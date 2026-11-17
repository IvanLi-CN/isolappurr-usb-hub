# USB 通信、固件更新与 Wi-Fi provisioning

## Context and Scope

IsolaPurr USB Hub 需要在同一套 Web / Desktop 控制台里支持三类连接路径：

- Wi-Fi / LAN：产品已联网时，Web App 可通过局域网 HTTP 连接 Hub。
- USB / Web Serial：浏览器支持 Web Serial 时，可通过 ESP32-S3 USB Serial/JTAG CDC-ACM 与 Hub 通信。
- Local USB：桌面 App 提供本机 USB 串口、烧录与代理能力，用于补足浏览器能力缺口。

这三条路径都是正式交付方案，不存在“主方案/次方案”的产品等级差异。它们的差异只体现在能力边界和可用前提上：

- 某些功能需要 USB 串口或本机代理时，Wi-Fi / LAN 不能替代。
- 浏览器私网访问策略可能限制 Wi-Fi / LAN 直连，但这不影响 Web Serial 或 Local USB 的交付品质。
- 当多个方案都已立即可用时，运行时才选择默认偏好；默认偏好只决定主路，不代表方案优先级高低。

旧文档来源：

- `docs/plan/0003:wifi-mdns-http/PLAN.md`
- `docs/plan/0005:device-http-api/PLAN.md`
- `docs/plan/0008:tauri-desktop-client/PLAN.md`
- `docs/plan/0012:desktop-persistent-storage/PLAN.md`

## Related ADRs

- [ADR 0001: IP Scan Session Ownership and Retention](../../adr/0001-ip-scan-session-ownership.md)

## Goals

- 通信方案等价交付
  将 `Wi-Fi / LAN`、`Web Serial`、`Local USB` 明确写成同等级的正式交付路径。规范应说明它们的适用场景、前提条件、能力边界，以及只有在多路立即可用时才触发默认偏好的规则。

- 统一设备通信协议
  USB CDC-ACM 与 Local USB 使用 JSONL request/response/event，字段尽量复用 HTTP API shape；HTTP 继续作为 LAN 路径的正式接口，不被描述成“备用接口”。

- 支持产品固件更新
  Web Serial 使用浏览器能力，Local USB 使用本机能力；UI 以“固件更新”呈现，不暴露内部开发调试口径，但也要写清楚何时必须依赖 USB 通道。

- Wi-Fi 运行时配置
  SSID/PSK 不再作为编译期必填项，凭据保存到板载 EEPROM U21 `M24C64-FMC6TG`，7-bit 地址 `0x50`；同时说明 Wi-Fi 配置读写在 Wi-Fi / LAN 通道下的限制边界。

- 产品控制台
  Web App 在原 Add device 流程中表达 Wi-Fi、Web Serial、Local USB 三条添加路径；已添加设备的 Hardware 页承载固件更新、遥测与端口维护动作，不另建独立连接流程。

- 短期 IP 扫描会话
  Add device 只记住当前浏览器配置文件中最近一次完整 IP 扫描十分钟；有效记录在下次打开时回填并合并展示，过期记录静默清除。

## Non-goals

- 不实现 TinyUSB 自定义 USB device、MSC/HID/composite device。
- 不实现多设备批量烧录、云同步、账号体系或远程 OTA。
- 不把任何单一通信方案写成产品上的“唯一正确路径”。
- 不新增第四种通信方案，也不把桥接/代理包装成独立主路径。
- 不把 Web Serial 视为所有浏览器都可用；不支持时必须展示替代路径。

## Scope

- in: 三种通信方案的产品定位、能力边界、默认偏好语义、LAN 绑定规则、USB/HTTP 交互口径。
- out: 运行时代码的实现变更、桥接代理新增、底层协议重写。

## LAN Address Terms

- `Verified IPv4 URL`: `http://<ipv4>`. This is the preferred saved Wi-Fi / LAN URL after the product verifies that the HTTP identity matches the target `device_id`.
- `mDNS URL`: `http://<hostname>.local`. This is the device's `.local` LAN URL derived from the published hostname / FQDN. It remains valid for manual input, discovery context, and diagnostics when the resolver is healthy, but it is not a transport fallback term.

## Communication Paths

多通信方案存在的原因是产品生命周期和运行环境不同，而不是交付质量分层：未联网设备需要 USB provisioning，已联网设备应能直接走 LAN，浏览器用户可能只具备 Web Serial 授权，桌面和 CLI 工作流需要本机 daemon 承担串口独占、烧录、reset/monitor 和身份校验。

| Path | Immediate availability | Intended use | Capability boundary |
|------|------------------------|--------------|---------------------|
| `Wi-Fi / LAN` | Device has network credentials, exposes a reachable LAN HTTP endpoint, and browser or desktop policy allows the request. | Day-to-day device control, telemetry, ports, power settings, and saved-device access without a USB cable. | Browser CORS/PNA or private-network policy can block direct access; Wi-Fi credential mutation and firmware flashing require a USB-capable channel so the user does not strand the device. |
| `Web Serial` | Browser supports Web Serial, the user grants the ESP32-S3 USB Serial/JTAG port, and the device firmware responds with IsolaPurr JSONL. | Browser-native USB setup, identity readout, Wi-Fi provisioning, supported controls, and firmware app updates for a saved device. | Unavailable in browsers without Web Serial or without user USB permission; native host operations that require daemon-managed leases belong to Local USB. |
| `Local USB` | Released host tools or the desktop daemon are installed/running, and a matching IsolaPurr hardware identity or owner-confirmed bootstrap port is available. | Desktop app and CLI workflows, local serial enumeration, JSONL proxying, firmware flashing, reset, monitor, and stronger host-side identity checks. | Depends on local daemon/CLI availability and host permissions; it is not required before using LAN or Web Serial when those paths are already immediately usable. |

Default selection is only defined after more than one path is immediately usable for the same saved device. In that case the runtime may keep the last successful path as the primary channel. If that path becomes unavailable, another immediately usable path is promoted. This selection rule must not be presented as a quality ranking or as a requirement that one path exist before another can be used.

## Requirements

- Firmware MUST expose a JSONL protocol over ESP32-S3 USB Serial/JTAG CDC-ACM.
- Firmware MUST accept at least these commands: `info`, `ports.get`, `port.power_set`, `port.data_set`, `port.replug`, `wifi.get`, `wifi.set`, `wifi.clear`, `settings.name.set`, `settings.name.clear`, `settings.reset`, `reboot`.
- `info` MUST add `device.display_name` (`string` or `null`) and `capabilities.device_name` without removing existing identity fields. Legacy firmware that omits either additive field remains readable and name mutation is disabled by clients.
- `port.data_set` MUST set the selected port's runtime data-path state with `{"port":"port_a|port_c","connected":true|false}`. The state is not persisted: power-off forces data disconnected, power-on restores data connected, and a request to connect data while power is off MUST return `port_power_off` without enabling power.
- HTTP MUST expose the equivalent `POST /api/v1/ports/{port_id}/data?connected=0|1` action and report `data_set: true` in the port capabilities when the firmware supports it. `port.replug` remains the separate fixed-duration compatibility pulse.
- Web runtime mutations for port power and data links MUST commit the exact confirming `ports.get` snapshot before completing, so an overlapping periodic poll cannot defer the visible confirmed state.
- Firmware MUST load Wi-Fi credentials from EEPROM at boot. If no credentials exist, networking remains unconfigured while USB provisioning remains available.
- Firmware MUST remove `USB_HUB_WIFI_SSID` and `USB_HUB_WIFI_PSK` as build-time required inputs.
- EEPROM storage MUST include a magic/version marker and checksum or equivalent corruption guard.
- Desktop agent MUST expose token-protected localhost APIs for serial port listing, command proxying, and firmware update operations.
- Desktop CLI MUST expose Local USB development commands for serial port listing, JSONL request forwarding, app `.bin` generation, app flash, reset, and monitor.
- Local USB development commands MUST NOT auto-select a serial port. They MUST require an explicit port argument or an owner-confirmed cache created by `serial identify` or the interactive selector.
- Development flash MUST read JSONL `info` before normal repeated writes and match the owner-confirmed `device_id` and/or `mac`. If identity is missing because the selected port is first-time hardware or download mode, one unverified bootstrap flash is allowed only after explicit confirmation; identity mismatch still fails before `espflash write-bin`.
- Development flash MUST write only an app `.bin` at `0x10000` during normal repeated flashing. First-time bootstrap flashing MUST write the bootloader, partition table, and app from the release ELF so new hardware can boot.
- Development reset MUST return the reset method and evidence that the serial port remained available or re-enumerated. Development monitor MUST keep the serial port open until interrupted and classify boot, JSONL, panic/backtrace, ordinary log lines, and raw binary/control-byte frames. JSON monitor output MUST NOT coerce non-UTF-8 or control-byte frames into ordinary `log` or `jsonl` records.
- Web UI MUST keep device connection inside the Add device modal. Web Serial and Local USB may read device identity and add the device there, but firmware update MUST NOT appear inside Add device.
- Firmware update UI MUST live on the selected device's Hardware page after the hub has been added, using Web Serial or Local USB as update paths for that saved device.
- Firmware update UI MUST default to writing the ESP32-S3 app image `.bin` at `0x10000`; merged full-flash images are not the default product update artifact.
- Product documentation and UI copy MUST present `Wi-Fi / LAN`, `Web Serial`, and `Local USB` as first-class delivery paths. Any preference, alternate-path prompt, or disabled state MUST be explained by immediate availability or capability boundary, not by product-quality hierarchy.
- Runtime control MUST treat Wi-Fi / LAN, Web Serial, and Local USB as concurrent channels for the same saved device. The active channel is the current primary; if it fails, another available channel MUST be promoted without creating a duplicate device entry.
- Browser-managed Web runtime MUST use one same-origin single-writer coordinator per browser profile. Exactly one leader tab may bootstrap USB-capable transports, poll device snapshots, or execute hardware writes at a time, but every same-origin tab MUST submit reads and writes through that shared runtime and receive the same canonical snapshot updates.
- The browser single-writer runtime MUST synchronize leader lease, active transport, runtime snapshots, shared command state, and browser-local transport handoff events through a same-origin cross-tab channel with a storage-backed fallback so a second tab cannot silently start a competing poller or transport owner.
- REQ-LEASE-SNAPSHOT: The browser single-writer runtime MUST reject a shared runtime snapshot when its origin is not the current lease leader or that leader lease has expired; a delayed snapshot from an expired leader MUST NOT replace the current runtime state.
- The browser single-writer runtime MUST scope its cross-tab lease, snapshot, and command channels by runtime mode. Live saved-device pages and `?demo=true` pages MUST NOT share the same leader election or cached snapshot namespace even when they run on the same origin.
- Browser-local permission or transport acquisition flows such as `navigator.serial.requestPort()` MAY trigger an internal leader handoff, but ordinary saved-device reads and writes MUST NOT require an owner-facing takeover step or imply that non-leader tabs are a different product role.
- When multiple channels are immediately available, the runtime MAY choose a default preference based on the last successful channel for that device. This preference is a selection rule only and MUST NOT be documented as a quality ranking.
- When only one channel is immediately available, the runtime MUST use that channel and MUST NOT require any other channel to exist first.
- When Web Serial or Local USB `info` reports a Wi-Fi IPv4 address, Web UI MUST immediately probe `http://<ipv4>` and bind that Wi-Fi / LAN base URL only when the HTTP identity matches the USB `device_id`.
- When discovery or later HTTP polling confirms a matching `device_id` at a verified Wi-Fi IPv4 address, the saved device's primary Wi-Fi / LAN URL MUST converge to that IPv4 address even if an older mDNS URL was previously stored.
- Wi-Fi / LAN MUST be documented as a first-class product path, with explicit limitations for browser private-network access and for operations that require USB-only capabilities.
- Web Serial MUST be documented as a first-class product path, with explicit limitations when the browser does not expose USB serial access.
- Local USB MUST be documented as a first-class product path, with explicit limitations tied to local daemon availability and host-tool installation.
- Add device MUST show recent Web Serial and Local USB connection steps, including authorization, port open, `info`, Wi-Fi probe, save/bind, and failure messages.
- The saved-device Hardware page MUST provide a delete action with an in-app confirmation. Confirmed deletion MUST remove the saved profile, clear runtime USB/channel records, and leave the user on a valid device list route.
- USB-only operations, including firmware update, MUST require a USB channel even when Wi-Fi / LAN is online.
- Web UI MUST provide clear states for unsupported Web Serial, no device, connected, flashing/updating, update failed, Wi-Fi empty/configured/error, telemetry online/offline, busy action, and disruptive action confirmation.
- Browser-only device-name cache refreshes MUST merge against the latest local profile before persistence so concurrent tabs cannot restore stale profile metadata.
- Web UI command controls MUST use one shared action system: `primary` for normal task completion, `secondary` for cancellation or safe alternatives, `quiet` for low-emphasis disclosure, `warning` for reset/clear or disruptive actions, and `danger` for saved-device deletion and irreversible final confirmation.
- Shared action and form surfaces MUST use theme tokens for resting, hover, focus-visible, disabled, and loading states in `isolapurr`, `isolapurr-dark`, and `system` themes. The `system` choice MUST remove the explicit theme attribute and follow the host color-scheme preference.
- Saved-device detail routes (`Overview`, `Settings`, `Power`) MUST promote the selected device identity into the shared app-shell header. On `lg` and wider viewports, the header MUST align to the main content column; on narrower viewports, it MUST retain a compact subtitle below the device name. The route body MUST NOT duplicate that same identity block above the tabs.
- REQ-HEADER-ENDPOINT: The shared saved-device header MUST present the selected device's name, short canonical `device_id` prefix, and active connection endpoint in its subtitle. The subtitle and copy action MUST resolve from the same current runtime connection snapshot.
- REQ-ENDPOINT-CLIPBOARD: The shared saved-device header copy action MUST write the current resolved device name, complete lowercase canonical `device_id`, active connection label, and active connection endpoint as one comma-separated single line in that order. `text/plain` MUST use `Device name: <name>, Device ID: <device_id>, Connection: <label>, Endpoint: <endpoint>` and `text/markdown` MUST provide the same four values as Markdown; when rich clipboard MIME support is unavailable, it MUST fall back to the complete plain-text payload.
- REQ-ENDPOINT-STATE: The copy action MUST label the connection `Wi-Fi / LAN`, `Web Serial`, or `Local USB` only when the device is online and that transport is active. When the device is disconnected or has no active transport, it MUST use `Connection: Not connected, Endpoint: Unavailable`. When it is online but endpoint metadata is unavailable or the active connection identity is not verified, it MUST retain the active transport label and use `Endpoint: Unavailable`. The endpoint MUST describe only the current connection; saved URLs, endpoints from other transports, daemon URLs, internal devd target IDs, and historical endpoints MUST NOT be used as a fallback. The copy action MUST remain hidden while the device name is being edited.
- REQ-ENDPOINT-SOURCES: For an active `Wi-Fi / LAN` connection, the endpoint MUST be the HTTP base URL actually used by the identity-verified runtime request. A newer network-link URL MUST supersede an in-flight older HTTP poll when HTTP is the active transport or next selected poll target; after identity verification, later HTTP polls MUST continue using that active runtime URL until it is invalidated. For `Local USB`, the endpoint MUST be the OS-visible serial `portPath` used by the current request. For `Web Serial`, it MUST describe the browser-authorized port held by the active transport and include its actual USB VID/PID when available; missing USB metadata MUST be stated as unavailable, with a missing field labeled individually when the other field is present and `details unavailable` used when both are missing. VID/PID MUST NOT be treated as a unique device identity or reusable port path. Poll results MUST NOT change runtime state after their generation is invalidated or their tab loses the writer lease.
- REQ-MUTATION-IDENTITY: Before dispatching a device mutation, the runtime MUST verify the canonical device identity on the exact transport binding selected for that dispatch and confirm that binding is the current active connection. It MUST recheck the binding at the final transport dispatch boundary after any queue wait and reject the mutation without dispatch if the binding changed or identity is unconfirmed. HTTP compares and dispatches to the actual active request URL, which may differ from the saved profile URL; Local USB compares the actual OS `portPath` including the path returned by the existing devd scan, and Web Serial compares the held transport object; VID/PID alone MUST NOT authorize a mutation.
- On viewports narrower than `lg`, the Dashboard and saved-device detail routes MUST replace the inline device list with a right-side device drawer opened from the header. That drawer MUST reuse the saved-device list panel, include `+ Add`, expose an `About` entry, and close before opening Add device, navigating to `About`, or selecting another saved device.
- The app-shell sidebar breakpoint MUST switch to the left-column layout at `lg` rather than `xl`, so `lg` and wider viewports keep the stable two-column saved-device shell while narrower viewports use the header-triggered drawer contract.
- Storybook MUST cover the Add device and saved-device Hardware page states before visual evidence is accepted.
- Add device MUST keep the dialog open after a successful discovery add while another deduplicated discovery result remains addable; it MUST close and navigate after the final addable result succeeds.
- Web UI MUST persist only the latest completed IP scan with normalized CIDR, deduplicated devices, completion time, and a ten-minute expiry. A completed zero-result scan replaces the previous session.
- Web UI MUST ignore expired sessions when Add device opens and MUST remove them from browser storage. Live and `?demo=true` sessions MUST use separate browser-local namespaces.
- Web UI MUST NOT persist typed-but-unstarted CIDR input, partial scans, cancelled scans, or failed scans. A completed scan MUST be persisted when at least one probe receives an HTTP response, even if other addresses are offline or browser-blocked; a scan with no HTTP responses that is entirely browser-blocked MUST remain non-persistable and show the private-network guidance.
- Desktop discovery MUST keep live service results separate from IP scan results and MUST associate scan progress/completion with a monotonic `runId` so stale runs cannot update a current run.
- Desktop IP scan start requests MUST include a client request token for cancellation before the server `runId` is observed. The desktop agent MUST scope token cancellation to the matching current run and reject CIDR ranges that exceed the web scan host limit before allocating scan hosts.

## JSONL Protocol

Each host request is one UTF-8 JSON object followed by `\n`.

```json
{"id":"1","method":"info"}
```

Each response includes the same `id` when available:

```json
{"id":"1","ok":true,"result":{}}
```

Errors use:

```json
{"id":"1","ok":false,"error":{"code":"bad_request","message":"invalid request","retryable":false}}
```

Events omit `id` and include `event`:

```json
{"event":"log","message":"wifi credentials saved"}
```

## Wi-Fi EEPROM Format

EEPROM U21 is `M24C64-FMC6TG` on I2C1 `SDA/SCL`, address `0x50`.

The stored record contains:

- magic/version
- SSID
- PSK
- optional hostname/static IPv4 fields
- checksum

The product UI should label writes as Wi-Fi configuration. After a successful `wifi.set`, firmware writes EEPROM and immediately reconnects Wi-Fi with the new credentials. After a successful `wifi.clear`, firmware clears EEPROM and immediately stops the Wi-Fi station. When the current device channel is Wi-Fi / LAN, Wi-Fi configuration is read-only; writes and clears require Web Serial or Local USB so the user cannot accidentally strand the hub from the same network path being edited.

`settings.reset` is the device-level reset command for persisted settings. It
accepts `{"scope":"wifi"|"other","owner"?:number}`. Scope `wifi` reuses the
same EEPROM erase and runtime disconnect path as `wifi.clear`, reports no reboot
requirement, and is only valid over Web Serial or Local USB. Firmware HTTP MUST
reject `scope=wifi` with `unsafe_transport` so a Wi-Fi / LAN client cannot erase
the credentials carrying its own connection.

`settings.name.set` accepts `{"name":"<utf8-name>"}` and `settings.name.clear`
has no payload. Firmware validates but never trims: the canonical value is
1-48 UTF-8 bytes with no Unicode control characters or outer whitespace. The
same operations are exposed by `PUT`/`DELETE /api/v1/settings/name`; a
successful response means the EEPROM write completed, and a write failure is
reported as an error rather than success. The display-name record lives at
U21 `0x0200..0x023f` and is independent from Wi-Fi, reset scopes, hostname,
mDNS, and URL identity.

## UI Design Brief

This is a product control console for people using IsolaPurr USB Hub in bench or desk workflows.

- Color strategy: Restrained.
- Scene: an engineer at a desk with the Hub physically connected, focused on connection state, update progress, port behavior, and power telemetry.
- Layout: Add device modal owns device discovery and connection only; added device pages own firmware update, telemetry, Wi-Fi maintenance, and port controls.
- Tone: dense, calm, precise, instrument-like.
- Operation hierarchy: routine completion uses the muted green primary action; reset, clear, and potentially disruptive actions use the warning treatment; deletion and irreversible confirmation use the error treatment. Disabled actions retain their layout and label without implying availability.
- Theme invariants: action buttons, icon buttons, confirmation dialogs, and form fields derive their surface, border, text, focus, disabled, and loading states from the active theme tokens rather than framework defaults.

## Acceptance Criteria

- Given no build-time `USB_HUB_WIFI_SSID` or `USB_HUB_WIFI_PSK`, when building the default firmware, then firmware compile does not fail because of missing Wi-Fi credentials.
- Given EEPROM contains valid Wi-Fi credentials, when default firmware boots, then Wi-Fi uses the stored credentials.
- Given a browser with Web Serial support, when the user connects over USB, then the app can fetch info/ports and run supported controls via JSONL.
- Given `Wi-Fi / LAN`, `Web Serial`, or `Local USB` satisfies its immediate-availability prerequisites, when the user runs a function supported by that path, then the UI treats the path as an official delivery route and does not require a different path first.
- Given a device already exists from Wi-Fi / LAN, when USB connects with the same full 12-character `device_id`, then the app updates the saved device runtime channel state and telemetry instead of creating a duplicate.
- Given Web Serial or Local USB reads a legacy 6-character `device_id`, when the user tries to add or use the device in a normal product flow, then the UI rejects the operation and instructs the user to upgrade firmware first.
- Given Web Serial or Local USB `info` reports a reachable Wi-Fi IPv4 address whose HTTP identity matches the USB identity, when the hub is added or reconnected, then the saved device base URL is updated to that Wi-Fi address and the Wi-Fi / LAN channel is marked available immediately.
- Given a saved device still uses the mDNS URL, when a later HTTP `info` poll succeeds at a matching verified IPv4 address, then the saved Wi-Fi / LAN URL is corrected to that IPv4 without changing the transport failover policy.
- Given multiple channels are simultaneously immediately available, when the runtime chooses a primary, then it prefers the last successful channel for that device; when that channel becomes unavailable, it falls back to another immediately available channel without changing the product-quality promise.
- Given only one channel is immediately available, when the user opens the device or runs a command, then that channel is used directly and no other channel is required to exist.
- Given Web Serial or Local USB is connecting, when the user watches Add device, then recent connection steps and failure causes are visible in the modal.
- Given a saved device exists, when the user confirms deletion from Hardware, then the profile is removed and the page navigates away from the deleted device route.
- Given the active runtime channel fails while another channel remains available, when the next control or polling operation runs, then the available channel becomes primary.
- Given one browser tab is already controlling a saved device, when the user opens another same-origin tab, then the second tab shows the shared live state, can submit supported commands through the shared runtime, and does not start another hardware controller or transport bootstrap path.
- Given one same-origin tab starts a persisted Power save through the shared
  runtime, when another same-origin tab is still open on that device, then both
  tabs keep the same canonical live state, toast-based feedback does not shift
  layout, and non-`Output mode` editing can continue during short background
  saves because slow-save warning/lock state is keyed to the initiating tab's
  actual running save rather than a shared queue timestamp.
- Given one same-origin tab holds an unsaved `Output mode` draft and another
  same-origin tab submits a newer `Output mode` write on that device, when the
  shared runtime serializes the newer mutation, then the first tab keeps its
  local draft visible but blocks `Save and apply` until the operator refreshes
  the page, without starting a second poller or transport owner.
- Given a device is currently managed through Wi-Fi / LAN, when the Hardware page renders Wi-Fi configuration, then stored settings are readable but save and clear controls are disabled until Web Serial or Local USB is active.
- Given Wi-Fi credentials are saved through Web Serial or Local USB, when EEPROM write succeeds, then firmware immediately reconnects Wi-Fi with the new credentials and reports no reboot requirement.
- Given Wi-Fi credentials are cleared through Web Serial or Local USB, when EEPROM clear succeeds, then firmware immediately stops the Wi-Fi station and reports no reboot requirement.
- Given `settings.reset` is called with `scope=wifi` through Web Serial or Local USB, when EEPROM clear succeeds, then `wifi.get` reports no stored credentials and Wi-Fi station runtime is stopped.
- Given `settings.reset` is called with `scope=wifi` through Wi-Fi / LAN HTTP, when the request is handled, then firmware returns `unsafe_transport` and leaves the Wi-Fi EEPROM record unchanged.
- Given a UTF-8 display name is set over USB JSONL or HTTP, when the EEPROM
  write succeeds, then the next `info` response reports the same value and
  immutable identity fields remain unchanged. Clearing reports `null` and
  does not alter Wi-Fi or other settings.
- Given Web Serial is unsupported, when the user opens Add device, then the UI offers Local USB or Wi-Fi/HTTP alternatives.
- Given the Desktop agent is running, when the user lists serial ports or proxies a command, then requests require the existing bearer token and origin policy.
- Given `mcu-agentd` is not installed, when a developer runs `just desktop-agent-build` once and then the Local USB Justfile flow, then they can list ports, identify a hub, generate an app `.bin`, flash `0x10000`, reset, and monitor using `isolapurr-desktop`.
- Given `.esp32-port` is missing or lacks `device_id`/`mac`, when a developer runs a flash/reset/monitor command that depends on the confirmed port, then it fails with instructions to run `just ports` and `PORT=/dev/cu.xxx just identify`.
- Given JSONL `info` returns a different `device_id` or `mac`, when Local USB flash runs, then it fails before writing flash.
- Given UI changes are complete, when Storybook renders the console states, then desktop and mobile evidence show no text overlap, clipping, or incoherent layout.
- Given a saved-device route is active, when the device list renders in either light or dark mode, then the current device is distinguishable from unselected devices through a high-contrast full-card boundary, a selected surface, and a non-color marker; the current card exposes `aria-current="page"`, while unselected cards do not.
- Given a saved-device detail route renders at desktop or narrow width, when the shell header is visible, then the selected device name and compact `id/current-endpoint` subtitle appear in the shared header, and the body starts with tabs instead of a duplicated identity block.
- Given the runtime has confirmed an online HTTP, Local USB, or Web Serial connection, when the shared saved-device header renders or the user copies from it, then the subtitle and clipboard use the same transport-specific current endpoint and the complete four-field payload is available as single-line plain text and Markdown.
- Given an HTTP profile's saved `baseUrl` differs from the URL used by its active HTTP transport, when the shared saved-device header renders or copies, then both surfaces use the actual identity-verified runtime request URL; subsequent HTTP polls and mutations continue to use that same active URL.
- Given a newer network-link URL arrives while an older HTTP poll is in flight, when the older response completes, then its result is discarded and the latest URL is identity-verified before it becomes the endpoint or mutation target.
- Given Local USB is active while an HTTP endpoint is saved, when the shared saved-device header renders or copies, then both surfaces show the actual OS serial `portPath` and omit the saved HTTP URL.
- Given the active Web Serial port exposes USB VID/PID or lacks USB metadata, when the shared saved-device header renders or copies, then both surfaces describe that browser-authorized port with the actual available VID/PID values or an explicit unavailable detail; they do not infer its OS path or identity from another granted port.
- Given the active transport changes, its connection identity is unverified, endpoint metadata is missing, the device becomes disconnected, or the writer tab loses its lease, when the shared saved-device header renders or copies, then no endpoint from another transport or an earlier connection is shown; stale poll results cannot restore connection state after invalidation. Disconnected state uses `Not connected` and `Unavailable`, while online state retains its active transport label with `Unavailable` when needed.
- Given a user copies from the shared saved-device header while rich clipboard MIME support is unavailable, when the copy completes, then the plain-text fallback contains all four fields. Copy feedback is shown only after the clipboard write succeeds.
- Given the Dashboard or a saved-device detail route renders below `lg`, when the owner opens the device drawer from the header, then the inline device list is absent, the drawer slides in from the right, and `+ Add`, saved-device cards, and `About` remain reachable from that drawer.
- Given the narrow device drawer is open, when the owner selects another device, opens `About`, or launches Add device, then the drawer closes before the next navigation state or modal takes focus.
- Given the saved-device Settings page renders on Wi-Fi / LAN, when Wi-Fi save/clear and Wi-Fi reset are unavailable, then they use the shared disabled action state while the available `Other` reset uses warning treatment and the firmware workbench keeps the primary action treatment.
- Given a user opens saved-device deletion or an irreversible recovery action, when the confirmation layer renders, then cancellation is secondary and the final destructive command is visually distinct as a solid danger action.
- Given an action or disabled form field renders in `isolapurr`, `isolapurr-dark`, or `system`, then it retains readable token-driven text, border, and fill contrast without a framework-default light surface leaking into dark mode.

## Verification

### VER-ENDPOINT-PRESENTATION

- Method: Web runtime resolver and clipboard tests, plus the saved-device header Storybook interactions and production demo evidence.
- covers: `REQ-HEADER-ENDPOINT`, `REQ-ENDPOINT-CLIPBOARD`, `REQ-ENDPOINT-STATE`, `REQ-ENDPOINT-SOURCES`
- Pass condition: The subtitle, plain-text clipboard, Markdown clipboard, and plain-text fallback agree on the active transport endpoint and use the exact unavailable behavior for disconnected or unverified state.

### VER-RUNTIME-SAFETY

- Method: Cross-tab lease tests, runtime mutation-dispatch tests, and the AppLayout runtime-scope Storybook interaction.
- covers: `REQ-LEASE-SNAPSHOT`, `REQ-MUTATION-IDENTITY`
- Pass condition: Expired-leader snapshots and mutations whose identity is unconfirmed, belongs to another transport, or whose confirmed request binding changed while queued cannot update or control the current runtime.

## Visual Evidence

Evidence sources:

- Storybook canvas for reusable component and composite-surface captures
- Production SPA routes where the caption explicitly names `?demo=true`

Active connection endpoint:

- source_type: ui_demo
  target_program: mock-only
  capture_scope: browser-viewport
  requested_viewport: 1440x900
  viewport_strategy: fixed Playwright viewport
  margin_policy: trim_only
  evidence_surface: page
  sensitive_exclusion: N/A
  submission_gate: approved
  state: `?demo=true` saved-device Overview with HTTP active
  evidence_note: verifies the current HTTP base URL appears under the selected device name on the formal demo route.

![Saved-device header with current HTTP endpoint in the formal demo route](./assets/active-endpoint-demo-desktop.png)

- source_type: storybook_canvas
  target_program: mock-only
  capture_scope: browser-viewport
  requested_viewport: 390x844
  viewport_strategy: storybook-viewport
  margin_policy: trim_only
  evidence_surface: page
  sensitive_exclusion: N/A
  submission_gate: approved
  story_id_or_title: `layouts-applayout--device-header-long-endpoint`
  scenario: active Local USB endpoint with a long OS port path
  evidence_note: verifies the narrow header keeps the name, copy action, and endpoint on separate readable rows without horizontal overflow.

![Narrow saved-device header with a long current Local USB endpoint](./assets/active-endpoint-storybook-mobile.png)

Two-stage port hold controls:

The shared Storybook state matrix covers connected, disconnected, both hold thresholds,
device confirmation, restoration, early release, failure, external change, and an
unavailable capability. Button labels remain complete in every state, and the visible
feedback slot contains exactly one actual-state icon rather than stage/result text.
Stage explanations remain available through a polite live region and an explicit-click
tooltip only. The button surface uses one bidirectional background indicator: the first
hold moves left-to-right until the device-confirmed changed state fills the control, and
continued holding moves the same fill right-to-left toward restoration. Each confirmed
stage has its own button-level success treatment; failures use button-level error
feedback. No state may use split or adjacent progress segments, an ellipsis label, or
visible `On` / `Off` / `Enabled` / `Disabled`-style feedback text.
Interaction stories separately cover pointer, keyboard, touch, click-only tooltip, and
early-release behavior, while component, detail-card, compact-card, sidebar and Demo
tests assert full labels, icon-only feedback, stable layout and reduced-motion behavior.

- source_type: storybook_canvas
  target_program: mock-only
  capture_scope: element
  requested_viewport: 1440x900
  viewport_strategy: storybook-viewport
  margin_policy: require_margin
  evidence_surface: component
  sensitive_exclusion: N/A
  submission_gate: approved
  story_id_or_title: `actions-twostageholdbutton--all-states`
  scenario: complete two-stage hold state matrix
  evidence_note: verifies every state preserves a full action label and one actual-state icon without visible status text.

![Desktop two-stage hold state matrix in Storybook canvas](./assets/two-stage-hold-feedback-state-matrix-desktop.png)

- source_type: storybook_canvas
  target_program: mock-only
  capture_scope: element
  requested_viewport: 393x852
  viewport_strategy: storybook-viewport
  margin_policy: require_margin
  evidence_surface: component
  sensitive_exclusion: N/A
  submission_gate: approved
  story_id_or_title: `actions-twostageholdbutton--all-states-mobile`
  scenario: complete two-stage hold state matrix at mobile width
  evidence_note: verifies all state labels, actual-state icons, and button feedback remain legible at the approved mobile viewport.

![Mobile two-stage hold state matrix in Storybook canvas](./assets/two-stage-hold-feedback-state-matrix-mobile.png)

- source_type: ui_demo
  target_program: mock-only
  capture_scope: browser-viewport
  requested_viewport: 1440x900
  viewport_strategy: fixed Playwright viewport after Chrome extension fallback
  margin_policy: trim_only
  evidence_surface: page
  sensitive_exclusion: N/A
  submission_gate: approved
  state: `?demo=true` Dashboard
  evidence_note: verifies four compact Dashboard actions keep complete names, single icons, and stable horizontal geometry.

![Desktop two-stage port hold in Demo mode](./assets/two-stage-hold-desktop.png)

- source_type: ui_demo
  target_program: mock-only
  capture_scope: browser-viewport
  requested_viewport: 393x852
  viewport_strategy: fixed Playwright viewport after Chrome extension fallback
  margin_policy: trim_only
  evidence_surface: page
  sensitive_exclusion: N/A
  submission_gate: approved
  state: `?demo=true` Dashboard mobile
  evidence_note: verifies the same compact actions have no overlap or truncation at the approved mobile viewport.

![Mobile two-stage port hold in Demo mode](./assets/two-stage-hold-mobile.png)

Add device discovery canonical device IDs:

![Add device discovery canonical device IDs](./assets/add-device-discovery-canonical-device-ids.png)

Add device cached IP scan restoration:

- source_type: storybook_canvas
  target_program: mock-only
  capture_scope: browser-viewport
  requested_viewport: 1082x965
  viewport_strategy: storybook-viewport
  margin_policy: trim_only
  evidence_surface: page
  sensitive_exclusion: N/A
  submission_gate: approved
  story_id_or_title: `dialogs-adddevicedialog--cached-scan`
  state: restored ten-minute IP scan session
  evidence_note: verifies the cached scan summary, discovered devices, and normalized CIDR are restored together without warning overlap or clipping.

![Add device cached IP scan restoration](./assets/add-device-cached-scan-restored.png)

Device info canonical device ID:

![Device info canonical device ID](./assets/device-info-canonical-device-id.png)

Add device Web Serial desktop:


![Add device Web Serial desktop](./assets/add-device-web-serial-desktop.png)

Add device Web Serial connection log:

![Add device Web Serial connection log](./assets/add-device-web-serial-connection-log.png)

Add device Local USB mobile:

![Add device Local USB mobile](./assets/add-device-local-usb-mobile.png)

Device Hardware firmware update:


![Device Hardware Web Serial firmware update](./assets/device-hardware-web-serial-flashing.png)

Device Hardware delete confirmation:

![Device Hardware delete confirmation](./assets/device-delete-confirmation.png)

Device list connection badges:


![Device connection badges](./assets/device-card-connection-badges.png)

Device list Serial history-only badge:

![Device list Serial history-only badge](./assets/device-card-serial-history-only.png)

Device list selected state, light theme:

![Device list selected state, light theme](./assets/device-card-selected-light.png)

Device list selected state, dark theme:

![Device list selected state, dark theme](./assets/device-card-selected-dark.png)

Device Hardware Wi-Fi configuration:


![Device Hardware Wi-Fi configuration](./assets/wifi-config-hardware-default.png)

Device Hardware Wi-Fi immediate apply:


![Device Hardware Wi-Fi immediate apply](./assets/wifi-config-immediate-apply.png)

Device Hardware Wi-Fi configuration mobile:


![Device Hardware Wi-Fi configuration mobile](./assets/wifi-config-narrow.png)

Device Hardware long identity values desktop:

![Device Hardware long identity values desktop](./assets/device-info-long-identity-desktop.png)

Device Hardware long identity values narrow:

![Device Hardware long identity values narrow](./assets/device-info-long-identity-narrow.png)

Discovery verified IPv4 URL with mDNS URL reference:


![Discovery verified IPv4 URL with mDNS URL reference](./assets/device-discovery-verified-ipv4-mdns.png)

Discovery browser-blocked LAN guidance:

![Discovery browser-blocked LAN guidance](./assets/device-discovery-browser-blocked-hint.png)

Device Hardware reset settings over Wi-Fi/LAN:


![Device Hardware reset settings Wi-Fi/LAN](./assets/settings-reset-http-only.png)

Device Hardware reset settings over Local USB:


![Device Hardware reset settings Local USB](./assets/settings-reset-usb-flow.png)

Action system evidence source: production SPA route `/devices/aabbcc001122/info?demo=true` with deterministic demo data. The `system` selection removes `data-theme` and follows the host dark preference used for this capture.

Action system, light desktop:


![Action system light desktop](./assets/action-system-settings-desktop.png)

Action system, dark desktop:


![Action system dark desktop](./assets/action-system-settings-dark.png)

Action system, narrow layout:

![Action system narrow layout](./assets/action-system-settings-mobile.png)

Action system, destructive confirmation:


![Action system destructive confirmation](./assets/action-system-delete-confirmation.png)

Saved-device Power shell header on desktop: production SPA route `/devices/aabbcc001122/power?demo=true`, showing the selected device identity promoted into the shared app shell instead of repeating the title above tabs.


![Saved-device Power shell header desktop](./assets/saved-device-power-shell-header-desktop.png)

Dashboard desktop shell, light theme: production SPA route `/?demo=true`,
showing the restored shared brand slot with the IsolaPurr mark plus single-line
product label, using the same controlled app-shell state source as the PWA
manifest screenshot refresh.


- source_type: `ui_demo`
- target_program: `mock-only`
- capture_scope: `browser-viewport`
- sensitive_exclusion: `No real device, desktop, or unrelated application data`
- submission_gate: `approved`

![Dashboard shell brand slot light](./assets/dashboard-shell-brand-light.png)

Dashboard desktop shell, dark theme: production SPA route `/?demo=true`,
showing the same restored shared brand slot under `isolapurr-dark` so the
owner-facing shell evidence matches the installed/header brand fix across both
supported themes.


- source_type: `ui_demo`
- target_program: `mock-only`
- capture_scope: `browser-viewport`
- sensitive_exclusion: `No real device, desktop, or unrelated application data`
- submission_gate: `approved`

![Dashboard shell brand slot dark](./assets/dashboard-shell-brand-dark.png)

Dashboard mobile device drawer: production SPA route `/?demo=true`, showing the header-triggered right-side drawer with saved-device cards, `+ Add`, and `About`.

![Dashboard mobile device drawer](./assets/dashboard-mobile-device-drawer.png)

Saved-device detail mobile drawer: production SPA route `/devices/aabbcc001122?demo=true`, showing the same right-side drawer contract from a saved-device detail route.

![Saved-device detail mobile drawer](./assets/device-detail-mobile-header-drawer.png)
