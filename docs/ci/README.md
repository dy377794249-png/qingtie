# CI 工作流（已启用）

工作流在 `.github/workflows/build.yml`（2026-12-23 由 Issue #12 从本目录移回）。在 `windows-latest` 上用 MSVC 工具链构建 release，输出产物体积与 SHA-256，并上传 `qingtie.exe` 构件。构建前额外运行 `python tools/contrast_audit.py --check`（Issue #11），校验 `Theme::light()/dark()` 的 37 组前景/背景组合仍全部满足 WCAG AA。

## 触发方式

- 推送到 `main` 或对 `main` 的 PR 自动触发
- Actions 页可手动 `workflow_dispatch`

## 查看结果

- Actions 页 → build → 最新一次运行，Summary 里有 `size=` 与 `sha256=`
- 运行页 Artifacts 下载 `qingtie-windows-x64`
- 命令行：`gh run list --workflow=build.yml`、`gh run watch`

首次运行记录见 Issue #12 的验收评论。

## 注意

- 本地开发机只有 GNU 工具链可用，MSVC 因缺 VS Build Tools 无法本地构建（见 `CONTRIBUTING.md` 1.1）。CI 走 MSVC，是对本地 GNU 路径的补充验证，两条都要能过。若 CI 报 MSVC 专属错误（GNU 本地不复现），优先查 `windows` crate 依赖或 `#[cfg]` 分支。
- 工作流只做对比度静态检查与构建，不跑 `tests/automation/`。回归脚本需要真实桌面会话与输入注入，hosted runner 上不可靠，仍须本地执行。
- 若后续要加发布自动化，注意 release profile 为体积优先配置，不要在 CI 里覆盖。