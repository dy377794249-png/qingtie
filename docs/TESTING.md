# 验收与测试

本项目没有 Rust 单元测试框架，验收靠 Python + ctypes 驱动真实窗口、真实剪贴板、真实按键。原因：核心行为（全局热键、跨进程焦点还原、SendInput 粘贴、剪贴板多格式）无法在进程内单测里复现。

## 一、脚本清单

| 脚本 | 作用 | 断言 |
| --- | --- | --- |
| `tests/automation/test_panel_v05.py` | 主回归：过滤、行内按钮、仅复制、预览、设置入口、键盘导航、Enter 直贴 | 14 项，退出码非 0 即失败 |
| `tests/automation/test_settings_v06.py` | 设置窗口验收（Issue #2 可滚动/缩放/尺寸记忆 + Issue #3 五组导航/断点切换/键盘切组）：默认尺寸、侧栏与顶部标签命中、Tab/Shift+Tab/←/→ 切组、拖拽缩放与尺寸记忆、最小尺寸、滚轮/键盘/滚动条滚动、小工作区收敛 | 43 项，退出码非 0 即失败 |
| `tests/automation/test_dark_theme.py` | 深色主题截图（`QINGTIE_FORCE_DARK`，不改系统设置） | 无断言，人工核对 4 张截图 |

依赖：Python 3.12+（3.12.10 与 3.13 均实测）、Pillow（`pip install pillow`）。

运行：

```bash
# 先构建并把产物拷到 dist/qingtie.exe
python tests/automation/test_panel_v05.py
python tests/automation/test_settings_v06.py
python tests/automation/test_dark_theme.py
```

`test_settings_v06.py` 会在真实屏幕内：点左侧栏 / 顶部标签切分组、拖拽窗口右/下边缘改尺寸（跨过 600 逻辑宽断点）、拖滚动条滑块、发滚轮消息、点「清空…」后在确认框点「否」，并读取 `dist/data/config.json`、`history.json` 校验落盘（「暂停监听」没有落盘字段，按行为验证：暂停期间新复制不入库、恢复后入库一条）；其中小工作区场景通过 `QINGTIE_FORCE_WORK_AREA=560x420`（逻辑像素）在不改系统显示设置的情况下模拟小屏，验证默认 660×540 收敛为 544×404、窄模式滚到底「清空…」与「完成」均可点击、自动收敛不写记忆。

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

## 二之二、设置窗口验收的 43 项（test_settings_v06.py）

A. 宽模式五组导航（默认 660×540）
1. 设置窗口打开并可见
2. 默认尺寸 660×540
3. 默认窗口完整位于工作区内
4. 默认宽度处于宽模式（左侧栏导航）
5. 侧栏切到「存储与清理」后行内控件命中正确（历史上限→500）
6. 侧栏切到「隐私」后控件命中正确（敏感自动清除→30秒）
7. 侧栏切到「内容处理」后开关命中正确（链接净化→关）
8. 内容处理开关可切回（链接净化→开）
9. 侧栏切回「通用」后暂停监听开关命中正确（暂停时不入库、恢复后入库一条）
10. 宽模式「完成」可点击并关闭设置

B. 记忆分组与键盘切换
11. 重开恢复上次查看的分组（存储与清理）
12. Tab 循环切换分组到「通用」后开关可点（暂停监听）
13. Shift+Tab 反向切换分组到「存储与清理」后控件可点（历史上限→1000）
14. 方向键 ← 切换到「隐私」后控件可点（敏感自动清除→关闭）
15. 方向键 → 切回「存储与清理」后控件可点（容量上限→200M）

C. 拖拽缩放跨断点与尺寸记忆
16. 拖拽右边缘可调整宽度（660→560）
17. 宽度低于 600 断点后切换为顶部标签导航
18. 窄模式顶部标签可切换分组且开关可点（暂停监听）
19. 拖拽下边缘可调整高度（540→420）
20. 拖拽后尺寸写入 `config.json`
21. 窄模式「完成」可点击并关闭设置
22. 重新打开恢复上次尺寸（560×420）并保持窄模式
23. 切换分组后滚动归零（顶部「历史上限 100」可点）

D. 最小尺寸 420×360 与窄标签
24. 最小尺寸约束 420×360（程序化改成 300×200 会被钳回）
25. 420 宽窄窗口内容区未被挤压（最右段「1000」可点）
26. 420 宽最左段「100」可点
27. End 滚到底后「清空…」可点击（弹出确认框）
28. 取消确认框可关闭
29. 取消确认不影响历史（对比操作前条数）
30. 取消确认后设置窗口仍打开
31. 滚出视口的控件不再响应点击
32. 滚轮下滚 2 格后「清空…」可点击（弹出确认框）
33. 拖拽滚动条到底后「清空…」可点击（弹出确认框）
34. 点击滚动条轨道可翻页（一次到底后清空按钮可点）
35. 窄模式 Tab 切到「通用」后开关命中正确（暂停监听）
36. 最小尺寸下底部「完成」可点击关闭

E. 小工作区（`QINGTIE_FORCE_WORK_AREA=560x420`）
37. 小工作区下设置窗口打开
38. 窗口按工作区收敛（660×540→544×404）
39. 收敛后的窗口完整位于真实屏幕内
40. 小工作区下为窄模式（顶部标签）
41. 小工作区下滚到底「清空…」可点击（弹出确认框）
42. 小工作区下「完成」可点击关闭
43. 自动收敛的尺寸不写入记忆

人工核对截图：`v06_01_settings_wide_group0`（宽模式默认全貌，左栏 + 组标题/说明 + 卡片 + 固定底栏）、`v06_02/03/04/05`（其余四组）、`v06_06_settings_wide_keyboard_group3`（键盘切组后）、`v06_07_settings_narrow_560x420`（窄模式顶部标签 + 滚动条）、`v06_08/v06_09_settings_min_420x360_top/bottom`（最小尺寸顶/底，五标签等宽且不挤压内容）、`v06_10/11`（拖滚动条、点轨道翻页）、`v06_12/13_settings_small_workarea*`（小工作区收敛）。深色核对看 `test_dark_theme.py` 的 `dark_04_settings`。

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

脚本顶部常量区必须与 `src/ui.rs`、`src/settings.rs` 一致：`PANEL_W=560`、`LIST_TOP=96`、`ROW_H=60`、`CARD_H=56`、`FILTER_TOP=60`、`FILTER_H=28`、`FOOTER_H=40`、`EMPTY_H=126`、`ACTION_BTN=24`、`ACTION_GAP=2`、`ACTION_COUNT=4`；设置窗口验收还要同步 `WIN_W=660`、`WIN_H=540`、`MIN_W=420`、`MIN_H=360`、`SIDEBAR_W=168`、`BREAKPOINT=600`、`HEADER_WIDE=78`、`HEADER_NARROW=144`、`FOOTER_H=62`、`ROW_H=44`、`RH52=52`、`GAP=10` 以及 `GROUP_H=[148,136,136,262,148]`。导航/控件坐标由 `nav_center(w,i)`、`seg_x(w,i)`、`toggle_xy`、`row_cy(w,scroll,i)`、`clear_cy(w,scroll)` 按宽高推导，不要写死某一尺寸的像素。改布局后不同步，点击会落在错误位置，失败信息会误导成"功能坏了"。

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