type HusbI2cDevice = embassy_embedded_hal::shared_bus::asynch::i2c::I2cDevice<
    'static,
    embassy_sync_07::blocking_mutex::raw::NoopRawMutex,
    isolapurr_usb_hub::pd_i2c::I2cAllowlist<esp_hal::i2c::master::I2c<'static, esp_hal::Async>>,
>;
type HusbSourceI2cDevice = embassy_embedded_hal::shared_bus::asynch::i2c::I2cDevice<
    'static,
    embassy_sync_07::blocking_mutex::raw::NoopRawMutex,
    isolapurr_usb_hub::telemetry::TelemetryI2cAllowlist<
        esp_hal::i2c::master::I2c<'static, esp_hal::Async>,
    >,
>;

#[cfg(feature = "board_tps_husb")]
#[embassy_executor::task]
async fn husb_source_runtime_task(
    i2c: HusbSourceI2cDevice,
    mut tps_i2c: HusbI2cDevice,
    mut vbus_gate: esp_hal::gpio::Output<'static>,
    mut ce_tps: esp_hal::gpio::Output<'static>,
) {
    use embassy_time::Timer;
    use isolapurr_firmware_core::pd_source::{
        FixedPdoSet, SourceAction, SourceEvent, SourcePolicy, decode_request,
        source_header, PD_CONTROL_ACCEPT, PD_CONTROL_GET_SOURCE_CAP, PD_CONTROL_PS_RDY,
        PD_CONTROL_REJECT, PD_CONTROL_SOFT_RESET, PD_DATA_REQUEST, PD_DATA_SOURCE_CAPABILITIES,
    };
    use isolapurr_firmware_core::pd_i2c::PowerSetpoint;
    use isolapurr_usb_hub::pd_i2c::tps55288::{TpsApplyState, apply_setpoint, stop_output_and_enable_discharge};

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
        .map_err(|_| fusb302::Error::Receive(fusb302::ReceiveError::InvalidSopToken(0)))?;
        phy.transmit(&packet).await
    }

    async fn disable(
        tps_i2c: &mut HusbI2cDevice,
        tps_state: &mut TpsApplyState,
        vbus_gate: &mut esp_hal::gpio::Output<'static>,
        ce_tps: &mut esp_hal::gpio::Output<'static>,
    ) {
        vbus_gate.set_low();
        ce_tps.set_high();
        let _ = apply_setpoint(
            tps_i2c,
            tps_state,
            PowerSetpoint { output_enabled: false, discharge_enabled: true, v_out_mv: 5_000, i_lim_ma: 3_000 },
        ).await;
        let _ = stop_output_and_enable_discharge(tps_i2c).await;
    }

    let mut phy = fusb302::Fusb302::new(i2c);
    let Ok(_) = isolapurr_usb_hub::pd_i2c::fusb302::configure_source(&mut phy).await else {
        ce_tps.set_high();
        vbus_gate.set_low();
        return;
    };
    let mut tps_state = TpsApplyState::new();
    let mut policy = SourcePolicy::new();
    let mut message_id = 0u8;
    let capabilities = FixedPdoSet::initial().encode();

    loop {
        let toggle = match phy.take_toggle_result().await {
            Ok(Some(status)) => status,
            Ok(None) => {
                Timer::after_millis(5).await;
                continue;
            }
            Err(_) => {
                disable(&mut tps_i2c, &mut tps_state, &mut vbus_gate, &mut ce_tps).await;
                return;
            }
        };
        if !matches!(toggle, fusb302::ToggleStatus::SourceCc1 | fusb302::ToggleStatus::SourceCc2) {
            continue;
        }
        let Some(active_cc) = toggle.settled_cc() else { continue };
        if phy.stop_toggle().await.is_err()
            || phy.set_measure_cc(Some(active_cc)).await.is_err()
            || phy.set_tx_cc(active_cc).await.is_err()
        {
            disable(&mut tps_i2c, &mut tps_state, &mut vbus_gate, &mut ce_tps).await;
            return;
        }
        let external_vbus = matches!(
            async {
                phy.configure_vbus_measurement(fusb302::VbusThreshold::VSAFE5).await.ok()?;
                phy.read_vbus_comparator().await.ok()
            }.await,
            Some(fusb302::VbusComparator::AboveThreshold)
        );
        if !matches!(policy.handle(SourceEvent::Attach { external_vbus }), SourceAction::EnableVbus5V) {
            disable(&mut tps_i2c, &mut tps_state, &mut vbus_gate, &mut ce_tps).await;
            return;
        }
        ce_tps.set_low();
        if apply_setpoint(&mut tps_i2c, &mut tps_state, PowerSetpoint { output_enabled: true, discharge_enabled: false, v_out_mv: 5_000, i_lim_ma: 3_000 }).await.is_err() {
            disable(&mut tps_i2c, &mut tps_state, &mut vbus_gate, &mut ce_tps).await;
            return;
        }
        vbus_gate.set_high();
        Timer::after_millis(30).await;
        let vbus_valid = phy.configure_vbus_measurement(fusb302::VbusThreshold::VSAFE5).await.is_ok()
            && matches!(phy.read_vbus_comparator().await, Ok(fusb302::VbusComparator::AboveThreshold));
        if !vbus_valid || !matches!(policy.handle(SourceEvent::VbusValid), SourceAction::SendSourceCapabilities) {
            disable(&mut tps_i2c, &mut tps_state, &mut vbus_gate, &mut ce_tps).await;
            return;
        }
        if send(&mut phy, PD_DATA_SOURCE_CAPABILITIES, message_id, &capabilities).await.is_err() {
            disable(&mut tps_i2c, &mut tps_state, &mut vbus_gate, &mut ce_tps).await;
            return;
        }
        message_id = (message_id + 1) & 7;

        loop {
            let receive = embassy_time::with_timeout(
                embassy_time::Duration::from_millis(100),
                phy.receive(),
            )
            .await;
            let Some(packet) = (match receive {
                Ok(Ok(packet)) => packet,
                Ok(Err(_)) => {
                    disable(&mut tps_i2c, &mut tps_state, &mut vbus_gate, &mut ce_tps).await;
                    return;
                }
                Err(_) => {
                    let status = match phy.read_status().await {
                        Ok(status) => status,
                        Err(_) => {
                            disable(&mut tps_i2c, &mut tps_state, &mut vbus_gate, &mut ce_tps).await;
                            return;
                        }
                    };
                    if status.status0 & (1 << 7) == 0 {
                        let _ = policy.handle(SourceEvent::Detach);
                        disable(&mut tps_i2c, &mut tps_state, &mut vbus_gate, &mut ce_tps).await;
                        if phy.arm_toggle_detection(fusb302::ToggleMode::Source).await.is_err() {
                            return;
                        }
                        break;
                    }
                    if status.status0a & 1 != 0 {
                        let _ = policy.handle(SourceEvent::HardReset);
                        disable(&mut tps_i2c, &mut tps_state, &mut vbus_gate, &mut ce_tps).await;
                        policy = SourcePolicy::new();
                        message_id = 0;
                        if phy.arm_toggle_detection(fusb302::ToggleMode::Source).await.is_err() {
                            return;
                        }
                        break;
                    }
                    continue;
                }
            }) else {
                continue;
            };
            let header = packet.header();
            let message_type = (header & 0x1f) as u8;
            let payload = packet.payload();
            let action = if (header >> 12) & 7 == 1 && message_type == PD_DATA_REQUEST {
                match decode_request(payload) {
                    Ok(request) => policy.handle(SourceEvent::Request(request)),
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
                    if send(&mut phy, PD_DATA_SOURCE_CAPABILITIES, message_id, &capabilities).await.is_err() {
                        disable(&mut tps_i2c, &mut tps_state, &mut vbus_gate, &mut ce_tps).await;
                        return;
                    }
                    message_id = (message_id + 1) & 7;
                }
                SourceAction::SendReject => {
                    if send(&mut phy, PD_CONTROL_REJECT, message_id, &[]).await.is_err() {
                        disable(&mut tps_i2c, &mut tps_state, &mut vbus_gate, &mut ce_tps).await;
                        return;
                    }
                    message_id = (message_id + 1) & 7;
                }
                SourceAction::SendAccept => {
                    if send(&mut phy, PD_CONTROL_ACCEPT, message_id, &[]).await.is_err() { disable(&mut tps_i2c, &mut tps_state, &mut vbus_gate, &mut ce_tps).await; return; }
                    message_id = (message_id + 1) & 7;
                    let Some(contract) = policy.pending_contract() else { continue };
                    if !matches!(policy.handle(SourceEvent::AcceptSent), SourceAction::ConfigureOutput { .. }) { continue; }
                    if apply_setpoint(&mut tps_i2c, &mut tps_state, PowerSetpoint { output_enabled: true, discharge_enabled: false, v_out_mv: contract.voltage_mv, i_lim_ma: contract.max_current_ma }).await.is_err() { disable(&mut tps_i2c, &mut tps_state, &mut vbus_gate, &mut ce_tps).await; return; }
                    Timer::after_millis(30).await;
                    if !matches!(policy.handle(SourceEvent::PowerConfigured), SourceAction::None) { continue; }
                    let threshold = fusb302::VbusThreshold::from_mdac_step((contract.voltage_mv / 420).saturating_sub(1) as u8);
                    let stable = threshold.is_some() && phy.configure_vbus_measurement(threshold.unwrap()).await.is_ok() && matches!(phy.read_vbus_comparator().await, Ok(fusb302::VbusComparator::AboveThreshold));
                    if stable && matches!(policy.handle(SourceEvent::PowerReady), SourceAction::SendPsRdy) {
                        if send(&mut phy, PD_CONTROL_PS_RDY, message_id, &[]).await.is_err() {
                            disable(&mut tps_i2c, &mut tps_state, &mut vbus_gate, &mut ce_tps).await;
                            return;
                        }
                        message_id = (message_id + 1) & 7;
                    } else {
                        disable(&mut tps_i2c, &mut tps_state, &mut vbus_gate, &mut ce_tps).await;
                        return;
                    }
                }
                SourceAction::SendHardReset | SourceAction::DisableVbus => { disable(&mut tps_i2c, &mut tps_state, &mut vbus_gate, &mut ce_tps).await; return; }
                _ => {}
            }
        }
    }
}
