# `tps-husb` 双 PD 电源路径硬件主题历史

## Lifecycle / Compatibility

- 作为从 `tps-fusb` 设计迭代的独立新版本建立；两个版本并存，旧版规格和网表保持原路径与原内容。
- `tps-husb` 的固件 profile 已接入 Fixed Source runtime；PPS 与完整 5 A / 100 W 交付仍未落地，不可用旧版镜像自动推断本版硬件能力。

## Replacements / Background

- 本版将输入 PD 控制器改为 HUSB311BLA，并使用 LM74800-Q1 外部 NMOS 输入路径；这属于新增版本，而非对 `tps-fusb` 历史文件的覆盖修订。
- U10 的器件侧事实（地址 `0x4E`，`VENDOR_ID=0x2E99`/`PRODUCT_ID=0x0311`，无 VBUS ADC 与电流测量）记在 `docs/datasheets/husb311-datasheet.md`；选型依据见 [ADR 0004](../../adr/0004-input-tcpc-selection.md)，检出判据归 [`tps-fusb-firmware-hardware-discovery`](../tps-fusb-firmware-hardware-discovery/SPEC.md)。
- 来源文件为 `Netlist_Schematic1_1_2026-09-30.enet`；保存的来源网表与仓库网表 SHA-256 相同。

## Source Capability Decision

- USB-C 输出的近期交付范围为 Fixed PDO 5 V、9 V、12 V、15 V、20 V，首阶段最高 3 A / 60 W。
- 产品最终目标为 Fixed + PPS Source。Fixed 档位为 5/9/12/15/20 V；PPS 范围为 3.3–21 V、20 mV 电压步进和 50 mA 电流步进。条件允许时最高为 5 A / 100 W：5 A 必须有有效的 5 A 电子标记线缆身份，输入功率必须有可信余量，TPS55288 和板级电热保护必须通过对应工作点资格验证；任一能力未知或失效时广告不得超过 3 A / 60 W，也不得广告超出该功率包络的 PPS APDO。PPS 能力与互操作验收仍为最终必交付项，功率回退不构成取消或失败豁免。
- 首阶段 Fixed Source runtime 已接入 U11 FUSB302B、TPS55288 和 VBUS gate，但仍需实物互操作与电气验证；PPS 不属于首阶段 Fixed 交付，后续实现必须补齐 APDO、PPS Request、PS_RDY、keep-alive 和重协商行为。
- 公开实现案例表明 FUSB302B 可用于 PD 3.0/PPS 协商，但案例主要覆盖 Sink；本项目仍以自身 Source 协议、功率和互操作测试作为验收依据。

## Related Changes

- 本版资料入口：`docs/tps-husb-hardware-design.md`。
- `PCB1_1` 网表与 Gerber 制造文件已按原始字节保存在 `hardware/tps-husb/manufacturing/2026-09-30/`；该目录记录网表与 Gerber 哈希，不取代可编辑设计源。
- Source 能力合同与验收条目见 `./SPEC.md`；当前实现覆盖见 `./IMPLEMENTATION.md`。

## References

- `./SPEC.md`
- `./IMPLEMENTATION.md`
- [`docs/fusb302-source-mode-feasibility.md`](../../fusb302-source-mode-feasibility.md)
