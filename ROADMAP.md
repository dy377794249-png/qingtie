# 轻贴 · 路线图

任务状态以 GitHub Issues 与里程碑为准，本文件只定义规格与验收标准。批次划分沿用 2026-12-23 的 UI 诊断结论：第一批（交互可发现性与信息层级）已在 v0.5.0 完成；第二批（v0.6.0 窗口适配与设置重构）已完成；第三批 v0.7.0（风格统一与对比度审计）已完成；另按 2026-12-23 用户新增需求设立 v0.8.0（快捷键预设、双栏视图、呼出位置）并已完成；2026-12-27 完成 v0.9.0（粘贴队列持久化、history.json 落盘加密、自定义自动规则、敏感识别语料库，Issue #14–#17）；同日完成 v0.10.0（借鉴 CopyBox 的窗口形态左/右侧边栏与富文本原格式粘贴）。

优先级定义：P0 影响可用性、必须做；P1 影响体验一致性；P2 增强项，需产品决策后再排期。

## 里程碑 v0.6.0 · 窗口适配与设置重构

主题：解决"层级不完善"。目标是让鼠标用户在任何屏幕尺寸下都能找到并完成全部操作。

### 1. 设置窗口可滚动与尺寸适配（P0）✅ 已完成（2026-12-23，见 Issue #2）

现状：`settings.rs` 中 `WIN_W = 500.0`、`WIN_H = 712.0` 固定，无滚动、无 `WM_SIZE` 处理。125% DPI 下实际高约 890px，1366×768 屏幕底部「完成」按钮不可达。

目标：
- 窗口高度按工作区可用高度收敛，内容超出时出现滚动区。
- 支持拖拽调整宽高，设最小尺寸；尺寸变化后重排并记忆。
- 底部操作条（完成/恢复默认）固定可见，不随内容滚走。

涉及：`src/settings.rs`（布局、绘制、消息处理）、`src/ui.rs`（滚动条绘制复用）、`src/main.rs`（`open_settings`/`close_settings` 尺寸记忆）。

验收：在 1366×768 + 125% 缩放下，「完成」与「清空」按钮均可点击；滚动到底部无内容截断；调整窗口大小后控件不重叠。

### 2. 设置分组导航（P0）✅ 已完成（2026-12-23，见 Issue #3）

现状：单页 12 行平铺，三张卡片无标题。第一组把呼出快捷键、历史上限、开机自启、自动规则四个不同维度混在一起。

目标：左侧分组导航 + 右侧内容区，分组建议：

| 分组 | 收纳项 |
| --- | --- |
| 通用 | 呼出快捷键、开机自启动、暂停监听 |
| 内容处理 | 自动规则、链接净化 |
| 隐私 | 敏感信息遮罩、敏感自动清除 |
| 存储与清理 | 历史上限、历史保留、容量上限、存储位置、清空全部历史 |
| 关于 | 版本、离线声明、开源许可 |

参考 `apple-design` skill 的 `references/hig/settings.md` 桌面端范式。分组切换不丢未保存状态（当前所有设置即时生效，切换只需重绘）。

涉及：`src/settings.rs` 为主，`src/main.rs` 的 `settings_*` 状态字段。

验收：五个分组均可达；每组标题与说明文案齐备；键盘可切换分组（Tab/方向键）；窄窗口下导航不挤压内容区。

### 3. 危险操作隔离与恢复默认（P1）✅ 已完成（2026-12-23，见 Issue #4）

现状：「清空全部历史」与「存储位置」同卡片；无恢复默认。

目标：危险操作独立分区，视觉上与常规设置分隔，按钮用 `theme.danger_fill`；新增「恢复默认设置」，二次确认后重置 `Config` 全字段并即时应用（热键、上限、开关、保留、容量）。

涉及：`src/settings.rs`、`src/model.rs`（`Config::default` 与重置应用）、`src/main.rs`（各 `set_*` 复用）。

验收：恢复默认后所有设置项回到出厂值且立即生效；清空与恢复默认均有二次确认；取消确认不产生副作用。

### 4. 设置语义统一（P1）✅ 已完成（2026-12-23，见 Issue #5）

现状：副标题「更改会立即生效，保存在本机」与「完成」按钮语义冲突。

目标：二选一。推荐保留即时生效，把「完成」改为「关闭」，副标题保持不变；或改为显式保存模型（改动暂存、点保存才落盘、关闭时提示未保存）。不要两种语义混用。

涉及：`src/settings.rs` 文案与按钮行为。

验收：文案与实际行为一致；无"点了完成才生效"的误解空间。

### 5. 面板可调整宽高与扩展视图（P1）✅ 已完成（2026-12-23，见 Issue #6）

现状：`ui::PANEL_W = 560.0`、`MAX_ROWS = 7` 固定，`panel_height` 按行数算死。300 条历史只能在 7 行小窗里滚。

目标：
- 面板支持拖拽调整宽高，设最小/最大约束，尺寸写入 `config.json` 并在下次呼出时恢复。
- 可见行数由高度推导，不再用固定 `MAX_ROWS`；`rows_visible`、`ensure_visible`、`scroll_by`、`move_selection_page` 全部随之改。
- 提供扩展视图（更多行 + 更宽内容区），入口可见。

涉及：`src/ui.rs` 几何与命中函数全套、`src/main.rs` 布局与滚动、`src/model.rs` 配置字段。

验收：调整后行内按钮、胶囊、序号键帽、缩略图均不错位；命中判定与绘制一致；重启后尺寸记忆生效；7 行以下与 20 行以上均正常滚动。

### 6. 预览窗口高度自适应与文案统一（P1）✅ 已完成（2026-12-23，见 Issue #7）

现状：`preview.rs` 中 `WIN_W = 740.0`、`WIN_H = 560.0` 固定，短文本也占满高编辑区；提示写「点『复制』」但按钮叫「仅复制」。

目标：按内容长度与图片尺寸收敛窗口高度（设上下限）；按钮命名与提示文案统一为「仅复制」「复制并粘贴」；图片小于内容区时不放大（已实现，保持）。

涉及：`src/preview.rs`。

验收：4 字文本不再出现 500px 空编辑区；长文本仍可滚动编辑；提示文案与按钮名逐字一致；编辑后不点按钮直接关闭不写回（现有行为保持）。

## 里程碑 v0.7.0 · 风格统一与对比度 ✅ 已完成（2026-12-23，见 Issue #8 / #9 / #11）

主题：消除自绘界面与系统控件的割裂（原含无障碍路径，#10 已按产品决策取消）。验收脚本：`tests/automation/test_scrollbar_v07.py`（21 项）、`tests/automation/test_menu_v07.py`（31 项）、`tools/contrast_audit.py --check`（37 组 0 失败）；全量回归 200 项断言通过。

### 7. 自绘上下文菜单（P1）✅ 已完成（见 Issue #8）

现状：右键菜单与托盘菜单用原生 Win32 菜单，灰底系统样式，无快捷键列、无图标、删除项无危险色。

目标：自绘菜单窗口，与面板同一套主题令牌；每项含图标、名称、快捷键列；删除项用危险色；支持键盘上下选择与 Enter 触发、Esc 关闭；菜单项与面板行内按钮、快捷键三者保持一一对应。

涉及：`src/main.rs`（`context_menu_for_row`、`tray_menu`）、新增菜单绘制模块或并入 `src/ui.rs`。

验收：浅色/深色下菜单与面板风格一致；快捷键列与实际按键一致；键盘可完整操作；点击外部关闭。

实现：新增 `src/menu.rs` 与独立弹窗类 `QingTieMenu`（`WS_POPUP` + `WS_EX_TOOLWINDOW | WS_EX_TOPMOST`、圆角 DWM、`CS_DROPSHADOW`），复用 `ui::Theme`、`Fonts` 与 `draw_action_icon`；每项 `MenuItem { cmd, label, shortcut, icon, danger, separator_before }`，按文本测量宽度并钳制到显示器工作区；选中项主色蓝底白字、危险项 `danger_text`、快捷键列 `meta` 字体右对齐；支持鼠标悬停/点击、点击外部关闭（`SetCapture` + 失活关闭）、`↑`/`↓`（循环）/`Home`/`End`/`Enter`/`Esc`，吞 `WM_CHAR`。行右键菜单 5 项 + 1 分隔线（普通条目，191 逻辑高）/ 6 项 + 1 分隔线（敏感条目多「显示/隐藏敏感内容」，225 逻辑高）；托盘菜单 6 项 + 3 分隔线（243 逻辑高），首项动态显示当前呼出快捷键。动作经 `menu_pending` + `PostMessageW(WM_MENU_DONE)` 回到主窗口 `execute_menu_cmd` 派发；删除/清空/退出用危险色。原生 `TrackPopupMenu` / `AppendMenuW` 已从 `main.rs` 移除。

验收：`test_menu_v07.py` 31/31 通过——行菜单浅色白底 `(255,255,255)` / 深色 `(28,28,30)`、首项主色蓝高亮、三项高度断言（191/225/243 逻辑像素）、`Enter` 置顶、`↓↓+Enter` 仅复制且收起面板、鼠标点「预览 / 编辑…」打开预览、点击外部关闭且不穿透、敏感菜单多 1 项并可键盘切换显示、`End+Enter` 删除、托盘菜单 Esc/Enter 打开轻贴、源码文案与快捷键逐项对应、原生菜单 API 已移除；截图 `docs/screenshots/v07_menu_01..06*.png`。

### 8. 自绘滚动条（P1）✅ 已完成（见 Issue #9）

现状：面板与预览使用系统原生滚动条。

目标：自绘细滚动条，悬停加宽，支持拖拽与点击轨道翻页；深浅色各一套令牌（`theme.scroll_bar` 已存在）。

涉及：`src/ui.rs`、`src/main.rs`、`src/preview.rs`、`src/settings.rs`（第 1 项引入滚动后复用）。

验收：拖拽、点击轨道、滚轮三种方式一致；内容不足时不显示；深色下对比度达标。

实现：`ui::panel_scrollbar` / `scrollbar_hit` 新增面板列表滚动条几何与命中（轨道 `SCROLLBAR_RAIL_W=8.0` 逻辑像素贴卡片右边距），`draw_scrollbar` 统一绘制（常态 6px、悬停/拖拽 8px）；`preview.rs` 移除 EDIT 原生 `WS_VSCROLL`，改为自绘滚动条并按 `EM_GETRECT` 高度 ÷ EDIT 实际行高计算一屏行数；`settings.rs` 沿用同一组件并补悬停加宽与 `WM_MOUSELEAVE`。面板滚动条 hover/拖拽、`set_scroll_index`/`scroll_page` 接入 `main.rs` 鼠标事件与捕获；`WM_NCHITTEST` 在滚动条热区返回 `HTCLIENT`、`WM_SETCURSOR` 保持箭头，同时最外侧 3 逻辑像素保留窗口右边缘缩放热区（`panel_scroll_hit`）。令牌 `scroll_bar` 调整为浅 `rgb(130,130,134)` / 深 `rgb(135,135,140)`，对 bg 对比度 3.83/4.76、对 field 3.33/3.90。

验收：`test_scrollbar_v07.py` 21/21 通过——内容不足一屏面板与短文本预览均无滑块；长内容面板常态/悬停滑块宽度 6→8px 与背景对比度达标；滑块拖拽到底/到顶、轨道上下翻页、滚轮滚动后首条与选中一致；长文本预览拖拽滚动条后首行文本变化，点击轨道翻页；浅/深色面板与深色长文预览截图均可见滚动条；面板 6px 右边缘缩放手势仍可用（`test_panel_v06.py` 14/14 回归）。截图 `docs/screenshots/v07_scroll_01..08*.png`。

### 9. 无障碍暴露（P0，合规向）❌ 已取消（2026-12-23，见 Issue #10）

产品决策（2026-12-23）：不考虑视障用户，不做屏幕阅读器适配，本项取消，原规格留档。

现状：纯自绘，无 MSAA/UIA，屏幕阅读器读不到任何内容。

目标：最小可用暴露。列表项暴露名称（类型 + 内容摘要 + 来源 + 时间）、选中态、置顶态；搜索框、操作按钮、设置控件暴露角色与名称；焦点变化可被辅助技术感知。实现路径二选一：`IAccessible` 最小实现，或 UIA provider。先做列表与搜索框，再扩设置。

涉及：`src/main.rs`（`WM_GETOBJECT`）、`src/ui.rs`（提供文本信息）、新增无障碍模块。

验收：Windows 讲述人可读出当前选中条目的内容与状态；Tab 移动时焦点播报正确；不引入可感知的性能回退。

### 10. 对比度与主题审计（P1）✅ 已完成（见 Issue #11）

现状：颜色按源码 hex 人工核算，无系统化记录。

目标：对 `Theme::light()` / `dark()` 全部前景/背景组合做 WCAG AA 核算（正文 4.5:1、大字号与图形 3:1），输出表格留档；不达标项调整令牌。注意系统色彩滤镜会让截图偏暖，核算以源码值为准。

涉及：`src/ui.rs` 主题令牌、`docs/` 下新增审计记录。

验收：审计表覆盖全部令牌组合；不达标项已修或有明确豁免理由。

实现：新增 `tools/contrast_audit.py`，直接从 `Theme::light()/dark()` 源码解析实际 `rgb()`，核算 37 组配对（20 文字 / 9 图形 / 8 装饰豁免），`--check` 输出 `pairs=37 text=20 graphic=9 exempt=8 failures=0`；新增 `docs/CONTRAST.md` 记录公式、复核命令、令牌调整表与完整 37 组明细（`<!-- BEGIN CONTRAST TABLE -->` 由脚本生成）。本轮调整：`scroll_bar` 旧值对比度 1.48–1.86 → 新值 3.33–4.76；`segment_track` 调整后未选中过滤/设置标签对轨道 `secondary` 4.56/4.85；`segment_selected` 由白/浅灰改为与 `selected` 同色主色蓝并配白字（`selected_text` 4.59），涉及 `src/ui.rs` 过滤分段条与 `src/settings.rs` `draw_segment`。CI 构建前增加 `python tools/contrast_audit.py --check` 静态校验。

验收：`tools/contrast_audit.py --check` 37 组 0 失败；文字最低 4.55（浅）/ 4.58（深），图形最低 3.04（深）/ 3.33（浅）；8 组装饰豁免均在 `docs/CONTRAST.md` 写明替代识别线索；`test_scrollbar_v07.py`、`test_menu_v07.py` 与全量回归均通过。

## 里程碑 v0.8.0 · 面板布局与呼出增强 ✅ 已完成（2026-12-23，见 Issue #18 / #19 / #20）

主题：呼出方式与面板形态可配置。验收脚本：`tests/automation/test_hotkey_v08.py`（14 项）、`test_columns_v08.py`（16 项）、`test_position_v08.py`（13 项）；当时全量回归 148 项通过（合入 v0.7.0 后共 200 项；补齐 #13 盲区验收后共 228 项）。

### 11. 呼出快捷键预设与 Win+V 接管（P1）✅ 已完成（见 Issue #18）

目标：呼出快捷键除自定义录制外提供 3 个预设——`Alt+V`（默认）、`Alt+Q`、`Win+V`。

实现：`settings.rs` 通用组新增「快捷键方案」三分段，选中态与 `config.hotkey_mods/hotkey_vk` 实时对应（自定义组合时均不选中）；控件宽度 60；录制/预设冲突时回退并提示。`Win+V` 采用 `RegisterHotKey(MOD_WIN, 'V')` 注册（实测 Windows 10/11 可成功注册且不弹系统剪贴板历史、开始菜单不弹出），轻贴运行期间接管该热键，退出或切回其他方案时 `UnregisterHotKey` 恢复系统行为；未采用低级键盘钩子（吞 Win 抬起会导致系统 Win 键状态卡住）。

验收：设置页三段切换正确写盘并立即注册；切到 `Alt+Q` 后 `Alt+Q` 呼出、`Alt+V` 不再响应（测试中热键切换后经 `Ctrl+,` 打开设置）；切到 `Win+V` 后注入 `Win+V` 面板可见且前台为面板、不弹开始菜单；恢复默认回到 `Alt+V`。`test_hotkey_v08.py` 14/14 通过，截图见 `docs/screenshots/v08_hotkey_*.png`。

### 12. 面板分栏：单栏 / 双栏竖排（P1）✅ 已完成（见 Issue #19）

目标：主面板列表支持单栏竖排（默认）与双栏竖排切换。

实现：`Config` 新增 `panel_cols`（1/2，默认 1，非法回退 1）；面板 footer 在「扩展」左侧新增「单栏 / 双栏」按钮（宽 64、间隙 6），设置 → 通用 → 列表分栏同步可切换。双栏网格行优先：视觉行 `j` 左列 `2j`、右列 `2j+1`；`ui.rs` 新增 `cell_rect` / `cell_at` / `action_rect_cell` / `content_right` / `cols_btn_rect` / `hit_cols`，`panel_height` 按 `ceil(count/cols)` 折算；双栏默认宽 920、最小宽 760，扩展视图 2 列最多 22 条（11 行 × 2 列）；`↓`/`↑` 按列步长 2 移动，搜索框为空时 `←`/`→` 同行换列，PageUp/PageDown 按容量 14，滚轮 1 格滚动 2 行（4 条）；悬停行内操作按钮按列命中。

验收：点击「双栏」→ 920×556、`panel_cols=2` 且尺寸记忆清零、可见 14 条；右列第 14 条点击直贴、右列悬停「仅复制」命中；`↓` 0→2、`→` 0→1、PageDown 选中 0→14、滚轮 1 格后首行左列为第 5 条；切回单栏回 560×556；双栏缩窄钳制 760 并写入 `config.panel_w`；双栏扩展 920×828；设置页切单栏与恢复默认清空；`test_columns_v08.py` 16/16 通过，截图见 `docs/screenshots/v08_cols_*.png`。

### 13. 面板呼出位置四选项（P1）✅ 已完成（见 Issue #20；v0.10.1 精简为「居中 / 鼠标」两选项）

目标：快捷键呼出面板位置可选：屏幕居中（默认）、鼠标指针位置、屏幕左侧、屏幕右侧。

实现：`Config` 新增 `panel_pos`（0/1/2/3，默认 0，越界归 0）；`App::reposition` 分支——0 保持原行为（当前显示器工作区水平居中、垂直约 18% 并钳制）；1 取 `GetCursorPos` 指针所在显示器，出现在指针右下方 12 逻辑像素并完整钳制在该显示器工作区内；2/3 取目标窗口所在显示器（无目标时指针所在显示器）工作区，距左右边缘 16 逻辑像素、垂直居中；新增 `work_rect_of_monitor` 复用 `monitor_work_rect` 的目标显示器选择。设置 → 通用 → 面板位置四分段（每段宽 52：居中/鼠标/左侧/右侧）。

验收：四模式坐标逐项断言（居中 440,153；鼠标指针 (300,160) 偏移 12 → (312,172)；靠近右边缘钳制到 880,172；左侧 16,208；右侧 864,208，均逻辑像素）；设置页点击写盘、Esc 后呼出生效；重启后保持右侧；恢复默认复位为居中；`test_position_v08.py` 13/13 通过，截图见 `docs/screenshots/v08_pos_*.png`。

> v0.10.1 更新：有了窗口形态的左右侧边栏后，浮窗位置的「左侧 / 右侧」与之重复，已从设置界面和 `reposition` 分支移除；仅保留「居中 / 鼠标」两段（每段宽 64），旧配置 `panel_pos=2/3` 启动时退回居中。规格与当前验收见下方 v0.10.1 小节。

## 里程碑 v0.9.0 · 产品决策四项 ✅ 已完成（2026-12-27，见 Issue #14 / #15 / #16 / #17）

主题：把交接时留下的四项待产品决策落地。验收脚本 `tests/automation/test_v09_features.py`（41 项）；Rust 单元测试 12 项（`secure::tests` 4、`rules::tests` 6、`sensitive::tests` 2）；全量回归 269 项通过（旧 10 个脚本 228 项 + 新增 41 项），`python tools/contrast_audit.py --check` 37 组 0 失败。版本号升至 `0.9.0`。v0.9.0 截图见 `docs/screenshots/v09_*.png`。

### 14. 粘贴队列持久化（P2）✅ 已完成（见 Issue #14）

目标：粘贴队列跨重启保留，仍保持轻量、纯本地。

产品口径：采用**历史条目 id 引用语义**。`data/queue.json` 只保存有序 id 数组（如 `[idA,idB]`），不保存文本/图片内容；启动时按 id 从 `history.json` 重建队列，失效 id 自动过滤并归一化。删除历史条目、检索清理淘汰、阅后即焚、清空全部历史都会同步移出队列并落盘；「恢复默认设置」不清空队列（除非历史被默认上限清理）；撤销删除只恢复历史、不恢复队列。`queue.json` 通过临时文件写入后 rename，避免半截文件。

实现：`main.rs` 新增 `QUEUE_FILE="queue.json"`、`App::queue_load()` / `App::queue_save()`，在启动注册热键后加载；`queue_add_current`、`queue_paste_next`、`toggle_queue_entry`、`delete_id`、`cleanup_after_prune`、`clear_all_with_confirm` 等路径同步落盘。队列过滤视图与历史可见性保持一致。

验收：`test_v09_features.py` C 段覆盖首次入队落盘、`queue.json` 不含明文、FIFO 顺序、重启恢复、`Ctrl+Alt+V` 依次贴出并出队、队列清空写 `[]`、删除历史同步移出、清空全部历史同步清空；截图 `v09_queue_persisted.png` 显示重启后队列过滤视图仍有 2 条（队列序号 1/2）。注：测试机 `Ctrl+Alt+C` 被其他程序占用，自动化改用面板 `Ctrl+Q` 等价入队路径；该全局热键注册逻辑未改。

### 15. history.json 落盘加密（P2）✅ 已完成（见 Issue #15）

目标：避免本地磁盘上的 `history.json` 直接可读，同时不破坏「删除 data 目录即彻底清空」。

产品口径：**始终开启**（不新增设置开关）。整份 `history.json` 用 Windows DPAPI 加密，作用域为当前登录用户，附加固定 entropy `qingtie.history.v1`；文件格式为 8 字节魔数 `QTHISTE1` + `CryptProtectData` 密文。密钥由 Windows 用户凭据托管，不落盘、无需口令。读取旧版明文 JSON 兼容，`Store::configure()` 启动保存自动迁移为密文；DPAPI 失败时只保留旧文件，绝不回退写明文。内存中仍解密为明文，搜索/拼音与敏感识别行为不变；`data/images` 图片文件本身、`config.json`、`queue.json`（仅 id）未加密。

实现：新增 `src/secure.rs`（`MAGIC`、`encode_history` / `decode_history`，原生 FFI 链接 `crypt32` 的 `CryptProtectData` / `CryptUnprotectData`，`LocalFree` 释放；无新增 Cargo 依赖/feature）；`model.rs` 的 `Store::open` / `Store::save` 接入；自动化测试新增 `tests/automation/qt_history.py`（同 entropy 的 Python ctypes 解密辅助），旧脚本读取历史统一改走该 helper。

验收：Rust 单测 `secure::tests` 4 项通过（DPAPI 往返 + 魔数、旧明文直通、篡改密文失败、截断密文失败）；`test_v09_features.py` A 段 7 项通过（落盘魔数、密文无明文、DPAPI 解密成功、解密 JSON 合法、旧明文写入、重启自动迁移、迁移后内容保留）；恢复默认设置后历史仍为密文。限制已写入 README：同一 Windows 用户/进程仍可解密，防的是离线翻文件，不是同账号恶意程序。

### 16. 自定义自动规则（P2）✅ 已完成（见 Issue #16）

目标：在内置自动规则之外，允许用户维护关键词规则，补足轻量可扩展性。

产品口径：`Config.custom_rules: Vec<CustomRule>`（`keyword` / `tag` / `auto_pin` / `enabled`），上限 20 条、关键词 ≤64 字符、标签 ≤16 字符。仅作用于 text 条目；关键词大小写不敏感、忽略首尾空白子串匹配；内置规则先应用，自定义规则按列表顺序全部命中生效，标签去重，任意一条 `auto_pin` 即置顶；必须在 `auto_rules=true` 时生效；不提供正则/来源匹配/脚本/阅后即焚。设置 → 内容处理新增第 3 行「自定义规则（已保存 N 条）」+「管理…」按钮，打开独立自绘 `QingTieRules` 窗口（列表 5 行可滚动、关键词/标签原生 EDIT 子控件支持中文输入法、自动置顶/启用复选、新建/删除/保存修改/关闭，Enter 保存、Esc 关闭，20 条上限提示）；「恢复默认设置」清空 `custom_rules`。

实现：`model.rs` 新增 `CustomRule` / 常量 / 配置字段；`rules.rs::classify` 增加 `custom: &[CustomRule]` 匹配与 6 个单测；新增 `src/rulesdlg.rs`（`QingTieRules` 窗口、子类化输入框、`rulesdlg::open/hide`）；`main.rs` 增加规则窗口状态与关闭设置时隐藏；`settings.rs` 内容处理组增至 3 行（`group_content_h(1)=3*ROW_H+12+20+16=180`）、绘制与点击入口、更新隐私组脚注（已加密）。

验收：Rust 单测 `rules::tests` 6 项通过；`test_v09_features.py` B/D 段覆盖管理入口打开规则窗口、原生输入框 2 个、新增 2 条规则写入配置、修改停用/启用、关闭隐藏、命中多规则标签全部追加、自动置顶、不置顶分支、总开关关闭不应用/恢复开启、恢复默认清空 `custom_rules`；截图 `v09_rules_empty.png`、`v09_rules_two.png`、`v09_settings_custom_rules.png`。

### 17. 敏感识别语料库与误报指标（P2）✅ 已完成（见 Issue #17）

目标：给敏感识别正则建立可回归的合成语料与量化门槛，降低改正则时漏报/误报风险。

产品口径：全部使用合成样本（id 以 `syn-` 开头），不引入真实 PII；`tests/fixtures/sensitive_corpus.json` 共 43 条（23 正例、20 负例），覆盖手机号、身份证、银行卡、密钥、密码与常见负例。验收门槛：标签级召回率 ≥95%、负例误报率 ≤5%、正例完全匹配率 ≥90%，每类敏感信息至少 3 条正例；不新增按类型识别开关。另修复 `boundary_ok`：紧邻小数点的数字（如 `13800138000.50`）不再误报为手机号/证件号/卡号。

实现：`sensitive.rs` 新增 `#[cfg(test)]` 语料加载与指标断言测试、掩码保留周围文本测试；`boundary_ok` 增加小数点邻接判定；语料文件通过 `include_str!` 打进测试（不增加发布二进制内容）。

验收：`cargo test -- --nocapture` 中 `sensitive::tests` 2 项通过，输出 `cases=43 positives=23 negatives=20 recall=100.0% exact=100.0% fpr=0.0%`（满足 ≥95% / ≤5% / ≥90% 门槛）。

## 里程碑 v0.10.0 · 借鉴 CopyBox：窗口形态与富文本 ✅ 已完成（2026-12-27）

主题：参考开源项目 CopyBox（https://github.com/1Than499/CopyBox ，调研时最新 v5.2.1）的侧边栏形态与富文本能力，在保持轻贴「单文件、纯本地、离线」前提下落地。本轮只取这两项；CopyBox 的 OCR、常用短语、钉屏、局域网快传、主题材质未纳入。验收脚本 `tests/automation/test_v10_features.py`（46 项）；Rust 单元测试 14 项（v0.9 的 12 项 + 新增 `rich::tests` 2 项）；全量自动化回归 315 项通过（旧 11 个脚本 269 项 + 新增 46 项）；`python tools/contrast_audit.py --check` 37 组 0 失败。版本号升至 `0.10.0`。截图见 `docs/screenshots/v10_*.png`。

### 18. 窗口形态：浮窗 / 左侧边栏 / 右侧边栏 ✅ 已完成

目标：主面板除默认浮窗外，可选择贴屏幕左缘或右缘的全高侧边栏，鼠标贴边自动唤出、移开自动收起，可固定、可拖宽。

产品口径与实现：
- 配置：`Config` 新增 `window_mode`（0 浮窗默认 / 1 左侧边栏 / 2 右侧边栏，load 时越界归 0）与 `sidebar_w`（0 表示默认 360；load 时只接受 0 或 300..=560，否则归 0）。设置 → 通用新增「窗口形态」三分段（浮窗 / 左侧边栏 / 右侧边栏，每段宽 72），通用组由 6 行增至 7 行（`group_content_h(0)=7*ROW_H+16=324`，逻辑行序：快捷键 / 开机自启 / 暂停监听 / 快捷键方案 / 窗口形态 / 浮窗位置 / 列表分栏）；原「面板位置」改名「浮窗位置」。
- 几何：侧边栏贴当前显示器工作区左缘或右缘、占满工作区全高（高=工作区高），宽取 `config.sidebar_w` 或默认 360 并钳制在 300–min(560, 工作区宽-24)；固定单栏竖排（`grid_cols()` 返回 1，忽略 `panel_cols=2`）。`QINGTIE_FORCE_WORK_AREA` 可覆盖工作区用于验收（本机 1440×852 逻辑工作区下侧边栏为 360×852）。
- 唤出与收起：侧边栏模式启用 50ms 轮询定时器（`TIMER_EDGE`）。隐藏时鼠标进入所选屏幕边缘 6 逻辑像素热区并停留约 120ms → 呼出面板（`SW_SHOWNOACTIVATE`，不调用 `SetForegroundWindow`/`SetFocus`，不抢当前窗口输入焦点，可直接点击条目走原有直贴链路）；显示后鼠标进入过面板再离开超过约 320ms 自动收起；刚隐藏后需离开 24 逻辑像素热区才可再次自动唤出；菜单、设置、预览、规则窗口打开时不自动唤出或收起；固定状态仅禁止自动收起，失去激活不隐藏。
- 固定与拖宽：侧边栏 footer 只保留提示文字、「固定 / 已固定」按钮与「设置」按钮（隐藏「单栏/双栏」「扩展/标准」按钮与 Esc 键帽），提示文案为「Esc 关闭 · 鼠标移开自动收起」或“侧边栏已固定 · 点「已固定」取消”；固定状态为运行期字段 `sidebar_pinned`（不写 `Config`）；`WM_GETMINMAXINFO` 锁定工作区全高、宽度限制 300–560；`panel_resize_hit` 只允许拖内侧竖边（左栏右边 / 右栏左边）；`WM_EXITSIZEMOVE` 写回 `config.sidebar_w`，重启保持。右侧边栏的「设置 / 固定」按钮集中在左下角（`settings_btn_rect` / `pin_btn_rect` 按 `right_sidebar` 分支），避免屏幕右下角系统输入法浮条遮挡按钮；提示文字右对齐，可能仍被浮条局部覆盖。
- 恢复默认：`window_mode=0`、`sidebar_w=0`，并同步重置运行态与边缘定时器；切回浮窗后恢复浮窗形态原有的居中 / 鼠标呼出位置与单栏/双栏行为（v0.10.1 起浮窗位置不再包含左/右）。

验收：`test_v10_features.py` 中窗口形态相关断言全部通过——设置页三段点击切换写入 `window_mode`；左/右侧边栏几何（贴边、全高、单栏、默认 360）；鼠标贴边唤出且不抢前台焦点；点击首张卡片直贴回原目标窗口；鼠标移开自动收起；固定后移开不收起、取消固定恢复自动收起；拖内侧竖边从 360 调到 420 并写回 `config.sidebar_w`；重启后保持所选侧与宽度；切回浮窗后按 Alt+V 恢复居中 560 宽。截图 `docs/screenshots/v10_settings_window_mode_left.png`、`v10_sidebar_left.png`、`v10_sidebar_left_pinned.png`、`v10_sidebar_left_resized_420.png`、`v10_sidebar_right.png`、`v10_back_to_floating.png`。

### 19. 富文本格式：HTML Format / RTF 捕获、加密保存、原格式/纯文本粘贴 ✅ 已完成

目标：复制网页、文档、聊天消息里的富文本时保留格式，需要时一键切回纯文本。

产品口径与实现：
- 编解码：新增 `src/rich.rs`（不新增 Cargo 依赖），纯 Rust 实现 base64 编解码；`MAX_RICH_BYTES = 512 KiB`（HTML Format 与 RTF 各自上限，超限跳过该格式）；`rich::tests` 2 项单测（多长度往返 / 非法 base64 拒绝）。
- 捕获：`clipboard.rs` 的 `Clip::Text` 改为结构体变体 `{text, html, rtf}`；文本读取时在同一次剪贴板事务里依次读取 `CF_UNICODETEXT`、`HTML Format`、`Rich Text Format`，去掉尾部 NUL，超过 512 KiB 的跳过；文本始终保留作为回退。
- 存储：`Entry` 新增带 serde 默认值的 `rich_html`（base64）、`rich_rtf`（base64）、`rich_plain`（该条默认纯文本粘贴，默认 false）；`Store::add_text_with_rich`（旧 `add_text` 转调）；去重命中时若新内容不带富文本则保留旧条目富文本；`entry_size` 把 base64 计入容量上限；`Store::toggle_rich_plain(id)` 切换并落盘；预览编辑调用 `update_text` 后清空该条富文本；富文本随整份 `history.json` 一起走 DPAPI 加密，旧历史/旧配置可直接读取。
- 粘贴：`App::clipboard_put(&mut self, entry, force_plain: bool)`——仅当 `!force_plain && !entry.rich_plain && entry.has_rich()` 时走原格式：一次写入 `CF_UNICODETEXT` + `HTML Format` + `Rich Text Format`（均 NUL 结尾），目标程序支持哪种就用哪种；否则只写 `CF_UNICODETEXT`。`Shift+Enter` 始终强制纯文本；队列、仅复制、预览复制同样遵循条目自身状态。
- 切换与界面：富文本卡片的状态胶囊追加「原格式 / 纯文本」胶囊（排在置顶/敏感/队列之后），点击切换该条默认粘贴方式并刷新胶囊与底栏提示，同时把焦点还给搜索框（保证随后按 Enter 可用）；`ui::hit_rich_pill` 负责命中。

验收：`test_v10_features.py` 中富文本相关断言全部通过——捕获 HTML/RTF 并写入加密 `history.json`、base64 还原内容一致、胶囊点击在原格式/纯文本间切换并持久化、原格式粘贴后剪贴板同时含纯文本/HTML Format/RTF、切纯文本后仅写纯文本、`Shift+Enter` 强制纯文本、去重保留富文本、超过 512 KiB 的 HTML 被跳过；`cargo test` 14 项通过（含 `rich::tests` 2 项）。截图 `docs/screenshots/v10_rich_original_pill.png`、`v10_rich_plain_pill.png`。

## 里程碑 v0.10.1 · 设置精简：浮窗位置只留「居中 / 鼠标」 ✅ 已完成（2026-12-27）

主题：用户反馈 v0.10.0 新增左右侧边栏后，设置 → 通用 →「浮窗位置」里的「左侧 / 右侧」与之重复（截图绿框标出），要求移除。本轮只做这一项设置精简，保留「居中 / 鼠标」及全部窗口形态能力。

实现：
- `settings.rs`：`Layout.seg_pos` 由 `[RECT; 4]` 改为 `[RECT; 2]`，仍在通用组第 6 行（逻辑 `y=320`）；每段宽 52→64，与下方列表分栏两段同宽对齐（中心 `x=526/590`）；选项文案改为「居中 / 鼠标」，点击提示改为「浮窗位置已改为屏幕居中 / 鼠标指针位置」；通用组副标题「面板位置与分栏」同步改为「浮窗位置与分栏」。
- `main.rs`：`App::reposition` 删除原 `2|3` 左右贴边分支，仅保留 `0` 居中、`1` 鼠标指针；`set_panel_pos` 仅接受 0/1。左右贴边统一由 `window_mode=1/2` 的左侧/右侧边栏承担。
- `model.rs`：`panel_pos` 语义收敛为 0 居中 / 1 鼠标；`Config::load` 把旧配置 `panel_pos=2/3`（任意 >1）归 0，避免老用户升级后选中越界段；「恢复默认设置」仍清回 0。
- 文档与截图：README / ROADMAP / HANDOFF / ARCHITECTURE / TESTING / screenshots README 同步；重拍设置页相关截图（v08_hotkey_01/02/03/05、v08_cols_06、v08_pos_00/01/02/05、v10_settings_window_mode_left），删除已废弃 `v08_pos_03_left.png`、`v08_pos_04_right.png`，新增 `v08_pos_03_legacy_centered.png`。

验收：`test_position_v08.py` 更新后 13/13 通过（源码核对仅「居中 / 鼠标」两段；居中/鼠标坐标；设置页写入与切回；重启保持；恢复默认居中；旧配置 `panel_pos=3` 启动退回居中）；Rust 单测 14/14 通过；全量 12 个自动化脚本 315 项通过（主回归与预览脚本首轮各有一项粘贴焦点偶发抖动，单跑复验分别 14/14、9/9 通过）；`python tools/contrast_audit.py --check` 37 组 0 失败。版本 `0.10.0 → 0.10.1`；发布件 2,705,408 字节，SHA-256 `752ca4bd72c9f7422526657a2b25772250000707a7c477714b621583bf5b52f9`。

## 里程碑 v0.10.2 · 置顶图标改为常规图钉 ✅ 已完成（2026-12-28）

主题：用户反馈行内操作按钮的第一个「置顶」图标看着奇怪、不像常规置顶符号。原实现是「圆头 + 竖线 + 横杠」，视觉上容易看成女符号「♀」或棒棒糖；本轮只重绘该图标，不改置顶逻辑、按钮命中区与状态胶囊。

实现：
- `ui.rs::draw_action_icon` 分支 0 重绘为常规竖直图钉轮廓：**宽圆帽（7.2 逻辑宽、1.0 圆角）＋ 细颈（4.8 宽）＋ 宽底座（9.2 宽）＋ 底部针尖**，整体约 9.2×14.5 逻辑像素，1.5 逻辑像素描边，比例参照常见 Material push_pin 图钉符号。
- 行内操作按钮与条目右键菜单 `Icon::Pin` / 托盘菜单共用 `draw_action_icon`，两处图标同步更新；删除、预览（眼睛）、仅复制、置顶四个按钮的尺寸/间距/命中区保持原样。
- 文档与截图：`docs/screenshots/v102_hover_pin_icon.png` 新增（行内操作按钮悬停态）；`v07_menu_01_row_light.png` 重拍为 v0.10.2 图钉图标；README / ROADMAP / HANDOFF / TESTING / screenshots README 同步。

验收：代码变更仅 `ui.rs::draw_action_icon` 与版本号 `0.10.1 → 0.10.2`；Rust 单测 14/14 通过；全量 12 个自动化脚本 315 项一次性通过；`python tools/contrast_audit.py --check` 37 组 0 失败；放大截图核对新图钉轮廓清晰、与眼睛/复制/垃圾桶图标光学尺寸一致，行内悬停态与右键菜单首项均为新图钉。发布件 2,705,920 字节，SHA-256 `75fae80ef288ad4e8a26b12eca13d99e0220910b7e768933ebbcf1df0a879d3a`。

## 其它待产品决策（P2，未排期）

| 项 | 说明 | 决策点 |
| --- | --- | --- |
| 多显示器与 DPI 混合 | 当前按主屏 DPI 缩放 | 跨屏拖动时的重缩放策略 |
| CopyBox 其它能力 | OCR、常用短语、钉屏、局域网快传、主题材质等本轮未纳入 | 是否值得在轻量定位内引入 |

## 已完成（归档）

第一批 · v0.5.0：行内操作按钮（置顶/预览/仅复制/删除）、分类过滤分段（全部/文本/图片/文件/置顶/队列）、统一 36×36 类型图标列、状态胶囊化、元信息精简为来源·时间·字数、Tab/Shift+Tab/Home/End/PageUp/PageDown 导航、F1 搜索语法帮助、footer 设置入口、按内容识别源码片段（修复代码图标此前只按来源打标的问题）。

已取消（2026-12-23）：#10 无障碍暴露（屏幕阅读器适配）——产品决策不考虑视障用户，不做 MSAA/UIA 暴露，对应规格留档于上方第 9 项。

另有追加批次 · v0.8.0（已完成，2026-12-23）：#18 呼出快捷键三预设（Alt+V / Alt+Q / Win+V，Win+V 运行期 RegisterHotKey 接管系统剪贴板历史）；#19 面板单栏/双栏竖排切换（footer 按钮与设置分段、双栏网格命中/键盘导航/滚轮分页、最小宽 760、扩展视图 2 列）；#20 面板呼出位置四选项（居中 / 鼠标指针 / 左侧 / 右侧，随显示器工作区与目标窗口，配置持久化与恢复默认复位）。规格与验收见上方 v0.8.0 小节。

第二批 · v0.6.0（已完成）：#2 设置窗口可滚动与尺寸适配——高度按工作区收敛（默认 500×720，最小 420×360）、拖拽边缘调整大小并写入 `config.json` 记忆、内容区滚动（滚轮 / 自绘滚动条拖拽与轨道翻页 / PageUp·PageDown·Home·End·↑·↓）、底部操作条固定；`ui.rs` 新增可复用滚动条组件。#3 设置分组导航——五组（通用 / 内容处理 / 隐私 / 存储与清理 / 关于）各配标题与一句说明；宽窗口左侧栏（168px）窄于 600 自动换顶部标签；默认尺寸改为 660×540；`Tab`/`Shift+Tab`/`←`/`→` 循环切换并重置滚动，重开恢复上次分组；单页平铺彻底移除。#4 危险操作独立分区与恢复默认——存储与清理组内新增红色「危险操作」标题 + 独立 `theme.danger_bg` 卡片，收纳清空全部历史 / 恢复默认设置（按钮 `theme.danger_fill` 白字），与常规设置以 16px 留白和组标题分隔；「恢复默认设置」经二次确认后 `Config::default()` 全字段重置（热键、历史上限、保留、容量、自动规则、链接净化、遮罩、敏感自动清除、窗口尺寸记忆）并即时生效（热键立即换回默认 Alt+V、历史按默认上限清理但不为恢复默认而清空、不改开机自启），取消无副作用；清空全部历史同样二次确认。#5 设置语义统一——保留即时生效模型，底部按钮「完成」改为「关闭」，默认底栏提示改为「更改即时生效并保存在本机 · v{版本}」，README 与设置内文案用词一致。#6 面板可调整宽高与扩展视图——面板支持拖拽四边/四角缩放（最小 460×220，宽上限 1100，高上限随工作区），`WM_GETMINMAXINFO` 约束与 `WM_NCHITTEST`/`WM_SETCURSOR` 边缘缩放；可见行数改由高度推导（`ui::rows_for_height`，`DEFAULT_ROWS=7`、`MAX_ROWS=30`），空态保持紧凑高度；`Config` 新增 `panel_w`/`panel_h`/`panel_ext`（带默认值与合法性校验），`WM_EXITSIZEMOVE` 写入记忆、下次呼出恢复，「恢复默认设置」清空；右下角新增「扩展 / 标准」按钮，扩展视图默认 920 宽、最多 20 行（实际行数受工作区高度收敛）；滚动与选中在缩放后自动钳制，行内按钮与命中按新宽度重排。#7 预览窗口高度自适应与文案统一——`preview::desired_height` 按文本行数（`estimate_lines`，中文字符按 2 单位折算）、文件项数、图片原图尺寸推导高度并钳制在 240–560（`MIN_H=240`、`WIN_H=560`、`CHROME_H=118`）；按钮与提示统一为「仅复制」「复制并粘贴」，「复制并粘贴」按钮宽 96，提示文案按文本/文件/图片分别说明；图片小于内容区不放大、编辑后不点按钮不写回保持既有行为。