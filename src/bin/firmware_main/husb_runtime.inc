{
    let config = esp_hal::Config::default().with_cpu_clock(CpuClock::max());
    let peripherals = esp_hal::init(config);
    // One PSRAM instance owns the peripheral; the allocator registers the same
    // mapped region, so the size report and the heap cannot disagree.
    let psram = esp_hal::psram::Psram::new(
        peripherals.PSRAM,
        esp_hal::psram::PsramConfig::default(),
    );
    #[cfg(feature = "net_http")]
    {
        let (_, psram_size_bytes) = psram.raw_parts();
        PSRAM_SIZE_BYTES.store(psram_size_bytes, Ordering::Release);
    }
    esp_alloc::heap_allocator!(#[esp_hal::ram(reclaimed)] size: 64 * 1024);
    esp_alloc::psram_allocator!(&psram);
    let timg0 = TimerGroup::new(peripherals.TIMG0);
    esp_rtos::start(timg0.timer0);
    info!(
        "boot: tps-husb profile={} (HUSB311 input TCPC + FUSB302 output PHY)",
        board_profile::COMPILED_PROFILE_NAME
    );

    // The common reset state is deliberately established before the buses,
    // the HUSB311, the display, Wi-Fi, or any profile controller exist.
    let _vin_en = Output::new(peripherals.GPIO34, Level::Low, OutputConfig::default());
    let _vin_sel = Output::new(peripherals.GPIO35, Level::Low, OutputConfig::default());
    let _vbus_gate = Output::new(peripherals.GPIO36, Level::Low, OutputConfig::default());
    let _ce_tps = Output::new(peripherals.GPIO37, Level::High, OutputConfig::default());
    let _p2_ced = Output::new(peripherals.GPIO2, Level::High, OutputConfig::default());
    let _p1_ced = Output::new(peripherals.GPIO4, Level::High, OutputConfig::default());
    let _p1_esp = Output::new(peripherals.GPIO5, Level::Low, OutputConfig::default());
    let _p1_en_n = Output::new(peripherals.GPIO16, Level::High, OutputConfig::default());
    let _blk = Output::new(peripherals.GPIO15, Level::High, OutputConfig::default());
    // Held low here so a mismatched board stays silent; the match-only path
    // below turns this pin into the LEDC tone output.
    let buzzer_pin = Output::new(peripherals.GPIO21, Level::Low, OutputConfig::default());
    let mut _gpio47 = Flex::new(peripherals.GPIO47);
    _gpio47.set_level(Level::High);
    _gpio47.set_output_enable(false);
    _gpio47.set_input_enable(true);

    #[cfg(feature = "net_http")]
    let device_names = net::init_device_names();

    // I2C0 carries the HUSB311 input TCPC (U10, 0x4E), the TPS55288, U17, and
    // U21-U23. I2C1 carries only the FUSB302 output PHY (U11, 0x22) and U13.
    let i2c0 = I2c::new(
        peripherals.I2C0,
        I2cConfig::default()
            .with_frequency(Rate::from_khz(400))
            .with_software_timeout(SoftwareTimeout::Transaction(Duration::from_millis(20))),
    )
    .unwrap()
    .with_sda(peripherals.GPIO39)
    .with_scl(peripherals.GPIO40)
    .into_async();
    let i2c1 = I2c::new(
        peripherals.I2C1,
        I2cConfig::default()
            .with_frequency(Rate::from_khz(400))
            .with_software_timeout(SoftwareTimeout::Transaction(Duration::from_millis(20))),
    )
    .unwrap()
    .with_sda(peripherals.GPIO8)
    .with_scl(peripherals.GPIO9)
    .into_async();
    let mut i2c0 = I2cAllowlist::new(i2c0);
    let mut i2c1 = TelemetryI2cAllowlist::new(i2c1);
    let observed = hardware_discovery::probe_topology(&mut i2c0, &mut i2c1).await;
    let discovery_state = observed.classify();
    let compatibility = observed.compatibility(board_profile::COMPILED_PROFILE);
    crate::set_hardware_discovery(observed);
    info!(
        "tps-husb discovery: state={} compatibility={}",
        discovery_state.as_str(),
        compatibility.as_str()
    );
    if !matches!(compatibility, ProfileCompatibility::Match) {
        #[cfg(feature = "net_http")]
        {
            let usb = UsbSerialJtag::new(
            peripherals.USB_DEVICE,
            peripherals.GPIO20,
            peripherals.GPIO19,
            UsbConfig::default(),
        )
        .expect("USB serial/JTAG init")
        .into_async();
            safe_mismatch_console(usb, observed, Some(device_names)).await;
        }
        #[cfg(not(feature = "net_http"))]
        loop {
            Timer::after_millis(1_000).await;
        }
    }

    // Bring up the read-only USB diagnostics channel before the sink task can
    // wait for a physical partner. A detached or faulty PD port must remain
    // observable instead of disappearing while startup blocks in CC detection.
    #[cfg(feature = "net_http")]
    {
        let usb = UsbSerialJtag::new(
            peripherals.USB_DEVICE,
            peripherals.GPIO20,
            peripherals.GPIO19,
            UsbConfig::default(),
        )
        .expect("USB serial/JTAG init")
        .into_async();
        _spawner.spawn(fusb_diagnostics_console(usb, observed, device_names).unwrap());
    }

    // U11 is on I2C1 (SDA/SCL); U10 and U14 share I2C0 (SDA2/SCL2).
    // Neither output GPIO is enabled until the Source task validates the
    // partner and completes the 5 V power-up sequence.
    let husb_i2c0_bus = HUSB_I2C0_BUS.init(embassy_sync_07::mutex::Mutex::new(i2c0));
    let husb_i2c1_bus = HUSB_I2C1_BUS.init(embassy_sync_07::mutex::Mutex::new(i2c1));
    let source_i2c = embassy_embedded_hal::shared_bus::asynch::i2c::I2cDevice::new(husb_i2c1_bus);
    let tps_i2c = embassy_embedded_hal::shared_bus::asynch::i2c::I2cDevice::new(husb_i2c0_bus);
    _spawner.spawn(husb_source_runtime_task(source_i2c, tps_i2c, _vbus_gate, _ce_tps).unwrap());
    _spawner.spawn(pd_heartbeat_task().unwrap());
    _spawner.spawn(husb311_input_runtime_task(embassy_embedded_hal::shared_bus::asynch::i2c::I2cDevice::new(husb_i2c0_bus), _vin_en, _vin_sel).unwrap());

    // Boot prompt tone. Only a verified match reaches this point, so the safe
    // mismatch path above never sounds the buzzer.
    let buzzer = LedcBuzzer::new_with_flex(peripherals.LEDC, buzzer_pin.into_flex())
        .expect("buzzer LEDC init");
    let mut prompt_tone = PromptToneManager::new(buzzer);
    prompt_tone.notify(SoundEvent::InitDone);
    info!(
        "buzzer: prompt_tone default freq={}Hz duty={}%",
        DEFAULT_FREQ_HZ, DEFAULT_DUTY_PCT
    );

    loop {
        let now_us = esp_hal::time::Instant::now()
            .duration_since_epoch()
            .as_micros();
        prompt_tone.tick(core::time::Duration::from_micros(now_us));
        Timer::after_millis(10).await;
    }
}
