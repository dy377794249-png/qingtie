# CI 工作流（待启用）

`build.yml` 是一份可直接使用的 GitHub Actions 工作流：在 `windows-latest` 上用 MSVC 工具链构建 release，输出产物体积与 SHA-256，并上传 `qingtie.exe` 构件。

## 为什么还没生效

交接时使用的 GitHub 令牌权限范围为 `gist, read:org, repo`，缺少 `workflow`。GitHub 对缺少该权限的令牌写入 `.github/workflows/` 下的文件一律返回 404，因此文件暂放在本目录。

## 启用步骤

1. 用具备 `workflow` 权限的凭据操作（SSH 密钥，或带 `workflow` 范围的 PAT，或 `gh auth refresh -s workflow`）。
2. 把文件移回工作流目录：

   ```bash
   git mv docs/ci/build.yml .github/workflows/build.yml
   git commit -m "ci: 启用 Windows MSVC 构建工作流"
   git push
   ```

3. 在 Actions 页确认首次运行通过。仓库已开启 Actions（`allowed_actions: all`），无需额外设置。

## 注意

- 原开发机只有 GNU 工具链可用，MSVC 因缺 VS Build Tools 无法本地构建（见 `CONTRIBUTING.md` 1.1）。CI 走 MSVC，是对本地 GNU 路径的补充验证，两条都要能过。
- 工作流只做构建，不跑 `tests/automation/`。回归脚本需要真实桌面会话与输入注入， hosted runner 上不可靠，仍须本地执行。
- 若后续要加发布自动化，注意 release profile 为体积优先配置，不要在 CI 里覆盖。