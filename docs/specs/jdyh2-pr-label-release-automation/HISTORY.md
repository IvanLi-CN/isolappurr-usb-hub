# PR Label Driven Automatic Release 演进历史（#jdyh2）

> 这里记录会影响 Agent 理解“为什么一步步变成现在这样”的关键演进；单次任务流水账不放这里，规范正文仍以 `./SPEC.md` 为准。

## Decision Trace

- 2026-06-01: 引入 PR label 驱动的 release intent、集中式 Release workflow 与 release failure notifier。
- 2026-07-20: 把 stable release、默认 GitHub Pages 公开面和 release web asset 收束成单次 `web/dist` 构建合同，消除“release 已发、Pages 没切”的漂移。
- 2026-07-20: 把 `pages.yml` 改为 PR build + `release_tag` backfill 双路径；默认公开 Pages 面不再由普通 `push main` 直接部署。
- 2026-07-20: 把 required checks、`merge_group` 可见性与 `quality-gates` truth source 对齐，避免 workflow 路径过滤导致 required check 缺席。
- 2026-07-21: 把 release shell 校验从 `release.yml` 条件分支里的内联 heredoc 挪到 `.github/scripts/release_workflow.py`，修复 stable draft 在 shell 解析阶段提前失败、导致 release 资产与 Pages 完全未发布的问题。
- 2026-07-21: 让 `Label Gate` 改为读取 PR 当前真实 labels，而不是依赖 `opened` 事件快照，修复“PR 创建时 labels 尚未挂稳却留下失败 required check”的 merge gate 竞态。
- 2026-07-21: 让 `host-tools.yml` 的 required matrix checks 始终展开并在无变更时走 no-op 成功，修复 branch protection 只看到占位检查名、导致 main 仍然无法合并的问题。
- 2026-07-21: 把 stable release 的 `VITE_BUILD_DATE` 改为写入 `$GITHUB_ENV` 并在 retention 脚本中对空串降级处理，修复主线 release 在 `Retain previous hashed assets` 阶段因空日期直接失败的问题。
- 2026-07-21: 把 draft release lookup 从 `/releases/tags/{tag}` 切到 `/releases?per_page=200` 列表查询，修复 workflow_dispatch 重放时无法复用既有 stable draft 的问题。
- 2026-07-21: 让 `desktop.yml` 的 required matrix checks 始终展开并在无桌面/Web 变更时 no-op 成功，修复 branch protection 只看到 `Desktop / ${{ matrix.name }}` 占位检查名的问题。
- 2026-07-21: 让 release asset upload 显式传 `--repo "$GITHUB_REPOSITORY"`，修复 upload-assets job 没有根 `.git` checkout 时 `gh release upload` 直接失败的问题。
- 2026-07-21: 让发布收尾的 `gh release edit` 也显式传 `--repo "$GITHUB_REPOSITORY"`，修复 release 已发布但 workflow 因无根 `.git` checkout 标红的问题。
- 2026-07-22: 让 stable retention 使用 GitHub Release web-dist 资产作为旧 hash 历史源，修复 live Pages manifest 已截断时无法恢复仍在 retention 窗口内的旧入口资源的问题。
- 2026-07-22: 让 release Web 包等待同一次 firmware artifact 并把当前 release 固件注入同源 manifest，修复 Web/PWA 固件列表只能看到上一版或更旧版本的问题。
- 2026-09-01: 将 release failure 与手动 smoke caller 从 `github-workflows` 的 Telegram reusable workflow 迁移到 Oidrune `notify.yml` trusted release SHA；调用方改为 OIDC、默认网关和完整 summary，移除旧 Telegram secret 传递。

## Key Reasons / Replacements

- 早期自动发布只保证“可以发 release”，没有冻结“哪个构建拥有默认公开站点”的合同，所以 stable 发布与 Pages 经常漂成两条线。
- 本次把 stable/public-site contract 纳入同一 spec，是因为这已经不只是 release automation，而是 owner-facing default surface 的正式交付边界。

## References

- `./SPEC.md`
- `./IMPLEMENTATION.md`

## Superseded

- 2026-12-13: 本主题的发布选择被 `docs/adr/0005-manual-release-intent.md` 与 `.github/release-contract.json` 取代。发布改为 `workflow_dispatch` 的单一 `target` 输入，由 trusted final baseline 解析版本；PR labels 不再决定版本，`Label Gate` 及其 required-check 引用一并移除。本主题仅保留为历史记录。
