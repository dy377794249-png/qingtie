## 改动内容

<!-- 一句话说清做了什么，对应哪个 Issue -->

Closes #

## 验收

- [ ] `python tests/automation/test_panel_v05.py` 全绿（写明 PASS/FAIL 数）
- [ ] 改主题令牌的，已跑 `test_dark_theme.py` 并核对浅色深色截图
- [ ] 改布局的，`src/ui.rs` 常量与测试脚本常量区已同步
- [ ] 新增交互已补断言，并在 `docs/TESTING.md` 第二节登记

## 文档同步

- [ ] README 功能 / 快捷键 / 已知限制已更新
- [ ] ROADMAP 对应项状态已更新，Issue 已关闭并写明验收结果
- [ ] 涉及架构或新坑的，`docs/ARCHITECTURE.md` 已补充

## 发布相关（仅发版 PR 填写）

- [ ] `Cargo.toml` 版本号已升
- [ ] `dist/data` 测试残留已清
- [ ] 发布件字节数与 SHA-256 已记录