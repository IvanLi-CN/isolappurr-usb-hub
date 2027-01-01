//! Exercise production TPS55288 setpoint conversion without ESP HAL.
use isolapurr_firmware_core::pd_i2c::{
    PowerRequest, PowerSetpoint, ProtocolStatus, Sw2303ActiveProtocol,
};

const TPS55288_ADDR_7BIT: u8 = 0x74;

mod power_config {
    pub use isolapurr_firmware_core::power_config::{LightLoadMode, TpsCdcRise};
}

#[allow(dead_code)]
#[path = "../../../src/pd_i2c/tps55288.rs"]
mod tps55288_impl;

fn request(voltage_mv: u16, current_ma: u16, protocol: ProtocolStatus) -> PowerRequest {
    PowerRequest {
        fast_protocol: true,
        fast_voltage: true,
        protocol_status: protocol,
        cc_attached: true,
        v_req_mv: voltage_mv,
        i_req_ma: current_ma,
        vbus_mv: Some(u32::from(voltage_mv)),
    }
}

#[test]
fn negotiated_pps_3a_contract_keeps_3000ma_iout_limit() {
    let setpoint = tps55288_impl::power_request_to_setpoint(request(
        12_500,
        3_000,
        ProtocolStatus::Active(Sw2303ActiveProtocol::Pps),
    ));

    assert_eq!(
        setpoint,
        PowerSetpoint {
            output_enabled: true,
            discharge_enabled: false,
            v_out_mv: 12_500,
            i_lim_ma: 3_000,
        }
    );
}

#[test]
fn fixed_5v_idle_request_keeps_3250ma_iout_limit() {
    let setpoint = tps55288_impl::power_request_to_setpoint(request(
        5_000,
        3_250,
        ProtocolStatus::Active(Sw2303ActiveProtocol::PdFixed),
    ));

    assert_eq!(setpoint.i_lim_ma, 3_250);
}

#[test]
fn current_limit_quantizes_down_without_subtracting_a_margin() {
    assert_eq!(tps55288_impl::quantize_ilim_ma_floor(0), 0);
    assert_eq!(tps55288_impl::quantize_ilim_ma_floor(3_000), 3_000);
    assert_eq!(tps55288_impl::quantize_ilim_ma_floor(3_049), 3_000);
    assert_eq!(tps55288_impl::quantize_ilim_ma_floor(3_250), 3_250);
    assert_eq!(tps55288_impl::quantize_ilim_ma_floor(6_350), 6_350);
    assert_eq!(tps55288_impl::quantize_ilim_ma_floor(7_000), 6_350);
}

#[test]
fn thermal_clamp_below_contract_still_limits_tps() {
    let pps_request = request(
        12_500,
        3_000,
        ProtocolStatus::Active(Sw2303ActiveProtocol::Pps),
    );

    assert_eq!(
        tps55288_impl::power_request_to_setpoint_with_current_limit(pps_request, 2_950).i_lim_ma,
        2_950
    );
    assert_eq!(
        tps55288_impl::power_request_to_setpoint_with_current_limit(pps_request, 2_999).i_lim_ma,
        2_950
    );
}
