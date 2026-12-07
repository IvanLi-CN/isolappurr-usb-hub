# 硬件 profile 与实物匹配合同 主题历史

> 这里记录主题局部生命周期、替换、兼容性与必要背景；完整 ADR 取舍保留在 `docs/adr/`。

## Lifecycle / Compatibility

- 新建主题，承接此前无人拥有的合同：设备如何声明自己确实在为目标板运行。
- 与 `docs/specs/m7q4v-tps-fusb-dual-pd-hardware/SPEC.md` 的「运行时 variant detection 不在范围内」以及 `docs/mcu-resource-allocation-tps-fusb.md` 的「不得运行时猜测硬件 variant」不冲突：两处约束与检出边界的关系由 `./SPEC.md` 的 `REQ-PROFILE-006` 定义。

## Replacements / Background

- 仓库原有两套相邻合同：`docs/specs/r7m2q-cli-devd-alignment/SPEC.md` 的 `firmware.name` + `firmware.version` 目标校验，以及 `docs/specs/x6cua-device-identify/SPEC.md` 的能力声明。两者都没有覆盖「镜像是否为目标板编译」。
- `tps-husb` 的输入控制器由 FUSB302B 改为 HUSB311BLA 后，原有「双 FUSB302B」检出向量无法再成立：HUSB311BLA 位于 `0x4E`，在 `0x22` 上不应答；其 `0x00` 读数为 `0x99`，会命中 FUSB302B 的高半字节家族判据（摘录见 `docs/datasheets/husb311-datasheet.md`）。

## Related Changes

- `./SPEC.md`
- `./IMPLEMENTATION.md`
