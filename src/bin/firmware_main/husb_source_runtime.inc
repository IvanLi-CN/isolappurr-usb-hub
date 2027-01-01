type HusbI2cDevice = embassy_embedded_hal::shared_bus::asynch::i2c::I2cDevice<
    'static,
    embassy_sync_08::blocking_mutex::raw::NoopRawMutex,
    isolapurr_usb_hub::pd_i2c::I2cAllowlist<esp_hal::i2c::master::I2c<'static, esp_hal::Async>>,
>;
type HusbSourceI2cDevice = embassy_embedded_hal::shared_bus::asynch::i2c::I2cDevice<
    'static,
    embassy_sync_08::blocking_mutex::raw::NoopRawMutex,
    isolapurr_usb_hub::telemetry::TelemetryI2cAllowlist<
        esp_hal::i2c::master::I2c<'static, esp_hal::Async>,
    >,
>;

/// Drive the U11 FUSB302B Source port and its output power path.
///
/// One attach attempt is a session. A fault ends the session with the VBUS gate
/// and the TPS55288 output disabled, and the task re-arms instead of exiting: an
/// exited task is indistinguishable from a detached port and leaves the output
/// permanently dead.
#[cfg(feature = "board_tps_husb")]
#[embassy_executor::task]
async fn husb_source_runtime_task(
    mut i2c: HusbSourceI2cDevice,
    mut tps_i2c: HusbI2cDevice,
    mut vbus_gate: esp_hal::gpio::Output<'static>,
    mut ce_tps: esp_hal::gpio::Output<'static>,
) {
    use embassy_time::Timer;
    loop {
        source_session(&mut i2c, &mut tps_i2c, &mut vbus_gate, &mut ce_tps).await;
        source_stage(SOURCE_STAGE_DISABLED);
        source_restart();
        Timer::after_millis(1_000).await;
    }
}

#[cfg(feature = "board_tps_husb")]
async fn source_session(
    i2c: &mut HusbSourceI2cDevice,
    tps_i2c: &mut HusbI2cDevice,
    vbus_gate: &mut esp_hal::gpio::Output<'static>,
    ce_tps: &mut esp_hal::gpio::Output<'static>,
) {
    use embassy_time::{Duration, Instant, Timer};
    use fusb302::InterruptMasks;
    use isolapurr_firmware_core::pd_i2c::PowerSetpoint;
    use isolapurr_firmware_core::pd_source::{
        decode_request, source_header, SourceAction, SourceEvent, SourcePolicy, SourceState,
        MAX_CURRENT_MA_5A,
        PD_CONTROL_ACCEPT, PD_CONTROL_GET_SOURCE_CAP, PD_CONTROL_PS_RDY, PD_CONTROL_REJECT,
        PD_CONTROL_SOFT_RESET, PD_DATA_REQUEST, PD_DATA_SOURCE_CAPABILITIES,
    };
    use isolapurr_usb_hub::pd_i2c::tps55288::{
        apply_light_load_mode, apply_setpoint, TpsApplyState,
    };
    use isolapurr_usb_hub::power_config::LightLoadMode;

    // USB PD R3.2 Table 7.23 SPR timing limits.
    const PD_SRC_TRANSITION_WAIT_MS: u64 = 30;
    const PD_SRC_SETTLE_MAX_MS: u64 = 275;
    const PD_SRC_READY_MAX_MS: u64 = 285;
    const PD_SRC_TRANS_REQ_MAX_MS: u64 = 325;

    // Conservative first-stage board profile. 5 A / 100 W advertising needs a
    // separately qualified board/thermal profile and stays disabled here.
    const BOARD_CONVERSION_EFFICIENCY_PERCENT: u32 = 80;
    const BOARD_SYSTEM_RESERVE_MW: u32 = 1_000;
    const BOARD_CONSERVATIVE_MAX_CURRENT_MA: u16 = 3_000;
    const BOARD_MIN_OUTPUT_BUDGET_MW: u32 = 100;

    fn input_power_budget_mw() -> Option<u32> {
        let contract =
            isolapurr_usb_hub::pd_i2c::usbpd_adapter::input_pd_contract()?;
        let input_mw = contract
            .voltage_mv
            .saturating_mul(contract.current_ma)
            / 1_000;
        let converted_mw = input_mw.saturating_mul(BOARD_CONVERSION_EFFICIENCY_PERCENT) / 100;
        let budget_mw = converted_mw.saturating_sub(BOARD_SYSTEM_RESERVE_MW);
        (budget_mw >= BOARD_MIN_OUTPUT_BUDGET_MW).then_some(budget_mw)
    }

    fn source_setpoint_fault<E>(error: &tps55288::Error<E>) -> u8 {
        match error {
            tps55288::Error::I2c(_) => SOURCE_FAULT_SETPOINT_I2C,
            _ => SOURCE_FAULT_SETPOINT_RANGE,
        }
    }

    async fn capture_regs<I2C>(phy: &mut fusb302::Fusb302<I2C>)
    where
        I2C: embedded_hal_async::i2c::I2c,
    {
        use fusb302::Register;
        let mut a = [0xffu8; 4];
        let mut b = [0xffu8; 4];
        for (index, register) in [
            Register::Switches0,
            Register::Switches1,
            Register::Measure,
            Register::Control0,
        ]
        .iter()
        .enumerate()
        {
            a[index] = phy.read_register(*register).await.unwrap_or(0xff);
        }
        for (index, register) in [
            Register::Control1,
            Register::Control2,
            Register::Control3,
            Register::MaskA,
        ]
        .iter()
        .enumerate()
        {
            b[index] = phy.read_register(*register).await.unwrap_or(0xff);
        }
        source_regs(u32::from_be_bytes(a), u32::from_be_bytes(b));
    }

    async fn send_packet<I2C>(
        phy: &mut fusb302::Fusb302<I2C>,
        packet: &fusb302::PdPacket,
    ) -> Result<(), fusb302::Error<I2C::Error>>
    where
        I2C: embedded_hal_async::i2c::I2c,
    {
        if let Err(error) = phy.transmit(packet).await {
            if matches!(&error, fusb302::Error::TransmitFifoBusy) {
                let _ = phy.flush_fifos().await;
            }
            let code = match &error {
                fusb302::Error::I2c(bus) => {
                    source_i2c_error(classify_i2c_error(bus));
                    1
                }
                fusb302::Error::TransmitFifoBusy => 2,
                fusb302::Error::Packet(_) => 4,
                fusb302::Error::Receive(_) => 5,
            };
            source_tx_error(code);
            if let Ok(status) = phy.read_status().await {
                source_phy_status(status.status0, status.status1, status.status0a, status.status1a);
            }
            capture_regs(phy).await;
            return Err(error);
        }
        for _ in 0..10 {
            let interrupts = phy.read_interrupts().await?;
            if interrupts.interrupt_a & (1 << 2) != 0 {
                source_tx_error(0);
                source_tx();
                source_tx_header(packet.header());
                return Ok(());
            }
            if interrupts.interrupt_a & (1 << 4) != 0 {
                source_tx_error(3);
                if let Ok(status) = phy.read_status().await {
                    source_phy_status(status.status0, status.status1, status.status0a, status.status1a);
                }
                let _ = phy.flush_fifos().await;
                return Err(fusb302::Error::TransmitFifoBusy);
            }
            Timer::after_millis(2).await;
        }
        source_tx_error(2);
        let _ = phy.flush_fifos().await;
        Err(fusb302::Error::TransmitFifoBusy)
    }

    async fn send<I2C>(
        phy: &mut fusb302::Fusb302<I2C>,
        message_type: u8,
        message_id: u8,
        payload: &[u8],
    ) -> Result<(), fusb302::Error<I2C::Error>>
    where
        I2C: embedded_hal_async::i2c::I2c,
    {
        let data_objects = (payload.len() / 4) as u8;
        let packet = fusb302::PdPacket::new(
            fusb302::SopType::Sop,
            source_header(message_type, message_id, data_objects),
            payload,
        )
        .map_err(fusb302::Error::Packet)?;
        send_packet(phy, &packet).await
    }

    async fn send_source_capabilities<I2C>(
        phy: &mut fusb302::Fusb302<I2C>,
        message_id: &mut u8,
        capabilities: &[u8],
    ) -> Result<(), fusb302::Error<I2C::Error>>
    where
        I2C: embedded_hal_async::i2c::I2c,
    {
        send(phy, PD_DATA_SOURCE_CAPABILITIES, *message_id, capabilities).await?;
        *message_id = (*message_id + 1) & 7;
        Ok(())
    }

    /// PD2 header for a Cable Plug message (SOP'/SOP''): the power-role and
    /// data-role bits are the cable-plug indicator and stay clear.
    const fn cable_header(message_type: u8, message_id: u8, data_objects: u8) -> u16 {
        (message_type as u16 & 0x1f)
            | (1 << 6)
            | ((message_id as u16 & 0x7) << 9)
            | ((data_objects as u16 & 0x7) << 12)
    }

    /// Discover the cable plug over SOP' and, when present, the far-end plug
    /// over SOP''. 5 A requires the SOP' Cable VDO to advertise 5 A and any
    /// responding SOP'' plug to agree; anything else falls back to 3 A.
    async fn discover_cable<I2C>(
        phy: &mut fusb302::Fusb302<I2C>,
        active_cc: fusb302::CcPin,
    ) -> (u16, u8, u32, u32)
    where
        I2C: embedded_hal_async::i2c::I2c,
    {
        let vconn_cc = match active_cc {
            fusb302::CcPin::Cc1 => fusb302::CcPin::Cc2,
            fusb302::CcPin::Cc2 => fusb302::CcPin::Cc1,
        };
        if phy.set_vconn(Some(vconn_cc)).await.is_err() {
            source_cable_vconn(false);
            return (0, 0, 0, 0);
        }
        source_cable_vconn(true);
        // Give the cable e-marker time to power up from VCONN.
        Timer::after_millis(20).await;

        let mut message_id = 0u8;
        let mut plugs = 0u8;
        let mut vdo1 = 0u32;
        let mut vdo2 = 0u32;
        for (index, sop) in [fusb302::SopType::SopPrime, fusb302::SopType::SopDoublePrime]
            .into_iter()
            .enumerate()
        {
            let mut cable_vdo = 0u32;
            let mut found = false;
            for _ in 0..3 {
                // SVID 0xFF00 (USB PD), structured VDM, SVDM version 1.0,
                // object position 0, command type REQ (0), command Discover
                // Identity (1).
                let vdm_header = 0xff00_8001u32;
                let payload = vdm_header.to_le_bytes();
                let Ok(packet) = fusb302::PdPacket::new(
                    sop,
                    cable_header(15, message_id, 1),
                    &payload,
                ) else {
                    break;
                };
                source_cable_attempt();
                if send_packet(phy, &packet).await.is_err() {
                    break;
                }
                message_id = (message_id + 1) & 7;
                let mut response = None;
                for _ in 0..50 {
                    match phy.receive().await {
                        Ok(Some(packet)) => {
                            if packet.sop() != fusb302::SopType::Sop {
                                source_cable_rx(packet.header());
                            }
                            if packet.sop() == sop {
                                let header = packet.header();
                                if (header & 0x1f) == 15 {
                                    let payload = packet.payload();
                                    if payload.len() >= 4 {
                                        let vdm = u32::from_le_bytes([
                                            payload[0], payload[1], payload[2], payload[3],
                                        ]);
                                        let command = vdm & 0x3f;
                                        let command_type = (vdm >> 6) & 0x3;
                                        if (vdm >> 16) == 0xff00
                                        && command == 1
                                        && command_type == 1
                                        {
                                            response = Some(packet);
                                            break;
                                        }
                                    }
                                }
                            }
                        }
                        Ok(None) => Timer::after_millis(1).await,
                        Err(_) => break,
                    }
                }
                let Some(response) = response else { continue };
                let payload = response.payload();
                if payload.len() >= 20 {
                    cable_vdo = u32::from_le_bytes([
                        payload[16], payload[17], payload[18], payload[19],
                    ]);
                    found = true;
                    break;
                }
            }
            if found {
                plugs |= 1 << index;
                if index == 0 {
                    vdo1 = cable_vdo;
                } else {
                    vdo2 = cable_vdo;
                }
            }
        }
        let sop_prime_5a = (plugs & 0b01) != 0 && ((vdo1 >> 5) & 0x3) == 2;
        let sop_double_ok = (plugs & 0b10) == 0 || ((vdo2 >> 5) & 0x3) == 2;
        let current_ma = if sop_prime_5a && sop_double_ok {
            MAX_CURRENT_MA_5A
        } else if plugs != 0 {
            3_000
        } else {
            0
        };
        (current_ma, plugs, vdo1, vdo2)
    }

    /// Sample the FUSB302 VBUS comparator for the pre-enable external-VBUS
    /// safety check and restore the settled CC route.
    ///
    /// `configure_vbus_measurement` disconnects MEAS_CC1/2 as the data sheet
    /// requires, so the PHY cannot receive or transmit BMC again until the CC
    /// measurement and transmit routes are restored. Output voltage
    /// confirmation for contracts uses U17 INA226, not this comparator.
    async fn vbus_above<I2C>(
        phy: &mut fusb302::Fusb302<I2C>,
        threshold: fusb302::VbusThreshold,
        cc: fusb302::CcPin,
    ) -> Result<bool, ()>
    where
        I2C: embedded_hal_async::i2c::I2c,
    {
        let configured = match phy.configure_vbus_measurement(threshold).await {
            Ok(()) => true,
            Err(fusb302::Error::I2c(bus)) => {
                source_i2c_error(classify_i2c_error(&bus));
                false
            }
            Err(_) => false,
        };
        if configured {
            // The FUSB302 measure block needs a short settling interval after
            // switching from CC measurement to VBUS measurement.
            Timer::after_millis(2).await;
        }
        let mut result = Err(());
        if configured {
            match phy.read_vbus_comparator().await {
                Ok(comparator) => {
                    let above = matches!(comparator, fusb302::VbusComparator::AboveThreshold);
                    let status0 = match phy.read_status().await {
                        Ok(status) => {
                            source_phy_status(status.status0, status.status1, status.status0a, status.status1a);
                            Some(status.status0)
                        }
                        Err(fusb302::Error::I2c(bus)) => {
                            source_i2c_error(classify_i2c_error(&bus));
                            None
                        }
                        Err(_) => None,
                    };
                    source_vbus_dbg(threshold.mdac_step(), above, status0.unwrap_or(0xff));
                    if status0.is_some() {
                        result = Ok(above);
                    }
                }
                Err(fusb302::Error::I2c(bus)) => {
                    source_i2c_error(classify_i2c_error(&bus));
                }
                Err(_) => {}
            }
        }
        if let Err(error) = phy.set_measure_cc(Some(cc)).await {
            if let fusb302::Error::I2c(bus) = error {
                source_i2c_error(classify_i2c_error(&bus));
            }
            result = Err(());
        }
        if let Err(error) = phy.set_tx_cc(cc).await {
            if let fusb302::Error::I2c(bus) = error {
                source_i2c_error(classify_i2c_error(&bus));
            }
            result = Err(());
        }
        // Allow the BMC switch and measure block to settle before the next PD
        // packet. The VBUS comparator temporarily disconnects the active CC
        // route, and an immediate FIFO start can otherwise lose the first
        // Source_Capabilities preamble.
        Timer::after_millis(2).await;
        result
    }

    /// Return whether the active CC pin still sees an Rd termination.
    ///
    /// With HOST_CUR=3 A the FUSB302B host-detect table uses the CC comparator
    /// at 2.6 V (MDAC 0x3e): COMP=0 means attached, COMP=1 means detached.
    async fn cc_attached<I2C>(
        phy: &mut fusb302::Fusb302<I2C>,
        active_cc: fusb302::CcPin,
    ) -> Result<bool, ()>
    where
        I2C: embedded_hal_async::i2c::I2c,
    {
        phy.set_measure_cc(Some(active_cc)).await.map_err(|_| ())?;
        phy.configure_cc_measurement(0x3e).await.map_err(|_| ())?;
        Timer::after_millis(2).await;
        let status = phy.read_status().await.map_err(|_| ())?;
        source_phy_status(status.status0, status.status1, status.status0a, status.status1a);
        Ok(status.status0 & (1 << 5) == 0)
    }

    fn other_cc(active_cc: fusb302::CcPin) -> fusb302::CcPin {
        match active_cc {
            fusb302::CcPin::Cc1 => fusb302::CcPin::Cc2,
            fusb302::CcPin::Cc2 => fusb302::CcPin::Cc1,
        }
    }

    /// PD vSrcNew static window: 95%-105% of the negotiated Fixed PDO voltage.
    fn rail_within_contract(rail_mv: u16, target_mv: u16) -> bool {
        let lower = (target_mv as u32 * 95) / 100;
        let upper = (target_mv as u32 * 105) / 100;
        (rail_mv as u32) >= lower && (rail_mv as u32) <= upper
    }

    fn classify_tps_error<E>(error: &tps55288::Error<E>) -> u8
    where
        E: embedded_hal::i2c::Error,
    {
        match error {
            tps55288::Error::I2c(bus) => match bus.kind() {
                embedded_hal::i2c::ErrorKind::NoAcknowledge(_) => 2,
                _ => 3,
            },
            _ => 4,
        }
    }

    fn classify_i2c_error<E>(error: &E) -> u8
    where
        E: embedded_hal::i2c::Error,
    {
        match error.kind() {
            embedded_hal::i2c::ErrorKind::NoAcknowledge(_) => 1,
            embedded_hal::i2c::ErrorKind::Bus => 2,
            embedded_hal::i2c::ErrorKind::ArbitrationLoss => 3,
            embedded_hal::i2c::ErrorKind::Overrun => 4,
            _ => 5,
        }
    }

    async fn probe_tps(i2c: &mut HusbI2cDevice) -> u8 {
        let mut dev = tps55288::Tps55288::with_address(
            &mut *i2c,
            isolapurr_usb_hub::pd_i2c::TPS55288_ADDR_7BIT,
        );
        match dev.read_reg(tps55288::registers::addr::MODE).await {
            Ok(_) => 1,
            Err(error) => classify_tps_error(&error),
        }
    }

    /// Program the TPS55288 output slew rate to 2.5 mV/us, safely below the
    /// USB PD vSrcSlewPos limit of 30 mV/us. This is the device reset value,
    /// written explicitly so the contract transition does not depend on POR
    /// state after an abnormal shutdown.
    async fn configure_tps_slew(i2c: &mut HusbI2cDevice) -> bool {
        use tps55288::data_types::{OcpDelay, VoutSlewRate};
        let mut dev = tps55288::Tps55288::with_address(
            &mut *i2c,
            isolapurr_usb_hub::pd_i2c::TPS55288_ADDR_7BIT,
        );
        dev.set_vout_sr(VoutSlewRate::Sr2p5MvPerUs, OcpDelay::Us128)
            .await
            .is_ok()
    }

    /// Verify the TPS55288 is enabled and has no latched fault. Output voltage
    /// confirmation is U17 INA226; this only guards the converter state.
    async fn tps_protection_ready(i2c: &mut HusbI2cDevice) -> bool {
        use tps55288::registers::{addr, ModeBits};
        let mut dev = tps55288::Tps55288::with_address(
            &mut *i2c,
            isolapurr_usb_hub::pd_i2c::TPS55288_ADDR_7BIT,
        );
        let Ok((_, faults)) = dev.read_status().await else {
            return false;
        };
        if faults.short_circuit || faults.over_current || faults.over_voltage {
            return false;
        }
        let Ok(mode_raw) = dev.read_reg(addr::MODE).await else {
            return false;
        };
        if !ModeBits::from_bits_truncate(mode_raw).contains(ModeBits::OE) {
            return false;
        }
        true
    }

    /// U17 INA226 bus-voltage register (0x02), 1.25 mV/LSB, big endian.
    /// Initialize U17 before using its bus-voltage register. The tps-husb runtime
    /// does not include the normal UI sampler, so discovery alone leaves INA226
    /// in its reset/power-down configuration.
    async fn init_rail_monitor(i2c: &mut HusbI2cDevice) -> bool {
        let config = ina226::Config {
            avg: ina226::AVG::_16,
            vbusct: ina226::VBUSCT::_1100us,
            vshct: ina226::VSHCT::_1100us,
            mode: ina226::MODE::ShuntBusVoltageContinuous,
        };
        let mut monitor = ina226::INA226::new(
            &mut *i2c,
            isolapurr_usb_hub::telemetry::hardware::INA226_U17_ADDR_7BIT,
        );
        monitor.set_configuration(&config).await.is_ok()
            && monitor
                .set_callibration_raw(isolapurr_usb_hub::telemetry::hardware::U17_CALIBRATION)
                .await
                .is_ok()
    }

    async fn read_rail_mv(i2c: &mut HusbI2cDevice) -> Result<u16, ()> {
        let mut monitor = ina226::INA226::new(
            &mut *i2c,
            isolapurr_usb_hub::telemetry::hardware::INA226_U17_ADDR_7BIT,
        );
        // INA226 bus voltage LSB is 1.25 mV. Use u32 arithmetic: 20 V is
        // 16000 LSB and raw * 125 overflows u16 above ~5.2 V.
        monitor
            .bus_voltage_raw()
            .await
            .map(isolapurr_firmware_core::telemetry::ina226_bus_voltage_mv)
            .map_err(|_| ())
    }

    async fn rail_report(i2c: &mut HusbI2cDevice) -> (u8, u8) {
        let mut monitor = ina226::INA226::new(
            &mut *i2c,
            isolapurr_usb_hub::telemetry::hardware::INA226_U17_ADDR_7BIT,
        );
        let u17_config = monitor.configuration_raw().await.unwrap_or(0xffff);
        let u17_bus = monitor.bus_voltage_raw().await.unwrap_or(0xffff);
        source_u17_diag(((u17_config as u32) << 16) | u17_bus as u32);
        let mut dev = tps55288::Tps55288::with_address(
            &mut *i2c,
            isolapurr_usb_hub::pd_i2c::TPS55288_ADDR_7BIT,
        );
        let mode = dev.read_reg(tps55288::registers::addr::MODE).await.unwrap_or(0xff);
        let status = dev.read_reg(tps55288::registers::addr::STATUS).await.unwrap_or(0xff);
        let vout_fs = dev.read_reg(tps55288::registers::addr::VOUT_FS).await.unwrap_or(0xff);
        let vout_sr = dev.read_reg(tps55288::registers::addr::VOUT_SR).await.unwrap_or(0xff);
        let vout_mv = dev.get_vout_mv().await.unwrap_or(0);
        source_tps_diag(((vout_mv as u32) << 16) | ((vout_sr as u32) << 8) | vout_fs as u32);
        (mode, status)
    }

    /// Release the TPS55288 enable pull-down and wait until it answers on I2C.
    ///
    /// `CE_TPS` only releases the pull-down on the converter's EN/UVLO
    /// divider; the divider still has to sit above the enable threshold and the
    /// device needs its own start-up time before registers respond. Probing too
    /// early reports a NACK for a converter that is merely still starting.
    async fn wait_tps_ready(
        i2c: &mut HusbI2cDevice,
        ce_tps: &mut esp_hal::gpio::Output<'static>,
    ) -> bool {
        ce_tps.set_low();
        for _ in 0..20 {
            Timer::after_millis(10).await;
            if probe_tps(i2c).await == 1 {
                return true;
            }
        }
        false
    }

    async fn disable(
        tps_i2c: &mut HusbI2cDevice,
        tps_state: &mut TpsApplyState,
        vbus_gate: &mut esp_hal::gpio::Output<'static>,
        ce_tps: &mut esp_hal::gpio::Output<'static>,
    ) {
        vbus_gate.set_low();
        // Keep TPS55288 enabled while clearing OE and enabling DISCHG so
        // VOUT actually discharges. Hard-shutdown only when the I2C path is
        // unavailable, and then invalidate the cached TPS state because a
        // shutdown resets the device registers.
        if apply_setpoint(
            tps_i2c,
            tps_state,
            PowerSetpoint { output_enabled: false, discharge_enabled: true, v_out_mv: 5_000, i_lim_ma: 3_000 },
        ).await.is_err() {
            ce_tps.set_high();
            *tps_state = TpsApplyState::new();
        }
    }

    async fn wait_vbus_safe0v(i2c: &mut HusbI2cDevice) -> bool {
        for _ in 0..130 {
            Timer::after_millis(5).await;
            if let Ok(millivolts) = read_rail_mv(i2c).await {
                if millivolts <= 800 {
                    return true;
                }
            }
        }
        false
    }

    async fn enable_5v_output(
        tps_i2c: &mut HusbI2cDevice,
        tps_state: &mut TpsApplyState,
        vbus_gate: &mut esp_hal::gpio::Output<'static>,
        ce_tps: &mut esp_hal::gpio::Output<'static>,
        tps_before: Option<u8>,
    ) -> Result<(), u8> {
        let ready = wait_tps_ready(tps_i2c, ce_tps).await;
        if let Some(before) = tps_before {
            let after = if ready { 1 } else { probe_tps(tps_i2c).await };
            source_tps_probe(before, after);
        }
        if !ready {
            return Err(SOURCE_FAULT_SETPOINT_I2C);
        }
        if !configure_tps_slew(tps_i2c).await {
            return Err(SOURCE_FAULT_SETPOINT_I2C);
        }
        if apply_light_load_mode(tps_i2c, tps_state, LightLoadMode::Fpwm)
            .await
            .is_err()
        {
            return Err(SOURCE_FAULT_SETPOINT_I2C);
        }
        if let Err(error) = apply_setpoint(
            tps_i2c,
            tps_state,
            PowerSetpoint {
                output_enabled: true,
                discharge_enabled: false,
                v_out_mv: 5_000,
                i_lim_ma: 3_000,
            },
        )
        .await
        {
            return Err(source_setpoint_fault(&error));
        }
        vbus_gate.set_high();
        let mut rail_mv: Option<u16> = None;
        for _ in 0..40 {
            Timer::after_millis(5).await;
            if let Ok(sample) = read_rail_mv(tps_i2c).await {
                rail_mv = Some(sample);
            }
        }
        let (tps_mode, tps_status) = rail_report(tps_i2c).await;
        source_rail(rail_mv.unwrap_or(0), tps_mode, tps_status);
        if matches!(rail_mv, Some(sample) if rail_within_contract(sample, 5_000)) {
            Ok(())
        } else {
            Err(SOURCE_FAULT_VBUS_INVALID)
        }
    }

    source_session_reset();

    if !init_rail_monitor(tps_i2c).await {
        source_fault(SOURCE_FAULT_SETPOINT_I2C);
        return;
    }

    let tps_before = probe_tps(tps_i2c).await;
    let mut phy = fusb302::Fusb302::new(i2c);
    let Ok(_) = isolapurr_usb_hub::pd_i2c::fusb302::configure_source(&mut phy).await else {
        source_fault(SOURCE_FAULT_PHY_INIT);
        disable(tps_i2c, &mut TpsApplyState::new(), vbus_gate, ce_tps).await;
        return;
    };
    let mut tps_state = TpsApplyState::new();
    let mut message_id = 0u8;
    let mut current_contract_mv = 5_000u16;
    let mut max_current_ma: u16;
    let mut available_power_mw: u32;
    let mut capabilities: [u8; 20];
    let mut policy: SourcePolicy;

    loop {
        let toggle = match phy.take_toggle_result().await {
            Ok(Some(status)) => status,
            Ok(None) => {
                Timer::after_millis(5).await;
                continue;
            }
            Err(_) => {
                source_fault(SOURCE_FAULT_CC_SETTLE);
                disable(tps_i2c, &mut tps_state, vbus_gate, ce_tps).await;
                return;
            }
        };
        let active_cc = if matches!(
            toggle,
            fusb302::ToggleStatus::SourceCc1 | fusb302::ToggleStatus::SourceCc2
        ) {
            toggle.settled_cc()
        } else {
            None
        };
        let Some(active_cc) = active_cc else {
            if phy
                .arm_toggle_detection(fusb302::ToggleMode::Source)
                .await
                .is_err()
            {
                source_fault(SOURCE_FAULT_CC_SETTLE);
                disable(tps_i2c, &mut tps_state, vbus_gate, ce_tps).await;
                return;
            }
            continue;
        };
        source_cc(match active_cc {
            fusb302::CcPin::Cc1 => 1,
            fusb302::CcPin::Cc2 => 2,
        });
        if isolapurr_usb_hub::pd_i2c::fusb302::route_cc(&mut phy, active_cc, true)
            .await
            .is_err()
            || phy.flush_fifos().await.is_err()
            || phy.pd_reset().await.is_err()
            || phy.set_interrupt_masks(InterruptMasks::new(0xff, 0xc0, 0x01)).await.is_err()
        {
            source_fault(SOURCE_FAULT_CC_SETTLE);
            disable(tps_i2c, &mut tps_state, vbus_gate, ce_tps).await;
            return;
        }
        // With the default 80 uA Rp a real Rd (5.1 kOhm) sits at ~0.41 V
        // (BC_LVL=01), while an e-marker cable's Ra (1 kOhm) sits at ~0.08 V
        // (BC_LVL=00) and an open pin rises above 1.23 V (BC_LVL=11).
        Timer::after_millis(2).await;
        match phy.read_status().await {
            Ok(status) => {
                source_phy_status(status.status0, status.status1, status.status0a, status.status1a);
                if status.status0 & 0x03 != 0x01 {
                    source_fault(SOURCE_FAULT_CC_NOT_SINK);
                    disable(tps_i2c, &mut tps_state, vbus_gate, ce_tps).await;
                    return;
                }
            }
            Err(_) => {
                source_fault(SOURCE_FAULT_CC_SETTLE);
                disable(tps_i2c, &mut tps_state, vbus_gate, ce_tps).await;
                return;
            }
        }
        // Confirm the pin is still Rd after raising Rp to the 3 A setting.
        if phy.set_host_current(fusb302::HostCurrent::MilliAmps3000).await.is_err() {
            source_fault(SOURCE_FAULT_CC_SETTLE);
            disable(tps_i2c, &mut tps_state, vbus_gate, ce_tps).await;
            return;
        }
        Timer::after_millis(2).await;
        match phy.read_status().await {
            Ok(status) => {
                source_phy_status(status.status0, status.status1, status.status0a, status.status1a);
                if status.status0 & 0x03 != 0x03 {
                    source_fault(SOURCE_FAULT_CC_NOT_SINK);
                    disable(tps_i2c, &mut tps_state, vbus_gate, ce_tps).await;
                    return;
                }
            }
            Err(_) => {
                source_fault(SOURCE_FAULT_CC_SETTLE);
                disable(tps_i2c, &mut tps_state, vbus_gate, ce_tps).await;
                return;
            }
        }
        capture_regs(&mut phy).await;
        source_stage(SOURCE_STAGE_CC_SETTLED);
        // Discover the e-marker cable before advertising 5 A. Without a
        // confirmed 5 A cable the Source stays at the safe 3 A limit.
        let (cable_current_ma, plugs, vdo1, vdo2) = discover_cable(&mut phy, active_cc).await;
        source_cable(cable_current_ma, plugs, vdo1, vdo2);
        let cable_max_current_ma = if cable_current_ma >= MAX_CURRENT_MA_5A {
            MAX_CURRENT_MA_5A
        } else {
            3_000
        };
        max_current_ma = cable_max_current_ma.min(BOARD_CONSERVATIVE_MAX_CURRENT_MA);
        source_max_current(max_current_ma);
        let Some(budget_mw) = input_power_budget_mw() else {
            source_input_budget_mw(0);
            source_fault(SOURCE_FAULT_INPUT_BUDGET);
            disable(tps_i2c, &mut tps_state, vbus_gate, ce_tps).await;
            return;
        };
        available_power_mw = budget_mw;
        source_input_budget_mw(available_power_mw);
        policy = SourcePolicy::new_with_power_budget(max_current_ma, available_power_mw);
        capabilities = policy.capabilities().encode();
        let external_vbus = match vbus_above(&mut phy, fusb302::VbusThreshold::VSAFE5, active_cc).await {
            Ok(above) => above,
            Err(()) => {
                source_fault(SOURCE_FAULT_VBUS_INVALID);
                disable(tps_i2c, &mut tps_state, vbus_gate, ce_tps).await;
                return;
            }
        };
        if !matches!(policy.handle(SourceEvent::Attach { external_vbus }), SourceAction::EnableVbus5V) {
            source_fault(SOURCE_FAULT_EXTERNAL_VBUS);
            disable(tps_i2c, &mut tps_state, vbus_gate, ce_tps).await;
            return;
        }
        if let Err(fault) = enable_5v_output(
            tps_i2c,
            &mut tps_state,
            vbus_gate,
            ce_tps,
            Some(tps_before),
        )
        .await
        {
            source_fault(fault);
            disable(tps_i2c, &mut tps_state, vbus_gate, ce_tps).await;
            return;
        }
        source_stage(SOURCE_STAGE_VBUS_5V);
        // U17 INA226 on VOUT_TPS is the output-voltage confirmation source.
        // A failed or out-of-window INA226 read must never report VBUS valid.
        if !matches!(policy.handle(SourceEvent::VbusValid), SourceAction::SendSourceCapabilities) {
            source_fault(SOURCE_FAULT_VBUS_INVALID);
            disable(tps_i2c, &mut tps_state, vbus_gate, ce_tps).await;
            return;
        }
        // A sink may still be bringing up its PD receiver when VBUS first
        // becomes valid. Keep the 5 V source alive and repeat the initial
        // capabilities message with the same MessageID until GoodCRC arrives.
        let mut capabilities_sent = false;
        for _ in 0..3 {
            if send_source_capabilities(&mut phy, &mut message_id, &capabilities)
                .await
                .is_ok()
            {
                capabilities_sent = true;
                break;
            }
            Timer::after_millis(20).await;
        }
        if capabilities_sent {
            source_advertised(5);
            source_stage(SOURCE_STAGE_ADVERTISED);
        }

        let mut idle_ms = 0u16;
        loop {
            let packet = match phy.receive().await {
                Ok(Some(packet)) => packet,
                Ok(None) => {
                    Timer::after_millis(5).await;
                    if phy
                        .read_register(fusb302::Register::Status0A)
                        .await
                        .map(|value| value & 1 != 0)
                        .unwrap_or(false)
                    {
                        source_fault(SOURCE_FAULT_HARD_RESET);
                        let _ = phy.set_vconn(None).await;
                        let _ = phy.set_cc_pull(active_cc, fusb302::CcPull::Open).await;
                        let _ = phy
                            .set_cc_pull(other_cc(active_cc), fusb302::CcPull::Open)
                            .await;
                        Timer::after_millis(25).await;
                        disable(tps_i2c, &mut tps_state, vbus_gate, ce_tps).await;
                        if !wait_vbus_safe0v(tps_i2c).await {
                            source_fault(SOURCE_FAULT_HARD_RESET);
                            disable(tps_i2c, &mut tps_state, vbus_gate, ce_tps).await;
                            return;
                        }
                        Timer::after_millis(800).await;
                        let _ = phy.set_cc_pull(active_cc, fusb302::CcPull::Up).await;
                        let _ = phy.set_measure_cc(Some(active_cc)).await;
                        let _ = phy.set_tx_cc(active_cc).await;
                        let _ = phy.flush_fifos().await;
                        let _ = phy.pd_reset().await;
                        let _ = phy
                            .set_interrupt_masks(InterruptMasks::new(0xff, 0xc0, 0x01))
                            .await;
                        let attached = match cc_attached(&mut phy, active_cc).await {
                            Ok(attached) => attached,
                            Err(()) => {
                                source_fault(SOURCE_FAULT_CC_SETTLE);
                                disable(tps_i2c, &mut tps_state, vbus_gate, ce_tps).await;
                                return;
                            }
                        };
                        if !attached {
                            let _ = phy.set_vconn(None).await;
                            let _ = phy.set_cc_pull(active_cc, fusb302::CcPull::Open).await;
                            let _ = phy
                                .set_cc_pull(other_cc(active_cc), fusb302::CcPull::Open)
                                .await;
                            source_session_reset();
                            source_fault(SOURCE_FAULT_DETACH);
                            source_stage(SOURCE_STAGE_DETACHED);
                            disable(tps_i2c, &mut tps_state, vbus_gate, ce_tps).await;
                            let _ = phy.set_host_current(fusb302::HostCurrent::Default).await;
                            if phy
                                .arm_toggle_detection(fusb302::ToggleMode::Source)
                                .await
                                .is_err()
                            {
                                source_fault(SOURCE_FAULT_CC_SETTLE);
                            }
                            break;
                        }
                        let _ = phy.set_vconn(Some(other_cc(active_cc))).await;
                        if enable_5v_output(
                            tps_i2c,
                            &mut tps_state,
                            vbus_gate,
                            ce_tps,
                            None,
                        )
                        .await
                        .is_err()
                        {
                            source_fault(SOURCE_FAULT_HARD_RESET);
                            disable(tps_i2c, &mut tps_state, vbus_gate, ce_tps).await;
                            return;
                        }
                        policy = SourcePolicy::new_with_power_budget(max_current_ma, available_power_mw);
                        capabilities = policy.capabilities().encode();
                        message_id = 0;
                        current_contract_mv = 5_000;
                        source_contract(0, 0);
                        source_request(0, 0);
                        source_advertised(0);
                        source_stage(SOURCE_STAGE_VBUS_5V);
                        if !matches!(
                            policy.handle(SourceEvent::Attach {
                                external_vbus: false,
                            }),
                            SourceAction::EnableVbus5V
                        ) {
                            source_fault(SOURCE_FAULT_HARD_RESET);
                            disable(tps_i2c, &mut tps_state, vbus_gate, ce_tps).await;
                            return;
                        }
                        if !matches!(
                            policy.handle(SourceEvent::VbusValid),
                            SourceAction::SendSourceCapabilities
                        ) {
                            source_fault(SOURCE_FAULT_HARD_RESET);
                            disable(tps_i2c, &mut tps_state, vbus_gate, ce_tps).await;
                            return;
                        }
                        if send_source_capabilities(&mut phy, &mut message_id, &capabilities)
                            .await
                            .is_err()
                        {
                            source_fault(SOURCE_FAULT_TRANSMIT);
                            disable(tps_i2c, &mut tps_state, vbus_gate, ce_tps).await;
                            return;
                        }
                        source_advertised(5);
                        source_stage(SOURCE_STAGE_ADVERTISED);
                        source_fault(SOURCE_FAULT_NONE);
                        idle_ms = 0;
                        continue;
                    }
                    idle_ms = idle_ms.saturating_add(5);
                    if idle_ms < 100 {
                        continue;
                    }
                    idle_ms = 0;
                    if let Ok(live_mv) = read_rail_mv(tps_i2c).await {
                        if live_mv > 0 {
                            source_rail_mv(live_mv);
                        }
                    }
                    let attached = match cc_attached(&mut phy, active_cc).await {
                        Ok(attached) => attached,
                        Err(()) => {
                            source_fault(SOURCE_FAULT_RECEIVE);
                            disable(tps_i2c, &mut tps_state, vbus_gate, ce_tps).await;
                            return;
                        }
                    };
                    if !attached {
                        let _ = phy.set_vconn(None).await;
                        source_session_reset();
                        source_fault(SOURCE_FAULT_DETACH);
                        source_stage(SOURCE_STAGE_DETACHED);
                        disable(tps_i2c, &mut tps_state, vbus_gate, ce_tps).await;
                        if phy.set_host_current(fusb302::HostCurrent::Default).await.is_err()
                            || phy.arm_toggle_detection(fusb302::ToggleMode::Source).await.is_err()
                        {
                            source_fault(SOURCE_FAULT_CC_SETTLE);
                            return;
                        }
                        break;
                    }
                    // Source_Capabilities is a periodic broadcast while the
                    // source waits for the sink's Request message. A lost
                    // GoodCRC is not a regulator fault.
                    if matches!(policy.state(), SourceState::AdvertiseCapabilities) {
                        if send_source_capabilities(&mut phy, &mut message_id, &capabilities)
                            .await
                            .is_ok()
                        {
                            if !capabilities_sent {
                                capabilities_sent = true;
                                source_advertised(5);
                                source_stage(SOURCE_STAGE_ADVERTISED);
                            }
                        }
                    }
                    continue;
                }
                Err(_) => {
                    source_fault(SOURCE_FAULT_RECEIVE);
                    disable(tps_i2c, &mut tps_state, vbus_gate, ce_tps).await;
                    return;
                }
            };
            if packet.sop() != fusb302::SopType::Sop {
                continue;
            }
            idle_ms = 0;
            let header = packet.header();
            let message_type = (header & 0x1f) as u8;
            let payload = packet.payload();
            source_rx();
            source_rx_header(header);
            let action = if (header >> 12) & 7 == 1 && message_type == PD_DATA_REQUEST {
                match decode_request(payload) {
                    Ok(request) => {
                        match request
                            .object_position
                            .checked_sub(1)
                            .and_then(|index| policy.capabilities().get(index as usize))
                        {
                            Some(pdo) => source_request(pdo.voltage_mv, request.operating_current_ma),
                            None => source_request(0, request.operating_current_ma),
                        }
                        policy.handle(SourceEvent::Request(request))
                    }
                    Err(_) => SourceAction::SendReject,
                }
            } else if (header >> 12) & 7 == 0 && message_type == PD_CONTROL_GET_SOURCE_CAP {
                SourceAction::SendSourceCapabilities
            } else if (header >> 12) & 7 == 0 && message_type == PD_CONTROL_SOFT_RESET {
                policy.handle(SourceEvent::SoftReset)
            } else {
                SourceAction::None
            };
            match action {
                SourceAction::SendSourceCapabilities => {
                    if send_source_capabilities(&mut phy, &mut message_id, &capabilities)
                        .await
                        .is_err()
                    {
                        source_fault(SOURCE_FAULT_TRANSMIT);
                        disable(tps_i2c, &mut tps_state, vbus_gate, ce_tps).await;
                        return;
                    }
                }
                SourceAction::AcceptSoftReset => {
                    // PD R3.2 6.7.1.1: receiving Soft_Reset resets the
                    // transmitter MessageIDCounter to zero before Accept.
                    message_id = 0;
                    if send(&mut phy, PD_CONTROL_ACCEPT, message_id, &[]).await.is_err() {
                        source_fault(SOURCE_FAULT_TRANSMIT);
                        disable(tps_i2c, &mut tps_state, vbus_gate, ce_tps).await;
                        return;
                    }
                    message_id = (message_id + 1) & 7;
                    if send_source_capabilities(&mut phy, &mut message_id, &capabilities)
                        .await
                        .is_err()
                    {
                        source_fault(SOURCE_FAULT_TRANSMIT);
                        disable(tps_i2c, &mut tps_state, vbus_gate, ce_tps).await;
                        return;
                    }
                    source_advertised(5);
                    source_stage(SOURCE_STAGE_ADVERTISED);
                }
                SourceAction::SendReject => {
                    source_reject();
                    if send(&mut phy, PD_CONTROL_REJECT, message_id, &[]).await.is_err() {
                        source_fault(SOURCE_FAULT_TRANSMIT);
                        disable(tps_i2c, &mut tps_state, vbus_gate, ce_tps).await;
                        return;
                    }
                    message_id = (message_id + 1) & 7;
                }
                SourceAction::SendAccept => {
                    if send(&mut phy, PD_CONTROL_ACCEPT, message_id, &[]).await.is_err() {
                        source_fault(SOURCE_FAULT_TRANSMIT);
                        disable(tps_i2c, &mut tps_state, vbus_gate, ce_tps).await;
                        return;
                    }
                    // send() returns after I_TXSENT, which the FUSB302B sets
                    // only after it received the GoodCRC for the Accept.
                    let accept_goodcrc_at = Instant::now();
                    message_id = (message_id + 1) & 7;
                    source_stage(SOURCE_STAGE_ACCEPT_SENT);
                    let Some(contract) = policy.pending_contract() else { continue };
                    if !matches!(policy.handle(SourceEvent::AcceptSent), SourceAction::ConfigureOutput { .. }) { continue }
                    // PD R3.2 Table 7.23: wait tSrcTransition (25-35 ms)
                    // after the Accept GoodCRC before changing VBUS or the
                    // current-limit threshold. 30 ms leaves margin at both
                    // ends of the window.
                    Timer::after_millis(PD_SRC_TRANSITION_WAIT_MS).await;
                    let transition_start = Instant::now();
                    let settle_deadline =
                        transition_start + Duration::from_millis(PD_SRC_SETTLE_MAX_MS);
                    let ready_deadline =
                        transition_start + Duration::from_millis(PD_SRC_READY_MAX_MS);
                    let ps_rdy_deadline =
                        accept_goodcrc_at + Duration::from_millis(PD_SRC_TRANS_REQ_MAX_MS);
                    // Large single-step boosts couple a transient into the
                    // FUSB302 I2C link. Ramp in 2 V steps while keeping the
                    // negotiated current limit so 20 V transitions stay inside
                    // the PHY's operating envelope.
                    let mut ramp_mv = current_contract_mv;
                    while contract.voltage_mv > ramp_mv + 2_000 {
                        ramp_mv += 2_000;
                        if let Err(error) = apply_setpoint(tps_i2c, &mut tps_state, PowerSetpoint { output_enabled: true, discharge_enabled: false, v_out_mv: ramp_mv, i_lim_ma: contract.max_current_ma }).await {
                            source_fault(source_setpoint_fault(&error));
                            disable(tps_i2c, &mut tps_state, vbus_gate, ce_tps).await;
                            return;
                        }
                        Timer::after_millis(5).await;
                    }
                    if let Err(error) = apply_setpoint(tps_i2c, &mut tps_state, PowerSetpoint { output_enabled: true, discharge_enabled: false, v_out_mv: contract.voltage_mv, i_lim_ma: contract.max_current_ma }).await {
                        source_fault(source_setpoint_fault(&error));

                        disable(tps_i2c, &mut tps_state, vbus_gate, ce_tps).await;
                        return;
                    }
                    source_contract(contract.voltage_mv, contract.max_current_ma);
                    source_stage(SOURCE_STAGE_POWER_CONFIGURED);
                    if !matches!(policy.handle(SourceEvent::PowerConfigured), SourceAction::None) { continue }
                    let mut rail = 0u16;
                    let mut stable = false;
                    loop {
                        if Instant::now() >= settle_deadline {
                            break;
                        }
                        match read_rail_mv(tps_i2c).await {
                            Ok(sample) if rail_within_contract(sample, contract.voltage_mv) => {
                                rail = sample;
                                stable = true;
                                break;
                            }
                            Ok(sample) => {
                                rail = sample;
                            }
                            Err(()) => {}
                        }
                        if Instant::now() >= settle_deadline {
                            break;
                        }
                        Timer::after_millis(5).await;
                    }
                    source_rail_mv(rail);
                    let _ = rail_report(tps_i2c).await;
                    let tps_ready = tps_protection_ready(tps_i2c).await;
                    let final_rail = read_rail_mv(tps_i2c).await.ok();
                    let final_rail_ok = final_rail
                        .map(|sample| rail_within_contract(sample, contract.voltage_mv))
                        .unwrap_or(false);
                    if let Some(sample) = final_rail {
                        source_rail_mv(sample);
                    }
                    let vbus_ready = stable
                        && tps_ready
                        && final_rail_ok;
                    let ready_now = Instant::now();
                    if vbus_ready
                        && ready_now < ready_deadline
                        && ready_now < ps_rdy_deadline
                        && matches!(policy.handle(SourceEvent::PowerReady), SourceAction::SendPsRdy)
                    {
                        current_contract_mv = contract.voltage_mv;
                        if send(&mut phy, PD_CONTROL_PS_RDY, message_id, &[]).await.is_err() {
                            source_fault(SOURCE_FAULT_PS_RDY);
                            disable(tps_i2c, &mut tps_state, vbus_gate, ce_tps).await;
                            return;
                        }
                        message_id = (message_id + 1) & 7;
                        source_stage(SOURCE_STAGE_CONTRACT_READY);
                    } else {
                        source_fault(SOURCE_FAULT_VBUS_INVALID);
                        disable(tps_i2c, &mut tps_state, vbus_gate, ce_tps).await;
                        return;
                    }
                }
                SourceAction::EnableVbus5V
                | SourceAction::ConfigureOutput { .. }
                | SourceAction::SendPsRdy => {
                    source_fault(SOURCE_FAULT_PROTOCOL);
                    disable(tps_i2c, &mut tps_state, vbus_gate, ce_tps).await;
                    return;
                }
                SourceAction::None => {}
            }
        }
    }
}
