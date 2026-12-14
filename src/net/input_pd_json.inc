// Input-side PD JSON: the requested target, the contract the policy engine
// last established, the keep-alive counters, and the source's declared power
// data objects.
//
// Kept out of `http_response.rs` so each file stays under the repo's source
// length guard.

/// Render the host-facing input PD state for `input.pd_get`.
///
/// `default_protocol` labels the automatic target that applies while no manual
/// target is stored. `target` is what the operator asked for and `contract` is
/// the contract the policy engine requested after capability selection; its
/// `status` only reaches `contract_*` once the source answered Accept and
/// PS_RDY. Neither field measures the rail, which this board cannot sense.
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
