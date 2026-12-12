use isolapurr_firmware_core::api_contract::{
    PORT_CAPABILITY_SCHEMA_V1, write_firmware_build_json, write_port_capabilities_json,
};
use isolapurr_firmware_core::hardware_discovery::write_hardware_descriptor_json;

fn write_info_json(
    body: &mut String,
    device_names: &DeviceNames,
    wifi: WifiState,
    display_name: Option<DeviceDisplayName>,
) {
    let mac = format_mac_lower(device_names.mac);
    let ipv4 = wifi.ipv4.map(format_ipv4);
    let wifi_state_s = wifi_state_str(wifi.state);
    let _ = core::write!(
        body,
        "{{\"device\":{{\"device_id\":\"{}\",\"hostname\":\"{}\",\"fqdn\":\"{}\",\"mac\":\"{}\",\"display_name\":",
        device_names.device_id.as_str(),
        device_names.hostname.as_str(),
        device_names.hostname_fqdn.as_str(),
        mac.as_str(),
    );
    match display_name {
        Some(name) => write_json_string(body, name.as_str()),
        None => body.push_str("null"),
    }
    let _ = core::write!(
        body,
        ",\"variant\":\"{}\",\"hardware\":",
        crate::board_profile::COMPILED_PROFILE_NAME,
    );
    let _ = write_hardware_descriptor_json(
        body,
        crate::board_profile::COMPILED_PROFILE,
        crate::hardware_discovery(),
    );
    let _ = core::write!(
        body,
        ",\"firmware\":{{\"name\":\"{}\",\"version\":\"{}\",\"build\":",
        env!("CARGO_PKG_NAME"),
        release_version(),
    );
    let _ = write_firmware_build_json(
        body,
        crate::BUILD_GIT_SHA_FULL,
        crate::BUILD_GIT_DIRTY == "true",
    );
    let _ = core::write!(
        body,
        "}},\"uptime_ms\":{},\"wifi\":{{\"state\":\"{}\",\"ipv4\":",
        uptime_ms(),
        wifi_state_s
    );
    match ipv4 {
        None => body.push_str("null"),
        Some(ip) => {
            let _ = core::write!(body, "\"{}\"", ip.as_str());
        }
    }
    let _ = core::write!(body, ",\"is_static\":{}", wifi.is_static);
    let _ = body.push_str("}},\"capabilities\":{\"identify\":true,\"device_name\":true}}");
}

fn write_port_telemetry_json(body: &mut String, telemetry: &ApiPortTelemetry) {
    let _ = core::write!(
        body,
        "{{\"status\":\"{}\",\"voltage_mv\":",
        telemetry.status.as_str(),
    );
    write_json_u32_or_null(body, telemetry.voltage_mv);
    let _ = body.push_str(",\"current_ma\":");
    write_json_u32_or_null(body, telemetry.current_ma);
    let _ = body.push_str(",\"power_mw\":");
    write_json_u32_or_null(body, telemetry.power_mw);
    let _ = core::write!(
        body,
        ",\"sample_uptime_ms\":{}}}",
        telemetry.sample_uptime_ms
    );
}

fn write_port_json(
    body: &mut String,
    port_id: ApiPortId,
    label: &str,
    port: &ApiPortSnapshot,
    capability_schema: Option<u8>,
) {
    let _ = body.push('{');
    if let Some(schema) = capability_schema {
        let _ = core::write!(body, "\"capability_schema\":{},", schema);
    }
    let _ = core::write!(
        body,
        "\"portId\":\"{}\",\"label\":\"{}\",\"telemetry\":",
        port_id.as_str(),
        label,
    );
    write_port_telemetry_json(body, &port.telemetry);
    let _ = body.push_str(",\"telemetry_raw\":");
    match port.telemetry_raw {
        Some(telemetry_raw) => write_port_telemetry_json(body, &telemetry_raw),
        None => {
            let _ = body.push_str("null");
        }
    }
    let _ = core::write!(
        body,
        ",\"state\":{{\"power_enabled\":{},\"data_connected\":{},\"replugging\":{},\"busy\":{}}},\"capabilities\":",
        if port.state.power_enabled {
            "true"
        } else {
            "false"
        },
        if port.state.data_connected {
            "true"
        } else {
            "false"
        },
        if port.state.replugging {
            "true"
        } else {
            "false"
        },
        if port.state.busy { "true" } else { "false" },
    );
    let _ = write_port_capabilities_json(body);
    let _ = body.push('}');
}

pub fn write_pd_diagnostics_json(
    body: &mut String,
    pd: &ApiPdSnapshot,
    idle_bias: &ApiIdleBiasSnapshot,
) {
    let _ = core::write!(
        body,
        "{{\"usb_c_power_enabled\":{},\"sw2303_i2c_allowed\":{},\"sw2303_profile_applied\":{},\"sw2303_stable_reads\":{},\"sw2303_error_latched\":{},\"tps_error_latched\":{},\"sw2303_readback_config\":",
        if pd.usb_c_power_enabled {
            "true"
        } else {
            "false"
        },
        if pd.sw2303_i2c_allowed {
            "true"
        } else {
            "false"
        },
        if pd.sw2303_profile_applied {
            "true"
        } else {
            "false"
        },
        pd.sw2303_stable_reads,
        if pd.sw2303_error_latched {
            "true"
        } else {
            "false"
        },
        if pd.tps_error_latched {
            "true"
        } else {
            "false"
        },
    );
    write_sw2303_readback_json(
        body,
        pd.sw2303_readback_config,
        pd.sw2303_readback_matches_config,
    );
    let _ = body.push_str(",\"sw2303_request\":{\"mv\":");
    write_json_u32_or_null(body, pd.sw2303_request_mv);
    let _ = body.push_str(",\"ma\":");
    write_json_u32_or_null(body, pd.sw2303_request_ma);
    let _ = body.push_str("},\"sw2303_vbus_mv\":");
    write_json_u32_or_null(body, pd.sw2303_vbus_mv);
    let _ = body.push_str(",\"sw2303_last_valid_request\":{\"mv\":");
    write_json_u32_or_null(body, pd.sw2303_last_valid_mv);
    let _ = body.push_str(",\"ma\":");
    write_json_u32_or_null(body, pd.sw2303_last_valid_ma);
    let _ = body.push_str("},\"active_protocol\":");
    match pd.active_protocol {
        Some(protocol) => write_json_string(body, protocol.as_str()),
        None => {
            let _ = body.push_str("null");
        }
    }
    let _ = body.push_str(",\"display\":{");
    write_usb_c_display_json(body, pd);
    let _ = body.push_str("},\"usb_c_actual\":");
    write_port_telemetry_json(body, &pd.usb_c_actual);
    let _ = body.push_str(",\"tps_setpoint\":{\"output_enabled\":");
    write_json_bool_or_null(body, pd.tps_setpoint_output_enabled);
    let _ = body.push_str(",\"discharge_enabled\":");
    write_json_bool_or_null(body, pd.tps_setpoint_discharge_enabled);
    let _ = body.push_str(",\"mv\":");
    write_json_u32_or_null(body, pd.tps_setpoint_mv);
    let _ = body.push_str(",\"iout_limit_ma\":");
    write_json_u32_or_null(body, pd.tps_setpoint_iout_limit_ma);
    let _ = body.push_str(",\"ilim_ma\":");
    write_json_u32_or_null(body, pd.tps_setpoint_iout_limit_ma);
    let _ = body.push_str("},\"tps_iout_limit_readback\":{\"enabled\":");
    write_json_bool_or_null(body, pd.tps_iout_limit_readback_enabled);
    let _ = body.push_str(",\"ma\":");
    write_json_u32_or_null(body, pd.tps_iout_limit_readback_ma);
    let _ = body.push_str("},\"thermal\":");
    write_thermal_json(body, &pd.thermal);
    let _ = body.push_str(",\"idle_bias\":");
    write_idle_bias_json(body, idle_bias);
    let _ = core::write!(
        body,
        ",\"runtime_recovery_count\":{},\"sample_uptime_ms\":{}}}",
        pd.runtime_recovery_count,
        pd.sample_uptime_ms
    );
}

fn write_thermal_json(body: &mut String, thermal: &isolapurr_usb_hub::thermal::ThermalTelemetry) {
    let _ = body.push_str("{\"sensors\":{\"mcu\":");
    write_thermal_sensor_json(body, thermal.sensors.mcu);
    let _ = body.push_str(",\"tmp112\":");
    write_thermal_sensor_json(body, thermal.sensors.tmp112);
    let _ = body.push_str("},\"hottest_temperature_deci_c\":");
    write_json_i32_or_null(body, thermal.hottest_temperature_deci_c.map(i32::from));
    let _ = body.push_str(",\"state\":");
    write_json_string(body, thermal.state.as_str());
    let _ = body.push_str(",\"reason\":");
    write_json_string(body, thermal.reason.as_str());
    let _ = core::write!(
        body,
        ",\"effective_power_watts\":{},\"sample_uptime_ms\":{}}}",
        thermal.effective_power_watts,
        thermal.sample_uptime_ms
    );
}

fn write_thermal_sensor_json(
    body: &mut String,
    sensor: isolapurr_usb_hub::thermal::ThermalSensorReading,
) {
    let _ = body.push_str("{\"temperature_deci_c\":");
    write_json_i32_or_null(body, sensor.temperature_deci_c.map(i32::from));
    let _ = body.push_str(",\"status\":");
    write_json_string(body, sensor.status.as_str());
    let _ = body.push('}');
}

fn write_usb_c_display_json(body: &mut String, pd: &ApiPdSnapshot) {
    let _ = body.push_str("\"mode\":{");
    write_usb_c_display_mode_json(body, pd.usb_c_display_mode);
    let _ = body.push('}');
    let _ = body.push_str(",\"measurements_visible\":");
    let _ = body.push_str(if pd.usb_c_display_measurements_visible {
        "true"
    } else {
        "false"
    });
    let _ = body.push_str(",\"badge\":{");
    write_usb_c_display_badge_json(body, pd.usb_c_display_badge);
    let _ = body.push('}');
}

fn write_usb_c_display_mode_json(
    body: &mut String,
    mode: isolapurr_usb_hub::display_ui::NormalUiPortMode,
) {
    let _ = body.push_str("\"kind\":");
    write_json_string(body, usb_c_display_mode_kind(mode));
    let _ = body.push_str(",\"label\":");
    let mut mode_buf = [0u8; isolapurr_usb_hub::display_ui::USB_C_DISPLAY_TEXT_CAPACITY];
    let len = isolapurr_usb_hub::display_ui::format_port_mode_text(mode, &mut mode_buf);
    let label = match mode {
        isolapurr_usb_hub::display_ui::NormalUiPortMode::Pd => "PD Fixed",
        isolapurr_usb_hub::display_ui::NormalUiPortMode::Unknown => "Unknown",
        _ => core::str::from_utf8(&mode_buf[..len]).unwrap_or("OFF"),
    };
    write_json_string(body, label);
}

fn write_usb_c_display_badge_json(
    body: &mut String,
    badge: isolapurr_usb_hub::display_ui::NormalUiPortBadge,
) {
    let _ = body.push_str("\"kind\":");
    write_json_string(body, usb_c_display_badge_kind(badge));
    let _ = body.push_str(",\"label\":");
    let mut badge_buf = [0u8; isolapurr_usb_hub::display_ui::USB_C_DISPLAY_TEXT_CAPACITY];
    let len = isolapurr_usb_hub::display_ui::format_port_badge_text(badge, &mut badge_buf);
    let label = core::str::from_utf8(&badge_buf[..len]).unwrap_or("---");
    write_json_string(body, label);
}

fn usb_c_display_mode_kind(mode: isolapurr_usb_hub::display_ui::NormalUiPortMode) -> &'static str {
    match mode {
        isolapurr_usb_hub::display_ui::NormalUiPortMode::UsbA => "off",
        isolapurr_usb_hub::display_ui::NormalUiPortMode::Pd => "pd",
        isolapurr_usb_hub::display_ui::NormalUiPortMode::Pps => "pps",
        isolapurr_usb_hub::display_ui::NormalUiPortMode::Dc => "dc",
        isolapurr_usb_hub::display_ui::NormalUiPortMode::ManualVoltageMv(_) => "dc",
        isolapurr_usb_hub::display_ui::NormalUiPortMode::Off => "off",
        isolapurr_usb_hub::display_ui::NormalUiPortMode::Unknown => "unknown",
    }
}

fn usb_c_display_badge_kind(
    badge: isolapurr_usb_hub::display_ui::NormalUiPortBadge,
) -> &'static str {
    match badge {
        isolapurr_usb_hub::display_ui::NormalUiPortBadge::VoltageMv(_) => "voltage",
        isolapurr_usb_hub::display_ui::NormalUiPortBadge::Focus => "focus",
        isolapurr_usb_hub::display_ui::NormalUiPortBadge::On => "on",
        isolapurr_usb_hub::display_ui::NormalUiPortBadge::Off => "off",
        isolapurr_usb_hub::display_ui::NormalUiPortBadge::Unknown => "unknown",
    }
}

pub fn write_idle_bias_json(body: &mut String, idle_bias: &ApiIdleBiasSnapshot) {
    let _ = core::write!(
        body,
        "{{\"correction_enabled\":{},\"dataset\":{{\"status\":\"{}\",\"min_voltage_mv\":{},\"max_voltage_mv\":{},\"step_mv\":{},\"point_count\":{},\"offsets_ma\":",
        if idle_bias.correction_enabled {
            "true"
        } else {
            "false"
        },
        if idle_bias.dataset_valid {
            "valid"
        } else {
            "missing"
        },
        idle_bias.metadata.min_voltage_mv,
        idle_bias.metadata.max_voltage_mv,
        idle_bias.metadata.step_mv,
        idle_bias.metadata.point_count,
    );
    if idle_bias.dataset_valid {
        let _ = body.push('[');
        for (index, offset_ma) in idle_bias.current_offsets_ma.iter().enumerate() {
            if index > 0 {
                let _ = body.push(',');
            }
            let _ = core::write!(body, "{}", offset_ma);
        }
        let _ = body.push(']');
    } else {
        let _ = body.push_str("null");
    }
    let _ = body.push_str("},\"current_applied_offset_ma\":");
    write_json_u32_or_null(body, idle_bias.current_applied_offset_ma);
    let _ = core::write!(
        body,
        ",\"run\":{{\"state\":\"{}\",\"completed_points\":{},\"point_count\":{},\"target_voltage_mv\":",
        idle_bias.run.state.as_str(),
        idle_bias.run.completed_points,
        idle_bias.run.point_count,
    );
    write_json_u32_or_null(body, idle_bias.run.target_voltage_mv.map(u32::from));
    let _ = body.push_str(",\"error\":");
    match idle_bias.run.error {
        Some(error) => {
            let _ = core::write!(body, "{{\"code\":\"{}\",\"message\":", error.as_str());
            write_json_string(body, error.message());
            let _ = body.push('}');
        }
        None => {
            let _ = body.push_str("null");
        }
    }
    let _ = body.push('}');
    let _ = body.push('}');
}

fn write_sw2303_readback_json(
    body: &mut String,
    readback: isolapurr_usb_hub::power_config::Sw2303CapabilityReadback,
    matches_config: bool,
) {
    let _ = core::write!(
        body,
        "{{\"available\":{},\"matches_config\":{},\"power_watts\":",
        if readback.available { "true" } else { "false" },
        if matches_config { "true" } else { "false" },
    );
    write_json_u32_or_null(body, readback.power_watts.map(|v| v as u32));
    let _ = body.push_str(",\"protocols\":{\"pd\":");
    write_json_bool_or_null(body, readback.pd_enabled);
    let _ = body.push_str(",\"qc20\":");
    write_json_bool_or_null(body, readback.qc20_enabled);
    let _ = body.push_str(",\"qc30\":");
    write_json_bool_or_null(body, readback.qc30_enabled);
    let _ = body.push_str(",\"fcp\":");
    write_json_bool_or_null(body, readback.fcp_enabled);
    let _ = body.push_str(",\"afc\":");
    write_json_bool_or_null(body, readback.afc_enabled);
    let _ = body.push_str(",\"scp\":");
    write_json_bool_or_null(body, readback.scp_enabled);
    let _ = body.push_str(",\"pe20\":");
    write_json_bool_or_null(body, readback.pe20_enabled);
    let _ = body.push_str(",\"bc12\":");
    write_json_bool_or_null(body, readback.bc12_enabled);
    let _ = body.push_str(",\"sfcp\":");
    write_json_bool_or_null(body, readback.sfcp_enabled);
    let _ = body.push_str("},\"pd\":{\"pps\":");
    write_json_bool_or_null(body, readback.pps_enabled);
    let _ = body.push_str(",\"fixed_voltages_mv\":[");
    write_fixed_voltage_json(body, readback.fixed_9v.unwrap_or(false), 9000);
    write_fixed_voltage_json(body, readback.fixed_12v.unwrap_or(false), 12000);
    write_fixed_voltage_json(body, readback.fixed_15v.unwrap_or(false), 15000);
    write_fixed_voltage_json(body, readback.fixed_20v.unwrap_or(false), 20000);
    let _ = body.push_str("]},\"current\":{\"pps3_limit_ma\":");
    write_json_u32_or_null(body, readback.pps3_limit_ma.map(u32::from));
    let _ = body.push_str(",\"pd_pps_5a\":");
    write_json_bool_or_null(body, readback.pd_pps_5a);
    let _ = body.push_str(",\"type_c_broadcast_ma\":");
    write_json_u32_or_null(body, readback.type_c_broadcast_ma.map(u32::from));
    let _ = body.push_str(",\"scp_limit_ma\":");
    write_json_u32_or_null(body, readback.scp_limit_ma.map(u32::from));
    let _ = body.push_str(",\"fcp_afc_sfcp_limit_ma\":");
    write_json_u32_or_null(body, readback.fcp_afc_sfcp_limit_ma.map(u32::from));
    let _ = body.push_str("},\"fast_charge\":{\"qc20_20v_enabled\":");
    write_json_bool_or_null(body, readback.qc20_20v_enabled);
    let _ = body.push_str(",\"qc30_20v_enabled\":");
    write_json_bool_or_null(body, readback.qc30_20v_enabled);
    let _ = body.push_str(",\"pe20_20v_enabled\":");
    write_json_bool_or_null(body, readback.pe20_20v_enabled);
    let _ = body.push_str(",\"non_pd_12v_enabled\":");
    write_json_bool_or_null(body, readback.non_pd_12v_enabled);
    let _ = body.push_str("}}");
}

pub fn write_power_config_json(body: &mut String, power: &ApiPowerSnapshot) {
    let cfg = power.config;
    let _ = core::write!(
        body,
        "{{\"hardware\":\"{}\",\"persisted\":{},\"tps_mode\":\"{}\",\"light_load_mode\":\"{}\",\"sw2303_line_compensation\":\"{}\",\"runtime\":{{\"output_enabled\":{},\"discharge_enabled\":{}}},\"capability\":{{\"profile\":\"full\",\"power_watts\":{},\"protocols\":{{\"pd\":{},\"qc20\":{},\"qc30\":{},\"fcp\":{},\"afc\":{},\"scp\":{},\"pe20\":{},\"bc12\":{},\"sfcp\":{}}},\"pd\":{{\"pps\":{},\"fixed_voltages_mv\":[",
        cfg.hardware.as_str(),
        if power.persisted { "true" } else { "false" },
        cfg.tps_mode.as_str(),
        cfg.light_load_mode.as_str(),
        cfg.sw2303_line_compensation.as_str(),
        if power.runtime_output_enabled {
            "true"
        } else {
            "false"
        },
        if power.runtime_discharge_enabled {
            "true"
        } else {
            "false"
        },
        cfg.capability.power_watts,
        cfg.capability.pd_enabled,
        cfg.capability.qc20_enabled,
        cfg.capability.qc30_enabled,
        cfg.capability.fcp_enabled,
        cfg.capability.afc_enabled,
        cfg.capability.scp_enabled,
        cfg.capability.pe20_enabled,
        cfg.capability.bc12_enabled,
        cfg.capability.sfcp_enabled,
        cfg.capability.pps_enabled,
    );
    write_fixed_voltage_json(body, cfg.capability.fixed_9v, 9000);
    write_fixed_voltage_json(body, cfg.capability.fixed_12v, 12000);
    write_fixed_voltage_json(body, cfg.capability.fixed_15v, 15000);
    write_fixed_voltage_json(body, cfg.capability.fixed_20v, 20000);
    let _ = body.push_str("]},\"current\":{");
    let _ = core::write!(
        body,
        "\"pps3_limit_ma\":{},\"pd_pps_5a\":{},\"type_c_broadcast_ma\":{},\"scp_limit_ma\":{},\"fcp_afc_sfcp_limit_ma\":{}",
        cfg.capability.current.pps3_limit_ma,
        cfg.capability.current.pd_pps_5a,
        cfg.capability.current.type_c_broadcast_ma,
        cfg.capability.current.scp_limit_ma,
        cfg.capability.current.fcp_afc_sfcp_limit_ma,
    );
    let _ = body.push_str("},\"fast_charge\":{");
    let _ = core::write!(
        body,
        "\"qc20_20v_enabled\":{},\"qc30_20v_enabled\":{},\"pe20_20v_enabled\":{},\"non_pd_12v_enabled\":{}",
        cfg.capability.fast_charge.qc20_20v_enabled,
        cfg.capability.fast_charge.qc30_20v_enabled,
        cfg.capability.fast_charge.pe20_20v_enabled,
        cfg.capability.fast_charge.non_pd_12v_enabled,
    );
    let _ = body.push_str("}}");
    let _ = core::write!(
        body,
        ",\"manual\":{{\"voltage_mv\":{},\"current_limit_ma\":{},\"usb_c_path_mode\":\"{}\",\"tps_cdc_rise_mv\":{},\"path_policy\":\"{}\"}},\"lock\":",
        cfg.manual.voltage_mv,
        cfg.manual.current_limit_ma,
        cfg.manual.usb_c_path_mode.as_str(),
        cfg.manual.tps_cdc_rise.rise_mv(),
        reported_manual_path_policy(power),
    );
    match power.lock {
        Some(lock) => {
            let _ = core::write!(
                body,
                "{{\"owner\":{},\"expires_at_ms\":{}}}",
                lock.owner,
                lock.expires_at_ms
            );
        }
        None => {
            let _ = body.push_str("null");
        }
    }
    let _ = body.push_str("}");
}

fn reported_manual_path_policy(power: &ApiPowerSnapshot) -> &'static str {
    if let Some(control) = power.last_path_control {
        return control.as_str();
    }

    if power.config.tps_mode != TpsMode::Manual {
        return "auto";
    }

    isolapurr_usb_hub::power_config::resolve_manual_path_control(
        power.config.manual.usb_c_path_mode,
        isolapurr_usb_hub::power_config::quantize_manual_voltage_mv(power.config.manual.voltage_mv),
        None,
    )
    .as_str()
}

fn write_fixed_voltage_json(body: &mut String, enabled: bool, mv: u32) {
    if !enabled {
        return;
    }
    if !body.ends_with('[') {
        let _ = body.push(',');
    }
    let _ = core::write!(body, "{}", mv);
}

fn write_json_bool_or_null(body: &mut String, v: Option<bool>) {
    match v {
        None => {
            let _ = body.push_str("null");
        }
        Some(true) => {
            let _ = body.push_str("true");
        }
        Some(false) => {
            let _ = body.push_str("false");
        }
    }
}

fn write_json_u32_or_null(body: &mut String, v: Option<u32>) {
    match v {
        None => {
            let _ = body.push_str("null");
        }
        Some(v) => {
            let _ = core::write!(body, "{}", v);
        }
    }
}

fn write_json_i32_or_null(body: &mut String, v: Option<i32>) {
    match v {
        None => {
            let _ = body.push_str("null");
        }
        Some(v) => {
            let _ = core::write!(body, "{}", v);
        }
    }
}

fn write_json_string(body: &mut String, value: &str) {
    let _ = body.push('"');
    for ch in value.chars() {
        match ch {
            '"' => {
                let _ = body.push_str("\\\"");
            }
            '\\' => {
                let _ = body.push_str("\\\\");
            }
            '\n' => {
                let _ = body.push_str("\\n");
            }
            '\r' => {
                let _ = body.push_str("\\r");
            }
            '\t' => {
                let _ = body.push_str("\\t");
            }
            ch if ch < ' ' => {
                let _ = core::write!(body, "\\u{:04x}", ch as u32);
            }
            ch => {
                let _ = body.push(ch);
            }
        }
    }
    let _ = body.push('"');
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApiActionError {
    Busy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApiPortDataActionError {
    Busy,
    PowerOff,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApiIdleBiasActionError {
    Busy,
    DatasetMissing,
}

const POWER_LOCK_TTL_MS: u64 = 15_000;
const IDENTIFY_RENDER_ACK_POLL_MS: u64 = 20;
const IDENTIFY_RENDER_ACK_TIMEOUT_MS: u64 = 1_000;

fn identify_sequence_matches(rendered: u32, requested: u32) -> bool {
    // A newer identify request supersedes an older one. It must not satisfy
    // the older request's first-frame acknowledgement while it waits for its
    // own generation.
    rendered == requested
}

pub async fn try_request_identify(
    api_state: &'static ApiSharedMutex,
) -> Result<u32, ApiActionError> {
    let mut guard = api_state.lock().await;
    if guard.pd.sw2303_error_latched
        || guard.pd.tps_error_latched
        || guard.pd.thermal.state.alarm_active()
        || !guard.identify_ui_ready
        || guard.ui_error_latched
        || guard.pending.settings_reset.is_some()
        || guard.pending.device_name.is_some()
        || guard.device_name_inflight
    {
        return Err(ApiActionError::Busy);
    }

    guard.identify_sequence = guard.identify_sequence.wrapping_add(1);
    guard.identify_requested_at_ms = uptime_ms();
    Ok(guard.identify_sequence)
}

pub async fn wait_for_identify_render(api_state: &'static ApiSharedMutex, sequence: u32) -> bool {
    let mut waited_ms = 0;
    while waited_ms < IDENTIFY_RENDER_ACK_TIMEOUT_MS {
        let state = api_state.lock().await;
        if state.identify_cancelled_sequence == sequence {
            return false;
        }
        if identify_sequence_matches(state.identify_rendered_sequence, sequence) {
            return true;
        }
        if state.ui_error_latched {
            return false;
        }
        drop(state);
        Timer::after(Duration::from_millis(IDENTIFY_RENDER_ACK_POLL_MS)).await;
        waited_ms += IDENTIFY_RENDER_ACK_POLL_MS;
    }
    let mut state = api_state.lock().await;
    if state.identify_cancelled_sequence == sequence {
        return false;
    }
    if identify_sequence_matches(state.identify_rendered_sequence, sequence) {
        return true;
    }
    if state.identify_sequence == sequence {
        state.identify_cancelled_sequence = sequence;
    }
    false
}

pub async fn try_set_power_lock(
    api_state: &'static ApiSharedMutex,
    owner: u32,
    acquire: bool,
) -> Result<(), ApiActionError> {
    let mut guard = api_state.lock().await;
    let now = uptime_ms();
    if let Some(lock) = guard.power.lock {
        if lock.expires_at_ms <= now {
            guard.power.lock = None;
        }
    }
    if acquire {
        if guard
            .power
            .lock
            .is_some_and(|lock| lock.owner != owner && lock.expires_at_ms > now)
        {
            return Err(ApiActionError::Busy);
        }
        guard.power.lock = Some(ApiPowerLock {
            owner,
            expires_at_ms: now + POWER_LOCK_TTL_MS,
        });
    } else if guard.power.lock.is_some_and(|lock| lock.owner == owner) {
        guard.power.lock = None;
    }
    Ok(())
}

pub async fn try_set_power_config(
    api_state: &'static ApiSharedMutex,
    command: ApiPowerConfigCommand,
    owner: Option<u32>,
) -> Result<(), ApiActionError> {
    let mut guard = api_state.lock().await;
    let now = uptime_ms();
    if let Some(lock) = guard.power.lock {
        if lock.expires_at_ms <= now {
            guard.power.lock = None;
        } else if owner != Some(lock.owner) {
            return Err(ApiActionError::Busy);
        }
    }
    if guard.pending.power_config.is_some()
        || guard.pending.power_runtime.is_some()
        || guard.pending.idle_bias.is_some()
        || guard.pending.settings_reset.is_some()
        || guard.pending.device_name.is_some()
        || guard.device_name_inflight
        || guard.idle_bias.run.state == ApiIdleBiasRunState::Running
    {
        return Err(ApiActionError::Busy);
    }
    crate::reset_power_config_result();
    guard.pending.power_config = Some(command);
    Ok(())
}

pub async fn try_set_power_runtime(
    api_state: &'static ApiSharedMutex,
    command: ApiPowerRuntimeCommand,
    owner: Option<u32>,
) -> Result<(), ApiActionError> {
    let mut guard = api_state.lock().await;
    let now = uptime_ms();
    if let Some(lock) = guard.power.lock {
        if lock.expires_at_ms <= now {
            guard.power.lock = None;
        } else if owner != Some(lock.owner) {
            return Err(ApiActionError::Busy);
        }
    }
    if guard.ports.port_c.state.busy
        || guard.pending.port_c.is_some()
        || guard.pending.usb_c_downstream_route.is_some()
        || guard.pending.power_config.is_some()
        || guard.pending.power_runtime.is_some()
        || guard.pending.idle_bias.is_some()
        || guard.pending.settings_reset.is_some()
        || guard.pending.device_name.is_some()
        || guard.device_name_inflight
        || guard.idle_bias.run.state == ApiIdleBiasRunState::Running
    {
        return Err(ApiActionError::Busy);
    }
    crate::reset_power_runtime_result();
    guard.pending.power_runtime = Some(command);
    Ok(())
}

pub async fn try_reset_settings(
    api_state: &'static ApiSharedMutex,
    scope: ApiSettingsResetScope,
    owner: Option<u32>,
) -> Result<(), ApiActionError> {
    let mut guard = api_state.lock().await;
    let now = uptime_ms();
    if let Some(lock) = guard.power.lock {
        if lock.expires_at_ms <= now {
            guard.power.lock = None;
        } else if owner != Some(lock.owner) {
            return Err(ApiActionError::Busy);
        }
    }
    if guard.ports.port_c.state.busy
        || guard.pending.port_c.is_some()
        || guard.pending.usb_c_downstream_route.is_some()
        || guard.pending.power_config.is_some()
        || guard.pending.power_runtime.is_some()
        || guard.pending.idle_bias.is_some()
        || guard.pending.settings_reset.is_some()
        || guard.pending.device_name.is_some()
        || guard.device_name_inflight
        || guard.idle_bias.run.state == ApiIdleBiasRunState::Running
    {
        return Err(ApiActionError::Busy);
    }
    crate::reset_settings_reset_result();
    guard.pending.settings_reset = Some(scope);
    Ok(())
}

pub async fn try_set_action(
    api_state: &'static ApiSharedMutex,
    port_id: ApiPortId,
    action: ApiPortAction,
) -> Result<(), ApiActionError> {
    let mut guard = api_state.lock().await;
    let port = match port_id {
        ApiPortId::PortA => guard.ports.port_a,
        ApiPortId::PortC => guard.ports.port_c,
    };

    if port.state.busy
        || (port_id == ApiPortId::PortC
            && (guard.pending.usb_c_downstream_route.is_some()
                || guard.pending.power_runtime.is_some()
                || guard.pending.settings_reset.is_some()
                || guard.pending.device_name.is_some()
                || guard.device_name_inflight
                || guard.pending.idle_bias.is_some()
                || guard.idle_bias.run.state == ApiIdleBiasRunState::Running))
    {
        return Err(ApiActionError::Busy);
    }

    let slot = match port_id {
        ApiPortId::PortA => &mut guard.pending.port_a,
        ApiPortId::PortC => &mut guard.pending.port_c,
    };
    // If a previous action is still pending, treat as busy.
    if slot.is_some() {
        return Err(ApiActionError::Busy);
    }
    *slot = Some(action);
    Ok(())
}

pub async fn try_set_data_action(
    api_state: &'static ApiSharedMutex,
    port_id: ApiPortId,
    connected: bool,
) -> Result<(), ApiPortDataActionError> {
    let guard = api_state.lock().await;
    let port = match port_id {
        ApiPortId::PortA => guard.ports.port_a,
        ApiPortId::PortC => guard.ports.port_c,
    };
    if !can_set_data(port, connected) {
        return Err(ApiPortDataActionError::PowerOff);
    }
    drop(guard);

    try_set_action(api_state, port_id, ApiPortAction::Data { connected })
        .await
        .map_err(|_| ApiPortDataActionError::Busy)
}

pub async fn try_set_device_name(
    api_state: &'static ApiSharedMutex,
    command: ApiDeviceNameCommand,
) -> Result<(), ApiActionError> {
    let mut guard = api_state.lock().await;
    if guard.pending.device_name.is_some()
        || guard.device_name_inflight
        || guard.pending.settings_reset.is_some()
        || guard.pending.power_config.is_some()
        || guard.pending.power_runtime.is_some()
        || guard.pending.usb_c_downstream_route.is_some()
        || guard.pending.idle_bias.is_some()
        || guard.idle_bias.run.state == ApiIdleBiasRunState::Running
    {
        return Err(ApiActionError::Busy);
    }
    crate::reset_device_name_result();
    guard.pending.device_name = Some(command);
    Ok(())
}

fn can_set_data(port: ApiPortSnapshot, connected: bool) -> bool {
    !connected || port.state.power_enabled
}

pub async fn try_set_usb_c_downstream_route(
    api_state: &'static ApiSharedMutex,
    route: UsbCDownstreamRoute,
) -> Result<(), ApiActionError> {
    let mut guard = api_state.lock().await;
    if guard.ports.port_c.state.busy
        || guard.pending.usb_c_downstream_route.is_some()
        || guard.pending.power_runtime.is_some()
        || guard.pending.idle_bias.is_some()
        || guard.pending.settings_reset.is_some()
        || guard.pending.device_name.is_some()
        || guard.device_name_inflight
        || guard.idle_bias.run.state == ApiIdleBiasRunState::Running
    {
        return Err(ApiActionError::Busy);
    }
    crate::reset_usb_c_route_result();
    guard.pending.usb_c_downstream_route = Some(route);
    Ok(())
}

pub async fn try_set_idle_bias(
    api_state: &'static ApiSharedMutex,
    command: ApiIdleBiasCommand,
    owner: Option<u32>,
) -> Result<(), ApiIdleBiasActionError> {
    let mut guard = api_state.lock().await;
    let now = uptime_ms();
    if let Some(lock) = guard.power.lock {
        if lock.expires_at_ms <= now {
            guard.power.lock = None;
        } else if owner != Some(lock.owner) {
            return Err(ApiIdleBiasActionError::Busy);
        }
    }
    if matches!(command, ApiIdleBiasCommand::SetCorrection { enabled: true })
        && !guard.idle_bias.dataset_valid
    {
        return Err(ApiIdleBiasActionError::DatasetMissing);
    }
    if guard.ports.port_c.state.busy
        || guard.pending.port_c.is_some()
        || guard.pending.usb_c_downstream_route.is_some()
        || guard.pending.power_config.is_some()
        || guard.pending.power_runtime.is_some()
        || guard.pending.idle_bias.is_some()
        || guard.pending.settings_reset.is_some()
        || guard.pending.device_name.is_some()
        || guard.device_name_inflight
        || guard.idle_bias.run.state == ApiIdleBiasRunState::Running
    {
        return Err(ApiIdleBiasActionError::Busy);
    }
    crate::reset_idle_bias_result();
    guard.pending.idle_bias = Some(command);
    Ok(())
}

pub async fn try_run_idle_bias(
    api_state: &'static ApiSharedMutex,
    owner: Option<u32>,
) -> Result<(), ApiActionError> {
    let mut guard = api_state.lock().await;
    let now = uptime_ms();
    if let Some(lock) = guard.power.lock {
        if lock.expires_at_ms <= now {
            guard.power.lock = None;
        } else if owner != Some(lock.owner) {
            return Err(ApiActionError::Busy);
        }
    }
    if guard.ports.port_c.state.busy
        || guard.pending.port_c.is_some()
        || guard.pending.usb_c_downstream_route.is_some()
        || guard.pending.power_config.is_some()
        || guard.pending.power_runtime.is_some()
        || guard.pending.idle_bias.is_some()
        || guard.pending.settings_reset.is_some()
        || guard.pending.device_name.is_some()
        || guard.device_name_inflight
        || guard.idle_bias.run.state == ApiIdleBiasRunState::Running
    {
        return Err(ApiActionError::Busy);
    }

    crate::reset_idle_bias_result();
    guard.pending.idle_bias = Some(ApiIdleBiasCommand::Run);
    guard.idle_bias.run = ApiIdleBiasRunSnapshot {
        state: ApiIdleBiasRunState::Running,
        completed_points: 0,
        point_count: guard.idle_bias.metadata.point_count,
        target_voltage_mv: Some(guard.idle_bias.metadata.min_voltage_mv),
        error: None,
    };
    Ok(())
}

async fn write_preflight_response(
    socket: &mut TcpSocket<'_>,
    origin: Option<&str>,
    requested_headers: Option<&str>,
    request_private_network: bool,
    device_names: &'static DeviceNames,
) -> Result<(), embassy_net::tcp::Error> {
    let allow_origin = cors_allow_origin(origin);

    let mut headers = String::new();
    if let Some(origin) = allow_origin {
        let _ = core::write!(
            headers,
            "Access-Control-Allow-Origin: {}\r\nVary: Origin\r\n",
            origin,
        );
    }

    let _ = headers.push_str("Access-Control-Allow-Methods: GET, POST, PUT, DELETE, OPTIONS\r\n");
    let _ = core::write!(
        headers,
        "Access-Control-Allow-Headers: {}\r\n",
        requested_headers.unwrap_or("Content-Type")
    );

    if request_private_network {
        let _ = headers.push_str("Access-Control-Allow-Private-Network: true\r\n");
        let _ = core::write!(
            headers,
            "Private-Network-Access-ID: {}\r\nPrivate-Network-Access-Name: {}\r\n",
            device_names.device_id.as_str(),
            device_names.hostname.as_str(),
        );
    }

    write_http_response(socket, "204 No Content", None, headers.as_str(), "").await?;
    Ok(())
}

async fn write_api_error(
    socket: &mut TcpSocket<'_>,
    status: &str,
    allow_origin: Option<&str>,
    code: &str,
    message: &str,
    retryable: bool,
) -> Result<(), embassy_net::tcp::Error> {
    let mut body = String::new();
    let _ = core::write!(
        body,
        "{{\"error\":{{\"code\":\"{}\",\"message\":\"{}\",\"retryable\":{}}}}}",
        code,
        message,
        if retryable { "true" } else { "false" }
    );
    write_json_response(socket, status, allow_origin, body.as_str()).await
}

async fn write_json_response(
    socket: &mut TcpSocket<'_>,
    status: &str,
    allow_origin: Option<&str>,
    body: &str,
) -> Result<(), embassy_net::tcp::Error> {
    let mut extra_headers = String::new();
    let _ = extra_headers.push_str("Cache-Control: no-store\r\n");
    if let Some(origin) = allow_origin {
        let _ = core::write!(
            extra_headers,
            "Access-Control-Allow-Origin: {}\r\nVary: Origin\r\n",
            origin,
        );
    }
    write_http_response(
        socket,
        status,
        Some("application/json; charset=utf-8"),
        extra_headers.as_str(),
        body,
    )
    .await
}

async fn write_plain_response(
    socket: &mut TcpSocket<'_>,
    status: &str,
    body: &str,
) -> Result<(), embassy_net::tcp::Error> {
    write_http_response(socket, status, Some("text/plain"), "", body).await
}

async fn write_http_response(
    socket: &mut TcpSocket<'_>,
    status: &str,
    content_type: Option<&str>,
    extra_headers: &str,
    body: &str,
) -> Result<(), embassy_net::tcp::Error> {
    let mut header = String::new();
    let _ = core::write!(header, "HTTP/1.1 {}\r\n", status);
    if let Some(ct) = content_type {
        let _ = core::write!(header, "Content-Type: {}\r\n", ct);
    }
    let _ = core::write!(header, "Content-Length: {}\r\n", body.as_bytes().len());
    let _ = header.push_str("Connection: close\r\n");
    let _ = header.push_str(extra_headers);
    let _ = header.push_str("\r\n");

    socket_write_all(socket, header.as_bytes()).await?;
    socket_write_all(socket, body.as_bytes()).await?;
    Ok(())
}

async fn socket_write_all(
    socket: &mut TcpSocket<'_>,
    mut buf: &[u8],
) -> Result<(), embassy_net::tcp::Error> {
    while !buf.is_empty() {
        let written = socket.write(buf).await?;
        if written == 0 {
            return Err(embassy_net::tcp::Error::ConnectionReset);
        }
        buf = &buf[written..];
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        ApiPortAction, ApiPortId, ApiPortSnapshot, can_set_data, identify_sequence_matches,
        parse_connected_query, write_port_json,
    };
    use alloc::string::String;

    #[test]
    fn identify_ack_requires_the_exact_generation() {
        assert!(identify_sequence_matches(7, 7));
        assert!(!identify_sequence_matches(8, 7));
        assert!(!identify_sequence_matches(7, 8));
    }

    #[test]
    fn data_query_requires_a_zero_or_one_connected_value() {
        assert_eq!(parse_connected_query("connected=1"), Some(true));
        assert_eq!(parse_connected_query("owner=7&connected=0"), Some(false));
        assert_eq!(parse_connected_query("connected=true"), None);
        assert_eq!(parse_connected_query("enabled=1"), None);
    }

    #[test]
    fn data_connect_rejects_a_powered_off_port_without_affecting_disconnects() {
        let port = ApiPortSnapshot::unknown();

        assert!(!can_set_data(port, true));
        assert!(can_set_data(port, false));
    }

    #[test]
    fn port_json_advertises_data_set_and_keeps_replug_separate() {
        let mut body = String::new();
        let mut port = ApiPortSnapshot::unknown();
        port.state.power_enabled = true;
        port.state.data_connected = true;

        write_port_json(
            &mut body,
            ApiPortId::PortA,
            "USB-A",
            &port,
            Some(PORT_CAPABILITY_SCHEMA_V1),
        );

        assert!(body.starts_with("{\"capability_schema\":1,"));
        assert!(body.contains("\"data_replug\":true"));
        assert!(body.contains("\"data_set\":true"));
        assert!(body.contains("\"data_connected\":true"));
        assert_ne!(
            ApiPortAction::Replug,
            ApiPortAction::Data { connected: false }
        );
    }
}

/// Render the host-facing input PD state for `input.pd_get`.
///
/// Reports the requested target and the established contract separately: the
/// target is what the operator asked for, the contract is what the source
/// actually agreed to. They differ while a request is in flight or after the
/// source rejected it.
pub fn write_input_pd_json(body: &mut String, default_protocol: &str) {
    use isolapurr_usb_hub::pd_i2c::usbpd_adapter::{
        input_pd_contract, input_pd_target, pd_keepalive_count, pd_refresh_failures, sink_status,
        source_pdos,
    };

    let target = input_pd_target();
    let _ = body.push_str("{\"manual\":");
    let _ = body.push_str(if target.is_some() { "true" } else { "false" });

    let _ = body.push_str(",\"target\":");
    match target {
        Some(t) => {
            let _ = core::write!(
                body,
                "{{\"protocol\":\"{}\",\"voltage_mv\":{},\"current_ma\":{}}}",
                t.protocol.as_str(),
                t.voltage_mv,
                t.current_ma
            );
        }
        None => {
            let _ = core::write!(
                body,
                "{{\"protocol\":\"{}\",\"voltage_mv\":9000,\"current_ma\":1000}}",
                default_protocol
            );
        }
    }

    let _ = body.push_str(",\"contract\":");
    // `SinkStatus` is a fixed vocabulary from the original 9 V policy, so its
    // name ("contract_9v_1a") is wrong once a host picks another voltage. The
    // status keeps the engine state; the protocol/voltage fields next to it
    // carry the truth.
    let status = sink_status();
    let _ = core::write!(body, "{{\"status\":\"{}\"", status.as_str());
    // The requested contract, as the firmware asked for it. Whether the
    // source honoured it can only be read off the supply: this board has no
    // input-side voltage sense.
    match input_pd_contract() {
        Some(c) => {
            let _ = core::write!(
                body,
                ",\"protocol\":\"{}\",\"voltage_mv\":{},\"current_ma\":{}",
                c.protocol.as_str(),
                c.voltage_mv,
                c.current_ma
            );
        }
        None => {
            let _ = body.push_str(",\"protocol\":null,\"voltage_mv\":null,\"current_ma\":null");
        }
    }
    let _ = body.push('}');

    let _ = core::write!(
        body,
        ",\"keepaliveCount\":{},\"refreshFailures\":{}",
        pd_keepalive_count(),
        pd_refresh_failures()
    );

    let _ = body.push_str(",\"sourcePdos\":[");
    let (entries, count) = source_pdos();
    for (index, pdo) in entries.iter().take(count).enumerate() {
        if index > 0 {
            let _ = body.push(',');
        }
        if pdo.is_pps {
            let _ = core::write!(
                body,
                "{{\"kind\":\"pps\",\"min_mv\":{},\"max_mv\":{},\"max_ma\":{}}}",
                pdo.lo_mv,
                pdo.hi_mv,
                pdo.max_ma
            );
        } else {
            let _ = core::write!(
                body,
                "{{\"kind\":\"fixed\",\"voltage_mv\":{},\"max_ma\":{}}}",
                pdo.lo_mv,
                pdo.max_ma
            );
        }
    }
    let _ = body.push_str("]}");
}
