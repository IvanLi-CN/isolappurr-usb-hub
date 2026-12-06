# 硬件 profile 与实物匹配合同 实现状态

> 当前有效规范仍以 `./SPEC.md` 为准；这里记录实现覆盖、交付进度与 rollout 相关事实。

## Current Status

- Implementation: 规格已冻结；固件实现未开始。当前工作树没有 profile 机制，相关代码在分支 `th/tps-fusb-firmware-discovery`。
- Lifecycle: active
- Catalog note: 新建主题；补上此前无人拥有的 profile 匹配合同。

## Implementation Coverage

- `REQ-PROFILE-001` / `REQ-PROFILE-002` / `REQ-PROFILE-005` / `REQ-PROFILE-006` / `REQ-PROFILE-007`: 现状参考实现位于分支 `th/tps-fusb-firmware-discovery` 的 `crates/isolapurr-firmware-core/src/hardware_discovery.rs` 与 `src/bin/firmware_main/safe_mismatch_console.inc`，未合入 `main`，不构成已实现证据。
- `REQ-PROFILE-003`: `docs/datasheets/husb311-datasheet.md` 记录 `HUSB311BLA` 的地址与身份寄存器。
- `REQ-PROFILE-004`: `docs/netlist/tps-husb-checklist.md` 与 `docs/mcu-resource-allocation-tps-husb.md` 记录 U10/U11 角色与总线归属。

## Verification Commands

- `python3 .github/scripts/test_tps_husb_power_contract.py`

## Remaining Gaps

- 固件未实现 `tps-husb` profile，也未实现 `HUSB311BLA` 驱动；现存实现只识别 `tps-sw` 与 `tps-fusb`。
- 现存判据在 `U10` 上要求 FUSB302B 家族 ID，因此 `HUSB311BLA` 板永远无法取得 `match`。
- 未见对 `not_verified` 与 `unsupported` 在 CLI/Web 呈现上的一致性验证。

## Related Changes

- `./SPEC.md`
- `./HISTORY.md`
