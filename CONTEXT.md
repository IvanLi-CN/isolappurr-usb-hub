# Context

## Device identity

- `device display name`
  An optional UTF-8 label assigned by the owner and persistently owned by one
  hub. When set, it is the primary owner-facing designation, but it is not a
  device identifier or network address.

- `local device profile name`
  A client-stored cached fallback for presenting a hub when its hardware
  display name cannot be read. It never overrides a hardware display name.

- `device_id`
  The only owner-facing device identity for an IsolaPurr USB Hub.
  It is a 12-character lowercase hex string derived from the base eFuse MAC with byte order `mac[3..6] + mac[0..3]`.
  All normal product flows, saved-device records, discovery dedupe, Wi-Fi/LAN binding, and runtime routing must resolve to the full `device_id`.

- `device_id` short display / prefix
  The first 6 characters of the full `device_id`.
  It is only a display or owner-input convenience. The system must resolve it back to one full `device_id` before continuing.
  Ambiguous prefixes must be rejected.

- `USB port ID`
  The OS-visible Local USB `port_path`, such as `/dev/cu.usbmodem21221401`.
  It describes a Local USB connection endpoint. As a user-supplied selector,
  it is only valid for advanced Local USB flows such as first flash, firmware
  upgrade, add-device bootstrap, and development maintenance.
  It is not a second device identity.

## Connection paths

- `active transport`
  The connection path currently used to communicate with a saved Hub. It describes the current path, not every available path or the client's saved preference.
  _Avoid_: preferred transport, available transport.

- `active connection endpoint`
  The transport-specific address or port information for a Hub's current
  primary connection. It belongs to that connection, can change independently
  of the Hub's identity, and is unavailable when the Hub is disconnected.
  A saved address or a last successful connection is not a current endpoint.
  _Avoid_: device identity, saved endpoint, last endpoint.

## Excluded terms

- `hardware_id`
  Not a valid project term.

- `saved hardware id`
  Not an owner-facing identity contract.

- `temporary devd target id`
  Not an owner-facing identity contract.

## Legacy boundary

- Legacy 6-character firmware `device_id` values are upgrade-only.
- Normal runtime, storage, and owner-facing control must reject them and require firmware upgrade first.
- Existing local records that do not use the canonical 12-character `device_id` are cleared instead of migrated by guesswork.

## Port controls

- `confirmed port state`
  The latest device-confirmed `power_enabled`, `data_connected`, or transient
  `replugging` state for one physical port. The associated port action control
  is its sole owner-facing visual representation.

- `port control availability`
  The evidence-based ability to safely offer one port action. It is distinct
  from confirmed port state and is one of `supported`, `unsupported`, or
  `unknown`.

- `capability schema`
  The versioned, endpoint-provided declaration that gives port control
  availability its meaning. Missing or unrecognized schema versions leave the
  relevant capability unknown; the Web client never infers it from firmware
  version strings.

- `supported`
  The device explicitly declares the capability required by the action.

- `unsupported`
  The device explicitly declares that the capability required by the action is
  unavailable.

- `unknown`
  The device does not provide enough compatibility information to safely offer
  the action. It must not be described as unsupported.

## Power configuration

- `tps_mode`
  The saved TPS output target source mode.
  `auto_follow` means TPS follows the live USB-C request.
  `manual` means TPS uses the saved manual voltage/current target.
  It does not describe the TPS switching mode.

- `light_load_mode`
  The saved TPS55288 light-load switching mode.
  `pfm` means the board-default PFM behavior.
  `fpwm` means force-PWM behavior through the TPS55288 `MODE` register override.
  It is independent from `tps_mode`.

- `output current limit`
  The applied TPS55288 `IOUT_LIMIT` output-current setpoint exposed by PD diagnostics.
  It is a configured limit value, not the live measured USB-C current.

- `enabled protocol`
  A protocol that remains advertised in the saved SW2303 capability profile.
  It means the source is willing to negotiate that protocol when a matching
  sink attaches. It does not mean the sink is currently using that protocol.

- `active protocol`
  The concrete charging mode currently negotiated on USB-C, such as PD Fixed
  or PPS. It is distinct from `enabled protocol`, because several protocols
  may stay enabled while only one protocol is active at a time. If the live
  mode cannot be confirmed, the active protocol is unknown.

- `fast-charge profile`
  The saved per-protocol high-voltage and current-limit toggles that extend the
  basic protocol on/off matrix, including QC2.0/QC3.0/PE2.0 20 V support and
  the shared non-PD 12 V path for FCP/AFC/SFCP.

## Hardware variants and profiles

- `hardware variant`
  A distinct hub board design with its own netlist, power path, and PD
  controller population. The current variants are `tps-sw`, `tps-fusb`, and
  `tps-husb`. They coexist and never replace one another.
  _Avoid_: board revision, model, firmware version

- `compiled profile`
  The hardware variant a firmware image was built for. It is fixed at build
  time and is the only source of that image's hardware capabilities.
  _Avoid_: detected board, runtime variant

- `detected profile`
  The variant the running firmware concludes from read-only evidence on a
  fixed set of populated component locations. It only decides whether the
  **compiled profile** may act; it never grants or revokes a capability.
  _Avoid_: real board, actual hardware, true variant

- `discovery state`
  The conclusion the read-only evidence supports: `verified` together with a
  **detected profile**, or `unknown` and `conflicting` without one.
  _Avoid_: detection result, board guess

- `profile compatibility`
  The relation between a device's **compiled profile** and its
  **detected profile**, reported as `match`, `mismatch`, or `not_verified`.
  Only `match` permits hardware-affecting commands.
  _Avoid_: firmware match, version match, board check

- `not_verified`
  No **detected profile** was established. It is not a mismatch and it is not a
  capability statement; it must never be presented as `unsupported`.
  _Avoid_: unknown error, unsupported board

- `input sink TCPC`
  The Type-C port controller on the upstream input of a variant whose PD policy
  engine is the MCU. It terminates CC and PD signaling and carries only the
  messages the MCU constructs.

- `output source PHY`
  The Type-C port controller on the downstream USB-C port of a variant whose PD
  policy engine is the MCU. It transmits only the source capabilities the MCU
  constructs.

- `autonomous PD controller`
  A port controller that owns its own PD negotiation, so the MCU constructs no
  messages for it. `tps-sw` uses one on each side: `CH224Q` on the input and
  `SW2303` on the output.
