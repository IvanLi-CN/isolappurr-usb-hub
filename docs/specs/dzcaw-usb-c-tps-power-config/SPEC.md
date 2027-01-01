# USB-C TPS Power Config（#dzcaw）

## Background

The `tps-sw` hardware uses `SW2303` for USB-C protocol negotiation and
`TPS55288` for the programmable output stage. Existing firmware applied a fixed
SW2303 full profile and followed the negotiated SW2303 request into the TPS
setpoint. Operators needed a controlled way to persist and immediately apply
USB-C source capability and manual TPS bench settings without relying on
temporary firmware edits.

The USB-C INA226 sits upstream of the SW2303 path, so its raw current and power
readings also include the SW2303 empty-load draw. Operators need a device-level
calibration flow that measures this bias with USB-C disconnected and subtracts
it from the main USB-C telemetry without losing access to the raw INA226 data
for diagnostics.

## Goals

- Persist a SW2303-only power configuration record in EEPROM.
- Apply saved settings immediately through HTTP, Web Serial, and Local USB.
- Keep the API write model as a whole-config transaction.
- Preserve the current full SW2303 profile as the restore-defaults behavior.
- Provide a Web USB-C / Power settings page with host lock protection.
- Show the live USB-C source semantics on the Web Dashboard.
- Provide on-device preset and advanced power pages for the GC9307 settings
  menu.
- Provide a USB-C idle-bias calibration flow that stores a per-voltage EEPROM
  dataset, exposes raw plus corrected telemetry, and lets Web or CLI enable the
  correction explicitly.

## Non-Goals

- Runtime support for SW2305, VOOC, or non-SW2303 hardware.
- Per-field query updates for power settings.
- Fine-grained voltage/current editing from the two-button GC9307 UI.
- Bypassing SW2303 protection to make sink-side measurements appear valid.
- USB-A idle-bias calibration or per-port generalization in this release.

## Requirements

- `hardware` MUST accept only `sw2303` in this release.
- `tps_mode` MUST mean only the TPS output target source mode with values
  `auto_follow|manual`.
- `light_load_mode` MUST mean only the TPS55288 light-load switching mode
  with values `pfm|fpwm`.
- `manual.tps_cdc_rise_mv` MUST accept only
  `0|100|200|300|400|500|600|700`.
- `sw2303_line_compensation` MUST accept only
  `off|0mohm|50mohm|100mohm|150mohm`.
- The API and EEPROM MUST retain those existing raw fields and encodings. They
  MUST NOT gain a second persisted cable-resistance field.
- The owner-facing TPS manual-compensation value MUST be expressed as cable
  loop resistance: the `R29=10mΩ` sense resistor maps the raw
  `0|100|...|700mV` ladder to `0|20|...|140mΩ`.
- The owner-facing Auto follow value MUST be expressed as cable loop
  resistance using the existing `off|0|50|100|150mΩ` SW2303 choices.
- Each Web compensation help popover MUST include an independent calculator
  that accepts measured voltage drop in mV plus actual load current in mA and
  calculates `R_loop(mΩ)=ΔV(mV)×1000/I(mA)`. It MUST describe the resistance
  as the VBUS-plus-return-path loop, not a single conductor.
- A valid calculator result MUST update only the corresponding unsaved Web
  power setting. TPS manual-compensation results inside `Output mode` MUST
  wait for the existing `Save and apply` action before the shared runtime
  writes hardware state. SW2303 Auto follow results outside `Output mode`
  MAY continue using the shared runtime's background auto-apply path. TPS
  results MUST round down to `20mΩ` steps and clamp at `140mΩ`; SW2303
  results MUST round down to `50mΩ` steps and clamp at `150mΩ`. Invalid
  inputs, including zero or negative current, MUST not alter the form.
- The owner-facing CLI MUST accept `--cable-resistance-mohm` for the TPS
  manual ladder, preserve `--tps-cdc-rise-mv` as a mutually exclusive legacy
  input, and render both manual and Auto follow compensation in mΩ.
- Defaults MUST restore the full SW2303 profile: PD, PPS, QC2, QC3, FCP, AFC,
  SCP, PE2.0, BC1.2, SFCP, fixed 9/12/15/20 V PDOs, and 100 W cap.
- Manual TPS voltage MUST stay in the 3 V to 21 V range.
- Manual TPS current MUST be capped by both TPS capability and the 100 W product
  ceiling.
- Manual TPS output MUST target the banana / 2 mm output path by default.
- The Power surface MUST expose a runtime-only `Power` action for the USB-C /
  banana output stage that maps directly to TPS55288 `OE` and does not persist
  to EEPROM.
- The Power surface MAY expose TPS55288 `DISCHG` only as an advanced runtime
  control for the TPS output-off state, and MUST NOT present it as a fix for
  SW2303 high-voltage heating.
- The persisted power-config surface MUST store `light_load_mode` inside the
  existing EEPROM power record without changing record length or forcing a
  record wipe.
- Missing or legacy power-config EEPROM bytes for `light_load_mode` MUST decode
  as `pfm`.
- Power config get/set/defaults/reset-other MUST expose `light_load_mode` at
  the top level of the existing `power/config` payload instead of introducing a
  dedicated route or EEPROM record.
- Power config get/set/defaults/reset-other MUST expose
  `sw2303_line_compensation` at the top level of the existing `power/config`
  payload and `manual.tps_cdc_rise_mv` inside the existing manual object
  instead of introducing dedicated routes or records.
- Legacy EEPROM power-config records that predate the compensation fields MUST
  decode as `manual.tps_cdc_rise_mv=0` and
  `sw2303_line_compensation=50mohm` without wiping the record.
- TPS55288 cable compensation MUST be limited to internal `CDC[2:0]` control on
  register `0x05`; the current board MUST NOT expose or apply external CDC pin
  compensation.
- Firmware MUST preserve `SC_MASK`, `OCP_MASK`, `OVP_MASK`, and reserved bits
  when updating TPS55288 register `0x05`.
- SW2303 line compensation MUST remain an owner-facing single choice even
  though firmware expands it to register `0x14`, register `0xA4`, and register
  `0xAD bit7`.
- In `auto_follow`, firmware MUST force TPS cable compensation to `0V rise`
  and apply the saved SW2303 line-compensation value.
- In `auto_follow`, firmware MUST quantize the SW2303 request current down to TPS55288 `IOUT_LIMIT` 50 mA register steps without subtracting an additional safety margin, so a negotiated PPS 3 A contract programs `3000 mA` when the runtime thermal power cap permits a 3 A current limit; the applied `IOUT_LIMIT` MUST NOT be lower than the negotiated request except when 50 mA quantization, the `ILIM_MAX_MA` clamp, or the runtime thermal power cap yields a lower current limit.
- In `manual`, firmware MUST force SW2303 line compensation off and apply the
  saved TPS cable-compensation rise.
- Web UI MUST add `TPS cable compensation` inside `Output mode` between
  `Current limit` and `USB-C path`.
- Web UI MUST add `SW2303 line compensation` below `TPS light-load mode` with
  helper copy that makes clear the value applies in `Auto follow`.
- Owner-facing CLI MUST expose both saved settings and clearly state that the
  line-compensation setting applies in `Auto follow`.
- Saving `light_load_mode=fpwm` MUST immediately force TPS55288 light-load
  behavior through the `MODE` register while explicitly preserving the board's
  external-VCC and `0x74` I2C-address semantics.
- Saving `light_load_mode=pfm` MUST immediately return TPS55288 light-load
  control to the board strap semantics without disturbing `OE`, `DISCHG`, or
  unrelated MODE bits.
- USB-C manual path mode MUST have three values:
  - `default`: force-close when no valid SW2303 request exists, or when manual
    VOUT exceeds the SW2303 request; otherwise clear force bits and return path
    control to SW2303 automatic behavior.
  - `disconnect`: force-close unconditionally.
  - `force`: force-open unconditionally.
- HTTP, Web Serial, and Local USB MUST expose config get, config set, defaults,
  and lock commands.
- HTTP power-config writes MUST accept the full browser LAN request envelope,
  including request line, CORS/PNA-related headers, and the whole-config JSON
  payload, so Web saves behave the same as CLI and Local USB writes.
- Firmware MUST store USB-C idle-bias state in a dedicated EEPROM record that
  is independent from the main power-config record.
- The idle-bias dataset MUST sweep `3000..21000 mV` in `500 mV` steps for a
  total of `37` points.
- Missing, invalid, or CRC-mismatched idle-bias EEPROM data MUST boot as
  `dataset missing` with `correction disabled`.
- Firmware MUST expose USB-C raw INA226 telemetry and corrected telemetry at
  the same time; the main `/ports` telemetry surface MUST report corrected
  values while a sibling raw field preserves the original INA226 reading.
- Firmware MUST expose `/api/v1/pd-diagnostics.tps_setpoint.iout_limit_ma` as
  the applied TPS55288 `IOUT_LIMIT` output current limit setpoint, not as the
  TPS55288 `ILIM` pin average-inductor-current limit.
- Firmware MUST expose `/api/v1/pd-diagnostics.tps_iout_limit_readback` as the
  raw TPS55288 `IOUT_LIMIT` register readback used for CLI/API/HIL write-path
  verification.
- Firmware MUST sample MCU internal temperature plus TMP112 temperature at
  `0x48` on the existing PD diagnostics cadence and expose both only through
  `/api/v1/pd-diagnostics.thermal`; `/api/v1/ports` MUST NOT gain temperature
  fields.
- `/api/v1/pd-diagnostics.thermal` MUST expose
  `sensors.mcu|tmp112.{temperature_deci_c,status}`,
  `hottest_temperature_deci_c`, `state`, `reason`,
  `effective_power_watts`, and `sample_uptime_ms`.
- Thermal protection MUST be a runtime-only overlay over the saved power
  config. When the hottest valid sensor is above `80.0°C`, the runtime cap
  MUST follow `100W - 5W * ceil(T-80°C)` and the effective live cap MUST be
  `min(saved power_watts, thermal cap)`.
- Any thermal input above `100.0°C` MUST immediately force TPS output off and
  enter `shutdown`. After both sensors recover below `98.0°C` for three
  consecutive samples, the device MUST enter `rearm_required`, stop the
  repeating alarm, keep output off, and require a new explicit output-enable
  action before normal control resumes.
- A thermal read failure MAY reuse that sensor's last successful sample for up
  to three refresh periods. Past that stale window, the sensor MUST report
  `status=error`, the thermal state MUST become `sensor_fault`, and output MUST
  stay off until healthy samples resume and the operator re-enables output.
- Corrected USB-C current MUST clamp at `0 mA` after subtracting the
  interpolated idle-bias offset, and corrected USB-C power MUST be recomputed
  from raw voltage times corrected current.
- HTTP, Web Serial, and Local USB MUST expose idle-bias get, correction set,
  run, and clear commands.
- Idle-bias calibration MUST run as a device-side async sweep job with host
  lock and busy-state checks. Partial sweeps or EEPROM failures MUST preserve
  the previous dataset and restore the prior runtime configuration.
- Each idle-bias sweep point MUST hold the target output for about `1 s`,
  spending the first `500 ms` settling and averaging multiple samples across
  the final `500 ms`.
- Device-level `settings.reset scope=other` MUST erase the persisted power
  config EEPROM record, restore the runtime config to the full SW2303 defaults,
  report `persisted=false`, and preserve the Wi-Fi EEPROM record.
- Device-level `settings.reset scope=other` MUST also erase the idle-bias
  EEPROM record and force `correction_enabled=false`.
- Host lock MUST use a TTL heartbeat. A host holding the lock MAY refresh it;
  other hosts MUST be rejected until the lock expires or is released.
- The browser Power surface MUST persist one browser-scoped `owner` value per
  device and keep a local resume window aligned with the existing device TTL so
  refresh or short reopen can resume the same lock owner without inventing a
  new host identity.
- When the browser Power surface observes the device lock as `Unlocked`, it
  MUST automatically acquire the lock for that browser-scoped `owner` so the
  page stays ready for write actions without a separate owner-facing acquire
  step.
- Automatic browser lock renewal MUST continue using the same browser-scoped
  `owner` when the browser has a recent local record that it previously held
  that device lock. An observed foreign owner MUST remain read-only until that
  lock expires or is released.
- Same-browser tabs MUST share one single-writer runtime leader for polling,
  lock heartbeat, and hardware writes. Every same-origin Power page MUST render
  the shared snapshot, submit mutations through that shared runtime queue, and
  stay synchronized without exposing ordinary takeover controls.
- Same-browser Power coordination MUST isolate live device pages from
  `?demo=true` Power pages. Demo and live routes MAY share an origin, but they
  MUST NOT share the same runtime lease or snapshot namespace.
- A same-browser mutation that cannot be confirmed by the current runtime
  leader MUST resolve as a retryable busy result instead of rejecting an
  unhandled Promise. The queued mutation MUST re-check leader ownership before
  every device transport dispatch and MUST refuse a stale leader write.
- When a same-origin runtime coordinator stops or unmounts, it MUST release its
  browser runtime lease before removing its listeners so a replacement Power
  page can acquire control without waiting for the lease TTL.
- A manual takeover MUST acquire only an expired or absent browser lease, read
  the lease back after writing, and settle its role asynchronously so concurrent
  retries cannot both proceed as runtime leader.
- The Web Power surface MUST keep the failed draft dirty and show a `Retry`
  action only for this takeover-recovery result. Activating `Retry` MUST first
  take over the browser runtime lease. When the failed save was an automatic
  background apply, retry MUST submit the latest auto-apply fields while
  retaining canonical `Output mode` values; unsaved `Output mode` edits remain
  local until `Save and apply`. When the failed save was an explicit `Save and
  apply`, retry MUST submit the latest local form including its `Output mode`
  draft. Ordinary device-lock, offline, and API errors MUST NOT silently take
  over or retry.
- Local advanced controls MUST be blocked while a host lock is active, except
  existing USB-C power on/off behavior.
- Web UI MUST show write/read errors instead of staying in a loading state.
- Web UI Power settings MUST expose `light_load_mode` inside the existing power
  settings panel and reflect the persisted value after reload or reconnect.
- Web UI and owner-facing CLI MUST warn that manual output above 5 V can still
  heat SW2303, that USB-C path options do not guarantee cooler operation, and
  that `auto_follow` is the preferred mode for sustained high-voltage use.
- Web UI protocol cards MUST label `PD` and `PPS` with a `CC` negotiation
  badge, and label the current non-PD protocol cards with a `DPDM` negotiation
  badge.
- Web UI protocol cards MUST hide the negotiation badge when an individual card
  is too narrow to fit the protocol name, badge, state, and toggle without a
  cramped layout.
- Web UI protocol cards MUST use card click as the enable/disable action and
  MUST NOT require a separate switch control inside the card.
- Web UI protocol cards MUST stay compact enough to fit within the existing
  Power panel without forcing the protocol matrix to dominate the page height.
- Web UI protocol cards MUST expose saved per-protocol option selectors inline
  when that protocol has additional persisted capability settings, including:
  `PPS`, `PPS3`, `PD/PPS 5 A`, fixed PD PDOs, `Type-C` current, `SCP` current,
  `FCP/AFC/SFCP` current, `QC2.0 20 V`, `QC3.0 20 V`, `PE2.0 20 V`, and
  non-PD `12 V`.
- These inline selectors MUST render every option directly in the card without
  a popover or summary trigger. Single-value groups MUST use content-width
  radio segments with a sliding selected indicator; boolean profiles MUST use
  one direct `On`/`Off` toggle; fixed PD PDOs MUST use independently selectable
  chips with `aria-pressed` state and MUST NOT render checkbox inputs.
- The protocol grid MUST keep all ten cards at one row height per breakpoint
  (104 px on desktop and 112 px below 768 px) and keep chip, radio-segment,
  and toggle controls at one height per breakpoint (28 px on desktop and
  36 px below 768 px). Single-value groups MUST size to their content instead
  of stretching to the full card width.
- `FCP`, `AFC`, and `SFCP` MUST each show the shared current and non-PD 12 V
  controls; changing either shared value in any card MUST update the other two
  cards immediately. These child controls remain editable for preconfiguration
  when their parent protocol is disabled.
- The selected radio indicator MUST move with a short transform transition and
  MUST disable that motion when `prefers-reduced-motion: reduce` is active.
  The indicator MUST be a borderless moving fill so it does not introduce an
  interior divider line while crossing between options.
- Web UI protocol cards MUST visually distinguish the currently active
  negotiated protocol from merely enabled protocols by consuming live PD
  diagnostics `active_protocol` instead of inferring it only from saved config.
- Firmware MUST decode the active SW2303 protocol from `REG 0x06[3:0]`:
  protocol ID `6` is fixed USB-PD and ID `7` is PPS. Other supported protocol
  IDs MUST keep their existing mappings. Requested voltage MUST NOT be used to
  infer protocol identity.
- Protocol diagnostics MUST distinguish an active protocol, confirmed
  inactivity, and unknown/unavailable status. A failed status/CC read or a
  retry-backoff interval MUST expose `active_protocol=null`; cached requested
  voltage/current MAY continue to drive the existing TPS fallback, but MUST
  NOT count as current protocol, CC, or fast-charge evidence.
- When USB-C is present but protocol status is unknown, Web display mode MUST
  be `unknown` with label `Unknown`, and no protocol card may be highlighted.
  No connection remains `Off`; confirmed inactivity and other confirmed
  non-PD protocols retain the existing `DC` display behavior.
- Web Power and Dashboard surfaces MUST label fixed USB-PD as `PD Fixed`, PPS
  as `PPS`, and unknown protocol status as `Unknown`; live voltage/current
  measurements remain visible in all three states.
- Inline chips, radio segments, and toggles inside the active protocol card MUST
  consume the same warm-amber active palette as the card, with selected and
  unselected values remaining visually distinct from one another.
- The Web Power page MUST poll `/api/v1/pd-diagnostics` every `1 s` for live
  PD plus thermal state instead of creating a separate thermal route or
  temperature-only API.
- The Web Power page MUST show thermal diagnostics for MCU, TMP112, hottest
  point, effective thermal cap, state, reason, and any required manual rearm
  or sensor-fault guidance while leaving saved-config views unchanged.
- Web UI MUST reserve `success` semantics for real positive device or port
  state, and MUST use the shared warm-amber `secondary` informational tone for
  active protocol / live emphasis instead of reusing the success fill.
- Dashboard, device cards, demo-panel badges, idle-bias summary cards, and
  toast success states MUST use the shared bordered semantic badge/surface
  tokens so bright and dark themes keep a consistent hierarchy.
- Manual TPS output live semantics MUST come from the shared USB-C display
  contract: `manual + output_enabled` sets the left USB-C badge to the manual
  TPS setpoint formatted as `x.xxV`; `force` fixes the right badge to `FOCUS`;
  other manual path modes show `ON/OFF` from the actual SW2303 VBUS path
  state.
- When `/api/v1/pd-diagnostics.tps_setpoint.iout_limit_ma` resolves to a live
  value, the Web Dashboard USB-C card header MUST also show an output current
  limit badge formatted as `x.xx A`, using that applied TPS55288
  `IOUT_LIMIT` setpoint rather than live measured current.
- When `/api/v1/pd-diagnostics.thermal.sensors.tmp112.temperature_deci_c`
  resolves to a live value, the Web Dashboard USB-C card header MUST also show
  a TMP112 temperature chip formatted as an integer `x°C` with no `TMP` label.
  The chip MUST use success styling below `80°C`, warning styling from
  `80.0°C` through `99.9°C`, and error styling at or above `100.0°C` so the
  Overview page mirrors the thermal derating and forced-off thresholds.
- When a compatible older device returns `/api/v1/pd-diagnostics` without the
  `thermal` object, the Web Dashboard MUST keep the saved-device page mounted
  and omit the TMP112 temperature chip instead of throwing during render.
- When live USB-C display badges are present and USB-C telemetry resolves
  cleanly, the Web Dashboard USB-C card header MUST render the shared
  mode/setpoint label plus the shared live state badge, and MAY prepend the
  TMP112 temperature chip plus the output current limit badge when those live
  diagnostics are present. In this live badge mode, no separate legacy status
  chip may replace those inline badges.
- When live USB-C display badges are absent, or USB-C telemetry is not `ok`,
  the Dashboard MUST preserve the existing USB-C status chip instead of hiding
  fault/legacy state behind the live badges.
- Web UI MUST add a `USB-C Idle Bias Calibration` section with dataset,
  correction, and run-state summaries, confirmation flows for destructive or
  calibration actions, and explicit copy telling the operator to disconnect
  USB-C before calibration.
- The power surface MUST follow the repository Web demo-surface policy:
  production route validation happens on `/devices/:deviceId/power`, mock-only
  verification happens through composite Storybook stories such as
  `Panels/DevicePowerPanel` and `Panels/DeviceDashboardPanel`, and owner-facing
  screenshots bind through this spec's `## Visual Evidence`. It MUST NOT
  introduce a dedicated Web demo page, route, or any power-specific demo query
  contract beyond the repository-wide controlled `?demo=true|false` mode.
- When a saved idle-bias dataset exists, the Web UI MUST keep the dataset
  detail surface collapsed by default, open into a chart-first review mode,
  and allow switching between a single-series voltage-to-offset chart and a
  wide-screen optimized table view for exact point inspection.
- Web UI and human CLI MUST show corrected USB-C telemetry by default and keep
  the raw INA226 reading on debug or JSON surfaces only.
- Every Web UI surface that renders live port `V/A/W` telemetry MUST format its
  integer `mV/mA/mW` API values with exactly three decimal places, including
  trailing zeroes. Missing telemetry MUST use the matching `--.---V/A/W`
  placeholder. This applies to Dashboard port cards, device summary cards, and
  the USB-C Power sidebar, but not to configuration values, negotiated-state
  badges, or output-current-limit badges.
- `/api/v1/pd-diagnostics.usb_c_actual` MUST keep exposing the raw U17 INA226
  reading used by the PD diagnostics surface so HIL can distinguish control
  faults from idle-bias correction effects.
- Storybook coverage MUST include normal, host-locked, failure,
  local-draft-save-action, restore, controlled-here, queued-mutation,
  running-shared-save, stale-draft-after-remote-write,
  locked-by-another-host, and narrow states
  for the power panel; power-panel idle-bias uncalibrated,
  correction off, correction on, running, confirmation, and failure states;
  power-panel thermal normal, derating, shutdown, rearm-required, and
  sensor-fault states;
  plus Dashboard USB-C card inline live-badge states for auto-follow, `FOCUS`,
  `ON`, and `OFF`, the legacy no-diagnostics fallback, and the telemetry-error
  regression where a real error status chip must remain visible.
- Power lock UI MUST distinguish at least `Unlocked`, `Controlled here`, and
  `Locked by another host`. Same-browser tabs that already share the active
  lock MUST all render `Controlled here`; queued or running shared commands MAY
  add transient busy state, but ordinary writes MUST NOT be disabled only
  because another same-origin tab currently holds the internal runtime lease.
- Same-origin tabs MUST keep using the shared runtime queue as the only
  hardware write path, but persisted Power-config interaction is split by
  surface: `Output mode` edits stay local until the operator clicks `Save and
  apply`, while the remaining persisted Power controls continue using the
  existing background auto-apply path. Non-blocking hints for both paths MUST
  use toast-style feedback rather than page-level banners, status rows, or
  other layout-shifting prompt surfaces.
- When same-origin tabs submit overlapping Power edits, the shared runtime MUST
  serialize them per device and rebroadcast the canonical snapshot. An
  unsaved `Output mode` draft that predates a newer shared `Output mode`
  snapshot MUST be blocked from saving until the operator refreshes the page.
- Power visual verification MUST NOT rely on page-level Storybook route stories.
  Route-level proof belongs to the production `/devices/:deviceId/power` page
  and this spec's live or mock-only evidence entries.

## Acceptance

- Given a missing or invalid EEPROM power record, when firmware boots, then it
  uses the full SW2303 auto-follow defaults and reports `persisted=false`.
- Given an old EEPROM power record that predates `light_load_mode`, when
  firmware boots, then it keeps the saved power settings and resolves
  `light_load_mode=pfm`.
- Given a valid saved record, when firmware boots, then it loads the record and
  applies the selected SW2303 capability profile after the SW2303 read gate.
- Given a legacy EEPROM power-config record with `version < 3`, when firmware
  boots, then it keeps the saved capability/manual/path settings and resolves
  `manual.tps_cdc_rise_mv=0` plus `sw2303_line_compensation=50mohm`.
- Given a whole power config write over HTTP, Web Serial, or Local USB, when the
  request validates and the lock allows it, then firmware stores the config to
  EEPROM, updates the API snapshot, and reapplies the SW2303 profile.
- Given a whole power config write that sets `light_load_mode=fpwm`, when the
  request succeeds, then TPS55288 immediately switches to forced PWM while
  preserving external-VCC and `0x74` board semantics.
- Given a whole power config write that sets `light_load_mode=pfm`, when the
  request succeeds, then TPS55288 immediately returns to strap-controlled PFM
  semantics without changing `OE` or `DISCHG`.
- Given `manual.usb_c_path_mode=default`, when no explicit SW2303 protocol
  request exists and manual VOUT is less than or equal to 5 V, then firmware
  clears SW2303 force-open and force-close bits as the Type-C fallback path.
- Given `manual.usb_c_path_mode=default`, when manual VOUT is higher than the
  latest explicit SW2303 protocol request, or higher than the 5 V Type-C
  fallback when no explicit request exists, then firmware force-closes the
  SW2303 path.
- Given `manual.usb_c_path_mode=default`, when manual VOUT is less than or
  equal to the explicit SW2303 protocol request, then firmware clears SW2303
  force-open and force-close bits.
- Given `tps_mode=auto_follow`, when firmware applies runtime power policy,
  then TPS55288 cable compensation is forced to `0V rise` and SW2303 line
  compensation is expanded from the saved owner-facing setting into
  `0x14 + 0xA4 + 0xAD bit7`.
- Given `tps_mode=auto_follow`, a PPS contract of `12500 mV @ 3000 mA`, and a runtime thermal power cap that permits a current limit at or above 3 A, when firmware applies the TPS setpoint, then `tps_setpoint.iout_limit_ma` is `3000 mA` rather than `2950 mA`.
- Given `tps_mode=auto_follow`, a `5000 mV @ 3250 mA` fixed request, and a runtime thermal power cap that permits a current limit at or above 3.25 A, when firmware applies the TPS setpoint, then `tps_setpoint.iout_limit_ma` is `3250 mA`.
- Given `tps_mode=auto_follow` and a runtime thermal power cap that yields a current limit below the negotiated request current, when firmware applies the TPS setpoint, then the limit is quantized down to the 50 mA step at or below that thermal-clamped current limit and may be lower than the contract current.
- Given `tps_mode=manual`, when firmware applies runtime power policy, then
  SW2303 line compensation is forced off while TPS55288 applies the saved
  `manual.tps_cdc_rise_mv` value using internal CDC mode only.
- Given a Web operator enters `300mV` voltage drop and `3000mA` load current in
  the manual TPS help calculator, then the power surface sets the TPS draft
  value to `100mΩ`, represented by `manual.tps_cdc_rise_mv=500`, and waits for
  `Save and apply` before the shared runtime writes hardware state.
- Given a Web operator enters `299mV` and `3000mA`, then the TPS calculator
  selects `80mΩ` by rounding down to the supported ladder.
- Given a calculator result exceeds a controller's maximum supported loop
  resistance, then it selects `140mΩ` for TPS or `150mΩ` for SW2303 and warns
  that voltage drop remains uncompensated.
- Given a CLI operator provides `--cable-resistance-mohm 100`, then the CLI
  sends the unchanged API field `manual.tps_cdc_rise_mv=500`; providing that
  flag together with `--tps-cdc-rise-mv` fails validation.
- Given a remote host lock, when another host attempts a config write, then the
  write is rejected as busy and the UI presents the locked state.
- Given the browser previously held the device lock, when the operator refreshes
  the Power page before the lock TTL expires, then the browser resumes the same
  `owner` and the page returns to `Controlled here` instead of showing itself
  as locked by another host.
- Given the browser previously held the device lock, when the tab closes and
  the operator reopens the page before the TTL expires, then the browser can
  resume the same `owner`; after the TTL expires, the page automatically
  acquires control again as long as no foreign host currently owns the lock.
- Given a second same-origin tab opens while the first tab controls the device,
  when the Power page loads, then it shows `Controlled here`, can submit writes
  through the shared runtime, and reflects shared live state without starting a
  second lock heartbeat or transport owner.
- Given the current same-origin runtime leader stops responding to a Power
  mutation, when the RPC timeout elapses, then the caller receives a retryable
  takeover result, no new device transport dispatch is started by the stale
  runtime, the local draft remains dirty, and the notification offers `Retry`.
- Given the operator activates that `Retry` action, when the current tab takes
  over the runtime lease and the save succeeds, then the latest local draft is
  submitted exactly once and the canonical response clears every deselected
  Fixed PDO, including 12 V.
- Given an automatic background save failed and the operator edits `Output
  mode` without clicking `Save and apply`, when the operator activates `Retry`
  and the save succeeds, then the latest auto-apply fields are saved while the
  canonical `Output mode` remains unchanged and its local draft remains dirty.
- Given an explicit `Save and apply` failed and the operator edits `Output
  mode` again, when the operator activates `Retry` and the save succeeds, then
  Retry submits the latest `Output mode` draft after taking over the runtime
  lease and the canonical response clears that draft.
- Given a stale leader loses its lease while a mutation is queued, when the
  queue reaches each device transport invocation boundary, then it returns the
  same takeover result and never starts a stale transport dispatch. A request
  already dispatched before lease loss may finish, but its result MUST NOT be
  treated as proof of current runtime authority.
- Same-origin device mutations MUST also acquire a persisted per-device
  mutation fence immediately before the single-writer queue invokes the device
  transport. A fence held by another tab MUST return the takeover-retryable
  busy result without invoking the device transport. The fence MUST remain
  valid for at least the longest supported Local USB JSONL request plus a
  bounded recovery margin (currently 210 seconds for the 178-second
  calibration request), and the owner MUST release it after the request and
  canonical refresh finish. Acquisition and owner release MUST use the same
  scoped non-blocking lock protocol, and the fence key MUST include the live or
  demo runtime scope. This prevents a new leader from overlapping an in-flight
  write from a suspended old leader without allowing demo state to block live
  state. If the browser does not expose Web Locks or persistent browser
  storage, the mutation MUST resolve as the same takeover-retryable busy result
  without invoking the device.
- When a mutation invokes a Local USB transport, authorization MUST be checked
  immediately before every registration, retry, devd, and legacy fallback
  dispatch, not only before entering the transport queue.
- Given a runtime mutation finishes its device request but loses the browser
  lease while canonical state is being refreshed, then the caller MUST receive
  the same takeover result instead of a successful mutation response.
- Given one same-origin tab edits `Output mode`, when the operator has not yet
  clicked `Save and apply`, then those `Output mode` changes remain local to
  that tab and the device state does not change.
- Given one same-origin tab keeps editing outside `Output mode` while a
  same-origin background Power save is in flight, when that save succeeds, then
  the response only clears the non-`Output mode` draft that was actually saved
  and later edits remain queued for the next automatic background apply.
- Given one same-origin tab holds an unsaved `Output mode` draft and another
  same-origin tab publishes a newer canonical `Output mode` snapshot first,
  when the local tab receives that newer snapshot, then the older draft stays
  visible, `Save and apply` becomes disabled, and the operator must refresh
  the page before saving again.
- Given a same-origin Power save from the current tab remains running past the
  optimistic thresholds, when about `3 s` elapse after the save actually starts,
  then the page shows toast feedback without shifting layout and still lets the
  operator keep editing; only when the same save is still running at about `6 s`
  do Power controls temporarily pause until the device confirms the update.
- Given another host currently holds the device lock, when the Power page
  refreshes, then the browser shows `Locked by another host`, keeps writes
  disabled, and MUST NOT restore write access only because of stale local lock
  history.
- Given the runtime `Power` action turns output off, when the request
  succeeds, then TPS55288 clears `OE`, the API reports
  `runtime.output_enabled=false`, and the saved power config remains unchanged.
- Given the runtime `Power` action turns output on again, when the request
  succeeds, then the PD/TPS coordinator has restarted from its boot setpoint
  path, the SW2303 source-profile readback matches the active configuration,
  and neither TPS nor SW2303 I2C has latched an error before resuming follow or
  manual behavior. The action MUST remain pending through the POR-only phase;
  releasing the I2C gate alone is not a successful output-on result.
- Given runtime output is turned off, when the PD/TPS coordinator processes the
  request, then it first parks GPIO39 and GPIO40 as open-drain low with no
  internal pull before applying the TPS55288 output-off setpoint. That transient
  setpoint MUST enable TPS discharge while the runtime restart gate is closed,
  regardless of the owner-facing runtime discharge preference. After the
  minimum off window has elapsed while output remains off, the physical
  discharge bit MUST reflect the owner-facing runtime discharge preference, and
  it MUST be clear before the TPS boot setpoint is applied.
- Given TPS55288 output-off application succeeds, when the runtime output is
  requested on before `TPS_RUNTIME_OFF_HOLD_MS=110`, then firmware keeps TPS
  output off and keeps the SW2303 I2C bus parked; a failed TPS write MUST NOT
  start or satisfy that hold interval.
- Given the 110 ms off hold has elapsed and runtime output is still requested,
  when firmware begins the restart sequence, then it physically releases
  GPIO39/GPIO40 without sending SW2303 I2C transactions, applies the TPS 5 V
  boot setpoint, waits `SW2303_POR_RELEASE_MS=100`, and only then permits
  SW2303 reads, configuration, or protocol negotiation.
- Given a runtime output-on request reaches SW2303 profile application, when the
  profile write fails or its readback does not match the active configuration,
  the pending runtime action MUST fail promptly; it MUST NOT remain pending
  until a later retry interval.
- Given a runtime output-on request has completed the POR hold, when SW2303
  reads remain unavailable and latch the existing I2C error state, the pending
  runtime action MUST fail promptly; it MUST NOT permanently block later Power
  actions.
- Given the unpowered SW2303 clamps its I2C pins low, when GPIO39/GPIO40 are
  physically released before the TPS boot setpoint, then firmware MUST NOT
  treat a low sampled line as a release failure; the I2C transaction gate
  remains closed until TPS boot and the 100 ms POR interval complete.
- Given live PD diagnostics are read over HTTP, Web Serial JSONL, or the host
  bridge, when thermal sampling succeeds, then the response includes one
  `thermal` object with MCU plus TMP112 temperatures, per-sensor status,
  hottest temperature, state, reason, effective power cap, and sample uptime,
  while `/api/v1/ports` remains unchanged.
- Given the hottest thermal reading rises above `80.0°C`, when runtime power
  policy is applied, then firmware derates the live cap as
  `100W - 5W * ceil(T-80°C)` and clamps the active limit to the lower of that
  result and the saved source-capability `power_watts`.
- Given `tps_mode=manual`, when the thermal cap is below the saved manual
  request, then firmware clamps the runtime current limit to the lower of the
  saved manual current limit, the thermal power budget at the current manual
  voltage, and the TPS hardware limit before applying the existing `50 mA`
  ladder.
- Given a thermal sensor stops updating, when the last good sample is no older
  than three refresh periods, then its status becomes `stale` and runtime
  protection may still use that cached temperature; after the third missed
  period, the status becomes `error`, the thermal state becomes
  `sensor_fault`, and output is forced off.
- Given either thermal input exceeds `100.0°C`, when the thermal controller
  evaluates that sample, then the state becomes `shutdown`, output is forced
  off immediately, and the audible safety alarm starts.
- Given `shutdown` or `sensor_fault` has recovered, when both sensors stay
  healthy and below `98.0°C` for three consecutive samples, then the state
  becomes `rearm_required`, the repeating alarm stops, and output remains off
  until a new explicit output-enable action is accepted.
- Given the Power page renders live diagnostics, when the page remains open,
  then it refreshes `pd-diagnostics` every `1 s` and shows the MCU/TMP112
  temperatures, hottest point, effective thermal cap, state, reason, and any
  required manual restart guidance.
- Given the default desktop power panel story, when the safe-profile protocol
  cards are wide enough, then `PD` and `PPS` show `CC`, and the current non-PD
  protocol cards show `DPDM`.
- Given manual TPS output with `usb_c_path_mode=force`, when the Dashboard
  USB-C card refreshes, then the left inline badge shows the manual setpoint
  (for example `3.30V`), the right inline badge shows `FOCUS`, the output
  current limit badge shows the applied `iout_limit_ma` when available, and
  the USB-C V/A/W on that card continue to come from the live U17 telemetry.
- Given manual TPS output with `usb_c_path_mode!=force`, when the Dashboard
  USB-C card refreshes, then the left inline badge shows the manual setpoint
  (for example `9.00V`), the right inline badge shows `ON` or `OFF` from the
  real VBUS path state, the output current limit badge shows the applied
  `iout_limit_ma` when available, and the USB-C V/A/W on that card continue
  to come from the live U17
  telemetry.
- Given PD diagnostics without `tps_setpoint.iout_limit_ma`, when the
  Dashboard USB-C card refreshes, then the output current limit badge stays
  hidden while the shared mode/setpoint and live state badges continue to
  render normally.
- Given legacy firmware without PD diagnostics, when the Dashboard USB-C card
  refreshes, then inline live badges stay absent and the existing USB-C status
  chip remains visible.
- Given live USB-C display badges and a USB-C telemetry error, when the
  Dashboard USB-C card refreshes, then the live mode/setpoint badges remain
  visible and the existing USB-C error status chip also remains visible.
- Given the narrow power panel story, when a protocol card becomes too narrow,
  then its negotiation badge is hidden without clipping the protocol card
  content or toggle.
- Given the protocol inline-controls story, when the owner selects a PDO chip,
  radio segment, or boolean profile, then the visible selection updates through
  the existing saved Power form and no checkbox or popover is rendered.
- Given any one of the `FCP`, `AFC`, or `SFCP` cards changes shared current or
  non-PD 12 V, then all three cards render the same new selection immediately.
- Given a parent protocol is switched off, when its inline child control is
  changed, then the child remains editable and the updated value remains part
  of the existing auto-applied configuration.
- Given the desktop and narrow protocol stories, then all ten cards are equal
  height and their chip, radio-segment, and toggle controls are respectively
  28 px and 36 px high without overflow.
- Given multiple protocols stay enabled, when live PD diagnostics report one
  `active_protocol`, then only that protocol card is visually highlighted as
  active while the remaining enabled cards keep the non-active enabled style.
- Given SW2303 `REG 0x06[3:0]` is `6` or `7`, when diagnostics refresh, then
  `active_protocol` is respectively `pd` or `pps`, independent of requested
  voltage, and the UI labels them `PD Fixed` and `PPS`.
- Given a protocol status read fails or is in retry backoff, when live power
  state refreshes, then `active_protocol` is null, no protocol card is active,
  and a connected Dashboard USB-C mode is neutral `Unknown`; cached request
  voltage/current remain available only to the existing TPS fallback.
- Given no active fast-charge protocol is confirmed, when the USB-C port is
  present, then the existing `DC` mode remains; when the port is absent, the
  mode is `Off`.
- Given the GC9307 settings menu, when the owner opens Power Preset, then the
  screen shows the current preset and a second confirm restores defaults.
- Given the GC9307 settings menu, when the owner opens Power Advanced, then the
  screen shows mode, manual voltage/current, and path policy; a second confirm
  toggles auto-follow/manual TPS through the same pending EEPROM transaction.
- Given a saved power config exists, when Web, Local USB, or CLI runs
  `settings.reset scope=other`, then the power config record is erased, runtime
  power config returns to defaults, the API reports `persisted=false`, and Wi-Fi
  credentials remain configured.
- Given `power defaults` or `settings.reset scope=other`, when the runtime power
  config is restored, then `light_load_mode` becomes `pfm`.
- Given a missing or invalid idle-bias EEPROM record, when firmware boots, then
  the API reports `dataset.status="missing"` and `correction_enabled=false`.
- Given a successful USB-C idle-bias calibration run, when the MCU completes
  all `37` points, then firmware writes the full dataset to EEPROM, restores
  the previous runtime output config, and leaves the correction enable state
  unchanged.
- Given an idle-bias calibration point is running, when the MCU samples that
  voltage, then it waits about `500 ms` for settling and averages multiple
  readings collected across the following `500 ms`.
- Given idle-bias correction is enabled and a valid dataset exists, when
  `/api/v1/ports` reports USB-C telemetry, then `ports[].telemetry` is the
  corrected value, `ports[].telemetry_raw` remains the raw INA226 value, and
  corrected current never goes below zero.
- Given a Web live port telemetry value of `9030mV`, `470mA`, or `4280mW`,
  when it renders in a Dashboard port card, device summary card, or USB-C
  Power sidebar, then it displays `9.030V`, `0.470A`, or `4.280W`
  respectively; a missing value displays the corresponding `--.---` form.
- Given a calibration run fails due to attach detection, controller readiness,
  telemetry gaps, or EEPROM write failure, when the job stops, then the prior
  dataset remains intact and the run state reports `failed` with a structured
  error.
- Given the operator clears the idle-bias dataset, when the request succeeds,
  then EEPROM no longer contains the dataset and correction is forced off.
- Given the Web power panel idle-bias confirmation story, when the operator
  requests calibration, then the modal warns them to disconnect USB-C and
  states that the sweep spans 3.0 V to 21.0 V before restoring the prior power
  configuration.

## Milestones

- [x] Firmware config model, validation, and path policy helpers.
- [x] EEPROM record load/store and startup default fallback.
- [x] HTTP and JSONL API commands for config, defaults, and host lock.
- [x] Runtime TPS/SW2303 application path for manual mode and path control.
- [x] Web power settings page and runtime transport integration.
- [x] Storybook state coverage and interaction checks.
- [x] GC9307 settings menu preset and advanced power pages.
- [x] Visual evidence.
- [x] USB-C idle-bias EEPROM dataset, corrected telemetry split, async sweep
  job, host/CLI/Web contracts, and calibration UI.

## Visual Evidence

- source_type: storybook_canvas
  story_id_or_title: `Panels/DevicePowerPanel/CrossTabRetryScreenshot`
  state: takeover-retryable Power save failure with `Retry` notification
  requested_viewport: `isolapurrLaptop` (1280x800 CSS px)
  viewport_strategy: `storybook-viewport`
  capture_scope: `browser-viewport`
  margin_policy: `require_margin`
  evidence_surface: `component`
  surface_selector: `[data-visual-evidence-surface]`
  target_selector: `[data-visual-evidence-target]`
  target_program: `mock-only`
  sensitive_exclusion: `N/A`
  submission_gate: `pending-owner-approval`
  evidence_note: verifies that a failed same-browser Power save leaves the
  Fixed PDO draft visible and exposes a single manual `Retry` action that can
  take over the browser runtime lease.

![Device power panel cross-tab save retry](./assets/device-power-panel-cross-tab-save-retry.png)

- source_type: storybook_canvas
  story_id_or_title: `Panels/DevicePowerPanel/CrossTabRetryScreenshotDark`
  state: takeover-retryable Power save failure with dark warning action
  requested_viewport: `isolapurrLaptop` (1280x800 CSS px)
  viewport_strategy: `storybook-viewport`
  capture_scope: `browser-viewport`
  margin_policy: `require_margin`
  evidence_surface: `component`
  surface_selector: `[data-visual-evidence-surface]`
  target_selector: `[data-visual-evidence-target]`
  target_program: `mock-only`
  sensitive_exclusion: `N/A`
  submission_gate: `pending-owner-approval`
  evidence_note: verifies the same Retry recovery state keeps the warning
  surface and action button on the dark semantic palette.

![Device power panel cross-tab save retry dark](./assets/device-power-panel-cross-tab-save-retry-dark.png)

- source_type: storybook_canvas
  story_id_or_title: `Panels/DevicePowerPanel/Default`
  state: unlocked fallback when shared coordination is unavailable
  requested_viewport: `1365x1700`
  viewport_strategy: `storybook-viewport`
  capture_scope: `browser-viewport`
  target_program: `mock-only`
  evidence_note: verifies the fallback unlocked state remains available only
  when shared coordination is unavailable, while ordinary same-origin pages now
  auto-acquire control instead of waiting for an explicit acquire step.

![Device Power unlocked](./assets/device-power-unlocked.png)

- source_type: production_spa_route
  route: `/devices/:deviceId/power`
  state: same-browser shared lock held
  capture_scope: real browser viewport
  target_program: real saved device over shared runtime
  evidence_note: verifies a real saved-device page resumes or acquires the
  shared browser owner identity and renders `Controlled here` without
  degrading another same-origin tab to a foreign host.

![Device Power controlled here](./assets/device-power-controlled-here.png)

- source_type: production_spa_route
  route: `/devices/:deviceId/power`
  state: optimistic shared runtime mutation in flight
  capture_scope: real browser viewport
  target_program: real saved device over shared runtime
  evidence_note: verifies a persisted Power edit remains interactive during a
  short background save while the shared canonical lock state remains visible.

![Device Power optimistic queued changes](./assets/device-power-optimistic-queued-changes.png)

- source_type: production_spa_route
  route: `/devices/:deviceId/power`
  state: auto-applied persisted Power setting
  capture_scope: real browser viewport
  target_program: real saved device over shared runtime
  evidence_note: verifies the shared runtime writes the canonical Power update
  and all same-browser pages can converge on the confirmed saved setting.

![Device Power auto-applied setting](./assets/device-power-auto-applied-setting.png)

- source_type: storybook_canvas
  story_id_or_title: `Panels/DevicePowerPanel/LockedByAnotherHost`
  state: foreign host lock
  requested_viewport: `1365x1700`
  viewport_strategy: `storybook-viewport`
  capture_scope: `browser-viewport`
  target_program: `mock-only`
  evidence_note: verifies the Power page distinguishes a foreign host owner
  from same-browser lock reuse and keeps the surface read-only.

![Device Power locked by another host](./assets/device-power-locked-by-another-host.png)

- source_type: ui_demo
  route: `/?demo=true`
  state: Dashboard and device-summary live telemetry
  requested_viewport: `1365x900`
  viewport_strategy: `devtools-emulate`
  capture_scope: `browser-viewport`
  target_program: `mock-only`
  render_commit: `da56cdc`
  submission_gate: approved
  evidence_note: verifies both dashboard devices render USB-A and USB-C live
  telemetry with fixed three-decimal precision in the compact PortMiniCard
  summary surface.

![Dashboard live telemetry precision](./assets/web-telemetry-dashboard-desktop-light.png)

- source_type: ui_demo
  route: `/devices/ddeecc003344/power?demo=true`
  state: Power sidebar, light theme
  requested_viewport: `1365x900`
  viewport_strategy: `devtools-emulate`
  capture_scope: `browser-viewport`
  target_program: `mock-only`
  render_commit: `da56cdc`
  submission_gate: approved
  evidence_note: verifies the Power sidebar renders fixed three-decimal live
  V/A/W telemetry with amber, green, and blue semantic values without nested
  cards.

![Power live telemetry light](./assets/web-telemetry-power-desktop-light.png)

- source_type: ui_demo
  route: `/devices/ddeecc003344/power?demo=true`
  state: Power sidebar, dark theme
  requested_viewport: `1365x900`
  viewport_strategy: `devtools-emulate`
  capture_scope: `browser-viewport`
  target_program: `mock-only`
  render_commit: `da56cdc`
  submission_gate: approved
  evidence_note: verifies the Power sidebar's semantic telemetry colors retain
  hierarchy and legibility in the dark theme.

![Power live telemetry dark](./assets/web-telemetry-power-desktop-dark.png)

- source_type: ui_demo
  route: `/devices/ddeecc003344/power?demo=true`
  state: Power sidebar, light theme narrow layout
  requested_viewport: `390x844`
  viewport_strategy: `devtools-emulate`
  capture_scope: `browser-viewport`
  target_program: `mock-only`
  render_commit: `da56cdc`
  submission_gate: approved
  evidence_note: verifies fixed three-decimal values remain readable with no
  horizontal overflow in the narrow Power layout.

![Power live telemetry narrow](./assets/web-telemetry-power-narrow-light.png)

- source_type: web_demo
  route: `/devices/aabbcc001122/power?demo=true`
  state: Manual TPS help calculator, 300mV drop at 3000mA
  requested_viewport: `1265x712`
  viewport_strategy: `runtime-default`
  capture_scope: `viewport`
  target_program: `mock-only`
  submission_gate: approved
  evidence_note: verifies the Manual TPS help popover keeps the measurement
  calculator with its explanatory copy and maps the 100mΩ recommendation onto
  the manual cable-loop compensation control that now auto-applies.

![Manual TPS cable loop calculator](./assets/device-power-panel-manual-cable-loop-calculator.png)

- source_type: web_demo
  route: `/devices/aabbcc001122/power?demo=true`
  state: Auto follow help calculator, 300mV drop at 3000mA
  requested_viewport: `1265x712`
  viewport_strategy: `runtime-default`
  capture_scope: `viewport`
  target_program: `mock-only`
  submission_gate: approved
  evidence_note: verifies the independent Auto follow help popover recommends
  100mΩ from the same loop measurement and updates only the Auto follow SW2303
  compensation control before the shared runtime auto-applies it.

![Auto follow cable loop calculator](./assets/device-power-panel-auto-follow-cable-loop-calculator.png)

- source_type: storybook_canvas
  story_id_or_title: `Brand/ThemePalette/Review`
  state: light theme token review with warm-amber `secondary`
  requested_viewport: `1440x2000`
  viewport_strategy: `storybook-viewport`
  capture_scope: `element`
  target_program: `mock-only`
  evidence_note: verifies the formal light-theme token palette keeps `primary`
  on task actions while the warm-amber `secondary` tone is reserved for live
  protocol emphasis and not confused with success semantics.

![Theme palette light review current](./assets/theme-palette-light-current.png)

- source_type: storybook_canvas
  story_id_or_title: `Brand/ThemePalette/Review`
  state: dark theme token review with warm-amber `secondary`
  requested_viewport: `1440x2000`
  viewport_strategy: `storybook-viewport`
  capture_scope: `element`
  target_program: `mock-only`
  evidence_note: verifies the dark-theme token palette preserves the same
  warm-amber active emphasis and keeps semantic status colors separate from the
  active protocol lift.

![Theme palette dark review current](./assets/theme-palette-dark-current.png)

- source_type: storybook_canvas
  story_id_or_title: `Panels/DevicePowerPanel/CalibrationApplied`
  state: semantic surfaces on power page summaries
  requested_viewport: `1440x1500`
  viewport_strategy: `storybook-viewport`
  capture_scope: `element`
  target_program: `mock-only`
  evidence_note: verifies the idle-bias summary cards now consume the shared
  semantic surface tokens instead of ad-hoc tinted fills, keeping the panel
  aligned with the rest of the page hierarchy.

![Device power panel semantic surfaces current](./assets/device-power-panel-semantic-surfaces-current.png)

- source_type: storybook_canvas
  story_id_or_title: `Panels/DeviceDashboardPanel/Default`
  state: bordered semantic badges on dashboard and USB-C live header
  requested_viewport: `1440x1400`
  viewport_strategy: `storybook-viewport`
  capture_scope: `element`
  target_program: `mock-only`
  evidence_note: verifies the dashboard status chips, success surfaces, and
  USB-C live header now share the bordered semantic badge treatment while the
  live informational emphasis remains visually distinct from success state.

![Device dashboard semantic badges current](./assets/device-dashboard-semantic-badges-current.png)

- source_type: storybook_canvas
  story_id_or_title: `Panels/DevicePowerPanel/ManualForceConfigOnly`
  state: power panel configuration-only manual force
  requested_viewport: `1440x1400`
  viewport_strategy: `storybook-viewport`
  capture_scope: `element`
  target_program: `mock-only`
  evidence_note: proves the Web power settings page stays configuration-only
  during manual `Force`, without trying to duplicate the live USB-C state
  badges that now belong on the Dashboard card.

![Device power panel manual force config only](./assets/device-power-panel-manual-force-config-only.png)

- source_type: storybook_canvas
  story_id_or_title: `Panels/DevicePowerPanel/Default`
  state: default desktop
  requested_viewport: `1280x900`
  viewport_strategy: `storybook-viewport`
  capture_scope: `element`
  target_program: `mock-only`
  evidence_note: verifies the normal SW2303 manual TPS settings layout,
  `CC`/`DPDM` negotiation badges on wide protocol cards, path mode choices,
  actions, and the uncalibrated USB-C idle-bias section, with the manual TPS
  cable-compensation slider and separate SW2303 line-compensation card both
  visible in the same saved power surface.

![Device power panel desktop](./assets/device-power-panel-default-desktop.png)

- source_type: storybook_canvas
  story_id_or_title: `Panels/DevicePowerPanel/ManualTpsCdcSet`
  state: manual TPS cable compensation set to `0.7V`
  requested_viewport: `1280x900`
  viewport_strategy: `storybook-viewport`
  capture_scope: `element`
  target_program: `mock-only`
  evidence_note: verifies `Output mode` now exposes the saved TPS cable
  compensation slider for `Manual TPS`, while the separate SW2303
  line-compensation card keeps the saved owner-facing role scoped to the next
  return to `Auto follow`.

![Device power panel manual TPS cable compensation](./assets/device-power-panel-manual-tps-cdc-set.png)

- source_type: storybook_canvas
  story_id_or_title: `Panels/DevicePowerPanel/ForcedPwmMode`
  state: saved `light_load_mode=fpwm`
  requested_viewport: `1440x1400`
  viewport_strategy: `storybook-viewport`
  capture_scope: `element`
  target_program: `mock-only`
  evidence_note: verifies the Power settings panel exposes the persisted TPS
  light-load mode toggle inside the existing saved power config surface, with
  `FPWM` selected alongside the unchanged `tps_mode` and source-capability
  controls.

![Device power panel light-load mode](./assets/device-power-panel-light-load-mode.png)

- source_type: storybook_canvas
  story_id_or_title: `Panels/DevicePowerPanel/OutputOffManualHighVoltage`
  state: runtime `Power` off with manual high-voltage warning
  requested_viewport: `1440x1400`
  viewport_strategy: `storybook-viewport`
  capture_scope: `element`
  target_program: `mock-only`
  evidence_note: verifies the runtime-only `Power` action can show the
  output-off state together with advanced TPS `DISCHG` enabled, while manual
  voltage above `5 V` shows the explicit SW2303 heating warning and `Auto
  follow` recommendation.

![Device power panel output off manual high voltage](./assets/power-output-off-manual-high-voltage.png)

- source_type: storybook_canvas
  story_id_or_title: `Panels/DevicePowerPanel/HostLocked`
  state: host lock active with saved compensation controls disabled
  requested_viewport: `1280x900`
  viewport_strategy: `storybook-viewport`
  capture_scope: `element`
  target_program: `mock-only`
  evidence_note: verifies host-lock disable rules still cover the new TPS
  cable-compensation slider and SW2303 line-compensation control, while the
  saved values remain visible for inspection.

![Device power panel host locked](./assets/device-power-panel-host-locked.png)

- source_type: live_hil_web_page
  story_id_or_title: `device 856a141cdbd4 power page`
  state: live page saved `light_load_mode=fpwm`
  requested_viewport: `1440x1600`
  viewport_strategy: `playwright-local-preview`
  capture_scope: `browser-viewport`
  target_program: `isolapurr-devd bridge-http + built web app`
  evidence_note: proves the real power page can save `FPWM` through the current
  bridge contract on hardware `656A14`, with the page showing `EEPROM saved`
  after the write.

![Device power panel fpwm saved live](./assets/device-power-panel-fpwm-saved-live.png)

- source_type: storybook_canvas
  story_id_or_title: `Panels/DevicePowerPanel/Default`
  state: compact full panel with inline protocol options
  requested_viewport: `1440x1400`
  viewport_strategy: `playwright-local-preview`
  capture_scope: `element`
  target_program: `mock-only`
  evidence_note: verifies the protocol area is tighter than the previous
  switch-based layout while keeping inline current and fast-charge selectors
  inside the same saved power-config surface.

![Device power panel compact protocol layout](./assets/device-power-panel-protocol-compact.png)

- source_type: storybook_canvas
  story_id_or_title: `Panels/DevicePowerPanel/Default`
  state: protocol grid active highlight and inline selectors
  requested_viewport: `1440x1400`
  viewport_strategy: `playwright-local-preview`
  capture_scope: `element`
  target_program: `mock-only`
  evidence_note: verifies card-click toggles, active-protocol highlight, and
  always-visible per-protocol selectors for current and extra fast-charge
  options inside the compact grid.

![Device power panel compact protocol grid](./assets/device-power-panel-protocol-grid.png)

- source_type: storybook_canvas
  story_id_or_title: `Panels/DevicePowerPanel/ManualForceConfigOnly`
  state: dark theme protocol grid with refined active highlight
  requested_viewport: `1280x800`
  viewport_strategy: `storybook-viewport`
  capture_scope: `element`
  target_program: `mock-only`
  evidence_note: verifies dark mode keeps the live protocol card separated by a
  cleaner warm-amber lift, while enabled non-live cards stay subdued instead of
  turning muddy against the dark panel surface.

![Device power panel protocol grid dark](./assets/device-power-panel-protocol-cards-dark.png)

- source_type: storybook_canvas
  story_id_or_title: `Panels/DevicePowerPanel/Default`
  state: final bright-theme compact protocol grid with corrected success badge contrast
  requested_viewport: `1440x1400`
  viewport_strategy: `playwright-local-preview`
  capture_scope: `element`
  target_program: `mock-only`
  evidence_note: verifies the final compact protocol layout keeps the larger
  inline selectors while the bright-theme success badge and card hierarchy stay
  readable after the accessibility polish pass.

![Device power panel final bright protocol layout](./assets/device-power-panel-protocol-final-light.png)

- source_type: storybook_canvas
  story_id_or_title: `Panels/DevicePowerPanel/Default`
  state: final dark-theme compact protocol grid with touch-safe inline selectors
  requested_viewport: `1440x1400`
  viewport_strategy: `playwright-local-preview`
  capture_scope: `element`
  target_program: `mock-only`
  evidence_note: verifies the final dark-theme protocol grid preserves the live
  active-card emphasis while the inline option controls remain compact on
  desktop and move to touch-safe hit areas on narrow screens.

![Device power panel final dark protocol layout](./assets/device-power-panel-protocol-final-dark.png)

- source_type: live_hil_web_page
  story_id_or_title: `device 856a141cdbd4 power page`
  state: live page reloaded with persisted `light_load_mode=fpwm`
  requested_viewport: `1440x1600`
  viewport_strategy: `playwright-local-preview`
  capture_scope: `browser-viewport`
  target_program: `isolapurr-devd bridge-http + built web app`
  evidence_note: proves a fresh page load still reflects the persisted light-
  load state from EEPROM instead of only showing an optimistic local toggle.

![Device power panel fpwm reloaded live](./assets/device-power-panel-fpwm-reloaded-live.png)

- source_type: live_hil_web_page
  story_id_or_title: `device 856a141cdbd4 power page`
  state: live page returned to `light_load_mode=pfm`
  requested_viewport: `1440x1600`
  viewport_strategy: `playwright-local-preview`
  capture_scope: `browser-viewport`
  target_program: `isolapurr-devd bridge-http + built web app`
  evidence_note: proves the same page can save back to `PFM`, leaving the final
  persisted hardware state at the default light-load mode.

![Device power panel current live](./assets/device-power-panel-current-live.png)

- source_type: storybook_canvas
  story_id_or_title: `Panels/DevicePowerPanel/CalibrationApplied`
  state: idle-bias dataset valid and correction enabled
  requested_viewport: `1280x900`
  viewport_strategy: `devtools-emulate`
  capture_scope: `element`
  target_program: `mock-only`
  evidence_note: verifies the corrected-telemetry state, applied offset summary,
  and idle-bias action cluster after a successful calibration dataset exists.

![Device power panel idle-bias applied](./assets/device-power-panel-idle-bias-applied.png)

- source_type: storybook_canvas
  story_id_or_title: `Panels/DevicePowerPanel/CalibrationReadyCorrectionOff`
  state: idle-bias dataset available with table collapsed by default
  requested_viewport: `1440x1400`
  viewport_strategy: `storybook-viewport`
  capture_scope: `browser-viewport`
  target_program: `mock-only`
  evidence_note: verifies the calibration dataset stays tucked behind a
  collapsed disclosure by default, while the dataset summary and action row
  remain immediately visible.

![Device power panel idle-bias dataset collapsed](./assets/device-power-panel-idle-bias-dataset-collapsed.png)

- source_type: storybook_canvas
  story_id_or_title: `Panels/DevicePowerPanel/CalibrationDatasetExpanded`
  state: idle-bias dataset chart expanded
  requested_viewport: `1440x1400`
  viewport_strategy: `storybook-viewport`
  capture_scope: `browser-viewport`
  target_program: `mock-only`
  evidence_note: verifies the saved `37`-point calibration dataset opens into
  a chart-first review surface with a single-series voltage-to-offset line and
  light area fill, without crowding the default panel state.

![Device power panel idle-bias dataset chart](./assets/device-power-panel-idle-bias-dataset-chart.png)

- source_type: storybook_canvas
  story_id_or_title: `Panels/DevicePowerPanel/CalibrationDatasetTableView`
  state: idle-bias dataset table view
  requested_viewport: `1440x1400`
  viewport_strategy: `storybook-viewport`
  capture_scope: `browser-viewport`
  target_program: `mock-only`
  evidence_note: verifies the table view reorganizes the saved `37` points into
  multiple side-by-side column groups on wide screens, reducing vertical scan
  length while preserving exact voltage and offset values.

![Device power panel idle-bias dataset table](./assets/device-power-panel-idle-bias-dataset-table.png)

- source_type: storybook_canvas
  story_id_or_title: `Panels/DevicePowerPanel/CalibrationRunning`
  state: idle-bias sweep in progress
  requested_viewport: `1280x900`
  viewport_strategy: `devtools-emulate`
  capture_scope: `element`
  target_program: `mock-only`
  evidence_note: verifies the running badge, `n/37` progress copy, target
  voltage display, and disabled power-configuration editing while the sweep is
  active.

![Device power panel idle-bias running](./assets/device-power-panel-idle-bias-running.png)

- source_type: storybook_canvas
  story_id_or_title: `Panels/DevicePowerPanel/RunConfirmation`
  state: idle-bias calibration confirmation modal
  requested_viewport: `1280x900`
  viewport_strategy: `devtools-emulate`
  capture_scope: `element`
  target_program: `mock-only`
  evidence_note: verifies the second confirmation copy for calibration, the
  USB-C disconnect warning, and the promise that the prior power configuration
  is restored after the sweep.

![Device power panel idle-bias confirmation](./assets/device-power-panel-idle-bias-confirmation.png)

- source_type: storybook_canvas
  story_id_or_title: `Panels/DevicePowerPanel/FailureState`
  state: idle-bias EEPROM or job failure
  requested_viewport: `1280x900`
  viewport_strategy: `devtools-emulate`
  capture_scope: `element`
  target_program: `mock-only`
  evidence_note: verifies that a failed idle-bias job reports the structured
  error state without collapsing the rest of the power panel.

![Device power panel idle-bias failure](./assets/device-power-panel-idle-bias-failure.png)

- source_type: storybook_canvas
  story_id_or_title: `Panels/DevicePowerPanel/Narrow`
  state: narrow responsive
  requested_viewport: `360x640`
  viewport_strategy: `devtools-emulate`
  capture_scope: `element`
  target_program: `mock-only`
  evidence_note: verifies the power settings panel stacks without clipping
  labels, power cap, segmented controls, action buttons, or narrow protocol
  cards after the negotiation badge hides, while keeping the compact TPS CDC
  control reachable above the light-load card.

![Device power panel narrow](./assets/device-power-panel-narrow.png)

- source_type: storybook_canvas
  story_id_or_title: `Panels/DevicePowerPanel/MediumWideCards`
  state: medium constrained two-column layout
  viewport_strategy: `decorator-constrained`
  capture_scope: `element`
  target_program: `mock-only`
  evidence_note: verifies the card-level badge rule still shows `CC`/`DPDM`
  when the protocol grid is constrained into a medium two-column layout with
  enough per-card width.

![Device power panel medium wide cards](./assets/device-power-panel-medium-wide-cards.png)

- source_type: storybook_canvas
  story_id_or_title: `Panels/DeviceDashboardPanel/ManualForceLive`
  state: Dashboard live manual `FOCUS`
  requested_viewport: `1280x900`
  viewport_strategy: `devtools-emulate`
  capture_scope: `element`
  target_program: `mock-only`
  evidence_note: verifies the Dashboard USB-C card shows inline manual
  setpoint + `FOCUS` badges while keeping the card V/A/W tied to the measured
  U17 telemetry.

![Device dashboard panel manual force live](./assets/device-dashboard-panel-manual-force-live.png)

- source_type: storybook_canvas
  story_id_or_title: `Panels/DeviceDashboardPanel/ManualPathOnLive`
  state: Dashboard live manual `ON`
  requested_viewport: `1280x900`
  viewport_strategy: `devtools-emulate`
  capture_scope: `element`
  target_program: `mock-only`
  evidence_note: verifies the Dashboard USB-C card shows inline manual
  setpoint + `ON` badges while keeping the card V/A/W tied to the measured
  U17 telemetry.

![Device dashboard panel manual path on live](./assets/device-dashboard-panel-manual-path-on-live.png)

- source_type: storybook_canvas
  story_id_or_title: `Panels/DeviceDashboardPanel/ManualPathOffLive`
  state: Dashboard live manual `OFF`
  requested_viewport: `1280x900`
  viewport_strategy: `devtools-emulate`
  capture_scope: `element`
  target_program: `mock-only`
  evidence_note: verifies the Dashboard USB-C card shows inline manual
  setpoint + `OFF` badges while keeping the card V/A/W tied to the measured
  U17 telemetry.

![Device dashboard panel manual path off live](./assets/device-dashboard-panel-manual-path-off-live.png)

- source_type: storybook_canvas
  story_id_or_title: `Panels/DeviceDashboardPanel/LegacyFirmwareUnknownIsolation`
  state: Dashboard legacy no-diagnostics fallback
  requested_viewport: `1280x900`
  viewport_strategy: `devtools-emulate`
  capture_scope: `element`
  target_program: `mock-only`
  evidence_note: verifies legacy firmware without PD diagnostics keeps the
  existing USB-C status chip instead of rendering incomplete live badges.

![Device dashboard panel legacy firmware unknown isolation](./assets/device-dashboard-panel-legacy-firmware-unknown-isolation.png)

- source_type: storybook_canvas
  story_id_or_title: `Panels/DeviceDashboardPanel/LiveBadgesKeepErrorStatus`
  state: Dashboard live badges with USB-C telemetry error
  requested_viewport: `1280x900`
  viewport_strategy: `devtools-emulate`
  capture_scope: `element`
  target_program: `mock-only`
  evidence_note: verifies live USB-C mode/setpoint badges do not suppress a
  real USB-C error status chip.

![Device dashboard panel live badges keep error status](./assets/device-dashboard-panel-live-badges-keep-error-status.png)

- source_type: storybook_canvas
  story_id_or_title: `Panels/DeviceDashboardPanel/Default`
  state: Dashboard USB-C live output current limit shown
  requested_viewport: `1280x900`
  viewport_strategy: `devtools-emulate`
  capture_scope: `element`
  target_program: `mock-only`
  evidence_note: verifies the USB-C header prepends the live applied
  `IOUT_LIMIT` badge as `0.50 A` while keeping the existing `PD` and `9V`
  badges on the same row.

![Device dashboard panel output current limit live](./assets/device-dashboard-panel-output-current-limit-live.png)

- source_type: storybook_canvas
  story_id_or_title: `Panels/DeviceDashboardPanel/MissingOutputCurrentLimit`
  state: Dashboard USB-C live output current limit missing
  requested_viewport: `1280x900`
  viewport_strategy: `devtools-emulate`
  capture_scope: `element`
  target_program: `mock-only`
  evidence_note: verifies the USB-C header hides the output current limit badge
  when live diagnostics omit `iout_limit_ma`, while the existing `PD` and `9V`
  badges still render.

![Device dashboard panel output current limit missing](./assets/device-dashboard-panel-output-current-limit-missing.png)

- source_type: live_hardware_browser
  story_id_or_title: `Local USB HIL overview`
  state: `HIL-f293cc-USB` default path fallback restored
  requested_viewport: `full page`
  viewport_strategy: `chrome-devtools full page screenshot`
  capture_scope: `page`
  target_program: `isolapurr-devd://usb--dev-cu-usbmodem21221401`
  evidence_note: verifies the real Local USB-backed HIL device
  `f293cc / 9C:13:9E:F2:93:CC` reports a manual sub-5V setpoint with live
  badge `ON` on the Overview page after restoring the Type-C default-path
  fallback behavior for non-negotiated sinks.

![HIL f293cc USB overview default path on](./assets/hil-f293cc-usb-overview-default-path-on.png)

- source_type: live_hardware_browser
  story_id_or_title: `Wi-Fi HIL overview TMP chip`
  state: Dashboard USB-C TMP112 temperature chip normal threshold
  requested_viewport: `full page`
  viewport_strategy: `chrome extension full page screenshot`
  capture_scope: `page`
  target_program: `http://127.0.0.1:51200/devices/856a141cdbd4`
  evidence_note: verifies the real Wi-Fi-backed HIL device `856a141cdbd4 /
  1C:DB:D4:85:6A:14` shows the inline TMP112 temperature chip as an integer
  `37°C` ahead of the live USB-C current-limit and display-state badges while
  remaining below the thermal derating threshold.

![HIL dashboard TMP temperature chip](./assets/hil-dashboard-usb-c-tmp-temperature-chip.png)

- source_type: storybook_canvas
  story_id_or_title: `Panels/DevicePowerPanel/ThermalDerating`
  state: Power page thermal derating live diagnostics
  requested_viewport: `1365x1900`
  viewport_strategy: `storybook-viewport`
  capture_scope: `element`
  target_program: `mock-only`
  evidence_note: verifies the Power page surfaces both temperature sensors, the
  hottest point, and the reduced effective cap while the runtime remains in
  `derating`.

![Device power panel thermal derating](./assets/device-power-panel-thermal-derating.png)

- source_type: storybook_canvas
  story_id_or_title: `Panels/DevicePowerPanel/ThermalRearmRequired`
  state: Power page thermal recovery awaiting manual re-enable
  requested_viewport: `1365x1900`
  viewport_strategy: `storybook-viewport`
  capture_scope: `element`
  target_program: `mock-only`
  evidence_note: verifies the recovered thermal state stays `rearm required`,
  keeps output off, and explains that the operator must turn Power back on
  manually.

![Device power panel thermal rearm required](./assets/device-power-panel-thermal-rearm-required.png)

- source_type: storybook_canvas
  story_id_or_title: `Panels/DevicePowerPanel/ThermalSensorFault`
  state: Power page thermal sensor fault
  requested_viewport: `1365x1900`
  viewport_strategy: `storybook-viewport`
  capture_scope: `element`
  target_program: `mock-only`
  evidence_note: verifies per-sensor `stale` / `error` badges, the forced-off
  effective cap, and the operator-facing fault guidance when temperature
  telemetry is no longer trustworthy.

![Device power panel thermal sensor fault](./assets/device-power-panel-thermal-sensor-fault.png)

- source_type: storybook_canvas
  story_id_or_title: `Panels/DevicePowerPanel/ActivePdFixed`
  state: confirmed SW2303 PD Fixed protocol
  requested_viewport: `isolapurrDesktop` (1440x900 CSS px)
  viewport_strategy: `storybook-viewport`
  capture_scope: `browser-viewport`
  target_program: `mock-only`
  evidence_note: verifies the PD Fixed card is active only for the confirmed
  fixed-PD status while live USB-C measurements remain visible.

![USB-C Power PD Fixed protocol](./assets/device-power-protocol-pd-fixed-desktop-1440x900.png)

- source_type: storybook_canvas
  story_id_or_title: `Panels/DevicePowerPanel/ActivePps`
  state: confirmed SW2303 PPS protocol
  requested_viewport: `isolapurrDesktop` (1440x900 CSS px)
  viewport_strategy: `storybook-viewport`
  capture_scope: `browser-viewport`
  target_program: `mock-only`
  evidence_note: verifies PPS is active while PD Fixed remains inactive and
  live USB-C measurements remain visible.

![USB-C Power PPS protocol](./assets/device-power-protocol-pps-desktop-1440x900.png)

- source_type: storybook_canvas
  story_id_or_title: `Panels/DevicePowerPanel/UnknownProtocol`
  state: protocol evidence unavailable
  requested_viewport: `isolapurrDesktop` (1440x900 CSS px)
  viewport_strategy: `storybook-viewport`
  capture_scope: `browser-viewport`
  target_program: `mock-only`
  evidence_note: verifies an unknown status does not activate a protocol card
  and does not hide live USB-C measurements.

![USB-C Power unknown protocol](./assets/device-power-protocol-unknown-desktop-1440x900.png)

- source_type: storybook_canvas
  story_id_or_title: `Panels/DeviceDashboardPanel/Default`
  state: confirmed SW2303 PD Fixed protocol
  requested_viewport: `isolapurrDesktop` (1440x900 CSS px)
  viewport_strategy: `storybook-viewport`
  capture_scope: `browser-viewport`
  target_program: `mock-only`
  evidence_note: verifies the Dashboard labels fixed USB-PD as `PD Fixed` and
  retains the live USB-C voltage, current, and power readings.

![USB-C Dashboard PD Fixed protocol](./assets/device-dashboard-protocol-pd-fixed-desktop-1440x900.png)

- source_type: storybook_canvas
  story_id_or_title: `Panels/DeviceDashboardPanel/LivePps`
  state: confirmed SW2303 PPS protocol
  requested_viewport: `isolapurrDesktop` (1440x900 CSS px)
  viewport_strategy: `storybook-viewport`
  capture_scope: `browser-viewport`
  target_program: `mock-only`
  evidence_note: verifies the Dashboard labels confirmed PPS and retains live
  USB-C measurements.

![USB-C Dashboard PPS protocol](./assets/device-dashboard-protocol-pps-desktop-1440x900.png)

- source_type: storybook_canvas
  story_id_or_title: `Panels/DeviceDashboardPanel/UnknownProtocol`
  state: connected device with protocol evidence unavailable
  requested_viewport: `isolapurrDesktop` (1440x900 CSS px)
  viewport_strategy: `storybook-viewport`
  capture_scope: `browser-viewport`
  target_program: `mock-only`
  evidence_note: verifies the Dashboard uses a neutral `Unknown` mode without
  inferring a protocol and retains live USB-C measurements.

![USB-C Dashboard unknown protocol](./assets/device-dashboard-protocol-unknown-desktop-1440x900.png)

## Risks

- SW2303 path forcing is intentionally limited to explicit manual mode policy.
  Production verification still needs sink-side measurement and must not rely on
  TPS front-end telemetry alone.
- Two-button on-device advanced controls are intentionally coarse; exact
  voltage/current editing stays in Web, Web Serial, and Local USB surfaces.
