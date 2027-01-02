/// Minimal console used before a profile can safely instantiate its runtime.
/// When `matched` is false it exposes only identity/diagnostics and never
/// touches power, route, EEPROM, or a PD controller. When `matched` is true
/// (verified `tps-husb`), it also serves input PD contract methods, including
/// `input.pd_set`/`pd_clear`/`pd_reset` writes.
#[cfg(feature = "net_http")]
async fn safe_mismatch_console(
    mut usb: UsbSerialJtag<'static, esp_hal::Async>,
    discovery: isolapurr_firmware_core::hardware_discovery::HardwareDiscoveryV1,
    device_names: Option<&'static net::DeviceNames>,
    matched: bool,
) -> ! {
    use embedded_io_async::Write as _;
    use isolapurr_firmware_core::hardware_discovery::write_hardware_descriptor_json;

    let mut rx = [0u8; 64];
    let mut line = [0u8; 256];
    let mut len = 0usize;
    loop {
        let n = usb.read_async(&mut rx).await.ok().unwrap_or(0);
        for byte in &rx[..n] {
            if *byte == b'\n' {
                let request = core::str::from_utf8(&line[..len]).unwrap_or("");
                let mut response = alloc::string::String::new();
                let id = parse_jsonl_id(request);
                // The input PD contract surface is served here rather than in
                // `usb_console_task` because the tps-husb runtime has no network
                // API state: without Wi-Fi there is no `ApiSharedMutex` to
                // service the rest of the JSONL methods.
                if handle_input_pd_request(request, id.as_str(), &mut response, matched) {
                    let _ = usb.write_all(response.as_bytes()).await;
                    let _ = usb.write_all(b"\n").await;
                    let _ = usb.flush_async().await;
                    len = 0;
                    continue;
                }
                let read_only = request.contains("\"method\":\"info\"")
                    || request.contains("\"method\": \"info\"")
                    || request.contains("\"method\":\"diagnostics\"")
                    || request.contains("\"method\": \"diagnostics\"")
                    || request.contains("\"method\":\"pd.diagnostics\"")
                    || request.contains("\"method\": \"pd.diagnostics\"");

                if !read_only {
                    if matched {
                        let _ = write!(
                            response,
                            "{{\"id\":{},\"ok\":false,\"error\":{{\"code\":\"not_supported\",\"message\":\"the tps-husb USB console serves info, diagnostics and the input PD contract; this method has no tps-husb implementation\",\"retryable\":false}}}}",
                            id.as_str()
                        );
                        let _ = usb.write_all(response.as_bytes()).await;
                        let _ = usb.write_all(b"\n").await;
                        let _ = usb.flush_async().await;
                        len = 0;
                        continue;
                    }
                    let _ = write!(
                        response,
                        "{{\"id\":{},\"ok\":false,\"error\":{{\"code\":\"safe_mismatch\",\"message\":\"Only info and diagnostics are available until the compiled profile matches the physical board.\",\"retryable\":false}}}}",
                        id.as_str()
                    );
                    let _ = usb.write_all(response.as_bytes()).await;
                    let _ = usb.write_all(b"\n").await;
                    let _ = usb.flush_async().await;
                    len = 0;
                    continue;
                }
                let _ = write!(
                    response,
                    "{{\"id\":{},\"ok\":true,\"result\":{{\"diagnostics\":true,\"device\":{{",
                    id.as_str()
                );
                if let Some(names) = device_names {
                    let _ = write!(response, "\"device_id\":\"");
                    response.push_str(names.device_id.as_str());
                    let _ = write!(response, "\",\"mac\":\"");
                    response.push_str(format_usb_mac_lower(names.mac).as_str());
                    let _ = write!(response, "\",");
                }
                let _ = write!(
                    response,
                    "\"variant\":\"{}\",\"firmware\":{{\"name\":\"{}\",\"version\":\"{}\"}},\"hardware\":",
                    crate::board_profile::COMPILED_PROFILE_NAME,
                    env!("CARGO_PKG_NAME"),
                    release_version(),
                );
                let _ = write_hardware_descriptor_json(
                    &mut response,
                    crate::board_profile::COMPILED_PROFILE,
                    discovery,
                );
                let _ = write!(
                    response,
                    ",\"pd\":{{\"inputSink\":\"{}\",\"stage\":\"{}\",\"cc\":\"0x{:02x}\",\"power\":\"0x{:02x}\",\"alert\":\"0x{:04x}\",\"softReset\":\"{}\",\"orientation\":{},\"drained\":{},\"beat\":{},\"rxBusErr\":{},\"rxProtoErr\":{},\"pdos\":{},\"fixedPdos\":{},\"ppsPdos\":{},\"requests\":{},\"keepalive\":{},\"getEvent\":{},\"maxFixedMv\":{},\"maxPpsMv\":{},\"rxPolls\":{},\"rxCount\":{},\"roleCtrl\":\"0x{:02x}\",\"rxDetect\":\"0x{:02x}\"}}",
                    isolapurr_usb_hub::pd_i2c::usbpd_adapter::sink_status().as_str(),
                    isolapurr_usb_hub::pd_i2c::usbpd_adapter::pd_stage(),
                    isolapurr_usb_hub::pd_i2c::usbpd_adapter::pd_cc_bits(),
                    isolapurr_usb_hub::pd_i2c::usbpd_adapter::pd_power_bits(),
                    isolapurr_usb_hub::pd_i2c::usbpd_adapter::pd_alert_bits(),
                    isolapurr_usb_hub::pd_i2c::usbpd_adapter::pd_soft_reset(),
                    isolapurr_usb_hub::pd_i2c::usbpd_adapter::pd_orientation(),
                    isolapurr_usb_hub::pd_i2c::usbpd_adapter::pd_drained(),
                    isolapurr_usb_hub::pd_i2c::usbpd_adapter::pd_heartbeat(),
                    isolapurr_usb_hub::pd_i2c::usbpd_adapter::pd_rx_bus_errors(),
                    isolapurr_usb_hub::pd_i2c::usbpd_adapter::pd_rx_protocol_errors(),
                    isolapurr_usb_hub::pd_i2c::usbpd_adapter::pd_pdo_counts().0,
                    isolapurr_usb_hub::pd_i2c::usbpd_adapter::pd_pdo_counts().1,
                    isolapurr_usb_hub::pd_i2c::usbpd_adapter::pd_pdo_counts().2,
                    isolapurr_usb_hub::pd_i2c::usbpd_adapter::pd_request_count(),
                    isolapurr_usb_hub::pd_i2c::usbpd_adapter::pd_keepalive_count(),
                    isolapurr_usb_hub::pd_i2c::usbpd_adapter::pd_get_event_count(),
                    isolapurr_usb_hub::pd_i2c::usbpd_adapter::pd_pdo_counts().3,
                    isolapurr_usb_hub::pd_i2c::usbpd_adapter::pd_pdo_counts().4,
                    isolapurr_usb_hub::pd_i2c::usbpd_adapter::pd_rx_polls(),
                    isolapurr_usb_hub::pd_i2c::usbpd_adapter::pd_rx_count(),
                    isolapurr_usb_hub::pd_i2c::usbpd_adapter::pd_role_control(),
                    isolapurr_usb_hub::pd_i2c::usbpd_adapter::pd_rx_detect(),
                );
                if matched {
                    let _ = write!(response, ",\"pdSource\":");
                    let _ = write_source_pd_json(&mut response);
                }
                response.push_str("}}}");
                let _ = usb.write_all(response.as_bytes()).await;
                let _ = usb.write_all(b"\n").await;
                let _ = usb.flush_async().await;
                len = 0;
            } else if *byte != b'\r' && len < line.len() {
                line[len] = *byte;
                len += 1;
            } else if len >= line.len() {
                len = 0;
            }
        }
    }
}

#[cfg(feature = "net_http")]
#[embassy_executor::task]
async fn fusb_diagnostics_console(
    usb: UsbSerialJtag<'static, esp_hal::Async>,
    discovery: isolapurr_firmware_core::hardware_discovery::HardwareDiscoveryV1,
    device_names: &'static net::DeviceNames,
) -> ! {
    safe_mismatch_console(usb, discovery, Some(device_names), false).await
}

/// Console for a verified `tps-husb` board.
///
/// The profile has no network API state, so this console is the only JSONL
/// surface: it serves identity, diagnostics (including the output-PD
/// snapshot) and the input PD contract methods, and answers every other
/// method with `not_supported` instead of the mismatch refusal.
#[cfg(feature = "net_http")]
#[embassy_executor::task]
async fn husb_console(
    usb: UsbSerialJtag<'static, esp_hal::Async>,
    discovery: isolapurr_firmware_core::hardware_discovery::HardwareDiscoveryV1,
    device_names: &'static net::DeviceNames,
) -> ! {
    safe_mismatch_console(usb, discovery, Some(device_names), true).await
}

/// Run U10 independently of boot diagnostics. A protocol or I2C fault must
/// end this task with VIN_USB disabled, never take down the boot task that
/// exposes the physical board identity.
#[cfg(feature = "board_tps_fusb")]
#[embassy_executor::task]
async fn fusb_input_runtime_task(
    i2c: I2cAllowlist<I2c<'static, esp_hal::Async>>,
    vin_en: Output<'static>,
    vin_sel: Output<'static>,
) {
    let mut phy = fusb302::Fusb302::new(i2c);
    let active_cc = match isolapurr_usb_hub::pd_i2c::fusb302::configure_sink(&mut phy).await {
        Ok(pin) => pin,
        Err(error) => {
            defmt::warn!(
                "tps-fusb U10 sink PHY setup failed: {:?}",
                defmt::Debug2Format(&error)
            );
            return;
        }
    };
    let driver = isolapurr_usb_hub::pd_i2c::usbpd_adapter::Fusb302UsbpdDriver::new(phy, active_cc);
    let dpm = isolapurr_usb_hub::pd_i2c::usbpd_adapter::FixedNineVoltSinkDpm::new(vin_en, vin_sel);
    let mut sink: usbpd::sink::policy_engine::Sink<
        _,
        isolapurr_usb_hub::pd_i2c::usbpd_adapter::EmbassyUsbPdTimer,
        _,
    > = usbpd::sink::policy_engine::Sink::new(driver, dpm);
    if let Err(error) = sink.run().await {
        defmt::warn!(
            "tps-fusb U10 sink policy stopped: {:?}",
            defmt::Debug2Format(&error)
        );
    }
}

/// Run the `tps-husb` U10 HUSB311 sink TCPC independently of boot diagnostics.
///
/// The HUSB311 is a pure PHY, so the MCU owns the PD policy: this task
/// configures the sink termination, enables the SOP receive path, and hands
/// the port to the shared `usbpd` sink policy engine. A protocol or I2C fault
/// must end this task with the input path disabled, never take down the task
/// that exposes the physical board identity.
#[cfg(feature = "board_tps_husb")]
/// Queue one SOP control message and report the transmit outcome as a code:
/// 1 = queued without a result, 2 = GoodCRC, 3 = failed, 4 = discarded,
/// 6 = bus write error, 7 = malformed packet.
async fn send_pd_message<I2C>(
    phy: &mut husb311::Husb311<I2C>,
    header: u16,
    payload: &[u8],
) -> u8
where
    I2C: embedded_hal_async::i2c::I2c,
{
    let Ok(packet) = husb311::PdPacket::new(husb311::FrameType::Sop, header, payload) else {
        return 7;
    };
    match phy.transmit(&packet).await {
        Ok(()) => {
            for _ in 0..60 {
                if let Ok(Some(result)) = phy.take_transmit_result().await {
                    return match result {
                        husb311::TransmitResult::Success => 2,
                        husb311::TransmitResult::Failed => 3,
                        husb311::TransmitResult::Discarded => 4,
                    };
                }
                Timer::after_millis(2).await;
            }
            1
        }
        Err(_) => 6,
    }
}

#[cfg(feature = "board_tps_husb")]
#[embassy_executor::task]
async fn pd_heartbeat_task() -> ! {
    loop {
        isolapurr_usb_hub::pd_i2c::usbpd_adapter::bump_pd_heartbeat();
        Timer::after_millis(100).await;
    }
}

#[cfg(feature = "board_tps_husb")]
#[embassy_executor::task]
async fn husb311_input_runtime_task(
    i2c: HusbI2cDevice,
    vin_en: Output<'static>,
    vin_sel: Output<'static>,
) {
    isolapurr_usb_hub::pd_i2c::usbpd_adapter::set_pd_stage(9);
    let mut phy = husb311::Husb311::new(i2c);
    if let Err(error) = phy.init().await {
        isolapurr_usb_hub::pd_i2c::usbpd_adapter::set_pd_stage(11);
        defmt::warn!(
            "tps-husb U10 TCPC init failed: {:?}",
            defmt::Debug2Format(&error)
        );
        return;
    }
    isolapurr_usb_hub::pd_i2c::usbpd_adapter::set_pd_stage(1);
    if let Err(error) = phy.set_role_control(husb311::RoleControl::SINK).await {
        isolapurr_usb_hub::pd_i2c::usbpd_adapter::set_pd_stage(12);
        defmt::warn!(
            "tps-husb U10 sink termination failed: {:?}",
            defmt::Debug2Format(&error)
        );
        return;
    }
    isolapurr_usb_hub::pd_i2c::usbpd_adapter::set_pd_stage(2);
    let receive = husb311::ReceiveSopMask {
        sop: true,
        hard_reset: true,
        ..husb311::ReceiveSopMask::NONE
    };
    if let Err(error) = phy.set_receive_detect(receive).await {
        isolapurr_usb_hub::pd_i2c::usbpd_adapter::set_pd_stage(13);
        defmt::warn!(
            "tps-husb U10 receive enable failed: {:?}",
            defmt::Debug2Format(&error)
        );
        return;
    }
    isolapurr_usb_hub::pd_i2c::usbpd_adapter::set_pd_stage(3);

    {
        let role = phy.role_control().await.unwrap_or(0xff);
        let rx = phy.receive_detect().await.unwrap_or(0xff);
        isolapurr_usb_hub::pd_i2c::usbpd_adapter::set_pd_config(role, rx);
    }

    // Do not consume the receive buffer here: a source advertises once per
    // attach, so anything already waiting is the advertisement this engine
    // needs. A drain would throw it away and leave the port deaf.
    isolapurr_usb_hub::pd_i2c::usbpd_adapter::set_pd_drained(0);

    // A source advertises once per attach. This firmware usually boots onto an
    // already-attached port, so that window has passed and the engine would
    // wait forever. A Soft Reset restarts the protocol without disturbing
    // VBUS, and it clears both message-ID counters so the engine's first frame
    // starts clean.
    let soft_reset = send_pd_message(&mut phy, 0x004D, &[]).await;
    isolapurr_usb_hub::pd_i2c::usbpd_adapter::set_pd_soft_reset(soft_reset);

    // The BMC transmitter follows TCPC_CONTROL.PLUG_ORIENT, and CC_STATUS
    // names the attached pin, so the orientation is read rather than guessed.
    let orientation = match phy.cc_status().await {
        Ok(cc) => cc.plug_orientation(),
        Err(_) => None,
    };
    let orientation = orientation.unwrap_or(false);
    let _ = phy.set_plug_orientation(orientation).await;
    isolapurr_usb_hub::pd_i2c::usbpd_adapter::set_pd_orientation(u8::from(orientation));

    let _ = phy
        .set_message_header_info(husb311::MessageHeaderInfo {
            power_role: husb311::PowerRole::Sink,
            data_role: husb311::DataRole::Ufp,
            pd_revision: husb311::PdRevision::Rev20,
            cable_plug: false,
        })
        .await;
    let driver = isolapurr_usb_hub::pd_i2c::usbpd_adapter::Husb311UsbpdDriver::new(phy);
    let dpm = isolapurr_usb_hub::pd_i2c::usbpd_adapter::FixedNineVoltSinkDpm::new(vin_en, vin_sel);
    let mut sink: usbpd::sink::policy_engine::Sink<
        _,
        isolapurr_usb_hub::pd_i2c::usbpd_adapter::EmbassyUsbPdTimer,
        _,
    > = usbpd::sink::policy_engine::Sink::new(driver, dpm);
    isolapurr_usb_hub::pd_i2c::usbpd_adapter::set_pd_stage(4);
    // Run the policy engine beside a heartbeat so a stall or reboot is visible
    // in the descriptor instead of looking like a healthy contract.
    let stopped = sink.run().await;
    if let Err(error) = stopped {
        // Expose the stop reason through the descriptor: the UART log is not
        // reachable from the host while the console owns the USB port.
        isolapurr_usb_hub::pd_i2c::usbpd_adapter::set_pd_stage(match error {
            usbpd::sink::policy_engine::Error::PortPartnerUnresponsive => 32,
            usbpd::sink::policy_engine::Error::Protocol(_) => 33,
        });
        defmt::warn!(
            "tps-husb U10 sink policy stopped: {:?}",
            defmt::Debug2Format(&error)
        );
    } else {
        isolapurr_usb_hub::pd_i2c::usbpd_adapter::set_pd_stage(31);
    }
}

/// Serve the `input.pd_*` JSONL methods.
///
/// `allow_write` is true only for the verified `tps-husb` console. In the safe
/// mismatch console it is false, so a mutating method returns `false` and the
/// caller's `safe_mismatch` refusal answers it.
///
/// Returns true when the method was an `input.pd_*` request, so the caller
/// stops before the diagnostics-only handling.
#[cfg(feature = "net_http")]
pub(crate) fn handle_input_pd_request(
    request: &str,
    id: &str,
    response: &mut alloc::string::String,
    allow_write: bool,
) -> bool {
    use isolapurr_usb_hub::pd_i2c::usbpd_adapter::{
        request_input_pd_renegotiation, set_input_pd_target,
    };

    fn has(request: &str, method: &str) -> bool {
        request.contains(&alloc::format!("\"method\":\"{method}\""))
            || request.contains(&alloc::format!("\"method\": \"{method}\""))
    }

    let matched = [
        "input.pd_get",
        "input.pd_set",
        "input.pd_clear",
        "input.pd_reset",
    ]
    .iter()
    .any(|method| has(request, method));
    if !matched {
        return false;
    }

    // The contract belongs to the `tps-husb` input policy engine; the other
    // profiles have no input PD surface to drive.
    if !cfg!(feature = "board_tps_husb") {
        write_jsonl_error(
            response,
            id,
            "not_supported",
            "input PD contracts are only available on the tps-husb profile",
            false,
        );
        return true;
    }

    if has(request, "input.pd_get") {
        let _ = write!(response, "{{\"id\":{},\"ok\":true,\"result\":", id);
        crate::net::write_input_pd_json(response, "pps");
        let _ = response.push('}');
        return true;
    }

    if !allow_write {
        return false;
    }

    if has(request, "input.pd_clear") {
        set_input_pd_target(None);
        request_input_pd_renegotiation();
        let _ = write!(response, "{{\"id\":{},\"ok\":true,\"result\":", id);
        crate::net::write_input_pd_json(response, "pps");
        let _ = response.push('}');
        return true;
    }

    if has(request, "input.pd_reset") {
        request_input_pd_renegotiation();
        let _ = write!(response, "{{\"id\":{},\"ok\":true,\"result\":", id);
        crate::net::write_input_pd_json(response, "pps");
        let _ = response.push('}');
        return true;
    }

    if has(request, "input.pd_set") {
        match parse_input_pd_set(request) {
            Ok(target) => {
                // Reject a target the source does not advertise before it is
                // stored: a deferred rejection would silently leave the port on
                // a 5 V fallback while the operator believes the request took
                // effect.
                if let Err((code, message)) = check_target_available(target) {
                    let _ = write!(
                        response,
                        "{{\"id\":{},\"ok\":false,\"error\":{{\"code\":\"{}\",\"message\":\"{}\",\"retryable\":false}}}}",
                        id, code, message
                    );
                    return true;
                }
                set_input_pd_target(Some(target));
                request_input_pd_renegotiation();
                let _ = write!(response, "{{\"id\":{},\"ok\":true,\"result\":", id);
                crate::net::write_input_pd_json(response, "pps");
                let _ = response.push('}');
            }
            Err((code, message)) => {
                let _ = write!(
                    response,
                    "{{\"id\":{},\"ok\":false,\"error\":{{\"code\":\"{}\",\"message\":\"{}\",\"retryable\":false}}}}",
                    id, code, message
                );
            }
        }
        return true;
    }

    false
}

/// Parse an `input.pd_set` body into a validated target.
///
/// Validation happens before any state change so a rejected request leaves the
/// previous target in place.
#[cfg(feature = "net_http")]
pub(crate) fn parse_input_pd_set(
    request: &str,
) -> Result<isolapurr_usb_hub::pd_i2c::usbpd_adapter::InputPdTarget, (&'static str, &'static str)> {
    use isolapurr_usb_hub::pd_i2c::usbpd_adapter::{InputPdProtocol, InputPdTarget};

    let protocol_text =
        extract_json_string(request, "protocol").ok_or(("bad_request", "missing protocol"))?;
    let protocol = InputPdProtocol::parse(protocol_text.as_str())
        .ok_or(("bad_request", "protocol must be fixed or pps"))?;
    let voltage_mv =
        extract_json_u32(request, "voltage_mv").ok_or(("bad_request", "missing voltage_mv"))?;
    if voltage_mv < isolapurr_usb_hub::pd_i2c::usbpd_adapter::MIN_INPUT_PD_VOLTAGE_MV
        || voltage_mv > isolapurr_usb_hub::pd_i2c::usbpd_adapter::MAX_INPUT_PD_VOLTAGE_MV
    {
        return Err(("out_of_range", "voltage_mv must be between 5000 and 21000"));
    }
    let current_ma = extract_json_u32(request, "current_ma").unwrap_or(0);
    if current_ma > isolapurr_usb_hub::pd_i2c::usbpd_adapter::MAX_INPUT_PD_CURRENT_MA {
        return Err(("out_of_range", "current_ma must be at most 5000"));
    }
    Ok(InputPdTarget {
        protocol,
        voltage_mv,
        current_ma,
    })
}

/// Verify that a requested target is covered by the capabilities the source
/// last advertised.
///
/// Fails closed when no capability list has been published yet: without one the
/// firmware cannot tell whether the request is satisfiable.
#[cfg(feature = "net_http")]
fn check_target_available(
    target: isolapurr_usb_hub::pd_i2c::usbpd_adapter::InputPdTarget,
) -> Result<(), (&'static str, &'static str)> {
    use isolapurr_usb_hub::pd_i2c::usbpd_adapter::InputPdProtocol;

    let (entries, count) = isolapurr_usb_hub::pd_i2c::usbpd_adapter::source_pdos();
    if count == 0 {
        return Err((
            "pdo_unavailable",
            "source capabilities have not been received yet",
        ));
    }
    for pdo in entries.iter().take(count) {
        match (target.protocol, pdo.is_pps) {
            (InputPdProtocol::Fixed, false) => {
                if pdo.lo_mv == target.voltage_mv
                    && (target.current_ma == 0 || target.current_ma <= pdo.max_ma)
                {
                    return Ok(());
                }
            }
            (InputPdProtocol::Pps, true) => {
                if target.voltage_mv >= pdo.lo_mv
                    && target.voltage_mv <= pdo.hi_mv
                    && (target.current_ma == 0 || target.current_ma <= pdo.max_ma)
                {
                    return Ok(());
                }
            }
            _ => {}
        }
    }
    Err((
        "pdo_unavailable",
        "the source does not advertise a matching capability",
    ))
}
