# 自动化验收脚本

完整说明见 [`docs/TESTING.md`](../../docs/TESTING.md)。

```bash
pip install pillow
python tests/automation/test_panel_v05.py     # 主回归，14 项断言，退出码非 0 即失败
python tests/automation/test_dark_theme.py    # 深色主题截图，人工核对
```

前置：已构建并把产物拷到 `dist/qingtie.exe`。脚本会结束运行中的 `qingtie.exe` 并清空其同目录测试数据，运行期间不要动鼠标键盘。截图输出到本目录 `_out/`（已 gitignore）。

改 `src/ui.rs` 的布局常量后，必须同步 `test_panel_v05.py` 顶部的常量区。