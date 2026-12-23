# 架构与实现说明

对应版本 v0.5.0（commit `dd9fd24`）。行号会随改动漂移，定位代码请按函数名检索。

## 一、技术选型与决策记录

| 决策 | 结论 | 理由 |
| --- | --- | --- |
| 语言 | Rust | 用户指定；单文件、无运行时依赖、体积可控 |
| UI 框架 | Win32 + GDI 自绘 | Tauri/WebView 会带进运行时与上百 MB 体积，Electron 更重；.NET 需运行时。目标是双击即用的单 exe |
| 依赖窗口 | `windows` crate 0.61.3 | 官方绑定，按 feature 裁剪，避免全量引入 |
| 存储 | JSON + 图片文件 | 可读、可迁移、删目录即清空；不引入 SQLite 以控体积 |
| 图片 | `image` 0.25，仅 png+jpeg feature | 只保留需要的编解码，避免默认 feature 拉进一堆格式 |
| 拼音 | `pinyin` 0.11 | 中文首字母搜索是核心体验 |
| 正则 | `regex` 1 | 搜索语法 `/正则/` 与敏感识别共用 |
| 自启 | `winreg` 0.56 | 写 HKCU Run 键，无需管理员 |
| 同步/账号 | 不做 | 产品边界，见 `HANDOFF.md` 第一节 |

release profile 体积优先（`opt-level="z"`、`lto`、`codegen-units=1`、`panic="abort"`、`strip`），当前产物约 2.6 MB。

## 二、进程与窗口结构

单进程、单线程消息循环，无后台工作线程。所有状态集中在 `App`，通过 `Box<App>` 挂在窗口的 `GWLP_USERDATA` 上。

| 窗口类名 | 用途 | 创建位置 |
| --- | --- | --- |
| `QingTiePanel` | 主面板，兼作隐藏消息窗口（托盘、热键、剪贴板监听都挂它） | `main.rs` |
| `QingTieSettings` | 设置窗口 | `settings.rs` |
| `QingTiePreview` | 预览/编辑窗口 | `preview.rs` |

面板为无边框 popup，自绘全部内容；搜索框是真实 EDIT 控件子类化（`edit_proc`），以便复用系统输入法与文本编辑。预览窗口的编辑区同理（`preview_edit_proc`）。

## 三、核心链路

### 3.1 剪贴板捕获

```
AddClipboardFormatListener(panel)
  → WM_CLIPBOARDUPDATE
  → GetClipboardSequenceNumber 与 last_clipboard_seq 比对去重
  → suppress_change 为真则跳过（自己写回剪贴板时置位）
  → paused 为真则跳过
  → clipboard::read_clipboard 按优先级取格式
  → rules::classify 打标签 / sensitive::detect 标敏感
  → Store::add_text / add_image / add_files 去重入库
  → 落盘 history.json + images\
```

格式优先级：文件（CF_HDROP）→ 图片（PNG / JFIF / DIBV5 / DIB）→ 文本（CF_UNICODETEXT）。来源应用名由 `clipboard::foreground_app_name` 取前台进程可执行名并做友好化映射（如 chrome → 浏览器）。

### 3.2 呼出与直贴

```
Alt+V → WM_HOTKEY(HOTKEY_ID=1)
  → 记录 target_hwnd = GetForegroundWindow()
  → 记录 target_focus（AttachThreadInput 后 GetFocus）
  → show_panel：定位到光标所在显示器工作区，SetForegroundWindow(panel)

选中条目 → paste_at
  → dismiss_panel（隐藏面板，清 hover）
  → clipboard_put(entry) 写回剪贴板
  → restore_target(target, focus, do_paste=true)
       SetForegroundWindow(target) + 轮询确认（最多 20×5ms）
       restore_focus_across_threads：AttachThreadInput + SetFocus
       window_process_elevated / current_process_elevated 判 UIPI
       管理员目标或切回失败 → notify_tray 提示手动 Ctrl+V，内容留在剪贴板
       wait_hotkey_released：等修饰键物理释放
       send_ctrl_v：SendInput 按下/抬起 Ctrl+V
```

三个全局热键：`HOTKEY_ID=1` 呼出（可自定义）、`HOTKEY_QUEUE_PUSH=2`（Ctrl+Alt+C）、`HOTKEY_QUEUE_PASTE=3`（Ctrl+Alt+V）。自定义热键注册失败会回退默认并提示冲突。

`Ctrl+Enter` 与行内「仅复制」走 `copy_only_*`，只写剪贴板不还原焦点、不发 Ctrl+V。`Shift+Enter` 走纯文本路径。

### 3.3 计时与清理

单个 `TIMER_STATUS`（200ms）按需启停，承担三件事：footer 临时状态到期、阅后即焚条目到期清除、撤销窗口（5 秒）过期。无待办时 `KillTimer`，不做常驻轮询。

淘汰策略在 `Store::prune`：条数上限 → 保留天数 → 容量上限，按最旧优先，置顶条目永不自动清理。图片文件随条目删除一并清理（`cleanup_after_prune`）。

### 3.4 队列

`App::queue: VecDeque<Entry>` 存的是加入时的内容副本，与历史解耦：删除历史不影响队列，退出进程即清空。`Ctrl+Alt+V` 在任意窗口贴出队首并弹出。

## 四、数据结构

### Config（`config.json`）

| 字段 | 类型 | 默认 | 说明 |
| --- | --- | --- | --- |
| `hotkey_mods` / `hotkey_vk` | u32 | Alt / V | 呼出热键 |
| `history_limit` | usize | 300 | 可选 100/300/500/1000 |
| `clean_links` | bool | true | 链接净化 |
| `mask_sensitive` | bool | true | 列表遮罩 |
| `burn_secs` | u32 | 0 | 0/30/60/300，敏感自动清除 |
| `retention_days` | u32 | 0 | 7/30/90/0（永久） |
| `max_mb` | u32 | 0 | 50/100/200/0（不限） |
| `auto_rules` | bool | true | 自动标签与验证码置顶 |
| `settings_w` | u32 | 0 | 设置窗口记忆宽度（逻辑像素），0 = 默认 660；非法值读取时归零；「恢复默认设置」清回 0 |
| `settings_h` | u32 | 0 | 设置窗口记忆高度（逻辑像素），0 = 默认 540；非法值读取时归零；「恢复默认设置」清回 0 |

全部字段带 `#[serde(default)]`，旧版本配置文件可直接升级读取。新增字段必须照此处理，否则老用户配置会解析失败。

### Entry（`history.json` 数组元素）

`id`、`kind`（text/image/file）、`text`、`image`（图片文件名）、`width`/`height`/`bytes`、`created_at`、`pinned`/`pinned_at`、`app`（来源）、`hash`（去重）、`paths`（文件列表）、`tags`、`sensitive`（命中的敏感类型）、`burn_at`、`truncated`。

文本超过 `MAX_TEXT_BYTES = 200_000` 字节会截断并置 `truncated`。

### Store

`entries: Vec<Entry>` 全量在内存，`initials_cache` 缓存拼音首字母避免每次搜索重算，`max_bytes`/`retention_ms` 由 Config 推导。

## 五、面板几何（改布局必读）

`ui.rs` 顶部常量，单位逻辑像素，`px(v, scale)` 按 DPI 换算：

| 常量 | 值 | 说明 |
| --- | --- | --- |
| `PANEL_W` | 560 | 面板宽（固定，第二批要改） |
| `PAD` | 12 | 左右留白 |
| `SEARCH_TOP` / `SEARCH_H` | 12 / 40 | 搜索框 |
| `FILTER_TOP` / `FILTER_H` | 60 / 28 | 分类分段 |
| `LIST_TOP` | 96 | 列表起点 |
| `ROW_H` / `CARD_H` | 60 / 56 | 行距与卡片高 |
| `FOOTER_H` | 40 | 底部提示区 |
| `EMPTY_H` | 126 | 空状态高 |
| `MAX_ROWS` | 7 | 可见行数（固定，第二批要改） |
| `ACTION_AREA_W` / `ACTION_BTN` / `ACTION_GAP` | 102 / 24 / 2 | 行内操作区 |
| `ACTION_COUNT` | 4 | 置顶 / 预览 / 仅复制 / 删除 |
| `FILTERS` | 6 项 | 全部/文本/图片/文件/置顶/队列 |

命中函数与绘制必须成对修改：`row_index_at`、`row_action_at`、`hit_filter`、`hit_clear`、`hit_settings`、`content_right`。只改绘制不改命中，会出现"看着按钮在 A 处、点 B 处才生效"。

行内元素排布：左侧 36×36 类型图标 → 标题（右端让位给状态胶囊）→ 元信息行（来源·时间·字数）→ 右端序号键帽，悬停时序号让位给四个操作按钮。

### 设置窗口几何（`settings.rs` 常量，逻辑像素）

| 常量 | 值 | 说明 |
| --- | --- | --- |
| `WIN_W` / `WIN_H` | 660 / 540 | 默认尺寸（宽模式，左侧栏 + 当前分组完整展示，不出现滚动条） |
| `MIN_W` / `MIN_H` | 420 / 360 | 最小尺寸，`WM_GETMINMAXINFO` + `WM_SIZE` 兜底双保险 |
| `SIDEBAR_W` | 168 | 宽模式左侧分组栏宽；内容列左缘 = 侧栏宽 + 24 |
| `SIDEBAR_BREAKPOINT` | 600 | 逻辑宽 ≥ 600 用左侧栏，< 600 换顶部标签（导航永不挤压内容区） |
| `HEADER_WIDE_H` | 78 | 宽模式标题区（分组标题 + 说明）高，内容视口从 78 开始 |
| `HEADER_NARROW_H` | 144 | 窄模式：标题行 + 顶部标签条 + 分组标题 / 说明，视口从 144 开始 |
| `FOOTER_H` | 62 | 固定底部操作条（分隔线 + 即时生效提示/版本 + 「关闭」；不再使用「完成」措辞，关闭仅收起窗口、不承担保存语义） |
| `ROW_H` / `ROW_H2` / `GAP` | 44 / 52 / 10 | 单行高 / 两行高行 / 卡片间距 |
| `WHEEL_STEP` | 56 | 滚轮一格滚动距离 |
| `RESIZE_BORDER` | 6 | 边缘缩放命中带 |
| `GROUP_COUNT` / `GROUP_NAMES` | 5 组 | 通用、内容处理、隐私、存储与清理、关于 |
| `group_content_h(g)` | 148/136/136/352/148 | 各组内容总高（含脚注与底部留白 16），超出视口即可滚动；组 3 为 352 = 3×44 + 10 + 52 + 16 + 18 + 4 + 2×52 + 16 |

分组与收纳：0 通用（呼出快捷键、开机自启动、暂停监听）· 1 内容处理（自动规则、链接净化 + 内置规则脚注）· 2 隐私（敏感信息遮罩、敏感自动清除 + 明文存储脚注）· 3 存储与清理（常规卡片：历史上限 / 历史保留 / 容量上限 + 存储位置；危险操作区：清空全部历史 / 恢复默认设置）· 4 关于（版本、离线运行、开源许可）。`paint_body` 按 `settings_group` 只画当前组；未激活组的控件矩形保持 `RECT::default()`，命中用 `hits()`（空矩形直接 false），不能直接用 `contains`（默认 RECT 左上角 0..12 会误命中）。

组 3 存储与清理：`Layout` 暴露 `cards: [RECT; 3]`、`danger_caption`、`row_clear`、`row_reset`、`clear`、`reset`；卡片 1（历史上限 / 历史保留 / 容量上限，3×44）→ 间距 10 → 卡片 2（存储位置 + 打开文件夹按钮，52）→ 间距 16 → 红色「危险操作」标题（18，`fonts.badge`，`th.danger_text`）→ 间距 4 → 卡片 3（`theme.danger_bg` 红底，清空全部历史 / 恢复默认设置，各 52）；两按钮均 `theme.danger_fill` 白字（「清空…」宽 68，「恢复默认」宽 76，右对齐 `card_r-14`）→ 底部留白 16。相对内容起点：卡片 1 `0..132`，卡片 2 `142..194`，危险标题 `210..228`，危险卡片 `232..336`。

- `layout(w, h, s, scroll, group)` 全部由当前客户区宽高推导：宽模式侧栏项 `y = 72 + i·36`、高 32、左右各 12；窄模式标签条 `x = 24..w-24`、`y = 48..80`，5 等分（段间 2px 间隙），选中项为 `theme.selected` 胶囊。内容元素统一加 `-scroll` 偏移并裁剪到 `viewport`（`SaveDC` + `IntersectClipRect` + `RestoreDC`），导航、分组标题与底部操作条不参与滚动。命中判定与绘制共用同一个 `Layout`。
- 滚动偏移按分组钳制：`max_scroll(w, h, s, group) = max(0, px(group_content_h) - (h - FOOTER_H - 头部高))`；切换分组时 `settings_scroll = 0` 且清空提示条。
- 分组状态：`App::settings_group`（`usize`，默认 0）。分组在进程内记忆，重开设置窗口恢复上次查看的组（对齐 HIG「重开回到上次的 pane」）；不写入 `config.json`。分组切换即时生效：所有控件本就直写 `Config`，无暂存态。
- 键盘切换：`Tab` / `Shift+Tab` / `←` / `→` 循环切组（`handle_keydown` 最前处理）；`↑/↓/PageUp/PageDown/Home/End` 仅在当前组可滚动时滚动。
- 初始尺寸：`initial_size(work_w, work_h, saved_w, saved_h)` 把记忆尺寸钳进工作区（各留 16 逻辑像素），小屏不会把「关闭」按钮顶到屏幕外。自动收敛后的尺寸不写入 `config.json`。
- 拖拽缩放：`WM_NCHITTEST` 先把 lparam 经 `ScreenToClient` 转客户区坐标，再判 6px 边缘带返回 `HTLEFT/HTRIGHT/HTTOP/HTBOTTOM/HT*角`；仅标题带返回 `HTCAPTION`（宽模式 `y < viewport.top 且 x ≥ 侧栏右缘`，窄模式 `y < 顶部标签条上缘`，均排除关闭按钮）——**不能把内容区整体当标题区，否则所有控件收不到 `WM_LBUTTONDOWN`**（#3 调测踩过）。`WM_SETCURSOR` 按命中码切换 `IDC_SIZE*` 光标；`WM_EXITSIZEMOVE` 把当前客户区尺寸（逻辑像素）写入 `settings_w/settings_h`。
- 滚动：`WM_MOUSEWHEEL`、`PageUp/PageDown/Home/End/↑/↓`、自绘滚动条（拖滑块 `ui::scroll_from_thumb_top`，点轨道翻页 `ui::scrollbar_geom`，绘制 `ui::draw_scrollbar`）。滚动条轨道 `x = w-18..w-4`，`y = 头部高+4 .. h-FOOTER_H-4`。状态在 `App::settings_scroll`（物理像素）与 `App::settings_drag`（抓取点偏移）。
- `ui.rs` 的滚动条组件是通用实现，v0.7.0 的全局自绘滚动条（ROADMAP 第 8 项）直接复用。
- 危险操作：`handle_click` 命中 `clear` 调 `App::clear_all_with_confirm(owner)`（MessageBoxW 标题「清空全部历史」MB_YESNO|MB_ICONWARNING，仅清空 `store` 与 `data/images`，不动配置）；命中 `reset` 调 `App::restore_defaults_with_confirm(owner)`（标题「恢复默认设置」）：确认后取消热键录制、若处于暂停监听则恢复监听并重置 `last_clipboard_seq`、`self.config = Config::default()` 并 `save(data_dir)`、`suspend_hotkey()` + `resume_hotkey()`（全局热键立即换回默认 Alt+V）、`store.configure(&config)`（按默认上限 prune 并落盘，不清空历史，超出默认上限的旧条目按规则清理）、`cleanup_after_prune` + `refresh_list` + `update_tray_tip` + 重绘设置窗，提示「已恢复默认设置，全部改动即时生效」；不触碰开机自启（自启是系统态，不在 `Config` 里）。两个确认框取消均直接返回，无任何副作用。

## 六、主题

`ui::Theme::light()` / `dark()` 集中定义全部令牌：`bg`、`field`、`hover`、`selected`、`selected_text`、`text`、`secondary`、`separator`、`accent`、`pill_bg`/`pill_text`、`badge_bg`/`badge_text`、`thumb_bg`、`scroll_bar`、`danger_fill`/`danger_text`、`danger_bg`（危险操作卡片底：浅色 `rgb(254,242,241)`，深色 `rgb(58,32,31)`）、`switch_off`/`switch_border`、`segment_track`/`segment_selected`。

主题跟随系统注册表 `AppsUseLightTheme`，`WM_SETTINGCHANGE` 时重取。`QINGTIE_FORCE_DARK` / `QINGTIE_FORCE_LIGHT` 可强制覆盖，用于验收。

## 七、搜索

`model::parse_query` 解析后由 `visible_indices` 过滤：`@来源`、`type:text|image|file`、`#标签` / `tag:`、`/正则/`、`sort:time`，其余文字匹配正文、文件路径、来源、标签与拼音首字母。正则用 `RegexBuilder` 开启 `case_insensitive` 与 `multi_line`，Rust regex 语法不支持环视。默认置顶优先，`sort:time` 改为纯时间倒序。

面板顶部分段过滤是在 `visible_indices` 结果之上再按 kind / pinned / 队列成员身份二次过滤（`App::refresh_list`），两者是叠加关系。

## 八、坑清单

### 构建

1. 中文路径导致 GNU 链接失败 → `CARGO_TARGET_DIR` 指纯英文路径。
2. GNU 工具链缺 `as.exe` 与运行库 → 从 MSYS2 补齐到 rustup `self-contained`，见 `CONTRIBUTING.md`。
3. 本机 MSVC 不可用：缺 VS Build Tools，`link.exe` 解析到 Git 的 GNU link，报 `link: extra operand`。

### Win32 API

4. `windows` 0.61 签名与旧示例差异大：`ClientToScreen` 在 Gdi 模块、`HOT_KEY_MODIFIERS` 是位标志、`HWND` 判空用 `.0.is_null()`、`GetClientRect` 返回 `Result`。
5. 右键菜单坐标必须 `ClientToScreen` 转换。
6. 跨进程 `SetFocus` 不可靠，必须 `SetForegroundWindow` + `AttachThreadInput`。
7. 模拟 Ctrl+V 前必须等热键修饰键物理释放，否则 Ctrl+Alt+V 会贴出错误内容。
8. 设置窗口录制 Alt 组合键要同时处理 `WM_SYSKEYDOWN` / `WM_SYSCHAR`，只处理 `WM_KEYDOWN` 会漏。
9. 自绘搜索框必须自己画 placeholder，否则深色下出现白色条带。
10. `WM_MOUSELEAVE` 需要 `TrackMouseEvent` 才会收到。
11. 注册表 Run 键写入的路径要正确转义引号与反斜杠。
12. `WM_NCHITTEST` 的 lparam 是**屏幕坐标**，必须先 `ScreenToClient` 再判边缘/标题区；当成客户区坐标会把客户区的普通点击误判成窗口边缘（HTBOTTOMRIGHT 等），点击被系统当成拖拽缩放吞掉。`WM_NCLBUTTONDOWN` 的 lparam 同样是屏幕坐标。

### 行为边界

13. 管理员窗口受 UIPI 限制无法自动粘贴，走托盘提示，不是 bug。
14. 预览/设置窗口关闭时必须还原原前台窗口，否则后续直贴目标错乱（`dismiss_panel` 的作用）。
15. 队列项是副本，删除历史不影响队列，这是设计不是 bug。
16. 敏感遮罩只影响显示，`history.json` 仍明文。

### 测试

17. 跨进程 `GetWindowTextW` 读 Notepad 编辑区返回空，用自建带消息泵的 EDIT + `WM_GETTEXT`。
18. x64 `INPUT` 必须 40 字节（pad 32），写错 SendInput 静默失败。
19. 截图偏暖可能是系统色彩滤镜，对比度以源码 hex 核算。
20. ctypes 调用返回句柄的 Win32 函数（`GlobalAlloc`、`GlobalLock`、`GetClipboardData`、`CreateWindowExW`、`GetModuleHandleW`）必须显式声明 `restype`；默认 `c_int` 会把 64 位句柄截断，表现为 `GlobalLock` 返回空指针或 `CreateWindowExW` 参数溢出（Python 3.12 x64 实测）。

## 九、扩展指引

- 加一种剪贴板格式：改 `clipboard.rs` 的读写与 `Clip` 枚举，再在 `model.rs` 增加对应 kind 与存储，最后补 `ui.rs` 图标与 `preview.rs` 展示。
- 加一条自动规则：改 `rules.rs`，注意 `looks_like_code` 是按内容识别、`app_tag` 是按来源识别，两者不要混。
- 加一个设置项：`Config` 加字段（带 serde default）→ `main.rs` 加 `set_*` → `settings.rs` 加行与命中 → README 与 ROADMAP 同步。
- 改面板布局：常量、绘制、命中三处同步，改完必跑 `tests/automation/test_panel_v05.py`。