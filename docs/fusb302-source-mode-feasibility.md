# `fusb302` crate 的 USB-C Source 可行性

## 结论

`fusb302` **0.2.2** 可以驱动 FUSB302B 作为 USB-C Source PHY，并提供 PD 报文传输能力；它不提供完整 Source policy、contract negotiation 或外部 VBUS 电源控制。当前仓库的 `Cargo.lock` 已锁定 0.2.2，且该版本是 crates.io 当前最新稳定版。

| 层级 | 结论 | 边界 |
| --- | --- | --- |
| `fusb302` 0.2.2 API | 支持 Source PHY | Source role、DFP、Rp、VCONN、Source toggle、PD FIFO TX/RX、VBUS comparator；不含 PD policy 或 VBUS 控制。 |
| FUSB302BMPX | 可作为 Source PHY 使用 | 官方数据手册以 PD 2.0 为标称能力；`fusb302` 提供显式 `PdRevision::Rev30` opt-in，实际 PD 3.0/PPS 互操作由目标硬件验证。 |
| `tps-husb` | 目标为 Fixed + PPS Source | U11 由 MCU 运行 Source policy，TPS55288 负责输出电压和限流，GPIO36/37 负责 VBUS/TPS 安全联动。 |

## 已有 crate API

`fusb302 0.2.2` 的 public API 包含：

- `PowerRole::Source`、`DataRole::Dfp` 和 `PhyConfig`；
- `CcPull::Up`、`set_host_current(HostCurrent)`、`set_vconn`、`set_measure_cc` 和 `set_tx_cc`；
- `ToggleMode::Source`、`start_toggle`、`stop_toggle` 和 toggle 结果读取；Source attach 必须消费 `take_toggle_result()` 返回的已完成结果，并确认结果是 `SourceCc1` 或 `SourceCc2`（可用 `settled_cc()` 获取稳定 CC 引脚）；`toggle_status()` 只是原始状态查询，不能单独作为已 Attach 的依据；
- `transmit`、`receive` 和 `transmit_hard_reset`；
- `configure_vbus_measurement` 与 `read_vbus_comparator`；
- 显式 `PdRevision::Rev20` / `PdRevision::Rev30` GoodCRC revision 选择。

该 crate 的边界是 PHY 和 packet transport。调用方仍需实现 Source Capabilities、Request 解析、Accept/Reject、PS_RDY、message ID、超时、重试、PPS keep-alive、功率策略和 TPS/VBUS 控制。

## 本仓库当前状态

- `src/pd_i2c/fusb302.rs` 已有 `configure_source`，能够配置 Source/DFP、RpDefault 和 Source toggle；`tps-husb` 的 `husb_source_runtime.inc` 已接入该 PHY、Fixed Source policy、TPS55288 和 VBUS gate。
- `crates/isolapurr-firmware-core/src/pd_source.rs` 现在提供 Fixed PDO wire encoding、Request 校验和电源稳定后才发送 `PS_RDY` 的状态机；硬件运行时接入仍需实物互操作验证。
- `tps-husb` 的近期交付范围已确定为 Fixed PDO 5 V、9 V、12 V、15 V、20 V，首阶段限制为最高 3 A / 60 W。
- 产品最终目标是 Fixed + PPS Source：Fixed 保持上述五个主要档位；PPS 支持 3.3–21 V、20 mV 步进，电流以 50 mA 步进，单次请求不超过 5 A 和 100 W。超过首阶段 3 A / 60 W 的广告必须通过 5 A 线缆身份、可信输入功率预算、TPS55288 工作点、已资格验证的板级热/电气范围和无故障状态的正向检查；任一条件未知或不满足时限制为不超过 3 A / 60 W，且不广告超过该预算的 PPS APDO。PPS 仍是最终必须完成的能力，不因回退广告而免除实现和互操作验收。

## FUSB302B PD 3.0/PPS 证据边界

公开资料中存在 FUSB302B 实际参与 PD 3.0/PPS 的成功案例。`PD_Micro` 使用 FUSB302 实现 PD 3.0 PPS，公开说明包含 Fixed PDO 选择、PPS 电压/电流设置和运行时 PPS 调节；其 issue 记录描述了一个 FUSB302 breakout、多个 PD 3.0 充电器/线缆、PPS 电压设置和限流负载测试，并报告了后续需修复的长时运行计时问题。`usb-pd-arduino` 的公开讨论明确区分 FUSB302 的 PHY/协议分层，并称其实现支持 PPS。上述案例主要是 Sink，不直接证明本项目 Source 已完成，但证明“FUSB302B 不能实现 PPS”不是成立的工程结论。

同时存在明确的兼容性风险：FUSB302B 官方数据手册将硬件 GoodCRC 标记为 USB PD 2.0，并将 `SPECREV=10` 标为 Do Not Use；`fusb302` 上游因此把 `PdRevision::Rev30` 设计为 FUSB302BMPX 的显式 opt-in，而不是通用 B-family 默认行为。该风险必须通过本项目实际 U11、目标 Sink、线缆和协议分析仪验证解决，不能用 mock test 替代。

## Source 实现验收边界

1. U11 只在匹配的 `tps-husb` profile 且输出电源处于安全态后初始化。
2. Source policy 广告 5 V、9 V、12 V、15 V、20 V Fixed PDO，并按首阶段 3 A / 60 W 预算和实时输入功率裁剪电流。
3. 每次 Request 必须经过 PDO/APDO、线缆能力、可信输入预算、TPS55288 工作点、热资格和保护状态校验。
4. 只有 TPS55288 输出稳定且 VBUS gate 状态正确时才能发送 `PS_RDY`。
5. detach、Hard Reset 恢复失败、超时、外部 VBUS、TPS fault、过流或 VBUS 异常必须关闭 GPIO36 VBUS gate 并保持 GPIO37 TPS disabled；正常 Hard Reset 必须先执行 USB-PD 定义的 VBUS 恢复和重新协商流程，只有恢复失败或检测到实际故障才进入关断故障态。
6. 后续 PPS 实现必须增加 3.3–21 V APDO、20 mV 电压步进、50 mA 电流步进、PPS Request、动态 TPS 电压调整、PS_RDY、keep-alive 和重协商测试。
7. 最终 5 A / 100 W 只能在 5 A 线缆能力、可信输入预算、TPS55288 工作点、已验证的热/电气范围和无故障状态全部满足时广告；任一检查缺失或失败时限制广告为 3 A / 60 W 以内，但不得将该回退视为免除 PPS 实现验收。

## 参考

- [`fusb302` 0.2.2 on crates.io](https://crates.io/crates/fusb302/0.2.2)
- [`fusb302` 0.2.2 API on docs.rs](https://docs.rs/fusb302/0.2.2/fusb302/)
- [`fusb302-rs` source and BMPX PD3 decision](https://github.com/IvanLi-CN/fusb302-rs)
- [`PD_Micro` FUSB302 PD3/PPS implementation](https://github.com/ryan-ma/PD_Micro)
- [`PD_Micro` PPS runtime issue](https://github.com/ryan-ma/PD_Micro/issues/10)
- [`usb-pd-arduino` FUSB302/PPS discussion](https://github.com/manuelbl/usb-pd-arduino/issues/17)
- [ON Semiconductor FUSB302B datasheet](https://www.onsemi.com/pdf/datasheet/fusb302b-d.pdf)
