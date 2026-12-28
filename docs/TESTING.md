# 验收与测试

除少量 Rust 单元测试（v0.9.0 起：`secure::tests` 4 项 DPAPI 加密、`rules::tests` 6 项自定义规则、`sensitive::tests` 2 项语料库指标；v0.10.0 新增 `rich::tests` 2 项 base64 编解码；v0.11.0 新增 `ui::tests` 9 项密度/卡高/预览/列数与工具提示、`view_shortcut_tests` 3 项视图快捷键，共 26 项）外，核心行为（全局热键、跨进程焦点还原、SendInput 粘贴、剪贴板多格式、窗口布局与交互）靠 Python + ctypes 驱动真实窗口、真实剪贴板、真实按键验收。

## 一、脚本清单

| 脚本 | 作用 | 断言 |
| --- | --- | --- |
| `tests/automation/test_panel_v05.py` | 主回归：过滤、行内按钮、仅复制、预览、顶部工具栏设置入口、键盘导航、Enter 直贴；v0.11.0 起按密度自适应卡高（含文本卡 3 行 92/图片 88/文件 68 与列表最小高 220）断言；v0.11.1 设置入口改点顶部齿轮（`w-26*sc, 32*sc`） | 15 项，退出码非 0 即失败 |
| `tests/automation/test_settings_v06.py` | 设置窗口验收（Issue #2 可滚动/缩放/尺寸记忆 + Issue #3 五组导航/断点切换/键盘切组 + Issue #4 危险操作分区与恢复默认 + Issue #5 语义统一「关闭」）：默认尺寸、侧栏与顶部标签命中、Tab/Shift+Tab/←/→ 切组、拖拽缩放与尺寸记忆、最小尺寸、滚轮/键盘/滚动条滚动、小工作区收敛、恢复默认二次确认（取消无副作用 / 确认后全字段回出厂值并即时生效）、清空确认路径 | 68 项，退出码非 0 即失败 |
| `tests/automation/test_panel_v06.py` | 面板缩放与扩展视图验收（Issue #6）：拖拽右/下边缘、尺寸写入 `config.json` 并重启记忆、高度推导可见行数与滚轮/键盘滚动、缩放后悬停命中、扩展/标准视图切换、最小/最大约束（含 `QINGTIE_FORCE_WORK_AREA` 模拟小屏与大工作区 20 行）、恢复默认清空尺寸记忆 | 14 项，退出码非 0 即失败 |
| `tests/automation/test_preview_v06.py` | 预览窗口验收（Issue #7）：短文本/长文本/400×500 图片/文件列表四类高度收敛、编辑后「仅复制」与「复制并粘贴」路径、Esc 不写回、提示文案与按钮名静态核对 | 9 项，退出码非 0 即失败 |
| `tests/automation/test_hotkey_v08.py` | 快捷键预设与 Win+V 接管验收（Issue #18）：三预设点击写盘、旧热键失效/新热键呼出、Win+V 注入接管且面板保持前台、自定义录制 Alt+K、恢复默认 | 14 项，退出码非 0 即失败 |
| `tests/automation/test_columns_v08.py` | 面板单栏/双栏/自动验收（Issue #19 + v0.11.0 #35）：手动双栏 920×556 与 14 条可见、右列点击与悬停操作命中、↓/→/PageDown/滚轮、切回单栏、最小宽 760、双栏扩展高度、设置页三段（单栏/双栏/自动）、自动模式 920 两列、恢复默认 | 17 项，退出码非 0 即失败 |
| `tests/automation/test_position_v08.py` | 浮窗位置验收（Issue #20，v0.10.1 设置精简）：源码核对只保留「居中 / 鼠标」两段；居中/鼠标（含右边缘钳制）坐标断言、设置页写入与切回、Esc 生效、重启持久化、恢复默认居中、旧配置 `panel_pos=3` 启动退回居中 | 13 项，退出码非 0 即失败 |
| `tests/automation/test_scrollbar_v07.py` | 自绘滚动条验收（Issue #9）：面板/短预览内容不足不显示、预览移除 `WS_VSCROLL`、面板滑块常态 6px/悬停 8px、拖拽到底/到顶、轨道上下翻页、滚轮同步、`End` 同步滚动；长文本预览 82 行（22 行/屏）拖拽、轨道翻页、滚轮 ±3 行；深色面板与长文预览截图 | 21 项，退出码非 0 即失败 |
| `tests/automation/test_menu_v07.py` | 自绘上下文/托盘菜单验收（Issue #8）：行菜单弹出与高度（191/225 逻辑像素）、浅/深色背景与首项高亮、Esc/Enter/↑↓/End 键盘操作（置顶/仅复制/显示敏感/删除）、鼠标点预览、点击外部关闭不穿透、托盘菜单高度（243 逻辑像素）/Esc/Enter 打开轻贴、文案快捷键静态核对、原生菜单 API 已移除 | 31 项，退出码非 0 即失败 |
| `tests/automation/test_blindspots_v13.py` | 验收盲区补齐（Issue #13）：JPEG（JFIF）捕获→PNG 落盘→预览→仅复制写回；真实资源管理器 `/select` 复制文件→轻贴捕获→粘贴回真实资源管理器目标文件夹（CF_HDROP）；真实提权目标窗口（宿主/目标 `TokenElevation=1`）分别搭配受限令牌非提权轻贴（`TokenElevation=0`，验证 UIPI 提示分支）与正常提权轻贴（自动粘贴成功）；保留 7 天启动清理 | 28 项，退出码非 0 即失败 |
| `tests/automation/test_v09_features.py` | v0.9.0 产品决策四项验收（Issue #14/#15/#16/#17）：DPAPI 密文落盘与旧明文自动迁移；设置→自定义规则管理窗口（原生 EDIT×2、增删改/启停/置顶、命中与应用、总开关、恢复默认清空）；队列 `queue.json` id 引用持久化、FIFO、重启贴出、删除/清空同步；恢复默认后历史仍密文 | 41 项，退出码非 0 即失败 |
| `tests/automation/test_v10_features.py` | v0.10.0 窗口形态与富文本验收：HTML Format/RTF 捕获、base64 加密落盘、原格式/纯文本胶囊切换、原格式粘贴三格式、Shift+Enter 强制纯文本、去重保留富文本、超大 HTML 跳过；设置页窗口形态三段、左侧/右侧边栏贴边全高、边缘悬停约 120ms 唤出不抢焦点、点击首张直贴、移开约 320ms 自动收起、固定/取消固定、拖内外侧竖边到 420 并写回、重启保持、切回浮窗恢复居中 560 | 46 项，退出码非 0 即失败 |
| `tests/automation/qt_history.py` | v0.9.0 辅助模块：用 Python ctypes 按同一 entropy `qingtie.history.v1` 调 `CryptUnprotectData`，供自动化脚本读取 DPAPI 密文 `history.json`（旧明文 JSON 也兼容） | 被 `test_settings_v06.py`、`test_v09_features.py` 等引用 |
| `tests/automation/test_dark_theme.py` | 深色主题截图（`QINGTIE_FORCE_DARK`，不改系统设置） | 无断言，人工核对 5 张截图（含设置危险操作区） |
| `tools/contrast_audit.py` | 深浅色对比度审计（Issue #11 + v0.11.0 #32）：解析 `Theme::light()/dark()` 实际 `rgb()`，核算 42 组（22 文字 / 11 图形 / 9 装饰豁免）WCAG AA，`--check` 有失败退出码 1 | 42 组，0 失败 |

依赖：Python 3.12+（3.12.10 与 3.13 均实测）、Pillow（`pip install pillow`）。

运行：

```bash
# 先构建并把产物拷到 dist/qingtie.exe
python tests/automation/test_panel_v05.py
python tests/automation/test_settings_v06.py
python tests/automation/test_panel_v06.py
python tests/automation/test_preview_v06.py
python tests/automation/test_hotkey_v08.py
python tests/automation/test_columns_v08.py
python tests/automation/test_position_v08.py
python tests/automation/test_scrollbar_v07.py
python tests/automation/test_menu_v07.py
python tests/automation/test_blindspots_v13.py
python tests/automation/test_v09_features.py
python tests/automation/test_v10_features.py
python tests/automation/test_dark_theme.py
python tools/contrast_audit.py --check
cargo test -- --nocapture   # 26 项 Rust 单测（需先设置 CARGO_TARGET_DIR 与 GNU self-contained PATH）
```

当前全量断言 **317 项** = 主回归 15 + 设置 68 + 面板缩放/扩展 14 + 预览 9 + 快捷键预设/Win+V 14 + 双栏/自动分栏 17 + 浮窗位置 13 + 自绘滚动条 21 + 自绘菜单 31 + 验收盲区 28 + v0.9.0 新功能 41 + v0.10.0 新功能 46。v0.11.1 验收记录（2026-12-28，1920×1020@125% 隔离桌面，逻辑 1536×816）：最终 release 构建（2,726,400 字节，SHA-256 `210953257bc4867a888d2628e05f2103d9b72919db23754c9b5fe0b464c4b286`）主回归 15/15 通过；全量 12 脚本 317/317（`test_settings_v06` 旧脚本仍点底栏设置坐标首轮失败，改顶部工具栏坐标后 68/68；`test_panel_v06` 首轮 PageDown 粘贴偶发空白，单跑复验 14/14；其余 10 个脚本首轮通过）；5 个直接点击工具栏/侧栏按钮的脚本（`test_panel_v05.py`、`test_panel_v06.py`、`test_columns_v08.py`、`test_settings_v06.py`、`test_v10_features.py`）坐标已改为顶部工具栏（逻辑中心 y=32*sc，浮窗设置/扩展/分栏/密度 x=w-26/58/90/122*sc，侧边栏设置/固定/密度 x=w-26/58/90*sc，侧边栏与浮窗左右一致），文案同步「顶部工具栏」；Rust 单元测试 **26 项**全过（`sensitive::tests` 输出 `cases=43 positives=23 negatives=20 recall=100.0% exact=100.0% fpr=0.0%`）；`tools/contrast_audit.py --check` **42 组 0 失败**（`pairs=42 text=22 graphic=11 exempt=9 failures=0`）；`docs/screenshots/v111_*.png` 8 张实拍核对顶部四按钮/侧栏三按钮、搜索框让位、底栏仅提示+「共 N 条」、密度/固定/扩展工具提示在按钮下方完整显示。v0.11.0 验收记录（同一隔离桌面）见下文历史记录。历史 200% 机器记录见下文各节。建议每个脚本之间先 `taskkill /IM qingtie.exe /F` 并等待 ≥1 秒再启动下一轮，避免上一进程刚退出时的焦点/剪贴板竞态造成偶发失败。`test_blindspots_v13.py` 需要在管理员/高完整性终端运行（需要创建真实受限令牌轻贴与真实提权目标；详见 4.12）。`test_v09_features.py` 注意导入顺序：先 `import test_panel_v05 as b` 再 `import test_settings_v06 as s`，否则 `SendInput` 的 `argtypes` 结构体类型会被覆盖。`test_columns_v08.py` 若出现多条 `got=''` 的连续失败，先确认易源 YiYuan 是否抢占前台（见 4.13），临时退出后单跑即可。

`test_panel_v06.py` 会在真实屏幕内：启动 25 条样本，拖面板右边缘缩窄到 480、拖下边缘缩到 3 行高，校验 `data/config.json` 写入 `panel_w/panel_h`，重启验证记忆；3 行高下滚轮 2 格后首行与选中项一致；480 宽下悬停第 2 行点「删除」命中正确；点「扩展」进入 920 宽视图并核对可见行数（本机 1440×852 逻辑工作区下为 11 行）、再点回标准；拖到最小约束 460×220、`QINGTIE_FORCE_WORK_AREA=800x600` 下最大约束 784×576；「恢复默认设置」清空面板记忆回到 560×556；`QINGTIE_FORCE_WORK_AREA=1600x1700` 下扩展达到 920×1336（20 行）并用 Home+PageDown+Enter 贴出第 21 条。`test_preview_v06.py` 用 `QINGTIE_EXE` 指向副本运行，清空 `data/` 后依次造短文本、80 行长文本、400×500 图片、2 个文件共 4 条，逐条打开预览量窗口逻辑尺寸，再分别验证「仅复制」写回不粘贴、「复制并粘贴」三处一致、Esc 不写回，并静态核对 `src/preview.rs` 文案。

`test_settings_v06.py` 会在真实屏幕内：点左侧栏 / 顶部标签切分组、拖拽窗口右/下边缘改尺寸（跨过 600 逻辑宽断点）、拖滚动条滑块、发滚轮消息、点「清空…」或「恢复默认」后在确认框点「否」/「是」，并读取 `dist/data/config.json`、`history.json` 校验落盘（「暂停监听」没有落盘字段，按行为验证：暂停期间新复制不入库、恢复后入库一条）；F 段先录制新热键 Alt+K 并改乱六项设置、写入尺寸记忆，再验证恢复默认的取消/确认两条路径与热键即时生效（旧热键不再呼出、默认 Alt+V 可呼出），最后复核清空确认路径；其中小工作区场景通过 `QINGTIE_FORCE_WORK_AREA=560x420`（逻辑像素）在不改系统显示设置的情况下模拟小屏，验证默认 660×540 收敛为 544×404、窄模式滚到底「清空…」与「关闭」均可点击、自动收敛不写记忆。

路径默认相对仓库根，可用 `QINGTIE_EXE`、`QINGTIE_OUT` 覆盖。截图落在 `tests/automation/_out/`（已 gitignore）。

运行期间不要动鼠标键盘。脚本会结束正在运行的 `qingtie.exe`，并清空其同目录 `data\history.json` 与 `data\images`，不要指向存有真实历史的 exe。

## 二、主回归覆盖的 15 项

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
12. 顶部工具栏设置按钮（齿轮）打开设置
13. Enter 直贴回归（内容真的进了目标编辑区）
14. 粘贴后面板已隐藏
15. 卡片高度按密度与内容自适应（v0.11.0：文本 5 行高 436、图片单行 228、文件单行不低于最小高度 220）

键盘导航（Tab/Shift+Tab、Home/End、Ctrl+Tab/Ctrl+Shift+Tab、PageUp/PageDown、F1）由脚本触发并截图，需人工核对 `v05_10_end`、`v05_11_tab2`、`v05_12_ctrlshifttab`、`v05_13_f1_help`。

## 二之二、设置窗口验收的 68 项（test_settings_v06.py）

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
10. 宽模式「关闭」可点击并收起设置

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
21. 窄模式「关闭」可点击并收起设置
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
32. 滚轮下滚 4 格后「清空…」可点击（弹出确认框）
33. 拖拽滚动条到底后「清空…」可点击（弹出确认框）
34. 点击滚动条轨道可翻页（两次到底后清空按钮可点）
35. 窄模式 Tab 切到「通用」后开关命中正确（暂停监听）
36. 最小尺寸下底部「关闭」可点击收起

E. 小工作区（`QINGTIE_FORCE_WORK_AREA=560x420`）
37. 小工作区下设置窗口打开
38. 窗口按工作区收敛（660×540→544×404）
39. 收敛后的窗口完整位于真实屏幕内
40. 小工作区下为窄模式（顶部标签）
41. 小工作区下滚到底「清空…」可点击（弹出确认框）
42. 小工作区下「关闭」可点击收起
43. 自动收敛的尺寸不写入记忆

F. 危险操作分区与恢复默认（Issue #4）+ 语义统一（Issue #5）
44. 危险区场景设置窗口打开
45. 拖宽到 640 并写入尺寸记忆（`settings_w=640`）
46. 录制热键 Alt+K 生效（`hotkey_vk=75`、`hotkey_mods=1`）
47. 六项设置改乱后写入 `config.json`（自动规则/链接净化/敏感遮罩关，敏感自动清除 30 秒，上限 500，保留 7 天，容量 200M）
48. 「恢复默认」弹出二次确认框
49. 取消恢复默认确认框可关闭
50. 取消恢复默认后配置无变化
51. 取消恢复默认后历史无变化
52. 取消恢复默认后设置窗口仍打开
53. 再次弹出恢复默认确认框
54. 确认恢复默认可点击（是）
55. 确认恢复默认后 `Config` 全字段回到出厂值（Alt+V、上限 300、保留永久/0、容量不限/0、三项开关恢复、敏感自动清除关、`settings_w/h=0`）
56. 恢复默认不删除历史记录
57. 恢复默认后设置窗口仍打开
58. 恢复默认后「关闭」按钮可收起设置
59. 恢复默认后旧热键 Alt+K 不再呼出面板
60. 恢复默认后默认热键 Alt+V 立即生效呼出面板
61. Esc 收起面板
62. 恢复默认后尺寸记忆清空，重开回到默认 660×540
63. 「清空…」弹出二次确认框
64. 确认清空可点击（是）
65. 确认清空后历史为空
66. 清空历史不影响配置（仍为默认值）
67. 清空后设置窗口仍打开
68. 清空后「关闭」仍可收起设置

人工核对截图：`v06_01_settings_wide_group0`（宽模式默认全貌，左栏 + 组标题/说明 + 卡片 + 固定底栏）、`v06_02/03/04/05`（其余四组）、`v06_06_settings_wide_keyboard_group3`（键盘切组后）、`v06_07_settings_narrow_560x420`（窄模式顶部标签 + 滚动条）、`v06_08/v06_09_settings_min_420x360_top/bottom`（最小尺寸顶/底，五标签等宽且不挤压内容）、`v06_10/11`（拖滚动条、点轨道翻页）、`v06_12/13_settings_small_workarea*`（小工作区收敛）、`v06_14_settings_danger_zone_changed`（存储与清理组：危险操作红色标题 + 红底卡片 + 两红按钮，六项设置已改乱、底部「关闭」）、`v06_15_settings_after_reset_defaults`（恢复默认后各项回默认、历史仍在、提示已恢复默认）、`v06_16_settings_after_clear_confirm`（确认清空后底栏提示「已清空全部历史」、配置仍为默认）。深色核对看 `test_dark_theme.py` 的 `dark_04_settings` 与 `dark_05_settings_danger`（深色危险区 `danger_bg` / `danger_fill` / `danger_text`）。

## 二之三、面板缩放与扩展视图验收的 14 项（test_panel_v06.py）

1. 面板窗口存在且可呼出
2. 默认 560 宽、最多 7 行高（25 条只显示 7 行，560×556）
3. 拖拽右边缘缩窄到 480 并写入 config（`panel_w=480`、`panel_h=556`）
4. 拖拽下边缘压到 3 行高（316 逻辑高）并写入 config
5. 3 行高下滚轮滚动生效（滚 2 格 scroll=4，点首行贴出第 5 条，按 `history.json` 顺序动态比对）
6. 重启后尺寸记忆生效（仍为 480×316）
7. 缩放后行内按钮命中与绘制一致（480 宽悬停第 2 行删除命中正确，其余条目保留）
8. 点击「扩展」进入扩展视图（宽 920、真实工作区 1440×852 下高 828 可见 11 行、`panel_ext=true` 且 `panel_w/panel_h=0`）
9. 再点「标准」回到 560 宽自动 7 行（560×556、`panel_ext=false`）
10. 最小尺寸约束 460×220 并写入 config
11. 最大尺寸约束（`QINGTIE_FORCE_WORK_AREA=800x600` → 宽钳到 784、高钳到 576）并写入 config
12. 恢复默认设置清空面板尺寸记忆（回到 560×556、`panel_ext=false`）
13. 大工作区下扩展视图达到 20 行（`QINGTIE_FORCE_WORK_AREA=1600x1700` → 920×1336）
14. 20 行可见时 `Home`+`PageDown`（20）翻页并 `Enter` 贴出第 21 条且内容一致

人工核对截图：`panel-v06-resized-480x316.png`（480 宽 3 行高）、`panel-v06-hover-resized.png`（480 宽悬停第 2 行，四个行内按钮对齐）、`panel-v06-extended.png`（920×828 扩展视图，行内键帽/按钮对齐）、`panel-v06-min-460x220.png`（最小宽高 1 行 + footer「扩展」与「设置」按钮不重叠）；脚本其余临时截图 `out_p06/` 含滚动后、footer 扩展 hover、最大约束 784×576。

## 二之四、预览窗口验收的 9 项（test_preview_v06.py）

1. 短文本预览窗口打开
2. 短文本预览高度收敛到下限 240（不再占满 560，宽 740）
3. 80 行长文本预览高度封顶 560（仍可滚动编辑）
4. 400×500 图片预览高度按原图尺寸收敛为 368（200% 缩放，不被放大）
5. 2 项文件列表预览高度收敛到下限 240
6. 「仅复制」路径：编辑后点「仅复制」→ 写回历史与剪贴板、不粘贴、预览关闭
7. 「复制并粘贴」路径：编辑后点「复制并粘贴」→ 剪贴板、目标编辑区、历史三处一致
8. 编辑后直接 Esc 关闭不写回历史（剪贴板不变）
9. 提示文案与按钮名静态核对：`src/preview.rs` 含「仅复制」「复制并粘贴」及三条提示，无旧「点「复制」」等措辞

人工核对截图：`preview-v06-short.png`（740×240 短文本）、`preview-v06-long.png`（740×560 长文本滚动编辑）、`preview-v06-image.png`（400×500 图片，740×368）、`preview-v06-files.png`（2 项文件列表，740×240）；四张图中底栏均为「复制并粘贴 / 仅复制 / 关闭」，提示文案与按钮名逐字一致。

## 二之五、快捷键预设与 Win+V 验收的 14 项（test_hotkey_v08.py）

1. 设置窗口正常打开
2. 默认快捷键为 Alt+V（mods=1, vk=0x56），预设/位置/分栏为默认值
3. 点击「Alt+Q」预设后写入 config（mods=1, vk=0x51）
4. 旧热键 Alt+V 已失效（面板不出现）
5. Alt+Q 可呼出面板
6. Alt+Q 呼出后可进入设置（经 `Ctrl+,`）
7. 点击「Win+V」预设后写入 config（mods=8, vk=0x56）
8. Win+V 接管：注入 Win+V 呼出轻贴面板
9. Win+V 接管：触发后轻贴仍在前台（开始菜单/系统剪贴板未弹出）
10. Win+V 呼出后可进入设置
11. 自定义录制 Alt+K 生效（mods=1, vk=0x4B）
12. 自定义 Alt+K 可呼出、Win+V 旧热键不再触发
13. 恢复默认后热键回到 Alt+V，新字段回默认
14. 恢复默认后 Alt+K 失效、Alt+V 立即生效

人工核对截图：`docs/screenshots/v08_hotkey_01_settings_default.png`、`02_altq_selected.png`、`03_winv_selected.png`、`04_winv_panel.png`、`05_after_reset.png`——通用组三段方案 Alt+V/Alt+Q/Win+V 对齐、选中态与配置一致，Win+V 呼出面板正常。

## 二之六、面板单栏 / 双栏验收的 16 项（test_columns_v08.py）

1. 初始单栏：560 宽、7 行高（560×556）
2. 点击「双栏」：面板 920×556，`config.panel_cols=2` 且尺寸记忆清零
3. 双栏右列第 14 条点击命中正确（行优先：左列序号小、右列序号大）
4. 双栏右列悬停操作区「仅复制」命中正确（写剪贴板为目标条）
5. 「仅复制」不覆盖目标编辑区
6. 双栏下 `↓` 在当前列下移一行（0→2），Enter 贴出对应条目
7. 双栏下 `→` 切到同视觉行右列，Enter 贴出第 2 条
8. 双栏 PageDown 按容量 14 翻页并贴出第 15 条
9. 双栏滚轮 1 格滚动 4 条，首行左列点击贴出第 5 条
10. 点击「单栏」切回 560×556 且 `config.panel_cols=1`
11. 双栏拖拽缩窄钳制到最小宽度 760 并写入 `config.panel_w`
12. 双栏扩展视图：920×828（11 行 × 2 列可见）
13. 从双栏扩展面板打开设置窗口
14. 设置页切换「单栏」写入 `panel_cols=1`
15. 恢复默认清空 `panel_cols` / `panel_ext` / 尺寸记忆
16. 恢复默认后重新呼出为单栏 560×556

人工核对截图：`docs/screenshots/v08_cols_01_single.png`、`02_double_920x556.png`、`03_hover_right_col.png`、`04_min_760.png`、`05_extended_920x828.png`、`06_settings_single_selected.png`——双栏两列卡片等宽、间隙 8、序号 1/2 同行排列、右列悬停四按钮不越列；760 最小宽下右列文字与按钮不重叠；footer「单栏 / 扩展 / 设置」不重叠。

## 二之七、浮窗位置验收的 13 项（test_position_v08.py，v0.10.1 两段版）

1. 设置源码浮窗位置只保留「居中 / 鼠标」两段，无左侧/右侧选项
2. 默认配置 `panel_pos=0`（屏幕居中）
3. 居中模式：水平居中 + 垂直约 18% 工作区高度（本机逻辑 440,153）
4. 从居中面板打开设置窗口
5. 设置页点击「鼠标」写入 `panel_pos=1`
6. 鼠标模式：面板出现在指针右下方 12 逻辑像素处（300,160 → 312,172）
7. 鼠标模式：指针靠近右边缘时钳制到工作区内（→ 880,172）
8. 设置页点击「居中」写回 `panel_pos=0`
9. 切回居中后重新呼出：水平居中 + 垂直约 18% 工作区高度
10. 重启后仍按已保存的鼠标位置呼出
11. 恢复默认设置将 `panel_pos` 复位为 0
12. 恢复默认后重新呼出回到屏幕居中位置
13. 旧配置 `panel_pos=3` 启动后退回居中（不再贴右）

人工核对截图：`docs/screenshots/v08_pos_00_center.png`、`01_mouse.png`、`02_mouse_clamped.png`、`03_legacy_centered.png`、`05_settings_row.png`——浮窗位置仅「居中 / 鼠标」两段（每段宽 64，与列表分栏对齐）；居中/鼠标窗口均完整在工作区内；旧配置 `panel_pos=3` 启动后居中显示，不贴右。原 v0.8 的 `v08_pos_03_left.png` / `v08_pos_04_right.png` 已随选项移除删除（左右贴边改由窗口形态的左/右侧边栏承担，截图见 `v10_sidebar_left*.png` / `v10_sidebar_right.png`）。

## 二之八、自绘滚动条验收的 21 项（test_scrollbar_v07.py）

1. 面板打开（仅 2 条历史）
2. 条目不足一屏时面板不显示滚动条（条带与背景像素差 0）
3. 短文本预览打开
4. 预览编辑框已移除系统 `WS_VSCROLL`（style 无 `0x200000`）
5. 短文本预览内容不足一屏时不显示滚动条
6. 面板滚动条出现（20 条，常态约 6 逻辑像素宽，滑块高 288px@200%）
7. 鼠标悬停滚动条时滑块加宽（11px→16px，即 6→8 逻辑像素）
8. 拖拽滑块到底后首行滚到最大偏移（行优先第 14 条）
9. 点击滚动条轨道下方翻页（一屏 7 条）
10. 点击滚动条轨道上方翻回上一页（回到首条）
11. 滚轮向下一格滚动 2 条（滚动条同步）
12. `End` 键选中最后一条并同步滚动（`ensure_visible` 未被破坏）
13. 长文本预览打开
14. 长文本预览显示自绘滚动条（82 行、实测 22 行/屏，滑块可见）
15. 预览拖拽滑块到底（首行 60 = 最大偏移，不再卡在 60 前）
16. 预览点击滚动条轨道上方翻回一页（60→38）
17. 预览滚轮向下一格拉 3 行（38→41）
18. 预览滚轮向上一格拉 3 行（41→38）
19. 深色模式面板打开
20. 深色模式面板滚动条可见（滑块 `rgb(135,135,140)`，对深色底达标）
21. 深色模式长文本预览滚动条截图完成

人工核对截图：`docs/screenshots/v07_scroll_01_panel_no_bar.png`（2 条无滚动条）、`02_panel_normal.png`（浅色面板常态细滑块）、`03_panel_hover.png`（悬停加宽）、`04_preview_short_no_bar.png`（短文本预览无原生滚动条）、`05_preview_long_top.png`、`06_preview_long_dragged.png`（长文预览拖拽前后）、`07_panel_dark_hover.png`、`08_preview_dark_long.png`。面板滚动条轨道宽 8 逻辑像素、贴右侧卡片边距外；最外侧 3 逻辑像素仍命中窗口右边缘缩放（`test_panel_v06.py` 的 6px 边缘拖拽回归通过）。

## 二之九、自绘菜单验收的 31 项（test_menu_v07.py）

1. 准备 3 条历史（含 1 条敏感手机号 `13800138000`）
2. 面板打开
3. 行右键打开自绘 `QingTieMenu`
4. 行菜单尺寸符合 5 项 + 1 分隔线（191 逻辑像素，200% 下 450×382）
5. 浅色菜单背景与面板主题一致（`(255,255,255)`）
6. 首项默认高亮为主色蓝（`(0,113,236)`）
7. `Esc` 关闭菜单且面板保留
8. `Enter` 触发首项「置顶」（history.json `pinned=true`）
9. `↓↓ + Enter` 触发「仅复制」写剪贴板且不粘贴
10. 仅复制后自动收起面板并恢复目标窗口
11. 仅复制后可再次呼出面板
12. 预览测试前行右键菜单打开
13. 鼠标点击「预览 / 编辑…」打开预览并关闭菜单
14. 外部点击测试前行右键菜单打开
15. 点击菜单外部关闭菜单且不穿透到面板
16. 敏感条目右键打开菜单
17. 敏感条目菜单多 1 项（225 逻辑像素：显示敏感内容）
18. 键盘触发「显示敏感内容」后菜单关闭且条目保留
19. `End + Enter` 触发危险项「删除」（3→2 条且手机号移除）
20. 托盘右键（`WM_TRAY`）打开自绘 `QingTieMenu`
21. 托盘菜单尺寸符合 6 项 + 3 分隔线（243 逻辑像素，200% 下 392×486）
22. `Esc` 关闭托盘菜单
23. 托盘 `Enter` 触发「打开轻贴」呼出面板
24. 深色模式面板打开
25. 深色模式行右键菜单打开
26. 深色菜单背景为深色主题（`(28,28,30)`，亮度 < 60）
27. 深色菜单首项高亮为主色蓝（`(9,116,223)`）
28. 深色模式托盘菜单打开
29. 行菜单/托盘文案与快捷键列在源码中逐项对应（置顶 Ctrl+P、预览 Ctrl+E、仅复制 Ctrl+Enter、显示敏感 Ctrl+R、队列 Ctrl+Q、删除 Ctrl+D、打开轻贴/暂停/清空/设置/关于/退出）
30. 原生 Win32 菜单 API（`TrackPopupMenu`/`CreatePopupMenu`/`AppendMenuW`/`MF_STRING`）已从 `main.rs` 移除
31. `menu.rs` 实现键盘（`WM_KEYDOWN`）与点击外部关闭（`dismiss`）

人工核对截图：`docs/screenshots/v07_menu_01_row_light.png`、`02_row_sensitive_light.png`（敏感条目多一项）、`03_panel_revealed_light.png`、`04_tray_light.png`、`05_row_dark.png`、`06_tray_dark.png`——浅色白底/深色 `bg` 底、蓝色高亮 + 白字、图标列与快捷键列对齐、危险项红色、分隔线分组清晰；两套主题风格与面板一致。菜单逻辑尺寸常量：`ITEM_H=34`、`PAD_Y=6`、`PAD_X=6`、`SEP_H=9`；普通行菜单 5×34+12+9=191，敏感 6×34+12+9=225，托盘 6×34+12+3×9=243；行菜单项命令 ID：1 置顶 / 2 仅复制 / 3 删除 / 4 预览 / 5 显示敏感 / 6 队列；托盘：10 打开 / 11 退出 / 12 暂停 / 13 清空 / 14 设置 / 15 关于。

## 二之十、对比度与主题审计（Issue #11）

`tools/contrast_audit.py` 从 `src/ui.rs` 的 `Theme::light()` / `Theme::dark()` 源码解析实际 `rgb(r,g,b)`，核算 37 组前景/背景配对（文字 20 组 ≥4.5:1、图形/控件 9 组 ≥3.0:1、装饰豁免 8 组并逐项写明理由）。运行：

```bash
python tools/contrast_audit.py --check
# pairs=37 text=20 graphic=9 exempt=8 failures=0
```

完整 37 组明细、令牌调整前后对比与豁免理由见 [`docs/CONTRAST.md`](CONTRAST.md)。CI 在构建前执行同一 `--check` 命令；改动 `Theme` 令牌或绘制使用的新前景/背景组合时，需同步在脚本 `PAIRS` 中登记并重新生成 `docs/CONTRAST.md` 的表格。本轮为达标调整了 `scroll_bar`、`segment_track`、`segment_selected` 三项令牌，并让过滤分段条与设置分段控件的选中态统一为主色蓝底白字。

## 二之十一、验收盲区补齐（Issue #13）的 28 项（test_blindspots_v13.py）

A. JPEG（剪贴板注册格式 `JFIF`）捕获端到端（7 项）
1. JFIF 样本为有效 JPEG 并写入剪贴板（仅注册格式 JFIF，无 CF_DIB 回退）
2. 轻贴捕获 JFIF 剪贴板为 image 条目（240×300）
3. JPEG 落盘为可解码 PNG（`.png` 魔数 + 240×300）
4. JPEG 解码像素与源图近似一致（左红右蓝采样误差 ≤30）
5. JPEG 捕获条目可打开预览窗
6. JPEG 预览高度按原图尺寸收敛（240×300 → 268 逻辑高）
7. 预览「仅复制」将 PNG 格式写回剪贴板（PNG 魔数 + 240×300）

B. 真实资源管理器文件复制 → CF_HDROP 贴出端到端（7 项）
8. 真实资源管理器窗口已打开并选中源文件（`explorer.exe /select,<文件>`）
9. 真实资源管理器 Ctrl+C 写入 CF_HDROP（路径与源文件一致）
10. 轻贴捕获资源管理器复制为 file 条目（`paths` 一致）
11. 真实资源管理器目标文件夹窗口已打开且为空
12. 目标资源管理器前台按 Alt+V 可呼出面板
13. 点击 file 条目后经 CF_HDROP 粘贴到真实资源管理器目标文件夹（文件落盘）
14. 资源管理器目标文件内容与源文件一致（CF_HDROP 端到端生效）

C. 真实管理员/提权目标窗口（12 项）
15. 自建带消息泵目标窗口已启动
16. 测试宿主进程 `TokenElevation=1`（真实管理员权限）
17. 真实目标窗口所属进程 `TokenElevation=1`（提权目标）
18. 受限启动的轻贴 `TokenElevation=0`（`LUA_TOKEN` + 禁用 Administrators SID，非 `QINGTIE_SIMULATE_UIPI`）
19. 非提权轻贴已捕获文本到历史
20. 非提权轻贴 Alt+V 呼出面板
21. 管理员窗口分支触发真实提权判断（`debug.log`: `target_elevated=true self_elevated=false simulate=false`）
22. 非提权轻贴不向提权目标自动粘贴（目标文本保持为空），剪贴板保留待粘贴内容
23. UIPI 分支触发后主面板已隐藏
24. 正常启动的轻贴 `TokenElevation=1`（提权自身）
25. 提权轻贴对真实提权目标判定为可自动粘贴（`debug.log`: `target_elevated=true self_elevated=true simulate=false`）
26. 提权目标窗口自动粘贴成功（目标文本与样本一致，剪贴板一致）

D. 保留天数启动清理（2 项）
27. 保留 7 天：启动清理删除 8 天前未置顶条目
28. 保留 7 天：当天条目保留

人工核对截图：`v13_jpeg_preview.png`（JFIF 捕获后预览，740×268 逻辑尺寸，红蓝双色图）、`v13_explorer_pasted.png`（真实资源管理器目标文件夹内出现粘贴后的 `q13_sample.txt`）。脚本会在测试输出目录同级创建 `v13_explorer/` 测试文件并从自身环境移除 `QINGTIE_SIMULATE_UIPI`。

## 二之十、v0.9.0 `test_v09_features.py` 覆盖的 41 项

### A. history.json 落盘加密（7 项）

1. `history.json` 以密文魔数 `QTHISTE1` 开头
2. 密文中不出现剪贴板明文
3. 测试辅助（`qt_history.py`）可按当前用户 DPAPI 解密并读到明文条目
4. 解密后 JSON 为合法数组且不含魔数
5. 旧版明文 `history.json` 初始为明文 JSON（无魔数）
6. 启动后旧明文自动迁移为 DPAPI 密文
7. 迁移后历史内容保留

### B. 自定义自动规则与规则窗口（共 16 项）

8. 设置窗口可打开
9. 点击「管理…」打开 `QingTieRules` 规则窗口
10. 规则窗口包含关键词与标签两个原生 EDIT 输入框
11. 新增规则 1 写入 `config.json`（关键词/标签/置顶/启用）
12. 新增规则 2 且自动置顶可取消
13. 选中已有规则可修改并保存（停用）
14. 重新启用并保存
15. 规则窗口关闭后隐藏
16. 文本命中多条规则标签全部追加（财务/会议）
17. 命中自动置顶规则时条目置顶
18. 只命中会议规则时仅追加标签不置顶
19. 自动规则总开关关闭写入配置
20. 总开关关闭时不应用自定义规则
21. 总开关可恢复开启
22. 设置窗口可收起
23. 恢复默认设置后 `custom_rules` 清空为 `[]`

### C. 粘贴队列持久化（15 项，另设置窗口开关 2 项计入 B/公共）

24. 队列项持久化到 `data/queue.json`
25. `queue.json` 只存 id 引用，不存剪贴板明文
26. 连续加入按先入先出顺序保存 id
27. 重启后 `queue.json` 保留两条 id
28. 重启后可呼出主面板
29. 重启后首次 `Ctrl+Alt+V` 贴出队列首条（甲）
30. 贴出后队首出队并落盘（仅剩乙）
31. 再次贴出队列第二条（乙）
32. 队列清空后 `queue.json` 为 `[]`
33. 第三条加入队列
34. 删除历史条目后同步移出队列并落盘
35. 历史中该条已删除
36. 清空前队列非空
37. 打开清空全部历史确认框
38. 清空全部历史后队列与 `queue.json` 同步清空
39. 清空全部历史后历史列表为空

### D. 恢复默认后的加密保持（2 项，另确认框出现 1 项计入）

40. 恢复默认设置确认框出现
41. 恢复默认设置后历史仍为加密落盘（`history.json` 仍以 `QTHISTE1` 开头且可解密）

人工核对截图：`v09_rules_empty.png`（空规则窗口，原生输入框白底与灰色卡片区清晰区分）、`v09_rules_two.png`（两条规则：财务+置顶、会议不置顶）、`v09_settings_custom_rules.png`（设置→内容处理第 3 行“自定义规则（已保存 2 条）+ 管理…”）、`v09_queue_persisted.png`（重启后队列过滤视图保留 2 条，序号 1/2）。规则窗口常量（逻辑像素，`rulesdlg.rs`）：窗口 540×520；列表区 top=80、5 行×40（行 0 中心 `(270,100)`，行 1 `(270,140)`）；关键词 EDIT `(120,318,506,346)`、标签 EDIT `(120,362,506,390)`（实际子控件内缩 2px）；自动置顶复选中心 `(112,420)`、启用 `(248,420)`；按钮中心：新建 `(56,478)`、删除 `(128,478)`、保存/新增 `(386,478)`、关闭 `(480,478)`、右上 X `(502,30)`；设置页「内容处理」管理按钮中心 `x = card_r - 14 - 44`、`y = row_cy(w,0,2)`（660 宽下 `(578,188)`）。测试中队列入队改用面板 `Ctrl+Q`：本机 `Ctrl+Alt+C` 被后台工具占用，`RegisterHotKey` 拿不到；贴出热键 `Ctrl+Alt+V` 正常。

## 二之十二、v0.10.0 `test_v10_features.py` 覆盖的 46 项

### A. 富文本：捕获、加密保存、胶囊切换与原格式 / 纯文本粘贴（16 项）

1. `history.json` 全程仍为 DPAPI 密文（魔数 `QTHISTE1`）
2. 同时写纯文本 + HTML Format + RTF 的剪贴板被捕获为一条历史
3. 该条 `kind=text`，`rich_html` / `rich_rtf` 非空（base64 字符串）
4. `rich_html` base64 解码还原为原始 HTML Format 字节
5. `rich_rtf` base64 解码还原为原始 RTF 字节
6. 富文本条目默认 `rich_plain=false`（默认原格式粘贴）
7. 点击「原格式」胶囊切换为纯文本（`rich_plain=true`）且不触发粘贴
8. 再点「纯文本」胶囊切回原格式（`rich_plain=false`）
9. Enter 原格式粘贴：目标编辑区纯文本内容正确
10. 原格式粘贴后剪贴板同时含文本 + 原始 HTML + 原始 RTF
11. 轻贴写回自己的剪贴板不产生重复历史
12. 切到「纯文本」后 Enter：目标文本正确，剪贴板仅有 `CF_UNICODETEXT`（无 HTML/RTF）
13. 胶囊再次切回原格式
14. `Shift+Enter` 强制纯文本（剪贴板无 HTML/RTF）且条目 `rich_plain` 仍为 false
15. 同文本以纯文本重新复制去重并保留原有富文本
16. 超过 512 KiB 的 HTML Format 被跳过，仅保留纯文本

### B. 窗口形态与左右侧边栏（30 项）

17. 浮窗默认存在（560 宽）
18. 从浮窗打开设置窗口
19. 设置页点击「左侧边栏」写入 `window_mode=1`
20. 切到侧边栏后不会沿用中间浮窗位置（关闭设置后处于隐藏态）
21. 鼠标停在左边缘热区约 120ms 后自动唤出左侧边栏
22. 左侧边栏贴左边缘、顶部对齐、宽 360、占满工作区高度（本机逻辑 1440×852 → `0,0,360×852`）
23. 边缘悬停唤出不抢目标窗口焦点（`GetForegroundWindow == 目标窗口`）
24. 左侧边栏点击首张卡片可将最新样本贴入目标窗口
25. 侧边栏粘贴后面板自动收起
26. 再次悬停左边缘可重新唤出
27. 未固定时鼠标移出面板约 320ms 自动收起
28. 准备测试固定：左侧边栏已再次唤出
29. 点「固定」后鼠标移开 320ms 仍保持展开
30. 再次点击「已固定」取消固定后，鼠标移开恢复自动收起
31. 准备拖拽宽度：左侧边栏已唤出
32. 拖内侧竖边到 420：宽约 420 且写回 `config.sidebar_w`，仍贴左全高
33. 拖拽结束后移开鼠标仍自动收起
34. 收起后再次悬停左边缘仍可唤出（宽 420）
35. 从侧边栏底部设置按钮可打开设置
36. 设置页点击「右侧边栏」写入 `window_mode=2`
37. 侧边栏宽度配置在切换形态后保持 420
38. 鼠标停在右边缘热区后自动唤出右侧边栏
39. 右侧边栏贴右边缘、顶部对齐、宽 420、占满工作区高度（`1020,0,420×852`，右缘 1440）
40. 右侧边栏边缘唤出也不抢焦点
41. 右侧边栏未固定时移开自动收起
42. 重启后配置仍为 `window_mode=2、sidebar_w=420`
43. 重启后右边缘悬停唤出仍为右侧 420 宽全高
44. 重启后可从右侧边栏打开设置
45. 设置页点击「浮窗」写回 `window_mode=0`
46. 切回浮窗后 Alt+V 恢复 560 宽并水平居中（`440,153,560×556`）

人工核对截图：`v10_rich_original_pill.png`（富文本卡片默认显示「原格式」胶囊）、`v10_rich_plain_pill.png`（点击后变「纯文本」胶囊且底栏提示）、`v10_settings_window_mode_left.png`（设置 → 通用第 5 行「窗口形态」选中「左侧边栏」，7 行完整可见）、`v10_sidebar_left.png`（左侧全高、底部右侧「设置 / 固定」）、`v10_sidebar_left_pinned.png`（固定后「已固定」主色态）、`v10_sidebar_left_resized_420.png`（拖宽到 420）、`v10_sidebar_right.png`（右侧全高 420 宽，「设置 / 固定」在左下角避让系统输入法浮条）、`v10_back_to_floating.png`（切回浮窗后居中 560 宽）。

## 三、造数据的方式

脚本直接写系统剪贴板，轻贴通过 `WM_CLIPBOARDUPDATE` 自然捕获，不走任何内部接口：

- 文本：`CF_UNICODETEXT`
- 图片：构造 24 位 bottom-up DIB 写 `CF_DIB`；JPEG 盲区用 Pillow 生成真实 JPEG 字节写注册格式 `JFIF`（仅该格式，强制走 JPEG 捕获分支）
- 文件：构造 `DROPFILES` + 双 null 结尾宽字符串写 `CF_HDROP`；盲区用例另用真实资源管理器 `/select` 选中文件后发送 Ctrl+C，由系统写入真实 `CF_HDROP`，再复制到目标资源管理器文件夹

样本固定为 5 条文本（含链接、验证码、手机号、SQL）+ 1 张带透明区的 PNG + 1 组两个文件。断言里的行数依赖这组样本，改样本必须同步改断言。

## 四、必须知道的坑

### 4.1 跨进程读文本

`GetWindowTextW` 读 Notepad 编辑区返回空（Win11 的 Notepad 是 RichEditD2DPT，跨进程取文本不可靠）。脚本改为自建带消息泵的 `EDIT` 窗口，用 `WM_GETTEXTLENGTH` + `WM_GETTEXT` 读取。不要改回 Notepad。

### 4.2 SendInput 结构体尺寸

x64 下 `INPUT` 必须 40 字节，union pad 用 32 字节。写成 24 字节时 `SendInput` 静默失败，表现为"热键没生效"，极难排查。脚本里有 `assert ctypes.sizeof(INPUT) == 40` 守住这条。

### 4.3 焦点获取

跨进程 `SetFocus` 不可靠。脚本用 `SetForegroundWindow` + 真实鼠标点击编辑区取焦点，再用 `EM_SETSEL` 把光标置末尾。

### 4.4 布局常量同步

脚本顶部常量区必须与 `src/ui.rs`、`src/settings.rs`、`src/preview.rs` 一致：`PANEL_W=560`、`LIST_TOP=96`、`ROW_H=60`、`CARD_H=56`、`FILTER_TOP=60`、`FILTER_H=28`、`FOOTER_H=40`、`EMPTY_H=126`、`ACTION_BTN=24`、`ACTION_GAP=2`、`ACTION_COUNT=4`；面板缩放（#6）还需同步 `PANEL_MIN_W=460`、`PANEL_MAX_W=1100`、`PANEL_MIN_H=220`、`DEFAULT_ROWS=7`、`MAX_ROWS=30`、`EXT_W=920`、`EXT_ROWS=20`，拖拽边缘带 6 逻辑像素；v0.11.1（#33 返工）顶部工具栏按钮为 28×28、间距 4、垂直中心 `y=32*sc`，从右往左中心 `x = w-26*sc`（设置）、`w-58*sc`（扩展/侧栏固定）、`w-90*sc`（分栏/侧栏密度）、`w-122*sc`（浮窗密度），按钮组左边 `toolbar_block_left` 与搜索框间隔 8；搜索框 560 宽 404、460 宽 304、300 宽侧边栏 176（`edit_rect` 左边 `PAD+38`，右边 = 搜索框右边 −30；`clear_center` = 搜索框右边 −20）；底栏无按钮，左侧提示区为 `fr.left .. stats_left-12`，右侧统计「共 N 条」右对齐到 `w-PAD-2`。v0.11.0 曾有 52×28 底栏按钮（中心 `(w-114*sc, h-20*sc)` 等），已废弃，不要再写回测试；v0.8.0 新增 `PANEL_MIN_W_COL2=760`、`COL_GAP=8`，双栏列宽 `(w-16*sc-8*sc)/2`、左列内边距 8 逻辑像素，分栏按钮顶部中心 `(w-90*sc, 32*sc)`，按当前列数绘制竖栏图标，双栏行优先 `fi = scroll + j*2 + col`、行内操作区相对本列右边计算；预览窗口（#7）需同步 `WIN_W=740`、`WIN_H=560`、`MIN_H=240`、`CHROME_H=118`、`LINE_H=22`、`TEXT_PAD_H=16`、`UNITS_PER_LINE=92`、`BTN_W_PASTE=96`、`BTN_W_COPY=66`、`BTN_W_CLOSE=66`，底栏按钮统一 `bottom = h-14*sc`、高 `32*sc`、间距 `10*sc`，从右向左「关闭」→「仅复制」→「复制并粘贴」；设置窗口验收还要同步 `WIN_W=660`、`WIN_H=540`、`MIN_W=420`、`MIN_H=360`、`SIDEBAR_W=168`、`BREAKPOINT=600`、`HEADER_WIDE=78`、`HEADER_NARROW=144`、`FOOTER_H=62`、`ROW_H=44`、`RH52=52`、`GAP=10` 以及 `GROUP_H=[324,180,136,352,148]`（v0.8.0 通用组新增 3 行后为 6×44+16=280；v0.10.0 再新增「窗口形态」行后 7×44+16=324；v0.9.0 内容处理组新增第 3 行自定义规则后 3×44+12+20+16=180）；v0.9.0 还需同步规则窗口常量（见上节）以及内容处理组管理按钮几何（右对齐 `card_r-14-88..card_r-14`、高 28，行中心 `row_cy(w,scroll,2)`）。通用组新控件坐标（逻辑，`y = 78 + row*44 + 22`）：快捷键框中心 `(552,100)`、快捷键方案行 `y=232` x `472/532/592`（每段宽 60）、窗口形态行 `y=276` x `442/514/586`（每段宽 72）、浮窗位置行 `y=320` x `526/590`（每段宽 64，v0.10.1 起仅「居中 / 鼠标」两段）、列表分栏行 `y=364` x `526/590`（每段宽 64）；`CARD3_TOP=232`（危险操作卡片相对内容起点顶部），组 3 几何：卡片 1 `0..132`、卡片 2（存储位置）`142..194`、危险标题 `210..228`、危险卡片 `232..336`（清空行中心 `232+26`，恢复默认行中心 `232+52+26`），按钮中心 x：清空 `card_r-48`、恢复默认 `card_r-52`、打开文件夹 `card_r-62`（宽 96 高 30），热键行中心 `card_r-14-70`。导航/控件坐标由 `nav_center(w,i)`、`seg_x(w,i)`、`toggle_xy`、`hotkey_xy`、`row_cy(w,scroll,i)`、`clear_cy(w,scroll)`、`reset_cy(w,scroll)`、`reset_x(w)` 按宽高推导，不要写死某一尺寸的像素。改布局后不同步，点击会落在错误位置，失败信息会误导成"功能坏了"。

v0.10.0 新增布局常量：`SIDEBAR_W=360`、`SIDEBAR_MIN_W=300`、`SIDEBAR_MAX_W=560`（`src/ui.rs` 与 `src/main.rs::panel_dimensions` 同步）；侧边栏贴边全高（本机逻辑 1440×852）。v0.11.1 起侧边栏顶部工具栏三按钮（密度/固定/设置，28×28，垂直中心 `y=32*sc`，中心 `x=w-90/58/26*sc`），左右侧边栏几何一致；不再有底栏按钮，也不要沿用 `(w-44, h-20)` 或左下角假设（测试点击用上述工具栏坐标或读截图确认）；边缘热区 6、重新武装区 24、唤出停留 120ms、离开收起 320ms、轮询 50ms；富文本胶囊由 `ui::paint_window` 记录在 `App.rich_pill_rects`，测试按 `entry.has_rich()` 的过滤后下标点击对应矩形。

v0.10.1 布局精简：设置 → 通用「浮窗位置」移除「左侧 / 右侧」，仅保留「居中 / 鼠标」两段，`Layout.seg_pos` 由 `[RECT; 4]` 改为 `[RECT; 2]`，每段宽 64，中心 x `526/590`、y `320`（与列表分栏两段同宽对齐）；`Config.panel_pos` 仅接受 0/1，`load` 时把旧配置 2/3 归 0；`App::reposition` 仅保留 `0` 居中、`1` 鼠标两分支。`test_position_v08.py` 的 `click_pos(st, idx)` 改为 `x = 526.0 + idx * 64.0`，并新增源码静态核对与旧配置 `panel_pos=3` 退回居中验证。

v0.10.2 置顶图标重绘：`ui::draw_action_icon` 分支 0 改为常规竖直图钉轮廓——宽圆帽 `7.2×2.3` 逻辑像素（圆角 1.0）＋细颈 `4.8` 宽＋宽底座 `9.2×1.7`＋底部针尖，整体约 `9.2×14.5`，1.5 逻辑像素描边；行内四按钮尺寸/间距/命中区不变（`ACTION_BTN=24`、`ACTION_GAP=2`、`ACTION_COUNT=4`），右键菜单 `Icon::Pin` 复用同一函数。人工核对截图：`docs/screenshots/v102_hover_pin_icon.png`（行内悬停态，图钉与眼睛/复制/垃圾桶光学尺寸一致）与重拍的 `v07_menu_01_row_light.png`（菜单首项图钉）。

v0.7.0 新增常量：面板滚动条轨道宽 `SCROLLBAR_RAIL_W=8` 逻辑像素（轨道 `x=w-8sc..w`、`y=LIST_TOP+4sc..LIST_TOP+rows*ROW_H-4sc`），滑块绘制常态 6 / 悬停与拖拽 8 逻辑像素，最外侧 3 逻辑像素（`px(3.0,sc).max(2)` 物理像素）优先命中窗口右边缘缩放；菜单项高 `ITEM_H=34`、上下内边距 `PAD_Y=6`、左右内边距 `PAD_X=6`、分隔线 `SEP_H=9`，普通行菜单 191、敏感行菜单 225、托盘菜单 243 逻辑像素（详见二之九）。预览滚动条一屏行数由 `EM_GETRECT` 高度 ÷ EDIT 实际行高（`EM_LINEINDEX(1)` 与 `EM_POSFROMCHAR` 的 y 差）推导，不能再用 `CHROME_H`/`LINE_H` 估算。

行数推导（#6 起可变）：`test_panel_v06.py` 的 `rows_from_h` 按物理像素 `floor((avail_h + 2) / row_h)` 计算、与 Rust `ui::rows_for_height`（`(avail + 2) / px(ROW_H)`）一致，不再用逻辑像素 `round` 反推；`test_panel_v05.py` 清空 `data/config.json` 以保证默认尺寸下固定行数断言从 560×7 行开始。

### 4.4.1 ctypes 句柄 restype

脚本里所有返回句柄的 Win32 函数都必须声明 `restype`/`argtypes`：`GlobalAlloc`→`HGLOBAL`、`GlobalLock`→`c_void_p`、`GetClipboardData`/`SetClipboardData`→`HANDLE`、`GetModuleHandleW`→`HMODULE`、`CreateWindowExW`→`HWND`。不声明时 ctypes 默认按 `c_int` 截断 64 位返回值：本机 Python 3.12 下 `GlobalAlloc` 返回的高位被截掉，`GlobalLock` 拿到空指针直接崩溃；`CreateWindowExW` 的 hInstance 参数溢出报 `ArgumentError: int too long to convert`。只声明 `restype` 还不够，`CreateWindowExW` 这类多参函数要连同 `argtypes` 一起声明。

### 4.5 DPI

脚本设 `SetProcessDpiAwareness(2)`（Per-Monitor V2），与被测进程一致。缩放系数由 `窗口宽 / 560` 反推，不要写死像素坐标。

### 4.6 截图颜色

系统色彩滤镜/夜间模式会让截图整体偏暖。对比度判定以 `src/ui.rs` 的 `Theme` 令牌 hex 核算，不要凭截图颜色下结论。

### 4.7 时序

剪贴板写入后需 350–500ms 让轻贴完成捕获与落盘；热键后 600–700ms 等窗口显示；粘贴后 900ms 等目标窗口处理。压缩这些等待会出现偶发失败。连续跑多个脚本时，每个脚本结束后 `taskkill /IM qingtie.exe /F` 并等待 ≥1 秒再启动下一进程；本机曾出现前一个测试的焦点/快捷键状态未完全释放导致下一脚本首条粘贴检查偶发失败，单独重跑即通过。`QINGTIE_DEBUG=1` 会在 exe 同目录 `data/debug.log` 写入 `restore:` 焦点切换日志，可辅助判断 `SetForegroundWindow` 是否成功（注意打开该环境变量会引入额外毫秒级延迟，可能掩盖时序类问题）。

### 4.8 系统输入法浮条遮挡

本机桌面右下角存在系统输入法悬浮工具条（置顶窗口）。v0.10.0–v0.11.0 期间当面板位于鼠标位置靠近屏幕右下角、或呼出位置/宽度使其 footer 落在右下角时，浮条可能盖住「单栏 / 扩展 / 设置」按钮并拦截点击——这是外部窗口遮挡，不是轻贴按钮失效。v0.11.1 起关键按钮已全部移到顶部搜索栏右侧（工具栏垂直中心 y=32 逻辑像素），底栏只剩文字提示与统计，不再被右下角输入法浮条遮挡；底部边缘缩放热区仍建议避开浮条区域操作。自动化打开设置优先点顶部齿轮或 `Ctrl+,`。

### 4.9 自绘滚动条与面板缩放热区重叠

面板右侧 6 逻辑像素边缘是窗口缩放热区，滚动条轨道也贴在右侧 8 逻辑像素内。`main.rs` 的 `panel_scroll_hit` 把最外侧 3 逻辑像素排除出滚动条命中，`WM_NCHITTEST` 在这 3 像素上交给 `panel_resize_hit` 返回缩放码；`WM_SETCURSOR` 同样用 `panel_scroll_hit` 判断是否保持箭头。不要改回直接 `ui::scrollbar_hit`，否则会出现「内容一多面板右边缘就拖不动」的回归（`test_panel_v06.py` 拖拽右边缘 4 项会失败）。拖滚动条时 `SetCapture` 与 `panel_scroll_drag` 只在 `panel_scroll_hit` 为真时触发。

### 4.10 自绘菜单测试要点

- 菜单是独立弹窗类 `QingTieMenu`，`b.find_cls("QingTieMenu")` 查找；关闭后窗口对象仍在但 `IsWindowVisible=0`，判断是否打开需同时看可见性。
- 托盘菜单没有真实托盘点击时，用 `PostMessageW(main_hwnd, WM_APP+1, 0, WM_RBUTTONUP)` 触发 `WM_TRAY`；测试里在菜单出现后 `SetForegroundWindow(menu)` 再发送键盘，确保注入按键进入菜单。
- 菜单「仅复制」动作会主动收起面板并恢复目标窗口，之后继续测右键需重新 `Alt+V` 呼出面板；菜单点击外部测试要在面板左侧空白点击，确保落在菜单矩形之外。
- 菜单高度断言按逻辑像素 × DPI 缩放（200% 下 191→382、225→450、243→486），不要写死物理尺寸。

### 4.11 对比度审计脚本

`python tools/contrast_audit.py --check` 必须 0 失败；`docs/CONTRAST.md` 的明细表由脚本生成（`<!-- BEGIN CONTRAST TABLE -->` 标记块），改令牌后要重新生成并替换该块。不要用截图取色代替源码令牌审计（系统色彩滤镜会让截图偏暖）。

### 4.12 管理员窗口、真实资源管理器与 JPEG 测试要点

- 管理员分支必须用真实提权目标与真实非提权轻贴验证，不要只设 `QINGTIE_SIMULATE_UIPI`。本测试机 `EnableLUA=0`（所有进程 High IL、`TokenElevation=1`），脚本用 `CreateRestrictedToken(LUA_TOKEN, 禁用 Administrators SID)` 生成受限令牌，再 `CreateProcessAsUserW` 以 `winsta0\default` 启动轻贴，使其 `TokenElevation=0`，但仍能与桌面交互；目标窗口（测试器自建 EDIT）所属进程保持 `TokenElevation=1`，从而真实走 `target_elevated && !self_elevated` 分支。受限轻贴需显式传入含 `QINGTIE_DEBUG=1` 的环境块（`CREATE_UNICODE_ENVIRONMENT`），并确保环境里没有 `QINGTIE_SIMULATE_UIPI`。
- `QINGTIE_DEBUG=1` 的 `data/debug.log` 会写出 `restore: target_elevated=... self_elevated=... simulate=...` 与 `notify_tray ok=... warning=true`，可判定分支是否命中；每阶段启动前清空 `debug.log`，否则会读到上一阶段的行。
- JPEG 捕获要只写注册格式 `"JFIF"`（`RegisterClipboardFormatW`），不要同时写 `CF_DIB`，否则会走 DIB 分支；样本需以 `FF D8 FF` 开头并用 Pillow 解码落盘 PNG 验证像素。
- 真实资源管理器测试：用 `explorer.exe /select,<源文件路径>` 打开源目录窗口（标题含目录名），仅 `SetForegroundWindow` 后发 Ctrl+C，不要在源窗口内容区点击（会取消文件选中）；目标文件夹用 `explorer.exe <目录>` 打开，需在内容区点击一次取得文件列表焦点，再让轻贴呼出并粘贴。测试前后按窗口标题关闭本用例的 `CabinetWClass` 窗口。Explorer 粘贴文件为异步，需轮询目标文件落盘（≤8 秒）。
- 保留天数测试通过预置 `history.json` 的旧 `created_at`（8 天前）+ `config.json` 的 `retention_days=7` 重启验证启动清理，不改系统时间。

### 4.13 外部全局热键/截图工具干扰与 DPAPI 测试要点

- 本机后台工具会占用全局热键：Snow Shot 占用 `F1`（截图浮层会抢焦点并残留工具栏）、YiYuan（易源）占用 `Alt+Q` 与 `Ctrl+Alt+C`。`test_panel_v05.py` 的 F1 帮助验证改用 `PostMessageW(panel, WM_KEYDOWN, VK_F1, 0)` 发给面板，避免触发系统截图工具；`test_hotkey_v08.py` 要求 `Alt+Q` 空闲，若失败提示「该快捷键已被其他程序占用」先退出占用程序；`test_v09_features.py` 入队改用面板 `Ctrl+Q`。v0.10.0 验收时发现：易源重启后若处于前台，会在 `test_columns_v08.py` 中抢走目标窗口焦点，导致 5 项连续 `got=''`（双栏右列点击、↓/→、PageDown、滚轮点击直贴全部失败而宽度/单栏切换断言仍通过）；临时退出 YiYuan 后该脚本 16/16 通过，测完可重新打开（`Start-Process 'D:\Program Files\YiYuan\YiYuan.exe'`）。这些是宿主环境冲突，不是轻贴功能回归。`test_v10_features.py` 运行期间不要把鼠标停在屏幕左右边缘热区（脚本自己移动鼠标；若手动并行操作可能触发横条唤出/收起）。
- `QingTieRules` 的原生输入框类名是 `Edit`（不是 `EDIT`）；用 `EnumChildWindows` 枚举时回调原型用 `WINFUNCTYPE(c_int, HWND, LPARAM)`，回调返回 1 继续枚举，且先设置好 `argtypes/restype`。
- 自动化读 `history.json` 必须走 `qt_history.read_history_file()` / `read_history()`：文件头 `QTHISTE1` + DPAPI 密文（entropy `qingtie.history.v1`，`CRYPTPROTECT_UI_FORBIDDEN=0x1`）；直接 `json.loads` 会失败。写旧明文模拟迁移时直接写 JSON 数组即可，程序启动保存会自动换成密文。
- `test_settings_v06.py` / `test_v09_features.py` 清理测试数据时同时删除 `history.json`、`config.json`、`queue.json` 与 `images/`，避免上一轮队列残留影响断言。

## 五、未覆盖的场景

以下尚未自动化，改动相关代码时需人工验证：

- 设置窗口在「真实 1366×768@125% 显示器」上的表现：本机为 2880×1704@200%（逻辑 1440×852，任务栏占 96px），小屏场景用 `QINGTIE_FORCE_WORK_AREA` 模拟工作区收敛；真实小屏还叠加系统位置/任务栏差异，换到小屏机器时跑一次 `test_settings_v06.py` 复核
- 微信/邮件客户端等具体第三方应用接收 `CF_HDROP` 的界面差异（真实资源管理器复制文件与贴出已由 `test_blindspots_v13.py` 覆盖）
- 多显示器混合 DPI
- 阅后即焚（30 秒倒计时）与容量上限淘汰的长时行为：保留天数启动清理已由 `test_blindspots_v13.py` 覆盖，阅后即焚与容量淘汰仍以缩短阈值/手工验证为主
- 「恢复默认设置」对开机自启的影响：自启状态在系统注册表，恢复默认有意不修改它；测试未覆盖注册表，需人工核对
- 真实小屏上扩展视图能否达到 20 行：本机 1440×852 逻辑工作区只够 11 行，20 行能力用 `QINGTIE_FORCE_WORK_AREA=1600x1700` 模拟验证
- 屏幕阅读器（产品决策不做无障碍适配，ROADMAP 第 9 项已取消）
- Win+V 与其他已占用该热键的软件（如第三方剪贴板工具）同时运行时的冲突场景：仅验证了本机系统剪贴板历史可被 `RegisterHotKey` 接管；若注册失败会按冲突提示回退（未单独模拟失败）
- 面板呼出位置在真实多显示器/混合 DPI 下的跨屏行为：本机单屏 200% 通过工作区坐标断言；多屏场景用 `MonitorFromPoint`/`MonitorFromWindow` 逻辑实现，尚未实机覆盖
- 双栏下窗口缩到小于 760 的极小屏（如工作区逻辑宽 < 776）：`panel_dimensions` 用 `max(min_w, work-16)` 兜底，未在真实极小屏验证
- `Ctrl+Alt+C`（队列入队全局热键）在与其他程序冲突时的行为未自动化：本机该热键被 YiYuan 占用，`test_v09_features.py` 改用面板 `Ctrl+Q` 等价入队；`Ctrl+Alt+V` 贴出正常
- 自定义规则窗口的中文输入法组词（IME composition）与 20 条上限满额后的滚轮翻页交互只做人工/截图核对，未写自动化断言
- DPAPI 密钥随 Windows 用户迁移/重装后的密文不可解场景：当前按空历史处理（不崩溃），未单独自动化
- 富文本在真实 Word / 浏览器 / 微信中的最终渲染效果：自动化只验证剪贴板同时含 `CF_UNICODETEXT`、`HTML Format`、`Rich Text Format` 且目标编辑区收到正确纯文本，以及胶囊切换/Shift+Enter/去重/超大跳过；不同应用对 CF_HTML 头与 RTF 的渲染差异需人工在目标应用粘贴确认
- 侧边栏在真实多显示器、混合 DPI、任务栏自动隐藏/小屏上的贴边与全高表现：本机单屏 200% 用工作区坐标断言（逻辑 1440×852）；切屏时按鼠标所在显示器工作区重算尚未实机多屏覆盖
- 右侧边栏底部提示文字被系统输入法浮条局部遮挡：按钮已移左下角可点，但提示文案被遮挡的视觉效果在实机截图中可见，未做像素级避让

## 六、新增断言的要求

- 断言必须可判定：读窗口状态、读剪贴板、读目标编辑区文本，不要只截图。
- 涉及"不应发生"的行为（如点按钮不粘贴），必须对比操作前后的状态。
- 新断言加进 `check()`，并在本文件第二节清单里登记。
- 改布局或快捷键，先跑一遍确认基线仍绿，再改代码。