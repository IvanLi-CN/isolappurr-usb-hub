# `tps-husb` 双 PD 电源路径硬件

> 本文件定义独立硬件版本的长期合同；文件保存情况和验证进度见 `IMPLEMENTATION.md`。

## Context and Scope

- Context: 在保留 `tps-fusb` 和 `tps-sw` 既有设计的前提下，建立由 HUSB311BLA 输入 TCPC、FUSB302B 输出 PHY 及双输入 NMOS 电源路径组成的新版本。
- In scope: `tps-husb` 独立网表、输入电源路径、复位默认态、MCU/PD 资源合同和设计资料归属。
- Out of scope: 修改任何旧版设计基线、宣称 PCB/BOM/固件已验证、无硬件条件的 10 A 或 30 V 工作保证。

## Terms and Interfaces

- `tps-husb`: 从 `tps-fusb` 迭代而来的独立新版本，不是旧版的别名或覆盖更新。
- 网表入口：`hardware/tps-husb/netlist.enet`；旧版各有独立网表。
- `DC_CE`: MCU GPIO35，High 禁止 DC 受控路径，Low 或高阻允许 U20 按自身条件工作。
- `PDIN`: USB 输入 VBUS；`VSYS`: 两路输入汇合的系统供电网络。
- `U10`: 输入 sink TCPC `HUSB311BLA`，位于 `SDA2/SCL2` 与 `INT2`；地址与身份寄存器见 [HUSB311 数据手册摘录](../../datasheets/husb311-datasheet.md)，选型依据见 [ADR 0004](../../adr/0004-input-tcpc-selection.md)，检出判据与降级边界由 [`tps-fusb-firmware-hardware-discovery`](../tps-fusb-firmware-hardware-discovery/SPEC.md) 拥有。
- `U11`: USB-C 输出 Source PHY `FUSB302BMPX`，位于 `SDA/SCL` 与 `INT`；输出能力由 MCU Source policy、TPS55288 和 VBUS 电源路径共同决定。
- FUSB302B 只负责 Type-C/PD PHY 和报文传输，不负责 PDO 选择、PD contract policy 或 VBUS 调节。
- `PPS APDO voltage range`: APDO 的最小/最大电压字段采用 100 mV 单位；PPS Request 的目标输出电压以 20 mV 步进，电流限制以 50 mA 步进。
- `AvailableInputPower`: 由已验证的上游 USB-PD contract 或明确配置且经板级资格验证的 DC 输入能力计算出的可用输出功率；无法取得可信值时视为未知。

## Requirements

### REQ-HUSB-001

- 新版本 MUST 使用独立的 `hardware/tps-husb/` 和 `docs/tps-husb-*` 资料归属；交付新版本时 MUST NOT 覆盖或改名 `tps-fusb`、`tps-sw` 的网表及专属文档。
- 输入是本版 EasyEDA 导出网表；输出是可追溯、可解析且与来源字节一致的独立文件。

### REQ-HUSB-002

- 输入 PD 角色 MUST 由 U10 HUSB311BLA sink TCPC 承担；输出 PD 角色 MUST 由 U11 FUSB302B source PHY 承担。二者使用各自的总线和驱动合同，且都不应被视为 VBUS 电源开关。
- U14 TPS55288 MUST 保持本版网表中的 R28=200 kΩ、R30=36 kΩ 配置。

### REQ-HUSB-003

- DC 路 MUST 保持 U20 LM74800-Q1 + Q2/Q3 双 NMOS；USB 路 MUST 保持 U25 LM74800-Q1 + Q10 单 NMOS 理想二极管。USB 路的反向阻断不得被表述为可正向硬关断。
- GPIO35=`DC_CE` High MUST 表示关闭 DC；Low/高阻 MUST 保留按 U20 UVLO/OV 条件工作的可能性。固件在 USB 供电未确认前 MUST NOT 将其置 High。

### REQ-HUSB-004

- 复位默认态 MUST 由 RN4 的 100 kΩ、1% 电阻网络提供：`DC_CE` 和 `TPS_USB_C_VBUS_EN` 下拉至 GND，`CE_TPS` 上拉到 `3V3`。
- MCU 资源合同 MUST 将 U10 放在 `SDA2/SCL2` 与 `INT2`，U11 放在 `SDA/SCL` 与 `INT`，并为新版本独立的固件 profile 预留上述语义。

### REQ-HUSB-005

- 本版网表与制造导出物 MUST 保存在独立、不可覆盖的版本文件集中；清单 MUST 记录文件 SHA-256，并区分可编辑设计源与制造导出物。
- 后续硬件修订 MUST 使用新的版本目录，不得替换 `tps-husb` 已保存的文件，也不得修改 `tps-fusb` 或 `tps-sw` 的资料。

### REQ-HUSB-006

- USB-C 输出 Source policy MUST support the Fixed PDO voltages 5 V, 9 V, 12 V, 15 V, and 20 V.
- The conservative Fixed fallback MUST advertise no more than 3 A per PDO and no more than 60 W total; each PDO current MUST be rounded down to a 10 mA step and bounded by `min(3 A, floor(60 W / voltage to 10 mA), available current under AvailableInputPower)`. A 5 A Fixed advertisement MUST satisfy the final-product eligibility gates in `REQ-HUSB-007`.
- The Source policy MUST validate every Request against the advertised PDO set, cable current capability, AvailableInputPower, TPS55288 operating limits, and protection state; it MUST configure and verify the requested rail before asserting `PS_RDY`.
- The 3 A / 60 W fallback envelope MUST only be advertised to the extent that a known input-power budget and a board-qualified electrical/thermal profile permit it. When either is unknown, the firmware MUST use a board-qualified conservative fallback; if no such profile exists, it MUST keep the VBUS gate and TPS output disabled and MUST NOT advertise Source capabilities.
- The Source policy MUST execute the USB-PD Hard Reset power-recovery sequence, including the required VBUS transition and re-advertisement. A completed Hard Reset MUST recover to a safe 5 V contract path; recovery failure or a power fault MUST disable the VBUS gate and TPS output and remain faulted.
- Detach, timeout, external VBUS, regulator fault, over-current, or out-of-range VBUS MUST leave the VBUS gate and TPS output disabled.

### REQ-HUSB-007

- The final product MUST support USB-PD Fixed and PPS Source operation over the U11 FUSB302B PHY. Fixed PDOs MUST include 5 V, 9 V, 12 V, 15 V, and 20 V; PPS APDOs MUST advertise ranges within 3.3–21 V in 100 mV range-field units, and PPS Requests MUST support 3.3–21 V targets in 20 mV steps with current limits in 50 mA steps, subject to the available power envelope.
- Final output advertising MUST be bounded by a 5 A port-current limit and a 100 W total output-power limit. A 5 A advertisement MUST require a successfully discovered and valid 5 A electronically marked cable; an absent, invalid, or unrecognized cable identity MUST limit the port to 3 A.
- The firmware MUST compute a conservative `AvailableInputPower` from a valid upstream USB-PD contract or an explicitly configured, board-qualified DC input capability, subtract required system reserve and conversion losses, and account for TPS55288's supported voltage/current operating region. Fixed PDO current MUST be no greater than `min(5 A, floor(100 W / voltage to 10 mA), cable limit, AvailableInputPower-derived current, qualified board limit)`. PPS APDO current MUST be rounded down to 50 mA at the configured current-field resolution and MUST be no greater than `min(5 A, floor(100 W / voltage to 50 mA), cable limit, AvailableInputPower-derived current, qualified board limit)`. When input capability is unknown or insufficient, the firmware MUST use only a board-qualified conservative fallback not exceeding 3 A / 60 W; if no qualified fallback exists, it MUST keep VBUS disabled and MUST NOT advertise Source capabilities.
- Advertising above 3 A or 60 W MUST additionally require a board profile qualified for the requested voltage/current and thermal operating envelope, a valid 5 A electronically marked cable whenever requested current exceeds 3 A, and no active regulator, over-current, voltage, or thermal fault. If any qualification or runtime eligibility check fails, the Source MUST advertise only the board-qualified conservative envelope from `REQ-HUSB-006`; if no safe fallback profile is available, Source advertisement and VBUS output MUST remain disabled.
- The Source MUST validate each PPS Request against the currently advertised APDO, cable limit, voltage/current step and range, total power cap, AvailableInputPower, thermal eligibility, and TPS55288 limits; it MUST reach the requested VBUS range before sending `PS_RDY` and MUST implement the required PPS keep-alive and renegotiation behavior.
- A contract is established only after its `PS_RDY` transmission completes successfully; failure to send `PS_RDY` MUST enter the safe fault path and MUST NOT be treated as a ready contract.
- For Fixed PDOs and each PPS APDO, the advertised current MUST be rounded down to the protocol's current-field resolution. The PPS APDO minimum and maximum voltage fields MUST use the 100 mV encoding defined in `PPS APDO voltage range`; the APDO range MUST contain only voltages supported by both TPS55288 and the qualified board profile.
- The 3 A / 60 W fallback is an electrical capability limit, not a waiver of the required PPS implementation or interoperability acceptance. Failure to implement PPS on the U11 PHY does not satisfy this requirement.

## Verification

### VER-HUSB-001

- Method: 文件路径、JSON 解析、源文件 `cmp`/SHA-256、版本目录差异审查。
- covers: `REQ-HUSB-001`
- Pass condition: 只新增本版资料；网表与来源字节一致；旧版专属文件相对原基线无差异。

### VER-HUSB-002

- Method: 解析网表的器件料号、引脚网络和电阻值，并对照本版设计文档。
- covers: `REQ-HUSB-002`, `REQ-HUSB-003`, `REQ-HUSB-004`
- Pass condition: U10/U11、U14、U20/U25、Q2/Q3/Q10、RN4、GPIO35 与文档逐项一致；固件接管和断电边界可在 bring-up 中复验。

### VER-HUSB-003

- Method: 对照文件清单中的 SHA-256，检查 Gerber ZIP 完整性，并确认保存的网表与本版设计网表字节一致。
- covers: `REQ-HUSB-005`
- Pass condition: 文件哈希匹配、ZIP 完整性检查通过、保存的网表与来源字节一致、旧版专属文件相对原基线无差异。

### VER-HUSB-004

- Method: Source policy unit tests, PD packet tests, TPS55288 register readback, protocol-analyzer traces, and controlled VBUS/load measurements.
- covers: `REQ-HUSB-006`
- Pass condition: the output advertises exactly the supported Fixed voltage set within the 3 A / 60 W and input-budget limits; accepts only valid Requests; follows the specified Hard Reset recovery sequence; sends `PS_RDY` only after the requested VBUS is verified; and leaves the gate and regulator disabled after detach or any listed terminal fault.

### VER-HUSB-005

- Method: Protocol-analyzer traces plus deterministic tests for cable identity, input-budget calculation, PDO/APDO generation, PPS Requests, repeated PPS updates, reset recovery, thermal/fault gating, and controlled 5 A load/thermal measurements.
- covers: `REQ-HUSB-007`
- Pass condition: traces prove the required Fixed PDO and eligible PPS APDO advertisements with protocol-correct field encoding; valid and invalid Request handling; `PS_RDY` only after VBUS reaches the requested range; PPS keep-alive and renegotiation; and Hard Reset recovery. Each advertised current respects voltage-specific power caps and protocol steps. Invalid/absent cable identity, unknown or insufficient input budget, missing board qualification, out-of-range or off-step Requests, power-cap violations, and thermal/fault conditions MUST NOT produce over-budget advertisements or `PS_RDY`. When no conservative board profile exists, Source capabilities MUST remain unadvertised and VBUS disabled. With a qualified board, sufficient input, and valid 5 A cable, tests MUST demonstrate up to 5 A / 100 W; ineligible operation MUST stay within its qualified fallback envelope. Repeat interoperability over the supported sink/cable matrix.

## Related ADRs

- [`../../adr/0004-input-tcpc-selection.md`](../../adr/0004-input-tcpc-selection.md)

## References

- `./IMPLEMENTATION.md`
- `./HISTORY.md`
- [`docs/datasheets/husb311-datasheet.md`](../../datasheets/husb311-datasheet.md)
- [`docs/datasheets/tps55288-datasheet.md`](../../datasheets/tps55288-datasheet.md)
