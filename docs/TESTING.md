# 验收与测试

本项目没有 Rust 单元测试框架，验收靠 Python + ctypes 驱动真实窗口、真实剪贴板、真实按键。原因：核心行为（全局热键、跨进程焦点还原、SendInput 粘贴、剪贴板多格式）无法在进程内单测里复现。

## 一、脚本清单

| 脚本 | 作用 | 断言 |
| --- | --- | --- |
| `tests/automation/test_panel_v05.py` | 主回归：过滤、行内按钮、仅复制、预览、设置入口、键盘导航、Enter 直贴 | 14 项，退出码非 0 即失败 |
| `tests/automation/test_settings_v06.py` | 设置窗口验收（Issue #2）：默认尺寸、拖拽缩放与尺寸记忆、最小尺寸、滚轮/键盘/滚动条滚动、小工作区收敛 | 27 项，退出码非 0 即失败 |
| `tests/automation/test_dark_theme.py` | 深色主题截图（`QINGTIE_FORCE_DARK`，不改系统设置） | 无断言，人工核对 4 张截图 |

依赖：Python 3.12+（3.12.10 与 3.13 均实测）、Pillow（`pip install pillow`）。

运行：

```bash
# 先构建并把产物拷到 dist/qingtie.exe
python tests/automation/test_panel_v05.py
python tests/automation/test_settings_v06.py
python tests/automation/test_dark_theme.py
```

`test_settings_v06.py` 会在真实屏幕内：拖拽窗口右/下边缘改尺寸、拖滚动条滑块、发滚轮消息、点「清空…」后在确认框点「否」，并读取 `dist/data/config.json`、`history.json` 校验落盘；其中小工作区场景通过 `QINGTIE_FORCE_WORK_AREA=1092x582`（逻辑像素，约等于 1366×768@125%）在不改系统显示设置的情况下模拟 1366×768 笔记本，验证窗口高度收敛到 566、「完成」与滚动到底后的「清空…」均可点击。

路径默认相对仓库根，可用 `QINGTIE_EXE`、`QINGTIE_OUT` 覆盖。截图落在 `tests/automation/_out/`（已 gitignore）。

运行期间不要动鼠标键盘。脚本会结束正在运行的 `qingtie.exe`，并清空其同目录 `data\history.json` 与 `data\images`，不要指向存有真实历史的 exe。

## 二、主回归覆盖的 14 项

1. 面板窗口存在
2. Alt+V 呼出
3. 文本过滤生效（5 行）
4. 图片过滤生效（1 行）
5. 文件过滤生效（1 行）
6. 队列过滤空状态
7. 删除按钮不触发粘贴（剪贴板前后一致）
8. 删除按钮生效（7→6 行）
9. 仅复制按钮不改目标文本
10. 仅复制写入剪贴板
11. 预览按钮打开预览窗
12. footer 设置按钮打开设置
13. Enter 直贴回归（内容真的进了目标编辑区）
14. 粘贴后面板已隐藏

键盘导航（Tab/Shift+Tab、Home/End、Ctrl+Tab/Ctrl+Shift+Tab、PageUp/PageDown、F1）由脚本触发并截图，需人工核对 `v05_10_end`、`v05_11_tab2`、`v05_12_ctrlshifttab`、`v05_13_f1_help`。

## 二之二、设置窗口验收的 27 项（test_settings_v06.py）

1. 设置窗口打开并可见
2. 默认尺寸 500×720
3. 默认窗口完整位于工作区内
4. 默认尺寸下「完成」可点击并关闭设置
5. 拖拽右边缘可调整宽度（500→460）
6. 拖拽下边缘可调整高度（720→460）
7. 拖拽后尺寸写入 `config.json`
8. 调整大小后「完成」仍在窗口底部可点击
9. 重新打开恢复上次尺寸（460×460）
10. 最小尺寸约束 420×360（程序化改成 300×200 会被钳回）
11. 程序化调整到 500×360 生效
12. 回顶后行内控件命中正确（历史上限→500）
13. End 滚到底后「清空…」可点击（弹出确认框）
14. 取消确认框可关闭
15. 取消确认不影响历史（仍 3 条）
16. 取消确认后设置窗口仍打开
17. 滚轮下滚 5 格后「清空…」可点击（弹出确认框）
18. 拖拽滚动条到底后「清空…」可点击（弹出确认框）
19. 滚出视口的控件不再响应点击
20. 点击滚动条轨道可翻页（两次到底后清空按钮可点）
21. 小窗口下底部「完成」可点击关闭
22. 小工作区下设置窗口打开
23. 高度按工作区收敛（720→566）
24. 收敛后的窗口底边不超出真实屏幕
25. 小工作区下「完成」可点击关闭
26. 自动收敛的尺寸不写入记忆
27. 小工作区下滚到底「清空…」可点击（弹出确认框）

人工核对截图：`v06_01_settings_default`（默认全貌）、`v06_02_settings_resized_460x460`（拖拽后重排+滚动条）、`v06_04_settings_360_bottom`（滚到底，最后一张卡片完整无截断、底栏固定）、`v06_07_settings_small_workarea`（小工作区收敛）、`v06_08/v06_09` 可另用 `QINGTIE_FORCE_WORK_AREA` 的手动脚本截最小尺寸 420×360 顶/底。

## 三、造数据的方式

脚本直接写系统剪贴板，轻贴通过 `WM_CLIPBOARDUPDATE` 自然捕获，不走任何内部接口：

- 文本：`CF_UNICODETEXT`
- 图片：构造 24 位 bottom-up DIB 写 `CF_DIB`
- 文件：构造 `DROPFILES` + 双 null 结尾宽字符串写 `CF_HDROP`

样本固定为 5 条文本（含链接、验证码、手机号、SQL）+ 1 张带透明区的 PNG + 1 组两个文件。断言里的行数依赖这组样本，改样本必须同步改断言。

## 四、必须知道的坑

### 4.1 跨进程读文本

`GetWindowTextW` 读 Notepad 编辑区返回空（Win11 的 Notepad 是 RichEditD2DPT，跨进程取文本不可靠）。脚本改为自建带消息泵的 `EDIT` 窗口，用 `WM_GETTEXTLENGTH` + `WM_GETTEXT` 读取。不要改回 Notepad。

### 4.2 SendInput 结构体尺寸

x64 下 `INPUT` 必须 40 字节，union pad 用 32 字节。写成 24 字节时 `SendInput` 静默失败，表现为"热键没生效"，极难排查。脚本里有 `assert ctypes.sizeof(INPUT) == 40` 守住这条。

### 4.3 焦点获取

跨进程 `SetFocus` 不可靠。脚本用 `SetForegroundWindow` + 真实鼠标点击编辑区取焦点，再用 `EM_SETSEL` 把光标置末尾。

### 4.4 布局常量同步

脚本顶部常量区必须与 `src/ui.rs`、`src/settings.rs` 一致：`PANEL_W=560`、`LIST_TOP=96`、`ROW_H=60`、`CARD_H=56`、`FILTER_TOP=60`、`FILTER_H=28`、`FOOTER_H=40`、`EMPTY_H=126`、`ACTION_BTN=24`、`ACTION_GAP=2`、`ACTION_COUNT=4`；设置窗口验收还要同步 `WIN_W=500`、`WIN_H=720`、`MIN_W=420`、`MIN_H=360`、`CONTENT_TOP=74`、`CONTENT_H=580`、`FOOTER_H=62`、`ROW_H=44`、`RH52=52`、`GAP=10`。改布局后不同步，点击会落在错误位置，失败信息会误导成"功能坏了"。

行数断言用窗口高度反推：`rows = round((h/scale - LIST_TOP - FOOTER_H) / ROW_H)`。第二批改成可变行数后，这套推断要重写。

### 4.4.1 ctypes 句柄 restype

脚本里所有返回句柄的 Win32 函数都必须声明 `restype`/`argtypes`：`GlobalAlloc`→`HGLOBAL`、`GlobalLock`→`c_void_p`、`GetClipboardData`/`SetClipboardData`→`HANDLE`、`GetModuleHandleW`→`HMODULE`、`CreateWindowExW`→`HWND`。不声明时 ctypes 默认按 `c_int` 截断 64 位返回值：本机 Python 3.12 下 `GlobalAlloc` 返回的高位被截掉，`GlobalLock` 拿到空指针直接崩溃；`CreateWindowExW` 的 hInstance 参数溢出报 `ArgumentError: int too long to convert`。只声明 `restype` 还不够，`CreateWindowExW` 这类多参函数要连同 `argtypes` 一起声明。

### 4.5 DPI

脚本设 `SetProcessDpiAwareness(2)`（Per-Monitor V2），与被测进程一致。缩放系数由 `窗口宽 / 560` 反推，不要写死像素坐标。

### 4.6 截图颜色

系统色彩滤镜/夜间模式会让截图整体偏暖。对比度判定以 `src/ui.rs` 的 `Theme` 令牌 hex 核算，不要凭截图颜色下结论。

### 4.7 时序

剪贴板写入后需 350–500ms 让轻贴完成捕获与落盘；热键后 600–700ms 等窗口显示；粘贴后 900ms 等目标窗口处理。压缩这些等待会出现偶发失败。

## 五、未覆盖的场景

以下尚未自动化，改动相关代码时需人工验证：

- 设置窗口在「真实 1366×768@125% 显示器」上的表现：本机为 2880×1800@200%，小屏场景用 `QINGTIE_FORCE_WORK_AREA` 模拟工作区收敛；真实小屏还叠加系统位置/任务栏差异，换到小屏机器时跑一次 `test_settings_v06.py` 复核
- 真实资源管理器复制文件后贴到微信/邮件客户端
- 真实管理员权限窗口（当前只用 `QINGTIE_SIMULATE_UIPI` 验证提示分支，未以提权进程实测 `window_process_elevated`）
- JPEG 捕获路径（未单独构造样本）
- 多显示器混合 DPI
- 阅后即焚、保留天数、容量淘汰的长时行为（v0.4 阶段手工验证过 30 秒阅后即焚）
- 屏幕阅读器（尚无无障碍暴露，见 ROADMAP 第 9 项）

## 六、新增断言的要求

- 断言必须可判定：读窗口状态、读剪贴板、读目标编辑区文本，不要只截图。
- 涉及"不应发生"的行为（如点按钮不粘贴），必须对比操作前后的状态。
- 新断言加进 `check()`，并在本文件第二节清单里登记。
- 改布局或快捷键，先跑一遍确认基线仍绿，再改代码。