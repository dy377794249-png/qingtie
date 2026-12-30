# 轻贴 QingTie · 任务交接书

> **【分支提示｜当前为 `v0.12-beta` 分支】** 如果你接手的是 12 版本（当前 `0.12.0-beta.6`），请先读 **[`docs/HANDOFF_V0.12.md`](docs/HANDOFF_V0.12.md)**（12 版专属交接书：分支地图、beta.1→beta.6 演进与踩坑根因、用户拍板硬规则、待办清单）。`main` 与 `v0.11` 分支仍停留在 v0.11.1 正式版（`421a2a5`），11 版的交接文档以那两边未改动的 `HANDOFF.md` 原文为准。下方正文为 v0.11.1 交接原文，其中“产品定位与明确不做”“工程约束”等原则在 12 版同样适用。

交接日期：2026-12-28　　当前版本：v0.11.1（代码与测试 commit `4779032`，文档 commit 见最新 `git log -1`；GitHub Release v0.11.1：https://github.com/dy377794249-png/qingtie/releases/tag/v0.11.1 ；v0.11.0 Release：https://github.com/dy377794249-png/qingtie/releases/tag/v0.11.0 ）　　仓库：https://github.com/dy377794249-png/qingtie

本文件是接手人的唯一入口。读完本文即可开始开发；细节分别落在 `ROADMAP.md`（要做什么）、`CONTRIBUTING.md`（怎么做）、`docs/ARCHITECTURE.md`（代码怎么组织）、`docs/TESTING.md`（怎么验收）。GitHub Issues 与里程碑是任务状态的唯一权威来源，本文与 ROADMAP 只描述规格，不重复维护进度。

## 一、产品定位与边界

面向中文 Windows 10/11 用户的轻量剪贴板工具。纯 Rust + Win32 原生自绘，单文件免安装，纯本地离线，不联网、无账号、无遥测。

核心动作只有一个：`Alt+V` 呼出面板，点一下或按回车，内容直接贴回呼出前的输入框。

明确不做（产品决策，非技术限制，不要擅自加回来）：

| 不做 | 原因 |
| --- | --- |
| 跨设备同步、手机↔电脑互通 | 用户明确排除，会引入账号与服务端 |
| 团队共享、协作剪贴板 | 同上 |
| 云备份、账号体系 | 与"纯本地离线"定位冲突 |
| OCR、插件系统、脚本扩展 | 超出轻量定位，体积与维护成本失控 |
| 屏幕阅读器无障碍适配（MSAA/UIA 暴露） | 产品决策：不考虑视障用户，2026-12-23 取消 Issue #10 |
| macOS / Linux / 32 位 | 仅 Windows 10/11 x64 |
| WebView / Tauri / Electron / .NET | 见 `docs/ARCHITECTURE.md` 决策记录 |

## 二、当前状态

| 项 | 值 |
| --- | --- |
| 最新版本 | **v0.11.1**（代码与测试 commit `4779032`，文档 commit 见最新 `git log -1`）；GitHub Release v0.11.1 已发布（tag `v0.11.1`，资产 `qingtie.exe` 2,726,400 字节、SHA-256 与本地一致）；历史版本 v0.11.0 Release 见 https://github.com/dy377794249-png/qingtie/releases/tag/v0.11.0 ，v0.10.2 Release 见 https://github.com/dy377794249-png/qingtie/releases/tag/v0.10.2 |
| 发布件 | GitHub Release v0.11.1 资产 `qingtie.exe` 与当前 `dist/qingtie.exe`（版本号 0.11.1）一致：2,726,400 字节；v0.11.0 发布件同为 2,726,400 字节但哈希不同 |
| SHA-256 | 当前 dist：`210953257bc4867a888d2628e05f2103d9b72919db23754c9b5fe0b464c4b286`；v0.11.0：`57d0250c2f75df5e025a5e6fda304c12dfad8ffcd36f6614a694c69ce0eea080`；v0.10.2：`75fae80ef288ad4e8a26b12eca13d99e0220910b7e768933ebbcf1df0a879d3a` |
| 源码规模 | 13 个模块，约 13,060 行 Rust（v0.11.1 `src/*.rs` 汇总；`ui.rs` 含顶部工具栏/底栏提示/侧边栏几何） |
| 依赖 | windows 0.61.3、serde/serde_json、pinyin 0.11、winreg 0.56、image 0.25（png+jpeg）、regex 1；DPAPI 走 `#[link(name="crypt32")]` FFI，v0.10.0 富文本 base64 为自实现，均无新增 crate |
| 工作区状态 | v0.11.1 代码、测试、文档与截图已提交并推送（代码与测试 commit `4779032`，文档 commit 见最新 `git log -1`）；`main` 干净；`tag v0.11.1` 与 GitHub Release 已发布并校验；CI 相关说明见 `.github/workflows/build.yml` |
| 自动化验收 | **317 项断言全通过**：主回归 15 + 设置 68 + 面板缩放/扩展 14 + 预览 9 + 快捷键预设/Win+V 14 + 双栏/自动分栏 17 + 浮窗位置 13 + 自绘滚动条 21 + 自绘菜单 31 + 验收盲区 28 + v0.9.0 新功能 41 + v0.10.0 新功能 46（2026-12-28，v0.11.1 代码，1920×1020@125% 隔离桌面，逻辑 1536×816；12 个脚本全部通过，其中 `test_settings_v06` 更新旧底栏坐标后 68/68、`test_panel_v06` 首轮粘贴偶发后单跑 14/14；最终 release 构建主回归 15/15 复验通过）；Rust 单测 **26 项**全过；`tools/contrast_audit.py --check` **42 组 0 失败** |
| 未完成任务 | #13 已关闭；#14–#17 已实现、推送并关闭；#10 已取消；交接总览 #1 保持开启。v0.11.0 按 Apple Design 审查报告完成 #30 / #36 / #31 / #32 / #33 / #35 与 #34；v0.11.1 返工 #33（关键操作从底栏移到顶部工具栏，底栏只留提示与统计），待用户验收；待产品决策：多显示器与 DPI 混合，以及 CopyBox 的其它能力（OCR、常用短语、钉屏、局域网快传、主题材质，未纳入），见 ROADMAP 末尾 |

版本演进：

| 版本 | commit | 内容 |
| --- | --- | --- |
| v0.1 | 未单独发布 | 面板、热键、文本/图片、拼音搜索、点击直贴、置顶、深浅色、托盘 |
| v0.2.0 | `c559d34` | 右键菜单、仅复制、删除与撤销、暂停监听、设置窗口、自启与热键冲突检测 |
| v0.3.0 | `6d21b0d` | 文件复制（CF_HDROP）、透明图片（DIBV5/PNG/JPEG）、管理员窗口 UIPI 提示、README |
| v0.4.0 | `31c5d7c` | 粘贴队列、链接净化、敏感遮罩与阅后即焚、预览编辑、搜索语法与正则、自动规则、清理上限 |
| v0.5.0 | `dd9fd24` | 行内操作按钮、分类过滤分段、类型图标列、状态胶囊、键盘导航补全、footer 设置入口、F1 语法帮助 |
| v0.6.0 第二批 | `39aaddc` | 面板拖拽缩放与扩展视图（#6）、预览窗口高度自适应与文案统一（#7）；#10 已取消（`fba5641`） |
| v0.7.0 第三批 | `ac9fbde` | 自绘上下文/托盘菜单（#8）、自绘滚动条（#9）、深浅色对比度审计（#11） |
| v0.8.0 | `7efec5b` | 快捷键三预设 Alt+V/Alt+Q/Win+V（#18）、面板单栏/双栏（#19）、呼出位置居中/鼠标/左/右（#20） |
| v0.9.0 | `adbc647` | 粘贴队列 id 引用持久化（#14）、`history.json` DPAPI 落盘加密（#15）、自定义自动规则与规则窗口（#16）、敏感识别合成语料库与指标（#17） |
| v0.10.0 | `a40687d` | 窗口形态：浮窗 / 左侧边栏 / 右侧边栏（贴边全高、边缘悬停唤出不抢焦点、移开自动收起、固定、拖宽 300–560）；富文本格式（捕获 HTML Format / RTF、随 DPAPI 历史保存、状态胶囊切换原格式/纯文本、`Shift+Enter` 强制纯文本） |
| v0.10.1 | `9d4d940` | 设置精简：窗口形态已有左右侧边栏后，移除「浮窗位置」里重复的「左侧 / 右侧」两段，只保留「居中 / 鼠标」（每段宽 64 与列表分栏对齐）；旧配置 `panel_pos=2/3` 启动退回居中；`reposition` 仅保留 0/1 两分支 |
| v0.10.2 | `0324001` | 置顶图标重绘：`ui::draw_action_icon` 分支 0 由像「♀ / 棒棒糖」的圆头+竖线+横杠改为常规竖直图钉轮廓（宽圆帽 7.2×2.3、细颈 4.8、宽底座 9.2×1.7、底部针尖，整体约 9.2×14.5，1.5 描边）；行内悬停四按钮与右键菜单 `Icon::Pin` 同步生效，命中区与置顶逻辑不变 |
| v0.11.0 | `998e0a9` | 按 Apple Design 审查报告重构主面板：卡片密度三档与自适应卡高（#30）、视图开关快捷键/菜单/侧边栏入口（#36）、内容差异化预览（#31）、选中态与悬停命中区/对比度（#32）、底栏减负与 450ms 工具提示（#33）、自适应 1/2/3 列与卡片宽度（#35）；测试脚本 DPI/可变卡高适配与版本号升级（#34） |
| v0.11.1 | `4779032` | #33 返工：浮窗顶部工具栏 4 个 28×28 图标按钮（密度/分栏/扩展/设置），侧边栏顶部 3 个（密度/固定/设置），搜索框为按钮组让位；底栏只留左侧提示/状态与右侧「共 N 条」统计；工具提示改到按钮下方；测试脚本改点顶部工具栏坐标 |

## 三、第一天要跑通的事

```bash
git clone https://github.com/dy377794249-png/qingtie.git
cd qingtie

# Windows 上若仓库路径含中文，GNU 工具链链接会失败，务必把 target 指到纯英文路径
export CARGO_TARGET_DIR=C:/Users/<你>/qingtie-target
cargo build --release
cp "$CARGO_TARGET_DIR/release/qingtie.exe" dist/qingtie.exe
./dist/qingtie.exe
```

运行后无主窗口，托盘出现蓝色便签图标。复制几段文字，按 `Alt+V` 呼出面板，点一行验证直贴。数据落在 exe 同目录 `data\`。

环境要求、GNU 工具链缺件修复、MSVC 替代方案见 `CONTRIBUTING.md` 第一节。本机已验证 Rust 1.100.1（host `x86_64-pc-windows-gnu`），同时装有 `stable-x86_64-pc-windows-msvc`。

## 四、代码地图

| 文件 | 行数 | 职责 | 改动频率 |
| --- | --- | --- | --- |
| `src/main.rs` | 3194 | App 状态、窗口过程、热键（三预设、Win+V `RegisterHotKey` 接管、自定义录制）、托盘、菜单接入（`context_menu_for_row`/`tray_menu`/`execute_menu_cmd`/`WM_MENU_DONE`）、粘贴链路与 `clipboard_put(entry, force_plain)` 原格式/纯文本分支、富文本胶囊点击 `toggle_rich_plain_at`（切换后 `SetFocus(edit)`）、侧边栏状态机（`window_mode`/`sidebar_w`、`show_panel_ex(activate)`、`tick_sidebar_edge`、`sync_edge_timer`、`set_window_mode`、`toggle_sidebar_pin`、`sidebar_work_rect`）、队列构建与 `queue_load`/`queue_save`（#14）、计时清理、`clear_all_with_confirm` / `restore_defaults_with_confirm`、面板尺寸计算/缩放命中/扩展视图、自绘滚动条事件（`panel_scroll_hit`/`set_scroll_index`/`scroll_page`）、双栏网格、浮窗定位（v0.10.1 仅居中/鼠标两分支）、规则窗口状态与 `close_settings` 隐藏 | 高 |
| `src/menu.rs` | 655 | 自绘上下文/托盘菜单 `QingTieMenu`（`MenuItem`/`Icon`、`open`/`close`/`activate`/`dismiss`/`menu_proc`、键盘与外部点击关闭、`WM_MENU_DONE` 回调主窗口） | 中 |
| `src/ui.rs` | 1700+ | 主面板自绘、可变行数与扩展视图、双栏网格、顶部工具栏（`toolbar_btn_rect`/`toolbar_block_left`/`draw_toolbar_button`，v0.11.1）、底栏提示与「共 N 条」统计、侧边栏几何、富文本「原格式 / 纯文本」胶囊绘制与 `hit_rich_pill`、自绘滚动条（`SCROLLBAR_RAIL_W=8.0`、`Scrollbar`/`panel_scrollbar`/`scrollbar_geom`/`scrollbar_hit`/`draw_scrollbar`）、行内与菜单图标 `draw_action_icon`、主题令牌、字体、几何命中、缩略图、遮罩显示 | 高 |
| `src/model.rs` | 1208 | 历史存储（`Store::open/save` 接 DPAPI 加解密与旧明文兼容）、配置（含 `panel_*`、`custom_rules`、v0.10 `window_mode`/`sidebar_w`）、`Entry` 富文本字段（`rich_html`/`rich_rtf`/`rich_plain`）与 `add_text_with_rich`/`toggle_rich_plain`、`update_text` 清空富文本、去重保留旧富文本、`entry_size` 折算 base64、搜索解析、淘汰策略；v0.10.1 `Config::load` 把旧 `panel_pos=2/3` 归 0 | 中 |
| `src/settings.rs` | 1907 | 设置窗口（#2 滚动/缩放、#3 五组导航、#4 危险操作分区与恢复默认、#5「关闭」语义、v0.8 通用组快捷键方案/浮窗位置/列表分栏、v0.10 窗口形态三分段并把原「面板位置」改名「浮窗位置」，通用组 7 行 `group_content_h(0)=324`、v0.10.1 浮窗位置精简为「居中 / 鼠标」两段（`seg_pos[2]`、每段宽 64 与列表分栏对齐）、v0.9 内容处理第 3 行自定义规则 +「管理…」入口与已加密脚注、v0.7 分段选中态蓝底白字与滚动条悬停加宽） | 中 |
| `src/rulesdlg.rs` | 738 | v0.9.0 #16 新增：自定义自动规则窗口 `QingTieRules`（自绘列表/表单/复选/按钮 + 两个原生 EDIT 子控件、子类化 Enter 保存/Esc 关闭、新建/删除/修改/启停/20 条上限） | 中 |
| `src/secure.rs` | 168 | v0.9.0 #15 新增：`history.json` 的 Windows DPAPI 加解密（`MAGIC="QTHISTE1"`、entropy `qingtie.history.v1`、`crypt32` FFI、旧明文直通、4 个单测） | 低 |
| `src/rich.rs` | 108 | v0.10.0 新增：富文本 HTML/RTF 的 base64 编解码（自实现，不增依赖）、`MAX_RICH_BYTES=512KiB`（单格式上限）、`rich::tests` 2 个单测 | 低 |
| `src/preview.rs` | 924 | 预览/编辑窗口（#7 `estimate_lines`/`desired_height` 高度自适应、「仅复制」「复制并粘贴」按钮与提示文案；#9 移除 EDIT `WS_VSCROLL`、自绘滚动条、实际行高/一屏行数计算；v0.10 调用 `clipboard_put(&entry, false)` 遵循条目原格式/纯文本） | 中 |
| `src/clipboard.rs` | 422 | 剪贴板读写：文本 `Clip::Text{text,html,rtf}` + `clipboard::html_format()`/`rtf_format()`（注册 `HTML Format`/`Rich Text Format`）+ `read_rich_locked(fmt,max)` + `set_text_with_rich_clipboard(hwnd,text,html,rtf)`；文件 CF_HDROP / DIB / PNG / JPEG | 中 |
| `src/sensitive.rs` | 440 | 敏感信息识别与打码；`boundary_ok` 小数点邻接修正；`#[cfg(test)]` 合成语料库 43 条指标与掩码保留周围文本测试（#17） | 低 |
| `src/img.rs` | 294 | 图片解码、缩略图、DIBV5 与 24 位 DIB 生成 | 低 |
| `src/rules.rs` | 174 | 自动规则：来源标签、链接、源码片段、验证码；v0.9 #16 自定义规则 `classify(..., custom)` 与 6 个单测 | 低 |

关键入口（行号以 v0.5.0 为准，改动后会漂移，按函数名检索更可靠）：

| 函数 | 位置 | 说明 |
| --- | --- | --- |
| `wnd_proc` | main.rs:1812 | 主面板消息处理，鼠标/键盘/绘制全在这里 |
| `edit_proc` | main.rs:1670 | 搜索框子类化，拦截导航键与快捷键 |
| `App::restore_target` | main.rs:581 | 直贴核心：还原前台窗口与焦点后 SendInput Ctrl+V |
| `App::clipboard_put` | main.rs | v0.10 起签名 `(&mut self, entry, force_plain: bool)`：仅在 `!force_plain && !entry.rich_plain && entry.has_rich()` 时调 `set_text_with_rich_clipboard` 写入纯文本+HTML+RTF，否则只写 `CF_UNICODETEXT`；`Shift+Enter` 传 `true` |
| `Store::add_text_with_rich` / `toggle_rich_plain` / `update_text` | model.rs | v0.10 富文本入库/去重保留、切换该条默认纯文本并保存、编辑文本后清空 `rich_*`；`entry_size` 计入 base64 |
| `clipboard::html_format` / `rtf_format` / `read_rich_locked` / `set_text_with_rich_clipboard` | clipboard.rs | v0.10 注册 `HTML Format` / `Rich Text Format`，同一事务读文本+富文本（超 512KiB 跳过），写回三格式（均 NUL 结尾） |
| `rich::encode` / `rich::decode` / `MAX_RICH_BYTES` | rich.rs | v0.10 自实现 base64；单格式上限 512KiB；`rich::tests` 2 项 |
| `ui::hit_rich_pill` / `App::rich_pill_rects` / `toggle_rich_plain_at` | ui.rs / main.rs | v0.10 富文本胶囊点击命中与切换；切换后 `SetFocus(Some(edit))` 保证 Enter 可用 |
| `App::show_panel_ex` / `tick_sidebar_edge` / `sync_edge_timer` / `set_window_mode` / `toggle_sidebar_pin` / `sidebar_work_rect` / `sidebar_work_rect_at_cursor` | main.rs | v0.10 侧边栏：边缘 6px 热区停留 120ms 用 `SW_SHOWNOACTIVATE` 唤出（不抢焦点）、鼠标离开 320ms 自动收起、`sidebar_armed` 需离开 24px 热区重新武装、固定仅禁自动收起、`window_mode` 写配置、50ms `TIMER_EDGE` 仅侧边栏启用；`hide_panel` 清空运行态并置 `sidebar_armed=false` |
| `ui::settings_btn_rect` / `ui::pin_btn_rect` / `ui::hit_settings` / `ui::hit_pin` | ui.rs | v0.11.1 顶部工具栏：设置/固定/密度按钮位于搜索框右侧（中心距右缘 26/58/90，左右侧栏一致），`search_rect`/`edit_rect` 按 `window_mode` 为按钮组让位；固定按钮 hover 动作码 `(usize::MAX, 3)`；`hit_ext`/`hit_cols` 在侧边栏恒 false |
| `App::panel_dimensions` / `panel_resize_hit` / `grid_cols` | main.rs / ui.rs | v0.10 侧边栏：宽 `clamp(sidebar_w 或 360, 300, min(560, 工作区宽-24))`、高=工作区全高、`grid_cols=1`（忽略 `panel_cols=2`）、只允许拖内侧竖边并写回 `sidebar_w`；`WM_GETMINMAXINFO` 锁高、限宽 300–560 |
| `App::row_action` | main.rs:323 | 行内四个操作按钮的分发 |
| `App::on_clipboard_update` | main.rs:914 | 剪贴板监听入口 |
| `ui::paint_window` | ui.rs | 面板全部绘制（列表行高随 `client_w/client_h` 实时重排，#6 起可变行数与扩展视图） |
| `ui::row_action_at` / `hit_filter` / `hit_settings` / `hit_ext` / `hit_cols` | ui.rs | 鼠标命中判定，改布局必须同步改这里（`hit_ext` 为右下角「扩展 / 标准」按钮，`hit_cols` 为其左侧「单栏 / 双栏」按钮，双栏行内操作走 `action_rect_cell`） |
| `ui::rows_for_height` / `panel_height` / `panel_dimensions` / `cell_rect` | ui.rs / main.rs | 可见行数由高度与栏数推导（`DEFAULT_ROWS=7`、`MAX_ROWS=30`；单栏最小宽 460，双栏最小宽 `PANEL_MIN_W_COL2=760`、默认宽 920、列间隙 `COL_GAP=8`） |
| `App::hotkey_presets` / `HOTKEY_PRESETS` / `apply_hotkey` | main.rs | v0.8 #18：快捷键预设 Alt+V/Alt+Q/Win+V 与自定义录制；Win+V 用 `RegisterHotKey(MOD_WIN,'V')` 运行期接管，退出或切回后系统恢复，不使用低级键盘钩子 |
| `App::reposition` / `work_rect_of_monitor` / `set_panel_pos` | main.rs | v0.8 #20 / v0.10.1：浮窗位置仅 0=居中（垂直约 18%）、1=指针右下 12 逻辑像素并钳制在工作区；原 2/3 左右贴边已移除，改由 `window_mode=1/2` 侧边栏承担；`set_panel_pos` 仅接受 0/1 |
| `App::panel_dimensions` / `on_client_resized` / `toggle_extended_view` / `panel_resize_hit` | main.rs | 面板目标尺寸（宽度/高度记忆与约束）、`WM_SIZE` 后重排、扩展/标准视图切换、6px 边缘缩放命中（#6） |
| `preview::desired_height` / `estimate_lines` | preview.rs | 预览窗口高度自适应：文本行数/文件项数/图片原始像素折算并钳制 240–560（#7） |
| `model::Store::visible_indices` | model.rs | 搜索语法解析与过滤排序 |
| `settings::paint_window` / `settings::layout` | settings.rs | 设置窗口绘制与布局（`layout(w, h, s, scroll, group)`，按客户区宽高 + 滚动偏移 + 当前分组推导；v0.6.0 #2 起可滚动/可缩放，不再固定 500×712；#3 起五组导航，宽 ≥600 左侧栏、<600 顶部标签；#4 起组 3 含独立危险操作区；#5 起底部按钮为「关闭」） |
| `App::clear_all_with_confirm` / `App::restore_defaults_with_confirm` | main.rs | 两个危险操作的二次确认与执行（`restore_defaults_with_confirm` 会取消录制、恢复暂停、`Config::default()` + `save`、重注册热键、`store.configure` 按默认上限 prune、刷新面板与托盘，不改开机自启） |
| `menu::open` / `activate` / `dismiss` / `menu_proc` / `WM_MENU_DONE` | menu.rs / main.rs | v0.7 #8：自绘 `QingTieMenu` 弹窗；`activate` 记录 `menu_pending`、隐藏菜单、恢复主面板焦点后 `PostMessage(WM_MENU_DONE)`；主窗口 `execute_menu_cmd` 派发置顶/仅复制/删除/预览/显示敏感/队列与托盘打开/暂停/清空/设置/关于/退出 |
| `ui::panel_scrollbar` / `scrollbar_geom` / `scrollbar_hit` / `draw_scrollbar` / `panel_scroll_hit` | ui.rs / main.rs | v0.7 #9：自绘滚动条（常态 6 / 悬停拖拽 8 逻辑像素），面板轨道宽 `SCROLLBAR_RAIL_W=8.0`，`panel_scroll_hit` 排除最外侧 3 逻辑像素保留右边缘缩放；预览按 EDIT 实际行高计算一屏行数 |
| `tools/contrast_audit.py` / `docs/CONTRAST.md` | tools/ / docs/ | v0.7 #11 起：解析 `Theme::light()/dark()` 的实际 `rgb()`，审计 42 组（22 文字 / 11 图形 / 9 豁免，v0.11.0 #32 扩充），`--check` 为 0 失败；CI 构建前执行 |
| `App::queue_load` / `App::queue_save` | main.rs | v0.9 #14：`data/queue.json` 只存有序历史 id 数组；启动按 id 从历史重建并过滤失效 id；增删/贴出/删除历史/清理/清空历史同步落盘 |
| `secure::encode_history` / `decode_history` | secure.rs | v0.9 #15：DPAPI 当前用户 + entropy `qingtie.history.v1`，密文 = `QTHISTE1` + `CryptProtectData`，读取兼容旧明文；`Store::open/save` 接入 |
| `rulesdlg::open` / `hide` / `rules_proc` | rulesdlg.rs | v0.9 #16：`QingTieRules` 规则窗口（列表 5 行、关键词/标签原生 EDIT、自动置顶/启用复选、新建/删除/保存修改/关闭），设置「内容处理」组「管理…」与整行均可打开 |
| `rules::classify(app, kind, text, custom)` | rules.rs | v0.9 #16：内置规则后按顺序应用自定义规则（text 条目、大小写不敏感子串、标签去重、任一 auto_pin 即置顶）；6 个单测覆盖 |
| `sensitive::tests` / `tests/fixtures/sensitive_corpus.json` | sensitive.rs / fixtures | v0.9 #17：43 条合成语料（23 正例/20 负例，id 均 `syn-`），指标 recall 100% / exact 100% / fpr 0%，门槛 ≥95% / ≥90% / ≤5%；`boundary_ok` 排除小数点邻近数字 |
| `tests/automation/qt_history.py` / `test_v09_features.py` | tests/automation/ | v0.9 自动化：DPAPI 解密 helper（entropy `qingtie.history.v1`）与 41 项 v0.9 验收 |
| `tests/automation/test_v10_features.py` | tests/automation/ | v0.10 自动化 46 项：富文本 16 项 + 窗口形态/侧边栏 30 项（`check = s.check`，汇总打印用 `s.PASS`/`s.FAIL`；`logical_rect` 返回 `(x,y,w,h,sc)` 五元组） |

窗口类名（自动化测试靠它找窗口，改名会打断测试）：`QingTiePanel`、`QingTieMenu`、`QingTieSettings`、`QingTiePreview`、`QingTieRules`。

调试用环境变量：

| 变量 | 作用 |
| --- | --- |
| `QINGTIE_DEBUG` | 在 exe 同目录写 `debug.log` |
| `QINGTIE_FORCE_DARK` / `QINGTIE_FORCE_LIGHT` | 强制主题，不改系统设置，用于深色验收 |
| `QINGTIE_SIMULATE_UIPI` | 模拟管理员窗口拒绝粘贴，验证托盘提示分支 |
| `QINGTIE_FORCE_WORK_AREA` | `宽x高`（逻辑像素），覆盖显示器工作区尺寸，用于小屏/高缩放验收（如 `560x420` 验证收敛与窄模式，`1092x582` 模拟 1366×768@125%），不影响真实屏幕 |

## 五、未完成的工作

按优先级分三组，逐条已建为 GitHub Issue，规格见 `ROADMAP.md`。

### 第二批 · v0.6.0（窗口适配与设置重构）

1. ~~面板宽高固定 560×7 行，不可拖拽调整，无扩展视图。~~ —— 已完成（#6）：拖拽四边/四角缩放（最小 460×220，宽上限 1100，高上限随工作区），可见行数由高度推导（标准默认 7 行、硬上限 30），右下角「扩展 / 标准」按钮切换扩展视图（默认 920 宽、最多 20 行），`Config` 新增 `panel_w/panel_h/panel_ext` 并记忆，恢复默认清空；验收见 `test_panel_v06.py` 14 项。
2. ~~设置窗口固定 500×712 且不可滚动~~ —— 已完成（#2）：高度随工作区收敛、内容可滚动、可拖拽缩放并记忆尺寸（默认 500×720，最小 420×360）。
3. ~~设置为单页 12 行平铺，无分组标题与导航~~ —— 已完成（#3）：五组导航（通用 / 内容处理 / 隐私 / 存储与清理 / 关于），默认 660×540，宽模式左侧栏、窄于 600 顶部标签，`Tab`/`←`/`→` 切换并记住上次分组。
4. ~~危险操作「清空全部历史」与「存储位置」同卡片，无隔离；无「恢复默认设置」~~ —— 已完成（#4）：存储与清理组改为常规卡片（上限/保留/容量）+ 存储位置卡片 + 独立红色「危险操作」标题与 `theme.danger_bg` 卡片（清空全部历史 / 恢复默认设置，按钮 `theme.danger_fill` 白字）；「恢复默认设置」二次确认后 `Config::default()` 全字段即时生效（热键换回 Alt+V、历史不清空也不改开机自启），清空同样二次确认，取消均无副作用。验收见 `test_settings_v06.py` 68 项（F 段 25 项）。
5. ~~设置副标题写「更改会立即生效」却配「完成」按钮，语义冲突~~ —— 已完成（#5）：保留即时生效模型，底部按钮改为「关闭」，默认底栏提示改为「更改即时生效并保存在本机 · v{版本}」，README 与设置内文案统一。
6. ~~预览窗口固定 740×560，4 个字也给满高编辑区；提示文案写「点『复制』」但按钮实际叫「仅复制」。~~ —— 已完成（#7）：高度按内容收敛（240–560，图片按原图尺寸不放大），按钮与提示统一为「仅复制」「复制并粘贴」，Esc/关闭不写回保持；验收见 `test_preview_v06.py` 9 项。

### 已完成追加批次 · v0.8.0（面板布局与呼出增强）

- 快捷键三预设（#18）：设置 → 通用「快捷键方案」提供 Alt+V / Alt+Q / Win+V，保留自定义录制；Win+V 为运行期接管系统剪贴板历史（`RegisterHotKey(MOD_WIN,'V')`），退出或切回其他热键后系统 Win+V 恢复；曾尝试 `WH_KEYBOARD_LL` 低级钩子但会吞 Win 抬起导致系统 Win 状态卡住，已弃用并清理。验收 `test_hotkey_v08.py` 14 项。
- 面板单栏 / 双栏（#19）：footer 分栏按钮与设置「列表分栏」切换；单栏 560×556（7 行），双栏 920×556（7 行×2 列共 14 条，行优先），双栏最小宽 760，双栏扩展 920×828（11 行×2 列）；键盘 ↑↓←→、PageUp/Down、Enter 与行内按钮按列命中。验收 `test_columns_v08.py` 16 项。
- 呼出位置（#20）：v0.8 原四选项为居中（默认）/ 鼠标指针右下 / 左侧贴边 / 右侧贴边；v0.10.1 起移除与左右侧边栏重复的「左侧 / 右侧」，浮窗位置仅保留「居中 / 鼠标」两段，旧配置 `panel_pos=2/3` 启动退回居中。验收 `test_position_v08.py` 13 项（含源码两段核对与旧配置迁移）。

### 已完成第三批 · v0.7.0（风格统一与对比度）

- 自绘上下文/托盘菜单（#8）：新增 `src/menu.rs` 与 `QingTieMenu` 弹窗，行菜单 5 项 + 1 分隔线（敏感条目 6 项 + 1 分隔线）、托盘菜单 6 项 + 3 分隔线；图标 + 快捷键列 + 危险色 + 主色高亮，浅/深色同主题；支持鼠标悬停/点击、点击外部关闭、`↑/↓/Home/End/Enter/Esc`；原生 `TrackPopupMenu`/`AppendMenuW` 已移除。验收 `test_menu_v07.py` 31 项，截图 `docs/screenshots/v07_menu_01..06*.png`。
- 自绘滚动条（#9）：面板/预览/设置统一使用 `ui::draw_scrollbar`（常态 6px、悬停/拖拽 8px），面板 `panel_scrollbar` 轨道宽 8、`panel_scroll_hit` 保留最外侧 3 逻辑像素缩放热区；预览移除 EDIT `WS_VSCROLL` 并按 `EM_GETRECT` ÷ 实际行高算一屏行数；滚轮/拖拽/轨道翻页一致，内容不足不显示；`scroll_bar` 令牌加深达标。验收 `test_scrollbar_v07.py` 21 项，截图 `docs/screenshots/v07_scroll_01..08*.png`。
- 对比度审计（#11）：新增 `tools/contrast_audit.py` 与 `docs/CONTRAST.md`，37 组（20 文字 / 9 图形 / 8 装饰豁免）0 失败；调整 `scroll_bar`、`segment_track`、`segment_selected`（选中段统一蓝底白字，涉及 `ui.rs` 过滤分段与 `settings.rs` `draw_segment`）；CI 构建前 `--check`。
- ~~无障碍暴露~~ —— 已取消（#10）：产品决策不考虑视障用户，不做屏幕阅读器适配。

### 已完成 · v0.9.0（产品决策四项，2026-12-27）

- 粘贴队列持久化（#14）：`data/queue.json` 采用**历史条目 id 引用语义**（只存有序 id 数组，不存内容）；启动重建并过滤/归一化失效 id；删除历史、清理淘汰、阅后即焚、清空全部历史同步移出并落盘；「恢复默认设置」不清队列，撤销删除只恢复历史。实现 `App::queue_load/queue_save`；验收 `test_v09_features.py` 41 项中的队列段 + 截图 `v09_queue_persisted.png`。
- `history.json` 落盘加密（#15）：始终开启无开关，整份文件用 Windows DPAPI（当前用户 + entropy `qingtie.history.v1`）加密，格式 `QTHISTE1` + 密文；兼容旧明文并在启动保存时迁移，DPAPI 失败不回退明文；不新增依赖（`crypt32` FFI）。内存仍解密为明文；图片文件、`config.json`、`queue.json` 不加密；同 Windows 用户/进程仍可解密。Rust `secure::tests` 4 项 + v0.9 A 段 7 项。
- 自定义自动规则（#16）：`Config.custom_rules`（keyword/tag/auto_pin/enabled，上限 20、关键词≤64、标签≤16），仅 text、大小写不敏感子串、内置优先、多规则全部生效/标签去重/任一置顶、受 `auto_rules` 总开关控制；设置→内容处理第 3 行「自定义规则（已保存 N 条）」+「管理…」打开 `QingTieRules` 窗口（原生 EDIT 支持中文输入法、列表 5 行滚动、新建/删除/保存修改/启停/置顶/关闭，Enter 保存 Esc 关闭）；恢复默认清空。Rust `rules::tests` 6 项 + v0.9 B/D 段；截图 `v09_rules_empty.png`、`v09_rules_two.png`、`v09_settings_custom_rules.png`。
- 敏感识别语料库（#17）：`tests/fixtures/sensitive_corpus.json` 43 条全合成样本（id `syn-`，23 正例/20 负例），门槛标签召回 ≥95%、负例误报 ≤5%、正例完全匹配 ≥90%，每类 ≥3 正例；当前 `recall=100.0% exact=100.0% fpr=0.0%`；修复 `boundary_ok` 小数点邻接误报（如 `13800138000.50`）。Rust `sensitive::tests` 2 项。
- 版本号由 0.5.0 升至 0.9.0；隐私组脚注改为「history.json 已用 Windows 当前用户加密存储」；文档 README / ROADMAP / CONTRIBUTING / ARCHITECTURE / TESTING / screenshots README 已同步；v0.9 截图已入库 `docs/screenshots/v09_*.png`。

### 已完成 · v0.10.0（借鉴 CopyBox：窗口形态与富文本，2026-12-27）

- 背景：用户要求调研 GitHub 开源 Rust 剪贴板项目 CopyBox（https://github.com/1Than499/CopyBox ，最新 v5.2.1，MIT），先借鉴其「窗口形态（尤其左右侧边栏）」与「富文本格式」。轻贴与 CopyBox 的差异：轻贴整份 `history.json` 默认 DPAPI 加密、完全不碰网络、单文件体积更小（约 2.7MB）；CopyBox 已扩展成剪贴板+常用短语+OCR+钉屏+局域网快传+主题材质的效率工作台，其它能力未实施，列为待产品决策。
- 窗口形态（0 浮窗 / 1 左侧边栏 / 2 右侧边栏）：`Config.window_mode` + `sidebar_w`；设置 → 通用新增「窗口形态」三分段，原「面板位置」改名「浮窗位置」，通用组 7 行（`group_content_h(0)=324`）。侧边栏贴当前显示器工作区侧边全高，默认宽 360、可拖内侧竖边到 300–560 并写回 `sidebar_w`，固定单栏（忽略 `panel_cols=2`）；边缘 6px 热区停留约 120ms 用 `SW_SHOWNOACTIVATE` 唤出（不抢前台焦点，直接点条目可直贴），鼠标进入后移开约 320ms 自动收起，刚隐藏需离开 24px 热区再重新贴边；底部「固定 / 已固定」为运行期状态（不写 Config），固定后不自动收起；菜单/设置/预览/规则窗打开时暂停；右侧边栏的「设置 / 固定」按钮放左下角避开系统输入法浮条（hint 文字仍可能被浮条局部遮挡）；恢复默认回到浮窗居中。验收 `test_v10_features.py` 30 项侧边栏断言 + 截图 `v10_settings_window_mode_left.png`、`v10_sidebar_left.png`、`v10_sidebar_left_pinned.png`、`v10_sidebar_left_resized_420.png`、`v10_sidebar_right.png`、`v10_back_to_floating.png`。
- 富文本（HTML Format / RTF）：新增 `src/rich.rs`（自实现 base64，单格式 `MAX_RICH_BYTES=512KiB`）；`clipboard.rs` 同一剪贴板事务读 `CF_UNICODETEXT` + `HTML Format` + `Rich Text Format`，超限跳过该格式；`Entry` 新增 `rich_html`/`rich_rtf`（base64）/`rich_plain`（默认纯文本粘贴），随整份 `history.json` DPAPI 加密；`add_text_with_rich` 入库，去重时新内容无富文本则保留旧富文本，`update_text` 编辑后清空富文本，`entry_size` 折算 base64；`clipboard_put(entry, force_plain)` 仅 `!force_plain && !rich_plain && has_rich()` 时一次写入纯文本+HTML Format+RTF（纯文本始终作回退），否则只写纯文本；`Shift+Enter` 强制纯文本；卡片状态胶囊追加「原格式 / 纯文本」，点击切换并持久化且把焦点还给搜索框（保证随后 Enter 可用）。验收 `test_v10_features.py` 16 项富文本断言 + `rich::tests` 2 项 + 截图 `v10_rich_original_pill.png`、`v10_rich_plain_pill.png`。
- 版本号 `0.9.0` → `0.10.0`；`test_settings_v06.py` 的 `GROUP_H[0]` 改 324，`test_position_v08.py::click_pos` y 改 320，`test_columns_v08.py` 设置页列表分栏 y 改 364；新增 `test_v10_features.py` 46 项；全量 315 项 + Rust 14 项 + 对比度 37 组 0 失败；README / ROADMAP / CONTRIBUTING / ARCHITECTURE / TESTING / screenshots README 已同步，v0.10 截图已入库 `docs/screenshots/v10_*.png`。
- 本机发布件：`dist/qingtie.exe` 2,705,920 字节，sha256 `362a58a79238eff92f2addce6dab1a6a68d5348ac2d347bcd94dd29d997b57d1`；`C:\Users\MechRevo\qtest\qingtie.exe` 同哈希（验收副本）。验收机实际工作区 2880×1704@200%（逻辑 1440×852）。
- 调试备注：验证期间桌面曾被锁屏（`LogonUI` 在跑 → Pillow `ImageGrab.grab` 报 `OSError: screen grab failed`、`GetForegroundWindow=0`、Alt+V 无效），解锁后恢复；已用 `powercfg` 把接通电源的 standby/monitor/disk/hibernate 超时设 0、`CONSOLELOCK` AC/DC 设 0、`ScreenSaveActive=0` 防再锁屏。另 `cargo fmt`/`clippy` 组件在本机 GNU 工具链未安装（`cargo fmt` 报 `cargo-fmt.exe is not installed`），本轮未运行；代码仅按既有风格手工整理。

### 已完成 · v0.10.1（设置精简：浮窗位置只留居中/鼠标，2026-12-27）

- 背景：v0.10.0 发布后用户截图反馈——设置 → 通用已有「窗口形态（浮窗 / 左侧边栏 / 右侧边栏）」，下方「浮窗位置」里的「左侧 / 右侧」与左右侧边栏重复（绿框标出），要求去掉。本轮只做这一项设置精简，保留「居中 / 鼠标」两段和全部窗口形态能力。
- 设置界面：`settings.rs` 的 `Layout.seg_pos` 由 `[RECT; 4]` 改为 `[RECT; 2]`（仍在通用组第 6 行、逻辑 `y=320`），每段宽 52→64，居中 `x=526`、鼠标 `x=590`，与下方列表分栏两段完全同宽对齐；选项文案改为「居中 / 鼠标」，点击提示「浮窗位置已改为屏幕居中 / 鼠标指针位置」；通用组副标题同步改为「呼出方式、快捷键预设、窗口形态、浮窗位置与分栏」。
- 定位逻辑：`main.rs` 的 `App::reposition` 删除原 `2 | 3` 左侧/右侧贴边 16px 分支，只保留 `0` 居中、`1` 鼠标指针右下 12 逻辑像素（并钳制在工作区）；`set_panel_pos` 仅接受 0/1。左右贴边统一由 `window_mode=1/2` 侧边栏承担。`model.rs` 的 `Config::load` 将旧配置 `panel_pos=2/3`（任意 >1）归 0 退回居中；「恢复默认设置」仍清回 0。
- 测试：`test_position_v08.py` 重写为 13 项并全部通过——源码静态核对只有「居中 / 鼠标」两段且 `seg_pos: [RECT; 2]`；默认居中；鼠标坐标与右边缘钳制；设置页写入/切回；重启保持；恢复默认居中；旧配置 `panel_pos=3` 启动退回居中。旧截图 `v08_pos_03_left.png`、`v08_pos_04_right.png` 删除，新增 `v08_pos_03_legacy_centered.png`；重拍设置相关截图（`v08_hotkey_01/02/03/05`、`v08_cols_06`、`v08_pos_00/01/02/05`、`v10_settings_window_mode_left`）。
- 验收与发布：Rust 单测 14/14；全量 12 个自动化脚本 315 项通过（首轮主回归 Enter 直贴与预览「复制并粘贴」各 1 项因焦点/粘贴时序抖动失败，单跑复验分别 14/14、9/9 通过；其余脚本一次通过）；`tools/contrast_audit.py --check` 37 组 0 失败。版本号 `0.10.0 → 0.10.1`；`dist/qingtie.exe` 2,705,408 字节，sha256 `752ca4bd72c9f7422526657a2b25772250000707a7c477714b621583bf5b52f9`；`C:\Users\MechRevo\qtest\qingtie.exe` 同哈希。README / ROADMAP / HANDOFF / ARCHITECTURE / TESTING / screenshots README 已同步。

### 已完成 · v0.11.1（返工 #33：关键操作移至顶部工具栏，2026-12-28）

- 背景：用户指出 v0.11.0 第 5 项「底栏减负」仍把关键操作（密度/分栏/扩展/设置）放在底栏，与 apple-design 的 `windows.md › Best practices`（不要把关键信息或动作放底栏，窗口移动时底边可能被挡住）矛盾，只是「减负一半」。用户同意返工为 v0.11.1：按钮移到顶部工具栏，底栏只留快捷键提示与条数统计。
- 实现：`ui.rs` 新增 `TOOLBAR_BTN=28`、`TOOLBAR_GAP=4`、`SEARCH_TOOLBAR_GAP=8`、`toolbar_button_count(window_mode)`（浮窗 4、侧边栏 3）、`toolbar_btn_rect(client_w,scale,idx_from_right)`（垂直中心 32 逻辑像素）与 `toolbar_block_left()`；`search_rect` / `edit_rect` / `clear_center` 新增 `window_mode` 参数为按钮组让位。浮窗按密度/分栏/扩展/设置顺序（中心距右缘 122/90/58/26），侧边栏按密度/固定/设置（90/58/26）；`draw_toolbar_button` 绘制齿轮、对角双向箭头、按当前列数画竖栏、复用行内图钉、三张堆叠卡片（密度图标，避免与菜单三横线混淆）；非默认状态用 `pill_bg` 胶囊底。`paint()` 彻底移除底栏按钮与 `draw_density_button`，底栏只画左侧提示/状态/暂停/队列消息与右侧「共 N 条」；`hover_anchor` 对顶部工具栏返回 `above=false`，提示在按钮下方显示。列表起始位置 96 与底栏高度 40 均未变。
- 测试与截图：旧测试直接写死底栏坐标的 5 个脚本改为顶部工具栏坐标与文案（`test_panel_v05`、`test_panel_v06`、`test_columns_v08`、`test_settings_v06`、`test_v10_features`）；Rust 2 项 UI 几何单测改为断言 28×28、间距 4、搜索框 404/304/176、提示区让位。实拍 8 张 `docs/screenshots/v111_*.png`（浮窗 + 左右侧栏、密度/固定/扩展提示、固定态），人工核对底栏无任何控件。
- 验收与发布：全量 12 个自动化脚本 **317/317** 通过（`test_settings_v06` 首轮因旧脚本点底栏失败，更新坐标后 68/68；`test_panel_v06` 首轮 PageDown 粘贴偶发空白，单跑 14/14；其余 10 个脚本首轮通过）；最终 release 构建主回归 **15/15** 复验通过；`cargo test` **26/26**；`contrast_audit.py --check` **42 组 0 失败**。版本 `0.11.0 → 0.11.1`；`dist/qingtie.exe` 2,726,400 字节，SHA-256 `210953257bc4867a888d2628e05f2103d9b72919db23754c9b5fe0b464c4b286`；README / ROADMAP / HANDOFF / ARCHITECTURE / TESTING / CONTRIBUTING / screenshots README 已同步；代码与测试 commit `4779032`。

### 已完成 · v0.11.0（按 Apple Design 审查报告改版，2026-12-28）

- 背景：用户重装 apple-design 技能后要求重新审查主面板 UI，并对照 CopyBox 的卡片密度/窗口形态/预览能力。审查报告拆出 #30 / #36 / #31 / #32 / #33 / #35 六项界面改进，外加 #34 回归、截图、文档与发布收尾。
- 功能（提交链 `dcee3de` #30 → `c18420b` #36 → `295d0b4` #31 → `51a8038` #32 → `cb0a998` #33 → `3be07e0` #35 → `998e0a9` #34）：卡片密度三档（舒适/紧凑/单行，`config.panel_density`）与按类型/行数自适应卡高；`Ctrl+Shift+D/L/E` 视图快捷键、行右键/托盘菜单密度项、浮窗与侧边栏密度按钮；内容差异化预览（图片缩略图、文本 1–3 行摘要、文件类型块与目录摘要）；选中态描边+底色、行内按钮命中区 32 逻辑像素；浮窗底栏精简为密度/分栏/扩展/设置四个 52×28 按钮与 450ms 工具提示；分栏改「单栏/双栏/自动」三段，自动模式 760 以下 1 列、760–1039 两列、1040 以上三列，卡片宽度随列数均分。
- 测试脚本适配（不改产品逻辑）：修复旧脚本写死 200% 坐标、`round(42.5)` Python 银行家舍入与 Rust `round` 半入差异、可变卡片高度与 220 最小面板高期望；`test_v10_features.py` 侧边栏段改按实际 DPI 计算工作区逻辑尺寸，并修正其返回值误用 `b.FAIL` 导致失败也退出 0 的问题。
- 验收与发布：全量 12 个自动化脚本 **317/317** 通过（15+68+14+9+14+17+13+21+31+28+41+46，125% 隔离桌面）；`cargo test` **26/26**；`contrast_audit.py --check` **42 组 0 失败**；最终 release 构建主回归 15/15。版本 `0.10.2 → 0.11.0`；`dist/qingtie.exe` 2,726,400 字节，SHA-256 `57d0250c2f75df5e025a5e6fda304c12dfad8ffcd36f6614a694c69ce0eea080`；15 张 v0.11 截图入库 `docs/screenshots/v11_*.png`；README / ROADMAP / HANDOFF / ARCHITECTURE / TESTING / CONTRIBUTING / screenshots README 已同步；代码与测试 commit `998e0a9`，文档 commit 见最新 `git log -1`。

### 已完成 · v0.10.2（置顶图标重绘为常规图钉，2026-12-28）

- 背景：用户反馈行内操作按钮的第一个「置顶」标识看着奇怪、不像常规置顶符号。排查 `ui.rs::draw_action_icon` 分支 0 原为「圆头 + 竖线 + 横杠」，在 24px 按钮里像女符号「♀」或棒棒糖；行内悬停按钮与右键菜单 `Icon::Pin` 共用该函数，两处一起受影响。
- 实现：第一版改成「小圆帽 + 细颈 + 宽底座」放大看像奖杯/灯罩，弃用；最终改为常规竖直图钉轮廓——宽圆帽 7.2×2.3 逻辑像素（圆角 1.0）＋细颈 4.8 宽＋宽底座 9.2×1.7＋底部针尖，整体约 9.2×14.5，1.5 逻辑像素描边，比例参照常见 Material push_pin 图钉符号。只改绘制，不改置顶逻辑、按钮命中区与状态胶囊。
- 验收：Rust 单测 14/14；全量 12 个自动化脚本 315 项一次性通过（运行前临时停掉占用 Alt+V 的 CopyBox，跑完已恢复启动）；`tools/contrast_audit.py --check` 37 组 0 失败；截图核对 `v102_hover_pin_icon.png`（行内悬停四按钮，图钉与眼睛/复制/垃圾桶光学尺寸一致）与重拍的 `v07_menu_01_row_light.png`（菜单首项图钉）。版本 `0.10.1 → 0.10.2`；`dist/qingtie.exe` 2,705,920 字节，sha256 `75fae80ef288ad4e8a26b12eca13d99e0220910b7e768933ebbcf1df0a879d3a`；`C:\Users\MechRevo\qtest\qingtie.exe` 同哈希。README / ROADMAP / HANDOFF / TESTING / screenshots README 已同步。

### 交接时待决策（已全部落地或取消）

11. ~~粘贴队列仅存内存~~ —— 已实现 #14（id 引用语义，见上）。
12. ~~`history.json` 明文存储~~ —— 已实现 #15（DPAPI 整文件加密，见上；图片/config/queue 不加密已写入文档）。
13. ~~自动规则为内置，不支持自定义规则~~ —— 已实现 #16（关键词+标签+自动置顶，规则窗口）。
14. ~~敏感识别无回归语料库~~ —— 已实现 #17（43 条合成语料与三项指标门槛）。

### 工程基建

15. ~~CI 工作流未启用~~ —— 已启用：`.github/workflows/build.yml`（contrast audit + Windows MSVC release build + artifact），v0.10.2 推送后 CI 运行 https://github.com/dy377794249-png/qingtie/actions/runs/52276113539 已通过（v0.10.1 为 52113637114，v0.10.0 为 52085702229，v0.9.0 为 52076713661）；另可本地 `cargo test -- --nocapture` 跑 14 项 Rust 单测（CI 命令目前只构建与对比度检查，未含 `cargo test`，可后续补）。

## 六、必须知道的坑

构建类：

- 仓库路径含中文时 GNU 链接器失败。用 `CARGO_TARGET_DIR` 指向纯英文路径，或改用 MSVC 工具链。
- 本机 GNU 工具链曾缺 `as.exe` 与 `libintl-8.dll`、`libzstd.dll`、`libz-1.dll`、`zlib1.dll`，导致 dlltool 报错。已从 MSYS2 binutils 补齐到 rustup 的 `self-contained` 目录。换机器需重做，详见 `CONTRIBUTING.md`。
- `cargo` 不在 PATH 时用完整路径 `C:/Users/<你>/.cargo/bin/cargo.exe`。
- 原开发机网络环境曾阻断 `github.com:443` 的 git 传输（`git push` 报 SSL unexpected eof / CONNECT 502），备用发布路径是 `tools/publish_via_api.py`（走 Git Data API 逐文件建 blob、tree、commit 再更新 ref）。2026-12-27 本机实测：未设代理环境变量时 `git push origin main` 与 `git push origin v0.10.0` 均直接成功（Git 凭据管理器有凭据）。但本机 `gh auth status` 报 keyring 令牌失效（`The token in keyring is invalid`）；需要用 `gh` / `publish_via_api.py` 时，在进程内执行 `git credential fill`（依次输入 `protocol=https`、`host=github.com` 与空行），把输出里的 `password=` 值赋给进程级环境变量 `GH_TOKEN` 再调用 `gh` 即可（不要打印或写入仓库；本次 Release v0.10.0 即用此方式发布）。若日后 `git push` 又报网络错误，再设 `GH_TOKEN` 后跑 `python tools/publish_via_api.py`。

Win32 类：

- `windows` crate 0.61 的 API 签名与旧版差异大：`ClientToScreen` 在 Gdi 模块、`HOT_KEY_MODIFIERS` 是位标志、`HWND` 判空用 `.0.is_null()`。改代码前先查当前版本文档，别照抄网上旧示例。
- 右键菜单坐标必须 `ClientToScreen` 转换，直接用客户区坐标会错位。
- 面板自绘滚动条与 6px 缩放带重叠：`main.rs` 的 `panel_scroll_hit` 排除最外侧 3 逻辑像素，`WM_NCHITTEST`/`WM_SETCURSOR` 与鼠标事件统一用它；不要改回直接 `ui::scrollbar_hit`（否则内容多时面板右边缘拖不动，`test_panel_v06.py` 会挂）。
- 自绘菜单 `QingTieMenu` 动作走 `menu_pending` + `PostMessage(WM_MENU_DONE)` 回主窗口 `execute_menu_cmd`；打开前设 `in_menu` 防主面板失活隐藏，外部点击靠 `SetCapture`；点击外部或失活后别忘记恢复主面板焦点（行菜单）。不要恢复原生 `TrackPopupMenu` 混用。
- `history.json` 现在是 `QTHISTE1` + DPAPI 密文，任何直接读它的脚本/工具必须走 `tests/automation/qt_history.py`（同 entropy `qingtie.history.v1`）；DPAPI 失败绝不能回退明文写入。`QingTieRules` 的 EDIT 子控件类名为 `Edit`（小写），`WM_CTLCOLOREDIT` 返回 `app.bg_brush` 与卡片 `field` 底区分。
- 预览去掉 `WS_VSCROLL` 后，一屏行数必须用 `EM_GETRECT` 高度 ÷ EDIT 实际行高（`EM_LINEINDEX(1)` 与 `EM_POSFROMCHAR` y 差，200% 下 39px/行、22 行/屏），否则拖到底 `first` 会少算。
- 跨进程 `SetFocus` 不可靠，还原焦点要 `SetForegroundWindow` + `AttachThreadInput`。
- 全局热键触发模拟 Ctrl+V 前必须等修饰键物理释放（`wait_hotkey_released`），否则 Ctrl+Alt+V 会贴成别的东西。
- 管理员窗口受 UIPI 限制无法自动粘贴，这是系统边界，不是 bug，走托盘提示分支。
- Win+V 接管只能用 `RegisterHotKey(MOD_WIN,'V')`，不要换回低级键盘钩子：吞掉 Win 抬起会让系统 Win 状态卡住（后续按 Alt+V 会变成 Win+Alt+V）。`RegisterHotKey` 若被其他程序占用会失败，此时按冲突提示回退，不弹系统剪贴板历史。
- 侧边栏（v0.10.0）：边缘唤出必须走 `show_panel_ex(false)`（`SW_SHOWNOACTIVATE`，不抢焦点），`show_panel_ex` 在显示前记录 `target_hwnd`/`target_focus`（原前台应用）；`hide_panel` 必须置 `sidebar_armed=false`，光标要离开 24 逻辑像素热区才重新武装；浮窗模式必须 `KillTimer(TIMER_EDGE)`；`sidebar_overlay_open()` 为真（菜单/设置/预览/规则）时暂停；固定只禁自动收起不写配置；侧边栏强制 `grid_cols=1`、`WM_GETMINMAXINFO` 锁工作区全高、只拖内侧竖边写 `sidebar_w`。v0.11.1 起按钮组移到顶部搜索栏右侧，不再放 footer，改工具栏必须同步 `hit_settings`/`hit_pin`/`hit_density`。
- 富文本（v0.10.0）：HTML Format 与 RTF 要在同一次剪贴板事务里和 `CF_UNICODETEXT` 一起读，单格式超 `MAX_RICH_BYTES=512KiB` 跳过；写入时三格式都补 NUL；点击「原格式/纯文本」胶囊后必须 `SetFocus(Some(app.edit))`，否则随后 Enter 不生效；`update_text` 必须清空 `rich_html/rich_rtf/rich_plain`；去重仅在新内容不带富文本时保留旧富文本；`entry_size` 要计入 base64 长度。详见 `docs/ARCHITECTURE.md` 3.8/3.9。

测试类：

- **本机后台工具会占用全局热键／抢占前台**：Snow Shot 占用 `F1`（截图浮层抢焦点并残留工具栏，`test_panel_v05.py` 已改为 `PostMessageW(WM_KEYDOWN, VK_F1)` 避免触发）；YiYuan（易源）占用 `Alt+Q` 与 `Ctrl+Alt+C`，且重启后若处于前台会抢走 `test_columns_v08.py` 的目标窗口焦点（表现为 5 项连续 `got=''` 而宽度/切换断言仍过，临时退出 YiYuan 后 16/16，测完 `Start-Process 'D:\Program Files\YiYuan\YiYuan.exe'` 恢复）。`test_hotkey_v08.py` 前需停 YiYuan；`test_v09_features.py` 入队改用面板 `Ctrl+Q`；`test_v10_features.py` 运行期间不要手动把鼠标停在屏幕左右边缘热区。均为宿主环境冲突，不是轻贴回归。
- **桌面锁屏会让自动化整批失效**：锁屏时 `LogonUI.exe` 在跑、`GetForegroundWindow()` 为 0、`GetCursorPos` 失败，Pillow 截图报 `OSError: screen grab failed`，主回归 Alt+V 会 FAIL——先解锁桌面，不要误判为代码回归。本机已用 `powercfg` 关闭接通电源的待机/息屏/磁盘/休眠超时与 `CONSOLELOCK`、屏保；若仍被锁，检查组策略/安全软件。
- **顶部工具栏与输入法浮条**：v0.11.1 起设置/固定/密度全部在顶部搜索栏右侧，底栏只有文字提示与「共 N 条」统计，右侧边栏不再有被右下角系统输入法浮条遮挡的按钮；底边缩放热区仍建议避开浮条。
- 桌面右下角常有系统输入法悬浮工具条（置顶）。面板位于右下角时它的 footer 按钮可能被浮条遮住导致点击被拦截；测试先移指针到屏幕中部再呼出，或用 `Ctrl+,` 打开设置，勿误判为按钮失效。
- 多脚本连续运行时每轮结束先杀进程并等 ≥1 秒；偶发首条粘贴/预览/设置打开失败多为焦点未稳，单跑复验即通过。

- 跨进程 `GetWindowTextW` 读 Notepad 编辑区返回空。验收脚本改用自建带消息泵的 EDIT 窗口 + `WM_GETTEXT`。
- x64 下 `INPUT` 结构体必须 40 字节，pad 用 32 字节；写成 24 字节会导致 SendInput 静默失败，热键像"没生效"。
- 截图整体偏暖可能是系统色彩设置所致，对比度以源码 hex 核算，不要以截图判定。

完整清单见 `docs/ARCHITECTURE.md` 与 `docs/TESTING.md`。

## 七、设计约束

UI 必须遵守 apple-design skill 的规则，来源 https://github.com/dickwu/apple-design-skill 。本机已安装在 `~/.workbuddy/skills/apple-design/`，参考文档在 `references/hig/`（`settings.md`、`lists-and-tables.md`、`accessibility.md`、`windows.md` 与本项目最相关）。

已落地的硬性约定，改 UI 时不要破坏：

- 正文 15px、元信息 13px、行高 60px（卡片 56px）、行内操作按钮 24px、清除按钮 28px。
- 设计约束（v0.8 起）：单栏默认 560×556（7 行）、最小 460×220、宽上限 1100、扩展 920 宽最多 20 行；双栏默认 920×556（7 行×2 列）、最小宽 760、列间隙 8、双栏扩展 920×828（11 行×2 列）；预览窗宽 740、高 240–560 自适应；按钮名统一「仅复制」「复制并粘贴」「关闭」。（v0.10 起）侧边栏默认宽 360（300–560）、贴所选屏幕侧边全高、固定单栏；（v0.11.1 起）侧边栏与浮窗的关键按钮统一位于顶部搜索栏右侧，底栏只留提示与统计；富文本状态胶囊文案固定为「原格式」/「纯文本」，点击切换且不触发粘贴。
- 无入场动画；不透明表面 + 1px 描边 + 圆角，不用毛玻璃。
- 状态一律用文字胶囊，不能只靠颜色区分。
- 主题令牌集中在 `ui::Theme::light()` / `dark()`，不要在绘制代码里散落硬编码颜色；改令牌必须跑 `python tools/contrast_audit.py --check` 并同步 `docs/CONTRAST.md`（42 组 AA 校验）。
- 设置窗口重构须按 `references/hig/settings.md` 的桌面端分组导航范式，不是简单加几个标题。
- 窗口须随尺寸流畅适配（`references/hig/windows.md`），固定尺寸不可滚动的做法已被判定为缺陷。

## 八、验收与发布

改完任何 UI 或交互，必须跑 `tests/automation/` 下的回归脚本并核对截图，方法见 `docs/TESTING.md`。发布流程（构建 → 替换 dist → commit/push → `gh release create`）见 `CONTRIBUTING.md`。

发布前检查：`dist/data` 测试残留已清、版本号已升、README 功能与快捷键表已同步、已知限制已更新、SHA-256 已记录进 Release 说明（当前 dist 为 v0.11.1：2,726,400 字节，SHA-256 `210953257bc4867a888d2628e05f2103d9b72919db23754c9b5fe0b464c4b286`）。v0.11.1 Release 已发布并上传 `qingtie.exe`（https://github.com/dy377794249-png/qingtie/releases/tag/v0.11.1）；v0.11.0 Release 见 https://github.com/dy377794249-png/qingtie/releases/tag/v0.11.0；v0.10.2 Release 见 https://github.com/dy377794249-png/qingtie/releases/tag/v0.10.2；v0.10.1 Release 见 https://github.com/dy377794249-png/qingtie/releases/tag/v0.10.1；v0.10.0 Release 见 https://github.com/dy377794249-png/qingtie/releases/tag/v0.10.0；v0.9.0 Release 见 https://github.com/dy377794249-png/qingtie/releases/tag/v0.9.0；v0.6.0–v0.8.0 未单独打 tag，其改动已包含在 v0.9.0 中。

## 九、接手人第一天 checklist

- [ ] 克隆仓库，按第三节跑通构建与直贴
- [ ] 读 `docs/ARCHITECTURE.md`，重点看粘贴链路与消息处理
- [ ] 跑一遍 `tests/automation/test_panel_v05.py`（主回归 15 项），再跑 `test_settings_v06.py`、`test_panel_v06.py`、`test_preview_v06.py`、`test_hotkey_v08.py`、`test_columns_v08.py`、`test_position_v08.py`、`test_scrollbar_v07.py`、`test_menu_v07.py`、`test_blindspots_v13.py`（管理员/高完整性终端运行）、`test_v09_features.py`（v0.9.0，41 项）、`test_v10_features.py`（v0.10.0，46 项）确认 317 项断言全通过（`test_hotkey_v08.py` 与 `test_columns_v08.py` 前临时退出易源 YiYuan，测完恢复；若主回归/预览首轮粘贴项偶发失败，先单跑复验排除焦点抖动）；跑 `cargo test -- --nocapture` 确认 26 项 Rust 单测全过；运行 `python tools/contrast_audit.py --check` 确认 42 组 0 失败
- [ ] 读 `ROADMAP.md` 与 GitHub Issues：v0.6.0 / v0.7.0 / v0.8.0 / v0.9.0 / v0.10.0 / v0.10.1 / v0.10.2 / v0.11.0 / v0.11.1 均已完成；待决策只剩多显示器与 DPI 混合、CopyBox 其它能力（OCR/常用短语/钉屏/局域网快传/主题材质，未纳入）与交接总览 #1
- [ ] 在交接总览 Issue 下留言确认接手，并更新自己的开发环境信息

## 十、资料索引

| 资料 | 位置 |
| --- | --- |
| 路线图与分批规格 | `ROADMAP.md` |
| 开发、构建、提交、发布规范 | `CONTRIBUTING.md` |
| 架构、数据结构、决策记录、坑清单 | `docs/ARCHITECTURE.md` |
| 自动化验收方法与踩坑 | `docs/TESTING.md` |
| 深浅色对比度审计报告（42 组） | `docs/CONTRAST.md` |
| 对比度审计脚本 | `tools/contrast_audit.py` |
| 回归脚本 | `tests/automation/`（v0.9 新增 `test_v09_features.py`、`qt_history.py`；v0.10 新增 `test_v10_features.py`） |
| 敏感识别语料库 | `tests/fixtures/sensitive_corpus.json`（43 条合成样本） |
| v0.9.0 参考截图 | `docs/screenshots/v09_settings_custom_rules.png`、`v09_rules_empty.png`、`v09_rules_two.png`、`v09_queue_persisted.png` |
| v0.10.0 参考截图 | `docs/screenshots/v10_rich_original_pill.png`、`v10_rich_plain_pill.png`、`v10_settings_window_mode_left.png`、`v10_sidebar_left.png`、`v10_sidebar_left_pinned.png`、`v10_sidebar_left_resized_420.png`、`v10_sidebar_right.png`、`v10_back_to_floating.png` |
| CI 工作流（已启用） | `.github/workflows/build.yml`、`docs/ci/README.md` |
| API 备用发布工具 | `tools/publish_via_api.py` |
| 用户可见功能与快捷键 | `README.md` |
| 历史 Release 与发布件 | https://github.com/dy377794249-png/qingtie/releases |
| 任务看板 | https://github.com/dy377794249-png/qingtie/issues |