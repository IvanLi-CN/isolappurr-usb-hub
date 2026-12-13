// Host-specified input PD contract. `input` is the counterpart of the
// output-side `power` namespace: this one asks the upstream source for a
// voltage, `power` sets the downstream converter.
//
// Split out of `usb_console.inc` to keep each file under the repo's source
// length guard.

use isolapurr_usb_hub::pd_i2c::usbpd_adapter;

/// Handle one `input.pd_*` request, writing the JSONL response into `body`.
///
/// Returns `true` when the method was an `input.pd_*` request, so the caller
/// stops dispatching.
#[cfg(feature = "net_http")]
async fn dispatch_input_pd_method(
    request: &str,
    id: &str,
    body: &mut alloc::string::String,
    api_state: &'static net::ApiSharedMutex,
) -> bool {
    let matches = |name: &str| {
        let mut needle = alloc::string::String::new();
        let _ = write!(needle, "\"method\":\"{}\"", name);
        let mut spaced = alloc::string::String::new();
        let _ = write!(spaced, "\"method\": \"{}\"", name);
        request.contains(needle.as_str()) || request.contains(spaced.as_str())
    };

    if matches("input.pd_get") {
        write_input_pd_ok(body, id);
        return true;
    }

    if matches("input.pd_set") {
        match apply_input_pd_set(request, api_state).await {
            Ok(()) => write_input_pd_ok(body, id),
            Err((code, message)) => write_jsonl_error(body, id, code, message, false),
        }
        return true;
    }

    if matches("input.pd_clear") {
        usbpd_adapter::set_input_pd_target(None);
        usbpd_adapter::request_input_pd_renegotiation();
        write_input_pd_ok(body, id);
        return true;
    }

    if matches("input.pd_reset") {
        // The target is unchanged; bumping the refresh timer makes the policy
        // engine re-run capability selection on the next poll.
        usbpd_adapter::request_input_pd_renegotiation();
        write_input_pd_ok(body, id);
        return true;
    }

    false
}

#[cfg(feature = "net_http")]
fn write_input_pd_ok(body: &mut alloc::string::String, id: &str) {
    let _ = write!(body, "{{\"id\":{},\"ok\":true,\"result\":", id);
    net::write_input_pd_json(body, "pps");
    let _ = body.push('}');
}

#[cfg(feature = "net_http")]
/// Apply an `input.pd_set` request: validate the protocol, then store the
/// target for the PD task to pick up on its next capability selection.
///
/// Fails before mutating anything so a rejected request leaves the previous
/// target in place.
async fn apply_input_pd_set(
    request: &str,
    _api_state: &'static net::ApiSharedMutex,
) -> Result<(), (&'static str, &'static str)> {
    let protocol_text =
        extract_json_string(request, "protocol").ok_or(("bad_request", "missing protocol"))?;
    let protocol = usbpd_adapter::InputPdProtocol::parse(protocol_text.as_str())
        .ok_or(("bad_request", "protocol must be \"fixed\" or \"pps\""))?;
    let voltage_mv =
        extract_json_u32(request, "voltage_mv").ok_or(("bad_request", "missing voltage_mv"))?;
    if voltage_mv < usbpd_adapter::MIN_INPUT_PD_VOLTAGE_MV || voltage_mv > 48_000 {
        return Err(("out_of_range", "voltage_mv must be between 5000 and 48000"));
    }
    let current_ma = extract_json_u32(request, "current_ma").unwrap_or(0);

    usbpd_adapter::set_input_pd_target(Some(usbpd_adapter::InputPdTarget {
        protocol,
        voltage_mv,
        current_ma,
    }));
    usbpd_adapter::request_input_pd_renegotiation();
    Ok(())
}
