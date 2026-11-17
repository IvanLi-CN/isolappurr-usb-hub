# Implementation

## Current State

- Created as the canonical topic spec for USB communication, firmware update, and Wi-Fi provisioning.
- The three supported communication paths are now described as equal product-grade delivery routes with different capability boundaries, not as a hierarchy.
- Firmware enables `net_http` by default for Local USB JSONL, Wi-Fi, mDNS, and HTTP support; it no longer requires build-time `USB_HUB_WIFI_SSID` or `USB_HUB_WIFI_PSK`.
- Firmware loads Wi-Fi credentials from EEPROM U21 `0x50` at boot and exposes a USB Serial/JTAG JSONL control task.
- Local USB exposes token-protected serial port listing, JSONL request forwarding, and selected binary firmware flash execution through the desktop app. The same core logic is available through `isolapurr-desktop` CLI for development-stage hardware work.
- Web UI keeps device connection inside the original Add device modal. Firmware update and Wi-Fi configuration live on the selected device's Hardware page. The standalone Hardware Console route and panel were removed so USB setup cannot bypass the add-device flow.
- Web actions now use shared `ActionButton`, `IconButton`, and `ConfirmDialog` primitives. Normal commands, safe alternatives, reset/clear actions, and destructive final confirmation have explicit semantic treatments instead of page-local button classes.

## Coverage

- Firmware USB JSONL: implemented for `info`, `ports.get`, `port.power_set`, `port.data_set`, `port.replug`, `wifi.get`, `wifi.set`, `wifi.clear`, `settings.reset`, and `reboot`.
- Firmware USB JSONL and HTTP now also implement `settings.name.set|clear` over the EEPROM-backed `IPNAME01` record, with additive `info.device.display_name` and `capabilities.device_name` fields and explicit write-failure responses.
- Host-side Desktop profile refreshes use `PUT /api/v1/storage/devices/{id}/name-cache` so runtime name observations update only the cache/hostname fields and cannot overwrite a stale local profile name.
- Browser-only profile refreshes likewise merge against the latest localStorage snapshot before writing the cache update.
- Runtime data-link control: `port.data_set` and the aligned HTTP route hold `data_connected` until the next power cycle or reboot; power-off rejects connect requests with `port_power_off` and never implicitly re-enables the port.
- Firmware USB JSONL rejects malformed port actions instead of defaulting to a port or power state.
- Local USB ESP32 port filtering accepts ESP32-S3 USB Serial/JTAG by VID/PID across macOS, Windows, and Linux path naming, while still excluding Bluetooth/debug-console noise.
- Firmware Wi-Fi HTTP channel: implemented for `info`, `ports.get`, port power/replug actions, and `wifi.get`. HTTP rejects `wifi.set`, `wifi.clear`, and Wi-Fi apply `reboot` with `unsafe_transport` because Wi-Fi configuration changes require Web Serial or Local USB.
- EEPROM Wi-Fi config: implemented with magic/version/checksum record, SSID/PSK fields, optional static IPv4 fields, and queued runtime writes through the telemetry I2C bus.
- Local USB: implemented for serial enumeration, JSONL request proxying, single-operation serial lock, `espflash save-image`, identity-checked `espflash write-bin` at `0x10000`, reset, and monitor using the user-selected app `.bin` and port path. First-time hardware or download mode can use the same selected port for one explicitly confirmed bootstrap flash before identity is available.
- Development CLI: implemented `serial ports`, `serial identify`, `serial request`, `firmware make-bin`, `firmware flash`, `firmware reset`, and `firmware monitor`. `just desktop-agent-build` builds the CLI once; `just ports` and related selector commands then execute the existing binary without implicit rebuilds. `just identify` writes `.esp32-port` with the owner-confirmed port plus `device_id`/`mac`; `just select-port` can also cache an `identity=unconfirmed` owner-confirmed port when `info` times out; `just flash` uses `espflash flash` on the release ELF for unconfirmed bootstrap flashing, then confirms identity; `just flash-monitor` validates identity, flashes only the app `.bin`, resets, and monitors without `mcu-agentd`.
- Development JSON monitor classifies non-UTF-8, control-byte, and short startup fragments as `binary` records with base64 payloads instead of coercing them into `log` or `jsonl` line records.
- Web transports and Add device UI: implemented with Add device flows for Wi-Fi / LAN, Web Serial, and Local USB; Web Serial JSONL; Local USB JSONL; and Wi-Fi HTTP channel.
- Device runtime: implemented concurrent Wi-Fi / LAN, Web Serial, and Local USB channel tracking. The active channel remains primary while healthy; when it fails, polling and controls promote the next available channel for the same saved device.
- Confirmed port mutations: the runtime commits the exact `ports.get` snapshot that confirms a power or data-link target before completing the command, so an in-flight periodic poll cannot defer the owner-visible final state.
- Browser single-writer runtime: implemented a same-origin coordinator so one leader tab owns discovery, transport bootstrap, polling, and hardware writes while every same-origin tab submits reads and writes through the shared runtime command channel.
- Cross-tab state propagation: implemented BroadcastChannel-first snapshot and
  message sync with a localStorage fallback, including shared queued/running
  command state, per-device snapshot revision tracking, browser-persistent
  per-device power-lock owner storage, and mixed Power-write coordination so
  same-origin tabs stay writable while the shared runtime serializes hardware
  writes: `Output mode` drafts wait for explicit save, while the remaining
  persisted controls continue background apply.
- Demo/runtime isolation: live saved-device routes and `?demo=true` routes now
  use separate cross-tab runtime scopes so a same-origin demo page cannot win
  leader election for the live app or overwrite the live device snapshot cache
  with demo data.
- Web runtime transport recovery: implemented a stricter split between transient Web Serial request failures and hard disconnects. Runtime channel selection now drops stale Web Serial state when the live browser link is gone, falls back to another immediately available channel for `deviceInfo()` and polling, and keeps Serial list badges in a history state unless a live link still exists.
- Runtime preference: when multiple channels are already available, the runtime can keep using the last successful channel for that device as the default primary. This is a selection heuristic, not a product-quality ranking.
- Communication path documentation: updated the product entry docs and this spec with a path matrix covering why multiple schemes exist, each path's immediate-availability prerequisite, intended use, and real capability boundary.
- USB-to-Wi-Fi binding: after Web Serial or Local USB `info`, the Add device flow probes a reported Wi-Fi IPv4 over HTTP, requires matching full `device_id`, persists the verified Wi-Fi base URL, and publishes the Wi-Fi / LAN channel without waiting for a page refresh.
- Wi-Fi / LAN address correction: discovery now prefers the verified IPv4 URL over the mDNS URL, and successful matching HTTP `info` polls can correct older saved mDNS URLs to the verified IPv4 URL without changing transport arbitration semantics.
- HTTP error classification: browser private-network blocking, `.local` name/reachability failures, and structured device API errors are now surfaced as separate user-facing categories instead of collapsing every secure-origin fetch failure into a generic preflight error.
- Web HTTP timeout budget: verified IPv4 requests keep the tighter default timeout, while `.local` requests use a slightly longer timeout budget so resolver-latency environments are less likely to misclassify a slow mDNS hostname as a hard device outage.
- macOS `.local` follow-up diagnosis: HIL on `856a141cdbd4` showed healthy direct IPv4 HTTP while generic `.local` access spent about 5 seconds in hostname resolution; `AF_INET` resolution was immediate but `AF_UNSPEC` / `AF_INET6` stalled, so the remaining instability is tracked as a host resolver / IPv6 interaction rather than a device HTTP outage.
- Firmware HTTP listener pool: the LAN API now uses a small multi-listener `TcpSocket` pool instead of a single listener, following the `embassy-net` model for accepting many incoming connections on one port. Each slot still keeps a 2-second idle timeout so speculative browser sockets release quickly.
- Single-device LAN concurrency: HIL confirmed that the listener-pool firmware on `856a141cdbd4` removes the prior sibling-request refusal pattern for concurrent same-device HTTP traffic, while an older-firmware device (`f293cc9c139e`) still reproduces the unstable behavior. The Web runtime still queues same-device HTTP work to stay conservative on constrained hardware and to keep owner-facing behavior predictable.
- Web and desktop storage now treat the full 12-character `device_id` as the only saved-device primary key. Legacy local records that do not use the canonical `device_id` are cleared instead of migrated by hostname, MAC, or random storage IDs.
- Web Serial robustness: JSONL reading uses a single background read loop with per-request response matching, so request timeouts do not leave abandoned `reader.read()` calls that can block the first authorized connection attempt.
- Connection observability: Web Serial and Local USB add-device flows render a recent connection log covering authorization/open, `info` attempts, Wi-Fi probe, save/bind, and failures.
- Runtime Wi-Fi apply: implemented with an in-memory Wi-Fi apply signal. After EEPROM store succeeds, the Wi-Fi task reconnects immediately with the new credentials. After EEPROM clear succeeds, the Wi-Fi task stops the station immediately. Devices with empty EEPROM still spawn the network task in idle mode so later USB provisioning can bring Wi-Fi online without reboot.
- Device Hardware page: implemented firmware update of a selected app `.bin` at `0x10000` through Local USB or Web Serial for the saved device, plus Wi-Fi configuration read/save/clear controls and saved-device deletion with confirmation. Wi-Fi configuration is read-only over Wi-Fi / LAN; credential changes require Web Serial or Local USB.
- Product docs: the entry README, interaction spec, and this topic spec now explain why three communication schemes exist, which capabilities each one covers, and why default preference only matters when more than one path is immediately usable.
- Storybook and visual evidence: implemented for disconnected, connected, flashing, Wi-Fi configured, Wi-Fi empty/error, immediate apply, mobile, offline failover, add-device connection log, and delete confirmation states.
- Device info identity layout: saved-device Hardware page now uses a shared two-column info-row layout so long `device_id`, `hostname`, and `fqdn` values truncate predictably instead of drifting off-grid; Storybook covers wide and narrow long-identity regressions.
- Action-system coverage: migrated production command controls across discovery, saved-device settings, reset, firmware flash, port power, power calibration, device add, theme selection, and demo controls. Selection cards and segmented controls retain their distinct selection semantics.
- Action-system accessibility: confirmation dialogs render above the app root, restore focus on close, trap keyboard focus while open, and support Escape dismissal when not busy. Storybook play coverage checks the portal-backed deletion and calibration confirmations.
- Theme-surface coverage: shared action tokens now cover primary, secondary, quiet, warning, danger, disabled, and loading states; shared form-field overrides keep disabled text inputs on `--panel-2` rather than leaking a light framework default into dark or system-dark mode.
- Saved-device shell header and drawer: `AppLayout` now derives shell state from the current route, promotes selected-device identity into the shared desktop header for `Overview`, `Settings`, and `Power`, moves the saved-device sidebar breakpoint to `lg`, and replaces the narrow inline device list with a right-side drawer on Dashboard plus saved-device detail routes. The drawer reuses `DeviceListPanel`, keeps `+ Add`, appends `About`, and closes before select/add/navigation transitions.
- Active connection endpoint: the leader stores a JSON-serializable endpoint in the shared runtime snapshot only after `ports.get` succeeds and a matching full `device_id` is confirmed by `info` from the same request target and poll generation. A newer network-link URL is coalesced ahead of an in-flight HTTP poll; only its identity-verified result can become active, and that runtime URL drives later HTTP polls and mutations even when the saved profile URL differs. Polls stop committing as soon as their generation changes or the tab loses its leader lease. Local USB records the dispatched OS `portPath` (including the path returned with the existing devd scan record), and Web Serial reads VID/PID from the `SerialPort` held by the active transport; a missing VID or PID is labeled unavailable, and both missing are reported as `details unavailable`. Disconnects, target changes, stale generations, identity mismatches, leader demotion, and exclusive flash locks clear or reject the endpoint; no saved/last endpoint or proxy identity is retained.
- Runtime safety follow-up: shared snapshots are accepted only while their origin remains the current unexpired lease leader. Mutations are rejected unless canonical identity is confirmed for the exact selected transport and request binding, with a final recheck after queue waits. HTTP checks the current request URL, Local USB checks the actual OS `portPath` returned by the existing devd scan, and Web Serial checks the exact held transport object; these binding references stay leader-local and are excluded from shared snapshots. Unit tests cover lease expiry, identity mismatch, cross-transport identity reuse, and endpoint replacement while queued; the runtime-scope Storybook interaction holds a mock Web Serial link and verifies cleanup when switching live/demo scopes.
- Shared device-info copy and header: desktop and narrow saved-device headers and the four-field clipboard formatter consume one runtime connection presentation. Plain text, Markdown, and the plain-text fallback include current device name, complete canonical `device_id`, connection label, and endpoint. AppLayout stories cover HTTP, Local USB, Web Serial, unavailable metadata, disconnected state, and narrow long endpoint text; the copy interaction checks the emitted payload.
- Add device discovery: a successful add marks one result as added and keeps the dialog open while other merged discovery results remain available. The latest completed browser IP scan is retained for ten minutes with live/demo storage isolation; a completed sweep with at least one HTTP response is retained even when other probes are offline or browser-blocked, while an all-blocked sweep remains non-persistable. Restored scan state also restores its normalized CIDR input; desktop scan progress is run-scoped and remains separate from live service discovery.
- Desktop discovery scan ownership: start requests carry a client request token in addition to the monotonic server `runId`; cancellation prefers the run ID, falls back to token ownership while the start response is pending, and keeps the no-argument path only for confirmed legacy responses. Desktop CIDR validation rejects ranges larger than the web host limit before host enumeration.

## Validation

- `cargo build --release`
- `cd web && bun run check`
- `cd web && bun run build`
- `cd web && bun test ./src`
- `cd web && bun run test:e2e`
- `cd web && bun run build-storybook`
- `cd web && bun run test:storybook`
- `cd desktop/src-tauri && cargo test`
- `just --list`
- `just host-tools-build`
- `just host-tools-test`
- `cargo +stable test --manifest-path desktop/src-tauri/Cargo.toml --target aarch64-apple-darwin`
- Hardware validation: `isolapurr-desktop firmware monitor --port /dev/cu.usbmodem21221401 --elf target/xtensa-esp32s3-none-elf/release/isolapurr-usb-hub --reset --json` produced valid JSON lines with startup binary/control-byte frames reported as `kind:"binary"` and no replacement/control bytes in `line` fields.
- Hardware validation: `isolapurr-desktop serial request --port /dev/cu.usbmodem21221401 --method info --json` succeeded after monitor interruption and reported full `device_id=f293cc9c139e`.
- GitHub Actions pass for Firmware, Web quality gates, Deploy web build, Dependency Review, and Desktop macOS/Windows/Linux/Linux ARM/Windows ARM packaging.
- Local USB hardware flash: generated an ESP32-S3 app `.bin` with `espflash save-image`, flashed it through `/api/v1/firmware/flash` at `0x10000`, and read back `info` from `/api/v1/serial/request`.
- Web Serial hardware flash: selected the saved device's current Web Serial channel from the Hardware page, wrote the ESP32-S3 app `.bin` at `0x10000`, did not open the Add device/browser serial chooser during update, restored the Web Serial channel after reboot, and re-read `info` for the full 12-character `device_id`.
- Web runtime hardware validation: an existing Wi-Fi device with the same `device_id` connected over Web Serial, promoted Web Serial as primary, updated telemetry without adding a duplicate list entry, and displayed connection-channel badges in the device list.
- Web reset hardware validation: served `web/dist` from `isolapurr-devd bridge-http`, opened the Device Hardware page against a Local USB-backed saved device, seeded saved Wi-Fi credentials plus non-default USB-C route and manual TPS state, then verified `Reset other settings` restored runtime defaults while preserving Wi-Fi and `Reset Wi-Fi` cleared credentials without re-persisting power or route settings.
- Storybook visual evidence refreshed from `Dialogs/AddDeviceDialog / WebSerialSetup`, `Dialogs/AddDeviceDialog / LocalUsbSetup`, `Panels/DeviceInfoPanel / WebSerialFlashing`, and `Cards/DeviceCard / ConnectedAndHistory`.
- Storybook visual evidence refreshed for `Cards/DeviceCard / SerialHistoryOnly` so the device list badge contract now proves that a historical Web Serial channel is rendered as history instead of a live connected Serial badge.
- Device selection now uses theme-specific selected surface, border, and ring tokens plus a visible check marker and `aria-current="page"`; `Cards/DeviceCard` autodocs and the light, dark, and mobile `Layouts/AppLayout` stories cover the selected and unselected states together.
- Storybook visual evidence refreshed for `Panels/DeviceInfoPanel / LongIdentityValues` and `Panels/DeviceInfoPanel / NarrowLongIdentityValues` so the Identity panel proves stable label/value alignment and predictable truncation for long identifiers and FQDNs on desktop and narrow layouts.
- Storybook visual evidence refreshed for `Layouts/AppLayout / DeviceHeaderDesktop`, `Layouts/AppLayout / DashboardMobileDrawer`, and `Layouts/AppLayout / DeviceHeaderMobileDrawer` so the shell-level header promotion and narrow drawer behavior stay covered alongside the selected-device list contract.
- `cd web && bun run build`
- `cd web && bun test ./src`
- `cd web && bun run build-storybook`
- `cd web && bun run test:storybook`
- Production demo visual review at `/devices/aabbcc001122/info?demo=true` for desktop, narrow, `isolapurr-dark`, and `system` rendering.
- Production demo visual review refreshed at `/?demo=true`, `/devices/aabbcc001122?demo=true`, and `/devices/aabbcc001122/power?demo=true` to capture the new desktop shell header plus the narrow right-side device drawer.
- Spec-owned route evidence refreshed at `/?demo=true` in both `isolapurr` and `isolapurr-dark` so the restored shared brand slot is anchored to formal dashboard captures instead of chat-only screenshots.
