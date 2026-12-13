# 手动发布以单一版本目标表达意图

Status: accepted

本仓库采用 `Manual version release delivery`，发布请求只以一个 `target` 输入表达版本目标。常规发布传递下一版意图 `patch`、`minor` 或 `major`，由执行端 Version Policy 依据可信基线解析完整版本；仅当维护者明确给出完整 final/prerelease version 时才使用指定版本语义，两种语义共用一个字段。

一次发布的 release unit 覆盖上一次可信正式发布之后、到手动触发时固定的 `main` 提交为止的全部变更。触发后即使 `main` 又前进，本次仍发布已固定的 source；后续提交属于下一次发布范围。发布 source 由 `github.sha` 固定，不由额外输入选择，因此不存在为历史提交补发版本时无法创建 tag 的情况。

该决定替代 `jdyh2-pr-label-release-automation` 中以 PR labels 分配版本的项目选择。PR labels 不再是发布意图真相；`Label Gate` 与其 required-check 引用一并移除。可信基线、质量门禁、不可变发布身份与 same-identity retry 仍是保留的约束。

## Consequences

- 版本只来自 `target` 与 trusted final baseline。baseline 是最近一个已发布、非 draft、非 prerelease 的正式 GitHub Release；没有 baseline 时 symbolic target 失败，首次发布必须显式给出完整版本。
- 预发布不替换正式基线，也不推进 latest 或部署公开站点；带 prerelease 标识的版本只发布 GitHub prerelease 与其资产。
- 版本冲突、target 不高于基线、tag 已被占用时停止，不自动换版本；retry 复用同一 identity，而不是分配 successor。
- 不创建 repository-side reservation 或 completion ref。并发由 `concurrency: release-main`（`cancel-in-progress: false`）串行化；发布完成以 tag、GitHub Release 与资产的实际回读为准。
- 已合入候选继续受正常 PR、签名与质量门禁保护；手动发布不绕过这些保护，也不要求额外的 `VERSION` 文件或版本提交。
- 可复用合同见 `skills/style-playbook/references/topics/manual-version-release-delivery/TOPIC.md`；本仓库的机器可读声明在 `.github/release-contract.json`。

## Verification

| 场景 | 必须满足的结果 |
| - | - |
| owner 只给出 `patch`、`minor` 或 `major` | 由 trusted final baseline 解析完整版本；不从 PR label、文件名或合并顺序推断。 |
| owner 给出完整 final 或 prerelease version | 同一字段按 explicit grammar 验证；接受 `v` 前缀，拒绝 build metadata。 |
| 目标版本不高于基线，或已被占用 | 失败并停止，不分配 successor。 |
| 触发后 `main` 前进 | 仍发布已固定的 source，新提交留给下一次发布。 |
| 发布 prerelease | 只生成 prerelease 与其资产，不更新 latest，不部署公开站点。 |
| 质量门禁 | `.github/quality-gates.json` 与实际 required checks 一致，且不再包含 `Label Gate`。 |
