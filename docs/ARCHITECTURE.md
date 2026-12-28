# 架构与实现说明

对应版本 v0.11.1 基线，已含 v0.6.0 第二批（#2–#7）、v0.7.0 第三批（#8/#9/#11）、v0.8.0（#18–#20）、v0.9.0（#14–#17）、v0.10.x（窗口形态左/右侧边栏、富文本原格式）与 v0.11.x 改动（卡片密度三档 #30、内容差异化预览 #31、选中态与命中区 #32、底栏减负与工具提示 #33 及 v0.11.1 返工、自适应 1/2/3 列 #35、视图快捷键与菜单入口 #36）。行号会随改动漂移，定位代码请按函数名检索。

## 一、技术选型与决策记录

| 决策 | 结论 | 理由 |
| --- | --- | --- |
| 语言 | Rust | 用户指定；单文件、无运行时依赖、体积可控 |
| UI 框架 | Win32 + GDI 自绘 | Tauri/WebView 会带进运行时与上百 MB 体积，Electron 更重；.NET 需运行时。目标是双击即用的单 exe |
| 依赖窗口 | `windows` crate 0.61.3 | 官方绑定，按 feature 裁剪，避免全量引入 |
| 存储 | JSON（`history.json` 用 Windows DPAPI 加密）+ 图片文件 + 队列 id 列表 | 保持可迁移、删目录即清空；不引入 SQLite 以控体积 |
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
| `QingTieMenu` | 自绘上下文 / 托盘菜单弹窗（v0.7.0 #8） | `menu.rs` |
| `QingTieSettings` | 设置窗口 | `settings.rs` |
| `QingTiePreview` | 预览/编辑窗口 | `preview.rs` |
| `QingTieRules` | 自定义自动规则编辑窗口（v0.9.0 #16） | `rulesdlg.rs` |

面板为无边框 popup，自绘全部内容；搜索框是真实 EDIT 控件子类化（`edit_proc`），以便复用系统输入法与文本编辑。预览窗口的编辑区同理（`preview_edit_proc`）。

## 三、核心链路

### 3.1 剪贴板捕获

```
AddClipboardFormatListener(panel)
  → WM_CLIPBOARDUPDATE
  → GetClipboardSequenceNumber 与 last_clipboard_seq 比对去重
  → suppress_change 为真则跳过（自己写回剪贴板时置位）
  → paused 为真则跳过
  → clipboard::read_clipboard 按优先级取格式（文本分支在同一次剪贴板事务内读 CF_UNICODETEXT + HTML Format + Rich Text Format）
  → rules::classify 打标签 / sensitive::detect 标敏感
  → Store::add_text_with_rich / add_image / add_files 去重入库（去重命中且新内容无富文本时保留旧富文本）
  → secure::encode_history(JSON) 写 history.json（DPAPI 密文，富文本以 base64 随 Entry 一起加密）+ images\<图片>
```

格式优先级：文件（CF_HDROP）→ 图片（PNG / JFIF / DIBV5 / DIB）→ 文本（CF_UNICODETEXT + HTML Format + RTF）。来源应用名由 `clipboard::foreground_app_name` 取前台进程可执行名并做友好化映射（如 chrome → 浏览器）。富文本规则见 3.8。

### 3.2 呼出与直贴

```
Alt+V（或预设 Alt+Q / Win+V / 自定义）→ WM_HOTKEY(HOTKEY_ID=1)
  → 记录 target_hwnd = GetForegroundWindow()
  → 记录 target_focus（AttachThreadInput 后 GetFocus）
  → show_panel：refresh_list 计算条目与面板尺寸 → reposition 按 config.panel_pos 定位
      0 居中：当前显示器工作区水平居中、垂直约 18% 并钳制
      1 鼠标指针：指针所在显示器工作区，指针右下方 12 逻辑像素并完整钳制
      2/3 左侧/右侧：目标窗口所在显示器工作区，距左/右边缘 16 逻辑像素、垂直居中
  → SetForegroundWindow(panel)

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

快捷键预设（v0.8.0 #18）：`HOTKEY_PRESETS` 定义三组 `(mods, vk, label)`——`Alt+V`（默认）、`Alt+Q`、`Win+V`；`App::hotkey_preset_index()` 把当前 `config.hotkey_mods/hotkey_vk` 映射到预设下标（自定义组合返回 `None`，设置页三段均不选中）。三预设与自定义录制走同一套 `suspend_hotkey()` / `apply_hotkey()` / `resume_hotkey()` 路径：先 `UnregisterHotKey` 旧热键，再 `RegisterHotKey(HOTKEY_ID=1, mods, vk)`，失败则保留旧值并提示。`Win+V` 在 Windows 10/11 上可直接由 `RegisterHotKey(MOD_WIN, 'V')` 注册成功，注册后按键直接进入轻贴 `WM_HOTKEY`，不弹系统剪贴板历史；退出或切回其他方案时注销即可恢复系统行为。不要改用 `WH_KEYBOARD_LL` 低级钩子：吞 Win 抬起会让系统 Win 键状态卡住（后续 Alt 组合键失效），实测已弃用并清理。

`Ctrl+Enter` 与行内「仅复制」走 `copy_only_*`，只写剪贴板不还原焦点、不发 Ctrl+V。`Shift+Enter` 走纯文本路径（`clipboard_put(entry, true)`）。

窗口形态（v0.10.0）：`config.window_mode` 为 1/2 时 `show_panel`（快捷键）仍以 `SW_SHOW` + `SetForegroundWindow` 显示，`reposition` 按侧边栏工作区贴左/右全高；边缘悬停唤出走 `show_panel_ex(false)`，使用 `SW_SHOWNOACTIVATE`，不调用 `SetForegroundWindow`/`SetFocus`，因此原应用仍是前台、焦点不变，但 `target_hwnd`/`target_focus` 已在显示前记录为原应用（`is_usable_target`）；用户点击面板或在面板内操作后再走原有 `paste_at → restore_target` 直贴链路。`clipboard_put(&entry, force_plain)` 中 `force_plain` 仅来自 `Shift+Enter`；原格式还要求 `!entry.rich_plain && entry.has_rich()`，详见 3.8。侧边栏细节见 3.9。

### 3.3 计时与清理

单个 `TIMER_STATUS`（200ms）按需启停，承担三件事：footer 临时状态到期、阅后即焚条目到期清除、撤销窗口（5 秒）过期。无待办时 `KillTimer`，不做常驻轮询。

淘汰策略在 `Store::prune`：条数上限 → 保留天数 → 容量上限，按最旧优先，置顶条目永不自动清理。图片文件随条目删除一并清理（`cleanup_after_prune`）。

### 3.4 队列（v0.9.0 #14 持久化）

`App::queue: VecDeque<Entry>` 是运行时队列，但落盘采用**历史条目 id 引用语义**：`data/queue.json` 只保存有序 id 数组（如 `[idA,idB]`），不保存内容副本。`App::queue_load()` 在启动注册热键之后、`refresh_list()` 之前执行：读取 id 数组，按 id 从 `store.entries` 重建 `VecDeque<Entry>`；不存在的 id 过滤掉，若有变化立即回写归一化后的数组。`App::queue_save()` 写 `queue.json.tmp` 后 rename，原子替换。

同步点：`queue_add_current` / `queue_paste_next` / `toggle_queue_entry` 增删时保存；`delete_id` 删除历史时同步移出队列；`cleanup_after_prune` 清理淘汰（含 `set_history_limit` / `set_retention_days` / `set_max_mb` 触发）后裁剪队列；`clear_all_with_confirm` 清空全部历史时清空队列；`restore_defaults_with_confirm` 不清队列（除非默认上限清理后队列成员失效）。撤销删除只恢复历史，不把条目放回队列。`Ctrl+Alt+V` 在任意窗口贴出队首并弹出。兼容提醒：`queue.json` 被手改/损坏时按空队列处理，不会影响历史。

### 3.5 history.json 加密（v0.9.0 #15，`secure.rs`）

`Store::save()` 把 `entries` 序列化为 JSON 字节后调用 `secure::encode_history`：用 `CryptProtectData`（当前用户作用域 + 固定 entropy `qingtie.history.v1`，`CRYPTPROTECT_UI_FORBIDDEN`）加密，输出 `MAGIC = b"QTHISTE1"`（8 字节）+ 密文，写 `history.json.tmp` 后 rename；DPAPI 失败时直接不覆盖旧文件，绝不回退明文。`Store::open()` 读文件先调 `secure::decode_history`：以 `QTHISTE1` 开头则 `CryptUnprotectData` 解密（失败返回空历史），否则按旧版明文 JSON 兼容读取；随后 `configure()` 的保存会把旧明文迁移为密文。加密始终开启无开关；`config.json`、`queue.json`、`data/images` 不加密；内存中仍是解密后的明文，搜索、拼音、敏感识别不受影响。

### 3.6 自绘菜单（v0.7.0 #8，`menu.rs`）

`QingTieMenu` 是独立 `WS_POPUP` 弹窗（`WS_EX_TOOLWINDOW | WS_EX_TOPMOST`、`CS_DROPSHADOW`、DWM 圆角 `DWMWCP_ROUND`），复用 `ui::Theme`、`Fonts` 与 `draw_action_icon`，不再调用原生 `TrackPopupMenu` / `AppendMenuW`。

- 数据：`MenuItem { cmd, label, shortcut, icon, danger, separator_before }`；`Icon` 枚举覆盖 Pin/Preview/Copy/Trash/Lock/Queue(bool)/Window/Pause/Play/Gear/Info/Quit。`menu::open(app, items, entry, x, y)` 记录 `menu_items`、`menu_entry`（行菜单带 `Entry`，托盘菜单为 `None`）、隐藏主面板并清 `menu_pending`，按文本测量宽度、高度为 `2*PAD_Y + n*ITEM_H + sep*SEP_H`，位置钳制在显示器工作区，然后显示并 `SetForegroundWindow`。
- 输入：鼠标悬停更新 `menu_selected` 并重绘；点击项调用 `activate(app, cmd)`；`SetCapture` 捕获鼠标，落在窗口外的点击触发 `dismiss`；`WM_ACTIVATE` 失活关闭；键盘 `↑/↓` 循环、`Home/End`、`Enter` 激活、`Esc` 关闭，`WM_CHAR` 吞掉避免叮声。`WM_KEYDOWN` 与 `dismiss` 是 `test_menu_v07.py` 静态核对点。
- 交互：`activate(app, cmd)` 记录 `menu_pending = Some(cmd)`、隐藏菜单、若为行菜单且主面板可见则恢复主面板焦点，再 `PostMessageW(main_hwnd, WM_MENU_DONE)`；主窗口 `WM_MENU_DONE` 分支取走 `menu_pending` 并调用 `App::execute_menu_cmd(cmd)`。命令 ID：行菜单 `1` 置顶、`2` 仅复制、`3` 删除、`4` 预览、`5` 显示敏感内容、`6` 队列；托盘 `10` 打开轻贴、`11` 退出、`12` 暂停/恢复监听、`13` 清空历史、`14` 设置、`15` 关于。`WM_DESTROY` 时调用 `menu::close(app)`。
- 构建函数：`App::context_menu_for_row(filtered_pos, x, y)` 普通条目 5 项 + 1 分隔线（191 逻辑高），敏感条目多一项「显示/隐藏敏感内容」为 6 项 + 1 分隔线（225 逻辑高）；`App::tray_menu()` 6 项 + 3 分隔线（243 逻辑高），首项快捷键列由 `hotkey_text()` 动态取当前呼出键。危险项（删除 / 清空历史… / 退出）用 `theme.danger_text`，选中项主色蓝底 + `selected_text` 白字。

### 3.7 自定义规则窗口（v0.9.0 #16，`rulesdlg.rs`）

`QingTieRules` 独立自绘 `WS_POPUP`（`WS_EX_TOOLWINDOW`、DWM 圆角 540×520 逻辑像素，顶部可拖动，右上角 X 关闭），打开时由 `settings::handle_click` 调 `rulesdlg::open(app)`，`close_settings` 调 `rulesdlg::hide(self)`。上半部列表 5 行（行高 40，列表区 top=80，滚轮按 5 行翻页，点击行回填表单）；下半部关键词/标签为两个原生 EDIT 子控件（支持中文输入法；`EM_SETCUEBANNER` 占位、`EM_SETLIMITTEXT` 限制 64/16 字符；子类化 `rule_edit_proc` 处理 Enter 保存、Esc 关闭）；`WM_CTLCOLOREDIT` 返回 `app.bg_brush`（与卡片 `field` 底区分），卡片内先画圆角描边再覆盖 EDIT；「自动置顶」「启用」自绘复选；底部新建 / 删除 / 保存修改（未选中时显示新增规则）/ 关闭。校验规则：`keyword` 与 `tag` 去首尾空白后均非空，上限 `MAX_CUSTOM_RULES=20`，超限提示不入库；点击行可加载并修改/停用/启用/删除，保存即写 `config.json` 并刷新列表/设置页与当前面板。`rules.rs::classify` 只对 text 条目按配置顺序应用已启用规则（大小写不敏感子串、标签去重、任一 auto_pin 即置顶），内置规则先应用。

### 3.8 富文本：捕获、保存与原格式/纯文本粘贴（v0.10.0，`rich.rs` + `clipboard.rs` + `model.rs` + `main.rs`）

- 格式与上限：`clipboard::html_format()` / `rtf_format()` 用 `RegisterClipboardFormatW` 注册 `"HTML Format"` 与 `"Rich Text Format"`；读取时在同一 `OpenClipboard` 事务内、读完 `CF_UNICODETEXT` 后调 `read_rich_locked(fmt, MAX_RICH_BYTES)`，去掉尾部 NUL；单格式原始字节超过 `rich::MAX_RICH_BYTES = 512 * 1024` 直接跳过（只保留纯文本）。`Clip::Text { text, html: Option<Vec<u8>>, rtf: Option<Vec<u8>> }`。
- 编解码：`rich::encode(Vec<u8>) -> String` / `rich::decode(&str) -> Option<Vec<u8>>` 为自实现的 base64（不新增 Cargo 依赖）；`Entry.rich_html` / `Entry.rich_rtf` 存 base64 字符串，`Entry.rich_plain`（`#[serde(default)]`，默认 false）记录该条是否默认按纯文本粘贴。三者都在 DPAPI 加密的 `history.json` 内，不落到其他文件；旧历史缺字段按空/false 读取。`entry_size` 把 base64 长度计入容量上限，避免富文本绕过 MB 上限。
- 入库与去重：`Store::add_text_with_rich(text, app, html, rtf)` 为新入口（`add_text` 转调）；去重命中时，如果新复制的内容不带富文本（html/rtf 都为空）则保留旧条目的富文本字段，如果新内容带富文本则按新内容更新；预览编辑 `Store::update_text` 后清空 `rich_html/rich_rtf/rich_plain`（文字已改，旧格式不再对应）。
- 写入剪贴板：`clipboard::set_text_with_rich_clipboard(hwnd, text, html, rtf)` 在一次清空并写入事务里依次写入 `CF_UNICODETEXT`（始终存在作回退）、`HTML Format`、`Rich Text Format`（均补 NUL 结尾）。`App::clipboard_put(entry, force_plain)` 仅当 `!force_plain && !entry.rich_plain && entry.has_rich()` 时走原格式；否则只写 `CF_UNICODETEXT`。`Shift+Enter` 传 `force_plain=true`；只复制/预览复制/队列贴出都传 `false`，遵循条目自身 `rich_plain`。
- 切换：`Store::toggle_rich_plain(id) -> Option<bool>` 翻转并保存，`main.rs` 的 `toggle_rich_plain_at(fi)` 同时设底栏提示并刷新；`ui::paint_window` 对 `entry.has_rich()` 的卡片在置顶/敏感/队列胶囊之后追加「原格式 / 纯文本」胶囊，并把 `(过滤后下标, RECT)` 记录到 `App.rich_pill_rects: RefCell<Vec<(usize, RECT)>>`（每帧清空重填）；`WM_LBUTTONDOWN` 命中 `ui::hit_rich_pill` 切换后 `SetFocus(Some(app.edit))`，保证随后按 Enter 仍作用于面板搜索框/选中项。

### 3.9 窗口形态与侧边栏（v0.10.0，`main.rs` + `ui.rs` + `settings.rs` + `model.rs`）

- 配置字段：`config.window_mode`（0 浮窗默认 / 1 左侧边栏 / 2 右侧边栏；load 越界归 0）、`config.sidebar_w`（0=默认 360；load 只接受 0 或 300..=560，其余归 0）。设置 → 通用第 5 行「窗口形态」三段调用 `App::set_window_mode(mode)`：写配置、清 `sidebar_pinned`/边缘状态、`sync_edge_timer()`、`refresh_list()`、重绘。
- 运行期字段：`sidebar_pinned`（固定，不写配置）、`sidebar_mouse_entered`、`sidebar_armed`、`sidebar_edge_since`、`sidebar_outside_since`、`sidebar_work: (i32, i32, i32, i32)`。
- 几何：`App::sidebar_work_rect()` 取 `sidebar_work`（每次呼出经 `sidebar_work_rect_at_cursor()` 按鼠标所在显示器工作区的 `rcWork` 更新，支持 `QINGTIE_FORCE_WORK_AREA`）；`panel_dimensions` 在侧边栏模式返回宽 `clamp(config.sidebar_w 或 360, 300, min(560, 工作区宽-24))`、高 = 工作区全高；`grid_cols()` 返回 1（App 与 ui 同步，因此 `panel_cols=2` 在侧边栏无效）；`reposition` 左栏 `x=l, y=t`、右栏 `x=r-w, y=t`。`WM_GETMINMAXINFO` 在侧边栏把最小/最大高都设为工作区高、宽限制 300–560；`WM_EXITSIZEMOVE` 只写回 `config.sidebar_w`；`panel_resize_hit` 侧边栏只在内侧竖边 6px 返回缩放命中（左栏右边 11、右栏左边 10）。
- 自动唤出/收起：`sync_edge_timer` 在 `window_mode != 0` 时 `SetTimer(TIMER_EDGE, 50ms)`，浮窗时 `KillTimer`。`tick_sidebar_edge`：当面板隐藏时，光标进入所选屏幕边缘 `SIDEBAR_EDGE_ZONE=6` 逻辑像素热区并连续停留 `SIDEBAR_EDGE_DELAY_MS=120ms` → `show_panel_ex(false)`（清 `sidebar_armed`）；`sidebar_armed` 仅在光标离开 `SIDEBAR_ARM_ZONE=24` 逻辑像素热区后重新置 true（`hide_panel` 置 false，防止刚收起立刻再弹）。面板可见且未固定时：光标进入过窗口（`sidebar_mouse_entered`）后离开超过 `SIDEBAR_RETRACT_MS=320ms` → `hide_panel()`；拖滚动条/拖宽期间不收起。`sidebar_overlay_open()`（菜单、设置、预览、规则窗口任一可见）时暂停唤出与收起。固定时只关闭自动收起；`WM_ACTIVATE` 失活不隐藏固定侧边栏。
- 顶部工具栏（v0.11.1 起）：`ui::settings_btn_rect(w, h, scale, right_sidebar)`、`sidebar_density_btn_rect`、`pin_btn_rect` 均返回搜索框右侧顶部工具栏的 28×28 矩形（忽略 `client_h`/`right_sidebar`，左右侧栏一致），中心距右缘依次为设置 26、固定 58、密度 90；底栏只有左侧提示与右侧「共 N 条」，无任何按钮。`hit_settings`/`hit_pin`/`hit_density` 与绘制共用同一矩形函数；固定按钮 hover 动作码 `(usize::MAX, 3)`，`toggle_sidebar_pin()` 切换并提示；固定后按钮绘制为主色胶囊底。
- 退出/恢复默认：`restore_defaults_with_confirm` 重置 `Config::default()` 后调用 `sync_edge_timer()` 并清运行态，回到浮窗 + 居中。`hide_panel` 也清空上述运行态并 `sidebar_armed=false`。

### 3.10 v0.11.0 主面板重构（#30 / #36 / #31 / #32 / #33 / #35，`ui.rs` + `main.rs` + `model.rs` + `settings.rs` + `menu.rs`）

- 卡片密度（#30）：`ui::density_tier(d)` 将 `config.panel_density`（0 舒适 / 1 紧凑 / 2 单行，默认 0）归一；`density_next` 0→1→2→0；`card_height_for_entry` 按类型、行数与密度返回卡片高度（舒适档文本 1/2/3 行 56/74/92、图片 88、文件 68；紧凑档 44/64/72/52；单行 32）；`card_height_comfort` 供测试与行高计算复用；`estimate_lines` 估算文本行数并限制最多 3 行。
- 内容差异化预览（#31）：`entry_media_layout(entry, density)` 统一文本 / 图片 / 文件三类预览的媒体框与摘要布局；舒适档图片 68×68 真实缩略图，文本 1~3 行摘要，文件显示扩展名类型块与「类型 · 所在目录」；紧凑与单行档依次收紧。
- 命中区、选中态与对比度（#32）：行内四按钮命中区 28→32 逻辑像素（视觉图标不变），选中卡片改为描边 + 浅色底双重提示；`Theme::light()/dark()` 新增/调整的选中、悬停、提示色均纳入 `tools/contrast_audit.py`（42 组，0 失败）。
- 工具栏与底栏减负（#33，v0.11.1 返工）：浮窗顶部工具栏 `density_btn_rect` / `cols_btn_rect` / `ext_btn_rect` / `settings_btn_rect` 均为 28×28 逻辑像素、间距 4、贴右对齐，垂直中心 `SEARCH_TOP + (SEARCH_H-28)/2 = 32`，中心距右缘 122/90/58/26（`TOOLBAR_BTN=28`、`TOOLBAR_GAP=4`、`SEARCH_TOOLBAR_GAP=8`、`toolbar_block_left()`）；侧边栏用 `sidebar_density_btn_rect` + `pin_btn_rect` + `settings_btn_rect`（中心距右缘 90/58/26）。`search_rect` / `edit_rect` / `clear_center` 接受 `window_mode` 参数为按钮组让位（560 宽搜索框 404、460 宽 304、300 宽侧边栏 176；编辑区右边同步左移 124）。`draw_toolbar_button` 按 `hover_action` 码 0 设置 / 1 扩展 / 2 分栏 / 3 固定 / 4 密度绘制图标，激活态用 `pill_bg` 胶囊底；底栏 `paint_window` 仅绘制左侧提示/状态/暂停/队列消息与右侧「共 N 条」，不再有任何可点击控件。`App.tip_key/tip_since/tip_ready` 与 `TIMER_TIP` 实现 450ms 渐显提示，顶部按钮的 `hover_anchor` 返回 `above=false`（提示在按钮下方）；`density_tip` / `cols_tip` / `pin_tip` 组合当前状态、点击去向与快捷键。
- 自适应列数（#35）：`cols_mode` 0 自动 / 1 单栏（默认）/ 2 双栏；`cols_mode_next` 1→2→0；`resolve_cols(window_mode, panel_cols, w_logical)` 侧边栏恒 1 列，自动模式 `w < 760` 1 列、`760..1040` 2 列、`>= AUTO_COL3_MIN_W=1040` 3 列（+0.05 容差）；`panel_min_width` 单栏/自动 460、手动双栏 760；`content_width_logical` 按列数扣除间距与内边距后均分卡片宽；设置「列表分栏」改三段（`Layout.seg_cols:[RECT;3]`，宽 64，单栏 / 双栏 / 自动）。
- 视图快捷键与菜单入口（#36）：浮窗 `Ctrl+Shift+D` 密度、`Ctrl+Shift+L` 分栏、`Ctrl+Shift+E` 扩展，由 `view_shortcut_tests` 校验必须同时按 Ctrl+Shift，且分栏/扩展快捷键只在浮窗生效；行右键菜单与托盘菜单加入卡片密度项；侧边栏顶部工具栏含密度按钮（v0.11.1）。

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
| `auto_rules` | bool | true | 自动标签与验证码置顶（总开关；关闭时自定义规则也不生效） |
| `custom_rules` | Vec\<CustomRule\> | [] | 自定义自动规则数组：`{keyword, tag, auto_pin, enabled}`，默认 `enabled=true`；load 时逐条去首尾空白并过滤空关键词/空标签/超长（关键词 ≤64 字符、标签 ≤16 字符），截断到最多 20 条；「恢复默认设置」清空 |
| `settings_w` | u32 | 0 | 设置窗口记忆宽度（逻辑像素），0 = 默认 660；非法值读取时归零；「恢复默认设置」清回 0 |
| `settings_h` | u32 | 0 | 设置窗口记忆高度（逻辑像素），0 = 默认 540；非法值读取时归零；「恢复默认设置」清回 0 |
| `panel_w` | u32 | 0 | 面板记忆宽度（逻辑像素），0 = 按视图取默认（标准 560 / 扩展 920）；load 校验 0 或 420..=2000，否则归 0；「恢复默认设置」清回 0 |
| `panel_h` | u32 | 0 | 面板记忆高度（逻辑像素），0 = 按条目数自动（7 行上限）或扩展 20 行；load 校验 0 或 180..=4000，否则归 0；「恢复默认设置」清回 0 |
| `panel_ext` | bool | false | 是否处于扩展视图；「恢复默认设置」清回 false |
| `panel_cols` | u32 | 1 | 列表分栏：0 自动（按宽度 1/2/3 列）/ 1 单栏 / 2 双栏；load 校验 >2 归 1；「恢复默认设置」清回 1 |
| `panel_density` | u32 | 0 | 卡片密度：0 舒适 / 1 紧凑 / 2 单行；load 校验 >2 归 0；「恢复默认设置」清回 0 |
| `panel_pos` | u32 | 0 | 浮窗位置：0 屏幕居中 / 1 鼠标指针位置（v0.10.1 起左右位置由 `window_mode` 承担）；load 校验 >1 归 0（旧配置 2/3 退回居中）；「恢复默认设置」清回 0 |
| `window_mode` | u32 | 0 | 窗口形态：0 浮窗 / 1 左侧边栏 / 2 右侧边栏；load 校验 >2 归 0；「恢复默认设置」清回 0 |
| `sidebar_w` | u32 | 0 | 侧边栏宽度（逻辑像素）：0 = 默认 360；load 仅接受 0 或 300..=560，其余归 0；在侧边栏拖内侧竖边时写回；「恢复默认设置」清回 0 |

全部字段带 `#[serde(default)]`，旧版本配置文件可直接升级读取。新增字段必须照此处理，否则老用户配置会解析失败。

### Entry（`history.json` 数组元素）

`id`、`kind`（text/image/file）、`text`、`image`（图片文件名）、`width`/`height`/`bytes`、`created_at`、`pinned`/`pinned_at`、`app`（来源）、`hash`（去重）、`paths`（文件列表）、`tags`、`sensitive`（命中的敏感类型）、`burn_at`、`truncated`；v0.10.0 起文本条目还可带 `rich_html`（HTML Format 原始字节的 base64）、`rich_rtf`（RTF 原始字节的 base64）、`rich_plain`（bool，默认 false；true 表示该条即使有富文本也默认纯文本粘贴）。三者均 `#[serde(default)]`，随整份 `history.json` DPAPI 加密；编辑文本后清空。

文本超过 `MAX_TEXT_BYTES = 200_000` 字节会截断并置 `truncated`。

### Store

`entries: Vec<Entry>` 全量在内存，`initials_cache` 缓存拼音首字母避免每次搜索重算，`max_bytes`/`retention_ms` 由 Config 推导。`open()` 兼容解密旧明文，`save()` 写 DPAPI 密文（见 3.5）。

### 队列文件（`queue.json`，v0.9.0 #14）

纯 JSON 数字数组，元素是历史条目 `id` 的有序引用（队首在前），不含文本/图片。启动时重建并过滤失效 id；历史删除/清理/阅后即焚/清空会同步裁剪并落盘。文件缺失、空数组或损坏按空队列。真正的历史数据只在 `history.json`（密文）。

### 敏感语料库（`tests/fixtures/sensitive_corpus.json`，v0.9.0 #17）

43 条合成样本（id 均 `syn-` 开头，23 正例 / 20 负例），字段 `{id, text, labels}`；`labels` 为空表示负例，否则要求检出集合包含全部 `labels`。`sensitive::tests` 通过 `include_str!` 读取，断言标签级召回率 ≥95%、负例误报率 ≤5%、正例完全匹配率 ≥90%，当前输出 `recall=100.0% exact=100.0% fpr=0.0%`。`boundary_ok` 额外排除紧邻小数点的纯数字串，避免 `13800138000.50` 误报手机号/证件号/卡号。

## 五、面板几何（改布局必读）

`ui.rs` 顶部常量，单位逻辑像素，`px(v, scale)` 按 DPI 换算：

| 常量 | 值 | 说明 |
| --- | --- | --- |
| `PANEL_W` | 560 | 面板默认宽（标准单栏视图；双栏默认宽为 `EXT_W=920`；实际宽高由 `App::panel_dimensions` 按记忆与限制决定） |
| `PANEL_MIN_W` / `PANEL_MAX_W` | 460 / 1100 | 单栏面板宽约束 |
| `PANEL_MIN_W_COL2` | 760 | 双栏面板最小宽约束（`WM_GETMINMAXINFO` 与 `panel_dimensions` 同步） |
| `COL_GAP` | 8 | 双栏两列之间间隙（左右内边距各 8，列宽 = (宽 - 16 - 8) / 2） |
| `PANEL_MIN_H` | 220 | 面板最小高 |
| `PAD` | 12 | 左右留白 |
| `SEARCH_TOP` / `SEARCH_H` | 12 / 40 | 搜索框 |
| `FILTER_TOP` / `FILTER_H` | 60 / 28 | 分类分段 |
| `LIST_TOP` | 96 | 列表起点 |
| `ROW_H` / `CARD_H` | 60 / 56 | 行距与卡片高 |
| `FOOTER_H` | 40 | 底部提示区 |
| `EMPTY_H` | 126 | 空状态高 |
| `DEFAULT_ROWS` / `MAX_ROWS` | 7 / 30 | 标准视图默认可见行数 / 可见行数硬上限 |
| `EXT_W` / `EXT_ROWS` | 920 / 20 | 扩展视图默认宽 / 目标行数（实际行数由 `rows_for_height` 按客户区高度推导） |
| `ACTION_AREA_W` / `ACTION_BTN` / `ACTION_GAP` | 102 / 24 / 2 | 行内操作区 |
| `ACTION_COUNT` | 4 | 置顶 / 预览 / 仅复制 / 删除 |
| `FILTERS` | 6 项 | 全部/文本/图片/文件/置顶/队列 |
| `SIDEBAR_W` / `SIDEBAR_MIN_W` / `SIDEBAR_MAX_W` | 360 / 300 / 560 | v0.10.0 侧边栏默认宽 / 最小宽 / 最大宽（逻辑像素；工作区更窄时上限收敛到 工作区宽-24） |

命中函数与绘制必须成对修改：`row_index_at`、`row_action_at`、`cell_at`、`action_rect_cell`、`hit_filter`、`hit_clear`、`hit_settings`、`hit_ext`、`hit_cols`、`content_right`。只改绘制不改命中，会出现"看着按钮在 A 处、点 B 处才生效"。

行内元素排布：左侧 36×36 类型图标 → 标题（右端让位给状态胶囊）→ 元信息行（来源·时间·字数）→ 右端序号键帽，悬停时序号让位给四个操作按钮。

面板缩放与扩展视图（v0.6.0 #6，`ui.rs` + `main.rs` + `model.rs`）：

- `ui::panel_height(count, cols, scale)`：自动高度——空态 `LIST_TOP + EMPTY_H + FOOTER_H`，非空按 `ceil(count / cols).min(DEFAULT_ROWS)` 行计算（单栏 `cols=1` 即原 `min(count, DEFAULT_ROWS)`；双栏 `cols=2` 时 14 条占 7 行）。`ui::rows_for_height(client_h, scale)`：`avail = h - px(LIST_TOP) - px(FOOTER_H)`，`rows = ((avail + 2) / px(ROW_H)).max(1).min(MAX_ROWS)`（`+2` 吸收取整，与自动化脚本的物理像素 floor 算法一致）；`App::capacity() = rows_visible * grid_cols()`，是翻页与滚轮步长的基数。
- `App::panel_dimensions(count)`（物理像素）：`cols = grid_cols()`（经 `resolve_cols` 按窗口形态 / `panel_cols` / 面板逻辑宽度得出 1–3 列），`min_w = panel_min_width(window_mode, panel_cols)`（单栏/自动 460、手动双栏 760），`max_w = (work_logical_w - 16).max(min_w).min(1100)`，`max_h = (work_logical_h - 24).max(220)`；宽度取 `config.panel_w` 否则 `(panel_ext || cols>=2) ? 920 : 560` 并按 `[min_w, max_w]` 钳制；高度取 `config.panel_h` 否则扩展为 `min(96 + 20*60 + 40, max_h)`、标准为 `panel_height(count, cols, scale)`；最终钳 `[220, max_h]`。自动模式在三列阈值（1040 逻辑像素）跨过时实时切换列数并重算卡片宽度与高度。`App::panel_w()` 在 `client_w > 0` 时返回实际客户区宽，否则默认 560。
- 消息处理：`WM_GETMINMAXINFO` 设最小宽按当前分栏取 `460`/`760`、最小高 220、最大 `max_w × max_h`；`WM_NCHITTEST` 经 `ScreenToClient` 后用 `panel_resize_hit`（6px 边缘带）返回缩放命中码，`WM_SETCURSOR` 切换对应 `IDC_SIZE*` 光标；`WM_ENTERSIZEMOVE` 记录起始尺寸，`WM_EXITSIZEMOVE` 若尺寸变化则把逻辑尺寸四舍五入写入 `config.panel_w/panel_h` 并 `save`；`WM_SIZE` 更新 `client_w/client_h` 并调 `App::on_client_resized()`（重算 `rows_visible`、钳制滚动与选中、清 hover、移动搜索编辑框、重绘）。搜索框仍由 `relayout` 定位；列表 hover/绘制按当前宽度实时重排，不缓存行坐标。
- 扩展视图：顶部工具栏「扩展 / 标准」图标按钮（双向箭头，v0.11.1 从 footer 移到搜索框右侧，28×28，`ui::ext_btn_rect` / `hit_ext`，hover 动作码 `(usize::MAX, 1)`）；`App::toggle_extended_view` 翻转 `config.panel_ext`、清空 `panel_w/panel_h`、保存、刷新列表并重新定位，状态栏提示「已进入扩展视图 · 拖动边缘可调整大小」/「已回到标准视图」。
- 双栏视图（v0.8.0 #19）：
  - 网格与几何：`App::grid_cols()` 读 `config.panel_cols`；`ui::cell_rect(j, col, cols, client_w, scale)` 返回第 `j` 视觉行第 `col` 列的卡片矩形（左右内边距 `PAD=8`、列间隙 `COL_GAP=8`、卡片高 `CARD_H=56`、行距 `ROW_H=60`）；`ui::cell_at` 返回命中的 `(fi, j, col)`，其中过滤后条目序号 `fi = scroll + j * cols + col`（行优先：同一视觉行左列序号小、右列序号大）；行内操作区按列用 `action_rect_cell` 与 `content_right(j, col, cols, …)` 计算，不跨列遮挡。`ui::paint_window` 按 `for j in 0..rows { for col in 0..cols }` 绘制，滚动条容量按 `rows * cols` 计算。`row_index_at`/`row_action_at` 对单栏双栏统一走 `cell_at`/`action_rect_cell`。
  - 分栏按钮：`ui::cols_btn_rect` / `hit_cols` 位于顶部工具栏「扩展」左侧（v0.11.1 起 28×28，hover 动作码 `(usize::MAX, 2)`，按当前 1–3 列画竖栏图标）；`App::toggle_cols_view` / `set_panel_cols` 翻转或设置 `panel_cols`、清空 `panel_w/panel_h`、保存、`refresh_list` 并重新定位。设置 → 通用 → 列表分栏三段（单栏 / 双栏 / 自动，每段宽 64）调用同一 `set_panel_cols`。
  - 键盘与滚动：`move_selection_vertical(±1)` 按 `±cols` 在同列上下移动；`move_selection_horizontal(±1)` 在双栏且搜索框为空时按 `±1` 换到同视觉行另一列（`←`/`→` 在 `edit_proc` 拦截，单栏保持原光标行为）；`PageUp/PageDown` 按 `capacity()`（`rows*cols`）翻页，`scroll_by(delta)` 中 `delta` 为条目数、步长乘 `cols`，`ensure_visible` 按 `capacity()` 判断翻页。
  - 约束：双栏切回单栏后若记忆宽小于 560 由 `panel_dimensions` 钳回 `PANEL_MIN_W`；进入双栏且无记忆宽时默认 920；手动尺寸记忆清空（`panel_w=0`），重新按双栏默认宽计算。
- 浮窗位置（v0.8.0 #20，v0.10.1 精简为两分支）：`App::reposition()` 在每次 `show_panel`（以及设置页修改 `panel_pos` 且面板可见）时执行，按 `config.panel_pos` 两分支：`0` 居中（`monitor_work_rect` 工作区水平居中；`y = top + 18% 工作区高`，上限 `bottom - h - 16`）；`1` 鼠标（`GetCursorPos` → `MonitorFromPoint` → `App::work_rect_of_monitor`，`x=(pt.x+12).min(r-w).max(l)`、`y=(pt.y+12).min(b-h).max(t)`）。原 v0.8 的 `2 左侧 / 3 右侧`（贴边 16 逻辑像素、垂直居中）已移除，左右贴边改由 `window_mode=1/2` 的侧边栏承担；`Config::load` 把旧配置 `panel_pos=2/3` 归 0，`set_panel_pos` 仅接受 0/1。`monitor_work_rect` 优先取可用目标窗口 `MonitorFromWindow`，否则取指针 `MonitorFromPoint`；`work_rect_of_monitor` 统一读 `MONITORINFO.rcWork`。以上两分支只在浮窗模式（`window_mode=0`）生效；侧边栏模式见 3.9（贴边全高、忽略 `panel_pos`）。
- 工作区：`monitor_work_rect()` 取目标/指针所在显示器工作区，`QINGTIE_FORCE_WORK_AREA=宽x高` 可覆盖（`forced_work_area`，设置窗口 `open_settings` 复用）。
- 侧边栏视图（v0.10.0）：`window_mode=1/2` 时 `grid_cols()` 固定返回 1；`App::panel_dimensions` 宽 = `config.sidebar_w` 或 `SIDEBAR_W=360` 并钳制 `300..=min(560, 工作区宽-24)`，高 = 工作区全高；`App::reposition` 左侧 `x=l`、右侧 `x=r-w`、`y=t`；`WM_GETMINMAXINFO` 锁定全高；`panel_resize_hit` 只允许拖内侧竖边；`ui::settings_btn_rect` / `pin_btn_rect` / `sidebar_density_btn_rect` 负责顶部工具栏三按钮（v0.11.1 起左右侧边栏一致、居中在搜索栏右侧，不再放 footer），`hit_settings` / `hit_pin` 共用；`ui::hit_ext` / `hit_cols` 在侧边栏恒为 false。边缘悬停定时器与状态机见 3.9。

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
| `group_content_h(g)` | 324/180/136/352/148 | 各组内容总高（含脚注与底部留白 16），超出视口即可滚动；组 0 自 v0.8.0 新增 3 行（快捷键方案 / 面板位置 / 列表分栏）、v0.10.0 再新增 1 行（窗口形态）为 7×44+16=324；组 1 自 v0.9.0 新增自定义规则行为 3×44+12+20+16=180；组 3 为 352 = 3×44 + 10 + 52 + 16 + 18 + 4 + 2×52 + 16 |

### 预览 / 编辑窗口几何（`preview.rs` 常量，逻辑像素）

| 常量 | 值 | 说明 |
| --- | --- | --- |
| `WIN_W` | 740 | 窗口宽（受工作区宽 - 40 钳制，最小 320） |
| `WIN_H` / `MIN_H` | 560 / 240 | 高度上限 / 下限 |
| `CHROME_H` | 118 | 标题区 56 + 底栏 62（`MAX_CONTENT_H = WIN_H - CHROME_H = 442`） |
| `MIN_CONTENT_H` | 96 | 内容区最小高（短文本收于此，配合外框即 240 下限） |
| `LINE_H` / `TEXT_PAD_H` | 22 / 16 | 文本估算单行高 / 编辑区上下留白 |
| `UNITS_PER_LINE` | 92 | 每行宽度单位（ASCII 1、中文等全角 2、tab 4），用于 `estimate_lines` 折算行数 |
| `BTN_W_PASTE` / `BTN_W_COPY` / `BTN_W_CLOSE` | 96 / 66 / 66 | 底栏「复制并粘贴」/「仅复制」/「关闭」按钮宽（从右向左排：关闭 → 仅复制 → 复制并粘贴，间距 10，高 32） |

- 高度自适应（#7）：`preview::desired_height(kind, entry, scale)`——图片按 `entry.height / scale`（0 时按 200），文件列表按 `paths.join("\n")` 估行数，文本按 `estimate_lines(text, 92)` 估行数；`content_h = 行数 × 22 + 16` 钳制到 `[96, 442]`，总高 `118 + content_h` 再钳到 `[240, 560]` 并受工作区高 - 40 限制。`estimate_lines` 按 `\n` 分段累加 `ceil(units / units_per_line)`（空行算 1 行，超过 400 行截断扫描）。窗口打开时按目标高度创建并居中于目标工作区；`MIN_H` 作为初始创建高度，随后用 `set_window_pos` 调整到计算值。
- 文案与按钮（#7）：按钮固定为「仅复制」「复制并粘贴」「关闭」；底部提示按条目类型分别说明（文本「可直接修改文字，点「仅复制」或「复制并粘贴」后生效 · Esc 关闭」、文件「文件列表仅浏览，点「仅复制」或「复制并粘贴」使用原条目 · Esc 关闭」、图片等「点「复制并粘贴」立即贴回原窗口 · Esc 关闭」）。与 `test_preview_v06.py` 的静态核对一致。
- 关闭语义保持：`Esc` / 「关闭」直接 `close(app, 0)` 不写回；「仅复制」`close(app, 1)` 写回历史并写剪贴板、不粘贴；「复制并粘贴」`close(app, 2)` 写回并 `restore_target(paste=true)`。编辑内容仅在 action != 0 时 `store.update_text` 写回。

分组与收纳：0 通用（呼出快捷键、开机自启动、暂停监听、快捷键方案三预设、窗口形态三选项（浮窗 / 左侧边栏 / 右侧边栏）、浮窗位置两选项（居中 / 鼠标，v0.10.1 起）、列表分栏两选项）· 1 内容处理（自动规则、链接净化、自定义规则（已保存 N 条）+「管理…」按钮 + 内置/自定义规则脚注）· 2 隐私（敏感信息遮罩、敏感自动清除 + 已加密脚注）· 3 存储与清理（常规卡片：历史上限 / 历史保留 / 容量上限 + 存储位置；危险操作区：清空全部历史 / 恢复默认设置）· 4 关于（版本、离线运行、开源许可）。`paint_body` 按 `settings_group` 只画当前组；未激活组的控件矩形保持 `RECT::default()`，命中用 `hits()`（空矩形直接 false），不能直接用 `contains`（默认 RECT 左上角 0..12 会误命中）。

内容处理组（v0.9.0）：`Layout` 新增 `row_custom`/`btn_custom`，第 3 行绘制“自定义规则”+“按关键词追加标签或自动置顶（已保存 N 条）”+右对齐 88×28「管理…」按钮（`btn_for` 定位），点击整行或按钮调 `rulesdlg::open(app)`；组高 180（`3*ROW_H + 12 + 20 + 16`）。隐私组脚注改为「遮罩只影响面板显示，history.json 已用 Windows 当前用户加密存储。」。

通用组分段控件（v0.8.0 + v0.10.0，v0.10.1 浮窗位置精简为两段）：`Layout` 新增 `row_preset`/`seg_preset[3]`（宽 60）、`row_mode`/`seg_mode[3]`（宽 72）、`row_pos`/`seg_pos[2]`（宽 64，与列表分栏同宽对齐）、`row_cols`/`seg_cols[2]`（宽 64），均右对齐；`draw_segment(app, hdc, &[RECT], &[&str], selected, s)` 接收切片与选中下标（999 表示不高亮，如录制中或自定义快捷键在方案行）。行顺序保持 0 呼出快捷键、1 开机自启、2 暂停监听不变，新行追加在 3–6：3 快捷键方案、4 窗口形态、5 浮窗位置（居中 / 鼠标）、6 列表分栏。点击预设调用 `apply_hotkey(mods, vk)`（Win+V 成功提示「呼出快捷键已切换为 Win+V（轻贴运行期间接管系统剪贴板历史）」）；点击窗口形态调用 `set_window_mode(i)`（提示已切换为浮窗/左侧边栏/右侧边栏）；点击位置调用 `set_panel_pos`；点击分栏调用 `set_panel_cols`（提示「列表已切换为双栏显示」/「列表已切换为单栏显示」）。物理坐标（逻辑，660×540；`y = 78 + row*44 + 22`）：快捷键框中心 `(552,100)`；方案行 `y=232`、`x=472/532/592`；窗口形态行 `y=276`、`x=442/514/586`；浮窗位置行 `y=320`、`x=526/590`；列表分栏行 `y=364`、`x=526/590`。

组 3 存储与清理：`Layout` 暴露 `cards: [RECT; 3]`、`danger_caption`、`row_clear`、`row_reset`、`clear`、`reset`；卡片 1（历史上限 / 历史保留 / 容量上限，3×44）→ 间距 10 → 卡片 2（存储位置 + 打开文件夹按钮，52）→ 间距 16 → 红色「危险操作」标题（18，`fonts.badge`，`th.danger_text`）→ 间距 4 → 卡片 3（`theme.danger_bg` 红底，清空全部历史 / 恢复默认设置，各 52）；两按钮均 `theme.danger_fill` 白字（「清空…」宽 68，「恢复默认」宽 76，右对齐 `card_r-14`）→ 底部留白 16。相对内容起点：卡片 1 `0..132`，卡片 2 `142..194`，危险标题 `210..228`，危险卡片 `232..336`。

- `layout(w, h, s, scroll, group)` 全部由当前客户区宽高推导：宽模式侧栏项 `y = 72 + i·36`、高 32、左右各 12；窄模式标签条 `x = 24..w-24`、`y = 48..80`，5 等分（段间 2px 间隙），选中项为 `theme.selected` 胶囊。内容元素统一加 `-scroll` 偏移并裁剪到 `viewport`（`SaveDC` + `IntersectClipRect` + `RestoreDC`），导航、分组标题与底部操作条不参与滚动。命中判定与绘制共用同一个 `Layout`。
- 滚动偏移按分组钳制：`max_scroll(w, h, s, group) = max(0, px(group_content_h) - (h - FOOTER_H - 头部高))`；切换分组时 `settings_scroll = 0` 且清空提示条。
- 分组状态：`App::settings_group`（`usize`，默认 0）。分组在进程内记忆，重开设置窗口恢复上次查看的组（对齐 HIG「重开回到上次的 pane」）；不写入 `config.json`。分组切换即时生效：所有控件本就直写 `Config`，无暂存态。
- 键盘切换：`Tab` / `Shift+Tab` / `←` / `→` 循环切组（`handle_keydown` 最前处理）；`↑/↓/PageUp/PageDown/Home/End` 仅在当前组可滚动时滚动。
- 初始尺寸：`initial_size(work_w, work_h, saved_w, saved_h)` 把记忆尺寸钳进工作区（各留 16 逻辑像素），小屏不会把「关闭」按钮顶到屏幕外。自动收敛后的尺寸不写入 `config.json`。
- 拖拽缩放：`WM_NCHITTEST` 先把 lparam 经 `ScreenToClient` 转客户区坐标，再判 6px 边缘带返回 `HTLEFT/HTRIGHT/HTTOP/HTBOTTOM/HT*角`；仅标题带返回 `HTCAPTION`（宽模式 `y < viewport.top 且 x ≥ 侧栏右缘`，窄模式 `y < 顶部标签条上缘`，均排除关闭按钮）——**不能把内容区整体当标题区，否则所有控件收不到 `WM_LBUTTONDOWN`**（#3 调测踩过）。`WM_SETCURSOR` 按命中码切换 `IDC_SIZE*` 光标；`WM_EXITSIZEMOVE` 把当前客户区尺寸（逻辑像素）写入 `settings_w/settings_h`。
- 滚动：`WM_MOUSEWHEEL`、`PageUp/PageDown/Home/End/↑/↓`、自绘滚动条（拖滑块 `ui::scroll_from_thumb_top`，点轨道翻页 `ui::scrollbar_geom`，绘制 `ui::draw_scrollbar`）。滚动条轨道 `x = w-18..w-4`，`y = 头部高+4 .. h-FOOTER_H-4`。状态在 `App::settings_scroll`（物理像素）与 `App::settings_drag`（抓取点偏移）。
- 全局自绘滚动条（v0.7.0 #9）：`ui::Scrollbar { track, thumb, content_h, view_h, ... }` 由 `ui::scrollbar_geom(track, content, view, scroll, scale)` 计算；`ui::draw_scrollbar(hdc, &sb, scale, color, active)` 画轨道内圆角滑块，常态宽 6 逻辑像素，`active=true`（悬停或拖拽）宽 8 逻辑像素；`ui::scrollbar_hit(&sb, x, y)` 判热区。面板用 `ui::panel_scrollbar(app, w)`：容量为 `rows_visible * grid_cols()`，轨道宽 `SCROLLBAR_RAIL_W=8.0`（`left=w-8sc..right=w`、`top=LIST_TOP+4sc`、`bottom=LIST_TOP+rows*ROW_H-4sc`），内容不足一屏返回 `None`，`ui::paint_window` 只在 `Some` 时绘制。`main.rs` 的 `panel_scroll_hit(app, &sb, cw, x, y)` 比 `scrollbar_hit` 再排除最外侧 3 逻辑像素（保留窗口右边缘缩放热区）；`WM_MOUSEMOVE` hover、`WM_LBUTTONDOWN` 滑块拖拽/轨道翻页、`WM_LBUTTONUP`/`WM_CAPTURECHANGED` 结束拖拽、`set_scroll_index`/`scroll_page` 更新 `scroll` 并 `invalidate`。预览窗口移除 EDIT 的 `WS_VSCROLL` 后由 `preview.rs` 用同一组件绘制与命中；一屏行数按 `EM_GETRECT` 高度 ÷ EDIT 实际行高计算（`EM_LINEINDEX(1)` 与 `EM_POSFROMCHAR` y 差，200% 下 39px/行、22 行/屏），不用估算常量。设置窗口复用 `draw_scrollbar` 并补悬停加宽与 `WM_MOUSELEAVE`。
- 危险操作：`handle_click` 命中 `clear` 调 `App::clear_all_with_confirm(owner)`（MessageBoxW 标题「清空全部历史」MB_YESNO|MB_ICONWARNING，仅清空 `store` 与 `data/images`，不动配置）；命中 `reset` 调 `App::restore_defaults_with_confirm(owner)`（标题「恢复默认设置」）：确认后取消热键录制、若处于暂停监听则恢复监听并重置 `last_clipboard_seq`、`self.config = Config::default()` 并 `save(data_dir)`、`suspend_hotkey()` + `resume_hotkey()`（全局热键立即换回默认 Alt+V）、`store.configure(&config)`（按默认上限 prune 并落盘，不清空历史，超出默认上限的旧条目按规则清理）、`cleanup_after_prune` + `refresh_list` + `update_tray_tip` + 重绘设置窗，提示「已恢复默认设置，全部改动即时生效」；不触碰开机自启（自启是系统态，不在 `Config` 里）。两个确认框取消均直接返回，无任何副作用。

## 六、主题

`ui::Theme::light()` / `dark()` 集中定义全部令牌：`bg`、`field`、`hover`、`selected`、`selected_text`、`text`、`secondary`、`separator`、`accent`、`pill_bg`/`pill_text`、`badge_bg`/`badge_text`、`thumb_bg`、`scroll_bar`、`danger_fill`/`danger_text`、`danger_bg`（危险操作卡片底：浅色 `rgb(254,242,241)`，深色 `rgb(58,32,31)`）、`switch_off`/`switch_border`、`segment_track`/`segment_selected`。

主题跟随系统注册表 `AppsUseLightTheme`，`WM_SETTINGCHANGE` 时重取。`QINGTIE_FORCE_DARK` / `QINGTIE_FORCE_LIGHT` 可强制覆盖，用于验收。

对比度审计（v0.7.0 #11；v0.11.0 #32 扩充至 42 组）：`tools/contrast_audit.py` 源码解析上述两个函数中的 `rgb(r,g,b)` 令牌，当前 `PAIRS` 为 42 组（22 文字 ≥4.5:1、11 图形 ≥3.0:1、9 装饰豁免并写明理由），`--check` 输出 `pairs=42 text=22 graphic=11 exempt=9 failures=0`；CI 构建前执行同一检查。当前为达标调整了 `scroll_bar`（浅 `rgb(130,130,134)` / 深 `rgb(135,135,140)`）、`segment_track`（浅 `rgb(236,236,238)` / 深 `rgb(44,44,46)`）、`segment_selected`（与 `selected` 同色主色蓝），过滤分段条与设置 `draw_segment` 的选中项统一用 `selected` 底 + `selected_text` 白字；v0.11.0 新增选中态描边、悬停命中区与工具提示配色审计。完整记录见 `docs/CONTRAST.md`，新增前景/背景组合时必须同步登记到脚本 `PAIRS` 并重新生成表格块。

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
12a. 面板右侧滚动条与 6px 缩放带重叠：`panel_scroll_hit` 排除最外侧 3 逻辑像素，`WM_NCHITTEST`/`WM_SETCURSOR` 必须与鼠标事件用同一判定；直接把 `scrollbar_hit` 用在 NCHITTEST 会让面板右边缘永久拖不动（`test_panel_v06.py` 回归会挂）。
12b. 自绘菜单 `QingTieMenu` 是独立 popup：打开前设 `in_menu` 防止主面板因失活而隐藏；动作不能直接同步执行，需 `activate` 隐藏菜单、恢复主面板焦点后 `PostMessage(WM_MENU_DONE)` 回主窗口派发；外部点击靠 `SetCapture` 捕获坐标判断。
12c. 预览 EDIT 去掉 `WS_VSCROLL` 后，一屏行数必须实测（`EM_GETRECT` ÷ 实际行高），否则拖拽到底 `first` 会少算几行；滚动值用 `EM_LINESCROLL` / `EM_GETFIRSTVISIBLELINE` 与自绘滑块保持一致。
12d. 侧边栏边缘唤出只能走 `show_panel_ex(false)`（`SW_SHOWNOACTIVATE`，不 `SetForegroundWindow`/`SetFocus`）：`show_panel_ex` 在显示前用 `GetForegroundWindow()` 记录 `target_hwnd`/`target_focus`，显示后原应用仍在前台，用户点击条目时 `paste_at → restore_target` 才能贴回原输入框。`hide_panel` 必须置 `sidebar_armed=false`，`tick_sidebar_edge` 要等光标离开 24 逻辑像素热区才重新 arm，否则自动收起后会立刻再次弹回。浮窗模式必须 `KillTimer(TIMER_EDGE)`；菜单/设置/预览/规则窗口打开时暂停唤出与收起，拖滚动条或拖宽时不收起。
12e. v0.10.0 曾把右侧边栏的「设置 / 固定」按钮放左下角以避系统输入法浮条；v0.11.1 起关键操作统一移至顶部搜索栏右侧（`toolbar_btn_rect` 从右往左 28×28、间距 4，中心距右缘 26/58/90），底栏只保留文字，从根上避开浮条遮挡。改顶部工具栏或 footer 布局必须同步改 `hit_settings` / `hit_pin` / `hit_density` / `hit_ext` / `hit_cols` / `search_rect` / `edit_rect` / `clear_center`。侧边栏固定单栏：`grid_cols()` 对侧边栏返回 1，`WM_GETMINMAXINFO` 锁工作区全高，`WM_EXITSIZEMOVE` 只写 `config.sidebar_w` 不写 `panel_w/panel_h`。固定按钮 hover 动作码为 `(usize::MAX, 3)`（`(MAX,1)` 扩展、`(MAX,2)` 分栏、`(MAX,4)` 密度）。
12f. 富文本读取必须和 `CF_UNICODETEXT` 在同一次 `OpenClipboard` 事务里完成；HTML/RTF 单格式超 `MAX_RICH_BYTES=512KiB` 直接跳过（保留纯文本），写入时去尾部 NUL 语义对应 `clipboard.rs::read_rich_locked` / `set_text_with_rich_clipboard`。点击「原格式 / 纯文本」胶囊后要 `SetFocus(Some(app.edit))`，否则焦点落空导致随后 Enter 无法直贴（`test_v10_features.py` 覆盖）。`update_text` 必须清空三个 rich 字段；去重时新内容不带富文本才保留旧富文本。

### 行为边界

13. 管理员窗口受 UIPI 限制无法自动粘贴，走托盘提示，不是 bug。
14. 预览/设置窗口关闭时必须还原原前台窗口，否则后续直贴目标错乱（`dismiss_panel` 的作用）。
15. 队列以历史条目 id 引用持久化到 `queue.json`，不是副本；删除历史/清理/阅后即焚/清空历史会同步移出队列，恢复默认设置不清队列，这是设计不是 bug。
16. 敏感遮罩只影响显示；`history.json` 已用 DPAPI 加密（同 Windows 用户/进程仍可解密），`data/images` 图片文件与 `config.json` 未加密，防的是离线直接翻文件。
16a. 自定义规则只支持关键词子串（大小写不敏感）+ 标签 + 自动置顶，仅文本条目，最多 20 条；不提供正则/来源/阅后即焚，且受「自动规则」总开关控制，这是产品口径不是缺陷。
16b. `history.json` 文件头 `QTHISTE1` 后是 DPAPI 密文，不是 JSON；自动化脚本读历史需用 `tests/automation/qt_history.py`（entropy `qingtie.history.v1`）解密，旧明文仍可被程序读取并会在启动保存时自动迁移。
16c. 富文本只保留 HTML Format 与 RTF 的原始标记（base64 随 `history.json` 加密），不下载/内嵌外部图片或样式，单格式上限 512 KiB；编辑文本后该条富文本自动清空；`rich_plain` 是该条默认粘贴方式，不是全局开关。侧边栏「固定」只是运行期状态，不写入 `config.json`；侧边栏固定单栏，忽略 `panel_cols=2`；右侧边栏底部提示文字可能被系统输入法浮条遮挡但不影响按钮。

### 测试

17. 跨进程 `GetWindowTextW` 读 Notepad 编辑区返回空，用自建带消息泵的 EDIT + `WM_GETTEXT`。
18. x64 `INPUT` 必须 40 字节（pad 32），写错 SendInput 静默失败。
19. 截图偏暖可能是系统色彩滤镜，对比度以源码 hex 核算。
20. ctypes 调用返回句柄的 Win32 函数（`GlobalAlloc`、`GlobalLock`、`GetClipboardData`、`CreateWindowExW`、`GetModuleHandleW`）必须显式声明 `restype`；默认 `c_int` 会把 64 位句柄截断，表现为 `GlobalLock` 返回空指针或 `CreateWindowExW` 参数溢出（Python 3.12 x64 实测）。

## 九、扩展指引

- 加一种剪贴板格式：改 `clipboard.rs` 的读写与 `Clip` 枚举，再在 `model.rs` 增加对应 kind 与存储，最后补 `ui.rs` 图标与 `preview.rs` 展示。富文本的 base64/上限在 `rich.rs`，字段与切换在 `model.rs`（`add_text_with_rich` / `toggle_rich_plain` / `update_text`），粘贴分支在 `main.rs::clipboard_put`，胶囊绘制与命中在 `ui.rs` / `ui::hit_rich_pill`。
- 加一条自动规则：内置规则改 `rules.rs`（`looks_like_code` 按内容识别、`app_tag` 按来源识别，不要混）；用户可维护的关键词规则在设置 → 内容处理 → 自定义规则窗口（`rulesdlg.rs`，配置字段 `custom_rules`）。
- 改历史落盘格式：同步 `secure.rs`（魔数/entropy/DPAPI 调用）与 `model.rs` 的 `Store::open/save`，并更新 `tests/automation/qt_history.py` 与全部读 `history.json` 的自动化脚本；旧明文兼容必须保留，DPAPI 失败不得回退明文。
- 加一个设置项：`Config` 加字段（带 serde default）→ `main.rs` 加 `set_*` → `settings.rs` 加行与命中 → README 与 ROADMAP 同步。
- 改面板布局：常量、绘制、命中三处同步，改完必跑 `tests/automation/test_panel_v05.py`（主回归）、`test_panel_v06.py`（缩放/扩展视图）与 `test_columns_v08.py`（双栏网格/键盘/滚轮）；改呼出位置或热键预设必跑 `test_position_v08.py`、`test_hotkey_v08.py`；改预览窗口文案或按钮几何必跑 `tests/automation/test_preview_v06.py`；改窗口形态或侧边栏 footer 必跑 `test_v10_features.py`（并跑 `test_settings_v06.py` 核对通用组 7 行布局）。