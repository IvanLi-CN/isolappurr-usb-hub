# ADR 0006: `tps-husb` USB 接口规范基线

## Context

`tps-husb` 网表（`hardware/tps-husb/netlist.enet`）对外提供五个 USB 接口：USB2、USB5 具备 USB PD 能力，USB1、USB3 是仅 USB Type-C 的 5 V 端口，USB4 是 USB-A 5 V 端口。此前研究笔记和规范在不同位置引用了不同 PD revision，且 USB5 的当前 Fixed Source runtime 仍使用 PD 2.0 报文头；需要为每个接口确定唯一的规范基线，并把“产品目标规范”与“当前实现状态”分开。

## Decision

以 `hardware/tps-husb/netlist.enet` 为准，确定 `tps-husb` 的 USB 接口规范基线如下：

| 接口 | 物理角色与连接 | 规范基线 | 协议角色与能力 | 当前实现状态 |
| --- | --- | --- | --- | --- |
| USB2 | USB-C 上行/调试口 + PD 输入；U10 HUSB311BLA；数据接 ESP32-S3 USB（GPIO19/GPIO20） | USB PD R3.1 V1.8（2023-04）；USB Type-C Release 2.2（2022-10）；USB 2.0 | PD Sink；目标为 28 V EPR + SPR Fixed/PPS | 当前只实现 SPR Fixed + PPS；EPR 未实现，实现前只声明 SPR 子集，不声明 28 V EPR |
| USB5 | USB-C 下行 PD 输出；U11 FUSB302B + U14 TPS55288；数据接 CH318T U2 下行口 | USB PD R3.1 V1.8（2023-04）；USB Type-C Release 2.2（2022-10）；USB 2.0 | PD Source；仅 SPR：Fixed 5/9/12/15/20 V + PPS 3.3–21 V，≤100 W；无 EPR/AVS | Fixed Source runtime 已实现但使用 PD 2.0 报文头；PPS、Revision 3.x 报文和 FUSB302B `Rev30` 验证未完成 |
| USB3 | USB-C 下行 5 V 输出；U9 HUSB305-01；数据接 CH318T U1 下行口 | USB Type-C Release 2.2（2022-10）；USB 2.0 | 无 USB PD；Type-C Rp 1.5 A/3 A 的 5 V Source | 硬件固定 5 V；不得声明 USB PD |
| USB1 | USB-C 上行主机口；CH318T U1 上行；CC1/CC2 为 5.1 kΩ Rd；VBUS 经 F2（500 mA）接 UVBUS | USB Type-C Release 2.2（2022-10）；USB 2.0 | 无 USB PD；Type-C 5 V Sink/UFP | 硬件固定 5 V；不得声明 USB PD |
| USB4 | USB-A 下行 5 V 输出；U12 CH217K；数据接 CH318T U2 下行口 | USB 2.0（含 Type-A 与 5 V VBUS） | 无 USB PD；无 USB Type-C | 不得声明 USB PD 或 USB Type-C |

补充决定：

- USB2 与 USB5 的 USB PD 规范基线统一为 **USB PD R3.1 V1.8（2023-04）**。USB5 只实现 PD 3.1 的 SPR 子集（Fixed + PPS），不实现 EPR/AVS；USB2 以 28 V EPR 为目标，但 EPR 实现并验证前只声明 SPR 子集。
- 五个接口的数据通道只支持 **USB 2.0**。CH318T 是 USB 2.0 Hub，所有连接器只连接 D+/D-，不得声明 USB 3.x 或 USB4 数据能力。
- USB Type-C 端口基线采用 **USB Type-C Cable and Connector Specification Release 2.2（2022-10）**，与 USB PD R3.1 V1.8 的规范性引用一致；不声明 Release 2.3/2.4 新增特性。PHY 芯片寄存器报告的 Type-C revision 是芯片自身能力，不替代端口级验证。
- 不实现 BC1.2 或其他非 PD 快充协议；不得在文档、UI 或产品声明中把 USB1、USB3、USB4 描述为支持 USB PD。
- 规范基线变更必须同时修改本 ADR、`docs/specs/tps-husb-dual-pd-hardware/SPEC.md` 和受影响的接口实现与验证条目。

## Consequences

- USB2 在 EPR 路径（cable e-marker discovery、EPR mode entry、EPR source capabilities、keep-alive、exit）完成并验证前，只能声明 PD 3.1 SPR Fixed/PPS；28 V 仍是输入目标，不是已交付能力。
- USB5 要满足 PD 3.1 基线，必须从当前 PD 2.0 报文头迁移到 Revision 3.x（`SPECREV=10b`），并完成 FUSB302B `Rev30` opt-in、PPS、输入功率预算和板级资格验证；当前 Fixed runtime 不得对外宣称 PD 3.1 合规。
- USB1、USB3、USB4 的测试和文档只覆盖 Type-C 5 V（USB1/USB3）或 USB 2.0 5 V（USB4），不引入 PD 测试项。
- 研究报告和规范引用统一使用 USB PD R3.1 V1.8；其他 PD revision 不作为本项目产品声明基线。

## Alternatives considered

- **输出口采用 USB PD R3.0**：不采用。PD 3.0 覆盖 SPR Fixed + PPS，但项目统一以 PD 3.1 V1.8 为基线；PD 3.1 覆盖 SPR，且与输入口基线一致。
- **输出口停留在 PD 2.0**：不采用。PD 2.0 不支持 PPS；当前 Fixed runtime 的 PD 2.0 报文头只是实现中间态，不是产品目标。
- **USB Type-C Release 2.4**：不采用。USB PD R3.1 V1.8 规范性引用 Release 2.2；本项目不依赖 2.3/2.4 新增特性。
- **把 USB1/USB3/USB4 纳入 USB PD 基线**：不采用。USB3 只有 HUSB305-01 的 Type-C Rp 5 V 源，USB1 只有 5.1 kΩ Rd 5 V 受电，USB4 是 USB-A；三者均无 PD PHY 或 PD 策略。
