---
title: TPS55288 IOUT_LIMIT follows negotiated contract current
module: firmware
problem_type: power-limit-mapping
component: tps55288
tags:
  - firmware
  - tps55288
  - usb-pd
  - pps
  - current-limit
status: active
related_specs:
  - dzcaw
symptoms:
  - A PPS 3 A contract reports TPS55288 iout_limit_ma 2950 instead of 3000.
  - A 5 V fixed 3250 mA idle request reports TPS55288 iout_limit_ma 3200 instead of 3250.
root_cause: Auto-follow quantization subtracted a 50 mA safety margin before flooring to the TPS55288 50 mA register grid.
resolution_type: quantization-fix
---

# TPS55288 IOUT_LIMIT follows negotiated contract current

## Context

On `tps-sw`, SW2303 negotiates the USB-PD/PPS contract and exposes the current request through `ctrl_icc` (`1000 mA + ctrl_icc * 50 mA`). Firmware polls that request and writes the TPS55288 `IOUT_LIMIT` register. In `auto_follow`, the SW2303 request is the negotiated contract current, not an owner-configured protection threshold.

## Symptoms

- A negotiated PPS `12500 mV @ 3000 mA` contract reports `tps_setpoint.iout_limit_ma=2950`.
- A `5000 mV @ 3250 mA` fixed idle request reports `tps_setpoint.iout_limit_ma=3200`.
- Expected TPS55288 behavior: the output stage enters constant-current regulation at the programmed `IOUT_LIMIT`, below the negotiated contract current, so a full-contract load can droop VBUS. This hardware effect remains a HIL verification item.

## Root cause

`quantize_ilim_ma_floor_with_margin` subtracted one TPS55288 `ILIM_LSB_MA` (50 mA) step before flooring to the 50 mA register grid. That extra subtraction turned an exact `3000 mA` contract into `2950 mA`.

## Resolution

Quantize the requested current down to the TPS55288 50 mA grid without subtracting an extra margin: clamp to `ILIM_MAX_MA` (`6350 mA`) and floor to the 50 mA step. Apply the runtime thermal power clamp before quantization so thermal protection can still lower the limit below the contract current. The production conversion is covered by `crates/isolapurr-firmware-core/tests/tps55288_setpoint.rs` for PPS 3 A, fixed 3250 mA, thermal-clamp, and quantization cases.

## Guardrails / Reuse notes

- Do not subtract a protection margin from a negotiated USB-PD/PPS contract current when writing TPS55288 `IOUT_LIMIT`; floor only to the register grid or to a lower thermal-clamped current limit.
- Do not lower advertised PPS current capability to match an accidental TPS `IOUT_LIMIT` shortfall; fix the setpoint mapping instead.
- Keep the thermal clamp before quantization and do not use this rule to bypass owner-configured manual current limits.

## References

- `docs/specs/dzcaw-usb-c-tps-power-config/SPEC.md`
- `docs/specs/dzcaw-usb-c-tps-power-config/IMPLEMENTATION.md`
- `src/pd_i2c/tps55288.rs`
- `src/bin/firmware_main/main_loop_pd.inc`
- `crates/isolapurr-firmware-core/tests/tps55288_setpoint.rs`
