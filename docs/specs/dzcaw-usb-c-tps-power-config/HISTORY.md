# History

## Auto-Follow TPS IOUT_LIMIT Contract Mapping

- Removed the 50 mA safety-margin subtraction from the auto-follow TPS55288 `IOUT_LIMIT` quantization. A negotiated PPS 3 A contract now programs `3000 mA` instead of `2950 mA`, and a `5 V @ 3250 mA` fixed request programs `3250 mA` instead of `3200 mA`; the runtime thermal power clamp remains applied before quantization.
- Added host coverage importing the production `src/pd_i2c/tps55288.rs` conversion code for the PPS 3 A, fixed 3250 mA, thermal clamp, and quantization cases.

## PPS3 Current-Limit Register

- Corrected the profile writer to call the typed `sw2303-rs` PPS3 current-limit API for the persisted 3 A / 5 A choice. The driver owns `PD_CONFIG1` bit 6 read-modify-write semantics, so unrelated bits remain preserved and a saved 3 A limit no longer keeps reading back as 5 A and preventing profile convergence.
- Added host integration coverage of the production writer and pinned driver, including error and readback-mismatch cases. Physical source-capability and periodic-interruption verification remain separate from this register-model proof.
- Pinned the standalone SW2303 host-test helper to the same driver commit, kept its checkout outside the firmware workspace, and rejected symlinked checkout entries so Cargo resolves the driver as an independent package.
- The typed driver implementation merged in [sw2303 PR #4](https://github.com/IvanLi-CN/sw2303-rs/pull/4) and shipped as crates.io `sw2303 0.0.2` after [version preparation PR #6](https://github.com/IvanLi-CN/sw2303-rs/pull/6). Firmware and firmware-core use the published registry package, replacing the development Git revision; the standalone driver tests track the matching published release commit.

## Live Protocol Identity

- Replaced request-voltage-based PD/PPS display inference with SW2303 status
  register protocol-ID decoding, distinguishing fixed PD, PPS, other confirmed
  protocols, confirmed inactivity, and unknown evidence.
- Made read failures and retry backoff invalidate protocol evidence immediately
  while preserving cached voltage/current only for the existing TPS fallback.
- Aligned Web diagnostics, Power cards, Dashboard, and GC9307 display labels;
  the deterministic LCD preview now exercises production rendering code.

## Runtime TPS Off Window

- Established a 110 ms TPS output-off guard before a runtime restart, while
  retaining the distinct 100 ms SW2303 POR interval after the TPS 5 V boot
  setpoint succeeds. The value is the measured 60 ms minimum plus 50 ms
  margin, rounded to 10 ms.
- Recorded the required order: park I2C before TPS off; enable a transient TPS
  discharge during the off hold; release the physical pins after the guard
  without permitting transactions; apply TPS boot; then enable SW2303 I2C only
  after POR. The transient discharge does not alter the owner-facing runtime
  preference or saved power configuration.
- Verified the timing on `f293cc9c139e` with the owner-supplied PPS-capable PD
  sink and no hardware changes. A 50 ms candidate failed with VBUS at 585 mV
  and `not_inserted`; 60/70/80/90/100 ms each passed 20 immediate cycles. The
  final 110 ms firmware passed 200 immediate cycles with runtime discharge
  disabled and 200 with it enabled, with USB-C telemetry visible within 700 ms.

## Runtime Output Completion

- A subsequent manual-reproduction investigation showed that the original
  runtime output-on response returned after the 100 ms POR gate, roughly
  222-276 ms after the request, while the PPS sink still needed another
  600-970 ms to regain VBUS and telemetry. At that early response point the
  SW2303 profile had not yet been applied.
- Kept the 110 ms measured TPS off window unchanged and changed only the
  runtime action completion condition: output-on succeeds after matching
  SW2303 profile readback with no TPS/SW2303 error latch, not merely after POR.
  On the same board and sink, the response then completed in about 1.48 s with
  PD telemetry already present.
- Verified the corrected Web-HTTP `POST /api/v1/power/runtime` path with 200
  immediate off/on cycles at `runtime.discharge_enabled=false` and another 200
  at `true`. Both sets completed without failures; after each successful
  response TPS output, SW2303 I2C, VBUS at or above 4.5 V, and visible USB-C
  telemetry were present within 3 s. The test restored
  `runtime.discharge_enabled=false`.
- Hardened the completion path so a profile write error or readback mismatch
  fails a pending runtime-on request immediately. The gate now parks a steady
  output-off state after the measured off window and reapplies the requested
  discharge preference, while preserving forced discharge during the restart
  window itself.

## 2026-07-22

- Kept the Web Dashboard compatible with older `pd-diagnostics` payloads that
  omit the nested `thermal` object; the Dashboard now omits the TMP112 chip
  instead of throwing during saved-device route render.

## 2026-07-11

- Standardized Web live port telemetry to fixed three-decimal `V/A/W` output
  and matching unavailable placeholders, preserving the final digit already
  supplied by the integer `mV/mA/mW` API without changing firmware sampling or
  transport contracts.
- Reworked the narrower Power sidebar into labelled telemetry rows, preserving
  the complete fixed-precision values without crowding the state controls.
- Added light and dark theme measurement rows to the Power sidebar so voltage,
  current, and power retain distinct category cues through dividers, labels,
  units, and valid readings without nesting cards; unavailable text remains
  neutral.
- Replaced the Power sidebar's heavy monospace telemetry text with proportional
  tabular figures and a lighter unit treatment so three-decimal readings remain
  precise without dominating the controls.
- Reframed manual TPS CDC and Auto follow line compensation as cable loop
  resistance for operators. The raw API and EEPROM encodings remain unchanged:
  the board's `R29=10mΩ` maps TPS `0..700mV` to `0..140mΩ` in `20mΩ` steps.
- Added independent Web help-popover calculators for the manual TPS and
  Auto-follow ladders. They calculate loop resistance from measured voltage
  drop and load current, update only the unsaved form, and warn when clamping
  to a controller maximum.
- Added the compatible CLI `--cable-resistance-mohm` input while retaining the
  mutually exclusive `--tps-cdc-rise-mv` legacy flag.

## 2026-07-17

- Moved Web power control from a per-tab lock owner and per-tab poller to a
  same-origin single-writer runtime leader with shared snapshots and shared
  writable tabs that forward commands through the leader queue.
- Persisted one browser-scoped power-lock owner per device and aligned the
  local resume window to the existing 15-second device TTL so refresh and short
  reopen can continue renewing the same owner instead of self-locking.
- Split the Power surface lock state into explicit `Unlocked`, `Controlled
  here`, and `Locked by another host` UI states, while keeping same-browser
  tabs writable through the shared runtime queue.

## 2026-07-18

- Changed same-origin Power pages so an observed `Unlocked` device is acquired
  automatically for the browser-scoped owner, removing the routine extra
  `Acquire control` step while still refusing to auto-take over from a foreign
  host lock.
- Kept same-origin shared writable tabs and the shared runtime queue together
  so every tab can edit while the browser still serializes hardware writes, but
  restored an explicit `Save and apply` action for the `Output mode` persisted
  draft instead of auto-submitting that region.
- Kept non-blocking save feedback on toast surfaces and only pauses controls
  when a shared Power save runs past the optimistic window, so the page layout
  stays stable.
- Rebased the slow-save timer onto the current tab's actual shared save start
  instead of queue time, moved the first toast to about `3 s`, and delayed the
  control lock to about `6 s` so normal LAN writes do not look like abnormal
  slow saves.
- Isolated `?demo=true` Power pages from live saved-device pages inside the
  shared browser runtime namespace so demo leader election and demo snapshots
  cannot replace live device state with `unknown` badges or `device not found`
  errors.

## 2026-07-06

- Fixed LAN Web manual-voltage saves by raising the firmware HTTP request
  buffer from `1024` to `4096` bytes so Chromium's larger request headers no
  longer truncate the whole-config `PUT /api/v1/power/config` body.
- Confirmed the built Web page can set the `856a141cdbd4` board from a 5 V
  baseline to `12.02 V`; the page's `PUT` response contained
  `manual.voltage_mv=12020`, and device diagnostics read back
  `tps_setpoint.mv=12020` plus `usb_c_actual.voltage_mv=12055`.
- Kept stale saved Local USB bindings from outranking a verified HTTP channel
  unless a live Local USB link is actually available.
- Stopped the idle-bias panel from continuously reloading when parent callbacks
  get recreated during Power page renders.

## 2026-06-29

- Added persisted manual cable-compensation and auto-follow line-compensation
  settings without changing the EEPROM record length.
- Locked the runtime rule that `auto_follow` uses SW2303 line compensation and
  forces TPS cable compensation off, while `manual` does the opposite.
- Collapsed SW2303 register `0x14`, `0xA4`, and `0xAD bit7` into one
  owner-facing setting and documented why the current board must not expose TPS
  external CDC mode.

## 2026-06-19

- Shrunk the Web protocol matrix so the capability area stays compact and
  card-first instead of spending vertical space on a second switch control.
- Changed Web protocol cards to toggle directly on click, while moving all
  persisted protocol-specific current and high-voltage options into inline
  compact selectors.
- Exposed the previously hardcoded SW2303 current and fast-charge axes through
  firmware, HTTP/USB JSONL, Web, and owner CLI so read/modify/write flows no
  longer drop those settings.
- Added live `active_protocol` diagnostics and used that signal to highlight
  the currently negotiated protocol separately from merely enabled protocols.
- Tightened the bright-theme success badge contrast, moved protocol option
  menus out of the clipped card stacking context, and restored touch-safe
  protocol controls on narrow screens without undoing the compact desktop
  layout.

## 2026-06-21

- Formalized the warm-amber `secondary` theme token as the Web informational
  highlight for the live active protocol instead of reusing success semantics.
- Added a `Brand/ThemePalette` Storybook review surface so the light/dark token
  palette and active-card emphasis can be audited in one stable place.
- Unified dashboard, device-card, demo-sheet, port-card, idle-bias summary,
  and toast semantic badges around bordered state surfaces so both themes keep
  a cleaner hierarchy between live emphasis and success status.

## 2026-06-03

- Added the SW2303-only power configuration topic.
- Chose whole-config transactions to avoid partial protocol/current/path state.
- Kept SW2305 and VOOC as reserved future schema space, not runtime support.
- Bound manual USB-C path control to explicit mode and SW2303 request checks.
- Added Web, USB JSONL, Local USB, and on-device GC9307 control surfaces.
- Captured Storybook canvas visual evidence for desktop and narrow layouts.

## 2026-06-10

- Added `CC` and `DPDM` negotiation badges to the Web power protocol cards.
- Hid negotiation badges on narrow cards with card-level container queries to
  preserve responsive readability.
- Extended Storybook/spec evidence to cover badge visibility on wide, narrow,
  and constrained medium-width protocol cards.

## 2026-06-11

- Added a device-level USB-C idle-bias calibration topic to the existing
  SW2303 power-config flow instead of burying it inside the power-config EEPROM
  schema.
- Split USB-C telemetry into corrected main output data plus preserved raw
  INA226 diagnostics.
- Added MCU async sweep execution, EEPROM persistence, bridge/CLI/Web
  contracts, and Storybook evidence for uncalibrated, applied, running,
  confirmation, and failure states.

## 2026-06-12

- Refined the Dashboard USB-C badge contract so live badges hide the legacy
  status chip only when USB-C telemetry resolves cleanly.
- Kept the legacy USB-C status chip visible for firmware without PD
  diagnostics and for real USB-C telemetry errors.
- Refreshed Dashboard visual evidence and added dedicated regression captures
  for the legacy no-diagnostics and telemetry-error states.
- Fixed the MCU idle-bias sweep so successful or failed calibration restores
  the pre-run runtime output configuration instead of leaving the final sweep
  voltage active.
- Changed each idle-bias sweep point to hold for about `1 s`, using the first
  `500 ms` as settle time and averaging multiple samples over the final
  `500 ms`.

## 2026-06-15

- Split TPS terminology so `tps_mode` now means only
  `auto_follow|manual`, while the persisted light-load switching policy lives
  in a new top-level `light_load_mode=pfm|fpwm`.
- Reused the existing power EEPROM record reserved byte for
  `light_load_mode`, keeping the saved power-config record length compatible
  and decoding legacy records as `pfm` without a wipe.
- Added immediate TPS55288 `MODE` register application for saved
  `light_load_mode`, including `power defaults` and `settings.reset other`
  fallback to `pfm`.
- Added Web Power settings and released CLI `isolapurr power config show|set`
  coverage for the unified saved power-config surface.
- HIL on device `856a141cdbd4` exposed and then cleared a Local USB transport
  regression: the whole-config `power.config_set` JSONL frame no longer fit the
  old `512`-byte firmware line buffer once `light_load_mode` joined the saved
  payload, so the firmware USB console buffer was raised to `1024` bytes.
- Tightened `power.config_set` / `power.config_defaults` response consistency
  so `manual.path_policy` no longer briefly falls back to `unknown` before the
  runtime SW2303 path snapshot catches up.
- Fixed the Web save path so `PUT /power/config` no longer echoes read-only
  `manual.path_policy` back to the device, which had blocked live page saves
  even though the persisted `light_load_mode` transport contract itself was
  already correct.
- Added a live Playwright HIL regression that drives the built Web power page
  against `isolapurr-devd bridge-http`, saves `PFM -> FPWM -> PFM`, and proves
  bridge readback stays aligned with what the operator sees after page reload.

## 2026-06-16

- Clarified that PD diagnostics `tps_setpoint.iout_limit_ma` means the applied
  TPS55288 `IOUT_LIMIT` output current limit, not the `ILIM` pin's average
  inductor-current limit.
- Added `tps_iout_limit_readback` so HIL can verify CLI/Web write-paths
  against the live TPS register state.
- Aligned LAN CLI power commands with owner-facing bare-host URLs by
  normalizing them to `http://...` API bases.
- Reconfirmed current-limit behavior on `f293cc9c139e @ 192.168.31.224` with
  LoadLynx CV loading: both CLI/devd and Web/LAN paths held the 3 A limit
  correctly under real load once the extra external supply was removed.

## 2026-06-17

- Extended the Dashboard USB-C card header to show the live TPS
  `IOUT_LIMIT` output current limit as a dedicated `x.xx A` badge when
  diagnostics provide `tps_setpoint.iout_limit_ma`.
- Kept the existing mode/setpoint and `FOCUS` / `ON` / `OFF` live badges,
  but stopped treating the header as a strict two-badge contract.
- Added Storybook regression coverage for both the rendered current-limit
  badge and the hidden-when-missing fallback.
- Bound the power surface to the new repository Web demo-surface policy so the
  topic now explicitly relies on production `/devices/:deviceId/power` proof,
  composite Storybook stories, and spec-owned visual evidence instead of any
  dedicated power demo page.
- Split the Power surface into a runtime-only output gate backed by TPS55288
  `OE` plus an advanced `DISCHG` control for the TPS output-off state.
- Added a manual high-voltage warning that explicitly says SW2303 can still
  heat under manual high-voltage operation and recommends `auto_follow` for
  sustained use.
- Kept the new runtime controls non-persistent and wired them through the Web,
  owner CLI, and firmware runtime snapshots.
- Reworked the owner-facing Web wording and layout so the live USB-C
  telemetry plus `Power` / `Replug` actions now sit in the right rail, and the
  old `2mm Output` page label is no longer presented as a standalone setting.

## 2026-07-19

- Extended the Dashboard USB-C header to show the live TMP112 temperature as a
  compact integer chip, and mapped its color to the same `<80°C`,
  `80-99.9°C`, and `>=100°C` thermal protection thresholds used by runtime
  derating and forced shutdown.
- Refreshed the Dashboard HIL visual evidence so the Overview page now proves
  the TMP112 chip renders inline with the existing live USB-C badges on the
  real `856a141cdbd4` device.

## 2026-07-18

- Added dual thermal sampling from the ESP32-S3 MCU sensor and TMP112 `0x48`
  to the shared PD diagnostics surface instead of creating a separate
  temperature endpoint.
- Introduced a runtime-only thermal overlay that derates from `80°C`,
  force-shuts TPS output above `100°C`, promotes recovered faults to
  `rearm_required`, and keeps the saved EEPROM power config unchanged.
- Extended owner-facing `isolapurr power show` and the Web Power page with live
  thermal state, effective power-cap, sensor status, and manual re-enable
  guidance, while leaving `power config show` as the saved-config view.
