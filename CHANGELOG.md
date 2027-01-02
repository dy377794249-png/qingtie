# 更新日志（Changelog）

本文件记录轻贴（QingTie）各版本的变更，格式遵循 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)，
版本号遵循 [语义化版本](https://semver.org/lang/zh-CN/)。

> 说明：`0.12.0-beta.6` 及之后的 `0.12.0-beta.x` 已合并到 `main` 并发布为 GitHub **预发布（Prerelease）** Release；
> GitHub Latest 与稳定回退版仍保持为 **v0.11.1**（分支 `v0.11` 与 tag `v0.11.1` 未改动）。

## [Unreleased]

- 待后续版本规划。

## [0.12.0-beta.9] — 2027-01-02（预发布，GitHub Releases）

> 主题：修复使用鼠标滚轮上下滚动列表时上方搜索栏仍闪烁的问题（beta.8 修好了鼠标悬停滑动闪烁，滚轮路径仍在整窗重绘）。

### 根因（与 beta.8 悬停闪烁的差别）

- **beta.8 只局部化了鼠标悬停，没动滚轮路径**：滚轮消息 `WM_MOUSEWHEEL` → `scroll_by` → `set_scroll_index`（以及滚动条拖动 `panel_scroll_drag`、滚动条轨道翻页 `scroll_page`）在 `src/main.rs` 的 `set_scroll_index` 里仍然调用 `self.invalidate()`，即 `InvalidateRect(hwnd, NULL, false)` **整个主窗口失效**（beta.8 只在 `WM_MOUSEMOVE` / `WM_MOUSELEAVE` 改成了局部脏矩形）。因此每拨一下滚轮都会整窗重绘一次搜索胶囊和静态工具栏。
- **滚轮清空悬停与合成 `WM_MOUSEMOVE` 叠加**：`set_scroll_index` 每次滚动把 `self.hover` 清成 `None` 并全窗失效；真实硬件滚轮后系统会根据静止鼠标位置合成新的 `WM_MOUSEMOVE`，再次触发 hover 状态变化（另在 beta.8 里无提示气泡变化时也会 `anim_kick()` 起 16ms 定时器），在真实滚轮连续输入下形成多路整窗/局部重绘叠加，Owner 看到搜索栏随滚轮翻页闪动。而 beta.8 修的是纯鼠标移动（不滚轮）时的 hover 分支，Owner 实测悬停已不闪、滚轮仍闪，与代码完全吻合。
- **列表绘制缺少严格视口裁剪**：此前 `src/ui.rs` 列表行循环只靠 `rows_for_view` 估算行数（带 `+2px` 容差与可变卡片高度），没有 GDI / GDI+ 列表视口裁剪；局部失效时若行文字/选中条/分隔线稍微越界，可能画进搜索框下方边缘或底栏留下残影。

### 修复

- **统一滚动失效入口**：新增 `App::invalidate_scroll_area()`，内部调用 `search_focus.rs` 新增的纯函数 `scroll_dirty_rects(client, protected_search, list_viewport, extra)`（列表视口 ∪ 滚动条轨道等附加区，裁剪到客户区后**扣除搜索框保护区**），只失效列表视口与滚动条区域，绝不包含搜索胶囊与上方静态工具栏。以下路径统一改走它：
  - `set_scroll_index`（覆盖 `WM_MOUSEWHEEL` 的 `scroll_by`、滚动条轨道 `scroll_page`、滚动条拖动）——替换原全窗 `self.invalidate()`；
  - 滚动条轨道点击分支原先紧跟的 `app.invalidate()` 改为 `app.invalidate_scroll_area()`；
  - `anim_tick` 非面板开合/位移弹簧分支改为直接调用 `self.invalidate_scroll_area()`（与滚轮共用同一套纯函数计算）。
- **滚动不丢焦点外观、不空转定时器**：保持 `search_focus` 的焦点语义完全不变（`set_scroll_index` 本身不清键盘焦点，也不重绘搜索框，故蓝环稳定）；`WM_MOUSEMOVE` / `WM_MOUSELEAVE` 里只有当提示气泡原本活跃（`tip_ready` 或 `K_TIP > 0.01`）时才 `anim_kick()`，纯悬停切换不再无意义地起 16ms 定时器。`set_scroll_index` 清空 hover 不需要额外全窗失效（本次视口失效已覆盖旧 hover 区域；真实鼠标位置变化时的下一次 `WM_MOUSEMOVE` 仍走局部脏矩形）。
- **列表视口严格裁剪**：新增 `ui::list_viewport_rect` 与 `legacy::ui::list_viewport_rect`（并在 `uistyle::Ui` 分发），与失效矩形计算共用同一几何：苹果风与内容面矩形一致（搜索与过滤条下方、底栏上方），极简风顶自 `LIST_TOP`、底至页脚顶。两套 `paint` 的非空列表行循环全部包上视口裁剪：GDI 用 `SaveDC` + `IntersectClipRect` + `RestoreDC`，苹果风 GDI+ 额外在 `Gfx` 新增 `save_clip_state`/`restore_clip_state`/`clip_rect`（`GdipSaveGraphics`/`GdipRestoreGraphics` + `GdipSetClipRect` 取交集），既不画进搜索框也不越界画进底栏，滚动条、底栏与提示气泡恢复正常绘制。极简风同样受益，外观配色不变。四角 `DWMWCP_DONOTROUND`、浮窗拖动 `HTCAPTION` 空白带、自动更新与 release profile 均未动。

### 测试

- 新增 2 个纯逻辑单测：`scroll_dirty_rects` 在 80 步滚轮/滚动动画 tick 及附加滚动条轨道下的失效矩形均与搜索保护区、搜索胶囊、工具栏按钮不相交，以及 hover 被滚动清空时的局部失效同样不碰搜索；`list_viewport_rect`（苹果与极简、1.0~2.0 缩放、460~1100 宽矩阵）与搜索框/过滤条/工具栏按钮/页脚无重叠，且经 `scroll_dirty_rects` 计算的失效矩形均不含搜索保护区。单测由 81 增至 **83 项全部通过**；`cargo check --all-targets` 0 error 0 warning；对比度审计 `failures=0`。
- 隔离环境真实 release 二进制滚轮像素采样（不注入真实键鼠，只投递 `WM_MOUSEWHEEL` `delta=±120`）：苹果风与极简风各跑 **4 轮（每轮 12 次向下 + 12 次向上，共 96 次滚轮）+ 10 次滚轮结束后的静止采样，共 106 次**，每次同时用 `PrintWindow` 位图裁剪哈希与屏幕 `ImageGrab` 哈希检查搜索胶囊（含外框保护区）——双 UI 两项结果均为 **106/106 全部恒定不变**。另保存多页向下滚动后的整窗截图目视确认列表上下边缘干净无残影、搜索框正常，离屏双 UI 快照确认设置页无回归（快照显示 `v0.12.0-beta.9`）。

## [0.12.0-beta.8] — 2027-01-02（预发布，GitHub Releases）

> 主题：修复苹果风主浮窗在鼠标滑过列表卡片时上方搜索栏边框反复闪烁（蓝环与灰框交替）的问题；本版同时作为首个由运行中的 `0.12.0-beta.7` 客户端自动更新实测升级的版本（无需手动替换 exe）。

### 根因

- **绘制时直接读瞬时 `GetFocus()` 决定蓝环/灰框**：`src/ui.rs` 的 `paint()` 在每次绘制搜索胶囊时用 `let focused = unsafe { GetFocus() } == app.edit;` 选择画 `focus_ring` 蓝环还是只画 `field_border` 灰框，把静态外观绑定到了「该次 `WM_PAINT` 被派发的瞬间键盘焦点在哪」。
- **列表鼠标悬停触发整窗高频全量重绘**：`main.rs` 的 `WM_MOUSEMOVE` 在悬停行/行内按钮变化时对**整个窗口** `InvalidateRect(hwnd, NULL, false)`，并启动 16ms 动画定时器 `TIMER_ANIM`；`anim_tick` 每帧也对主窗口**全窗失效**。于是鼠标在列表卡片间滑动时，静态搜索栏被以约 60fps 反复重画；一旦某次 `WM_PAINT` 正好夹在系统焦点/激活/非客户区（含 beta.7 新增的 `HTCAPTION` 拖动带）消息派发间隙、`GetFocus()` 瞬时返回非 `app.edit`（NULL 或主窗口 `hwnd`），该帧就把蓝环画成灰框，下一帧又画回蓝环，形成蓝/灰交替闪烁。
- 另外主面板本体此前未处理 `WM_SETFOCUS`：鼠标点进浮窗拖动空白带等非客户区后，焦点可能停在主窗口 `hwnd` 而不回到搜索框 `edit`，使蓝环长时间消失。

### 修复

- 新增 `src/search_focus.rs` 纯逻辑模块：
  - `SearchFocusState`：只在 `edit_proc` 收到 `app.edit` 的真实 `WM_SETFOCUS` / `WM_KILLFOCUS` 时更新（`WM_KILLFOCUS` 的 `wParam` 下一焦点为本主窗口 `app.hwnd` 时视为面板内部焦点转移，保持聚焦不变）；`paint()` 改为只读 `app.search_focused()`，彻底移除绘制里的 `GetFocus()`。焦点外观真正变化时只失效搜索胶囊外扩 4px 的区域，不重绘列表与整窗。
  - `hover_dirty_rects` / `subtract_rect`：列表悬停变化（`WM_MOUSEMOVE` / `WM_MOUSELEAVE`）只计算「旧悬停行 ∪ 新悬停行 ∪ 滚动条/提示气泡等附加区」的脏矩形并**扣除搜索胶囊保护区**后做局部 `InvalidateRect`；两个悬停项相同时不产生任何重绘。`anim_tick` 非面板开合/位移动画时也只失效搜索保护区以下区域。主窗口 `WM_SETFOCUS` 时把焦点交回 `app.edit`，点拖动空白带也不丢键盘输入。
- 绘制仍保持原有内存 DC 双缓冲 + 一次 `BitBlt`，`WM_ERASEBKGND` 返回 1（无系统白底擦除）。浮窗拖动 `HTCAPTION` 空白带、四角 `DWMWCP_DONOTROUND` 修复、自动更新与双 UI 逻辑均不变。极简风搜索框本身固定画蓝色描边（无蓝/灰切换分支），同样受局部脏矩形优化保护，外观未改。

### 测试

- `SearchFocusState` 状态转换、重复焦点消息不重绘、内部焦点转移不闪灰、`WM_KILLFOCUS` 到外部才灰；`union`/`subtract_rect`/`hover_dirty_rects` 的空值、包含、相交、裁剪、面积守恒、互不相交，以及模拟连续 50 步列表 A→B 悬停下焦点态恒定且脏矩形从不与搜索保护区相交。单测总数由 77 增至 **81 项全部通过**（另有 1 项 `#[ignore]` 网络测试）；`cargo check --all-targets` 0 error 0 warning；对比度审计 `failures=0`。

## [0.12.0-beta.7] — 2027-01-02（预发布，GitHub Releases）

> 主题：加入全自动更新（基于 GitHub Releases + SHA-256 校验，发布后无需手动替换）、区分启动来源（手动启动前台显示 / `--autostart` 开机后台驻留）、浮窗鼠标拖动（侧边栏除外），并彻底修复设置窗四角外侧白块残留。

### 新增：自动更新（基于 GitHub Releases）

- **默认全自动**：`auto_update` 默认 `true`（serde default 向后兼容旧 `config.json`），启动后延迟约 **20 秒**首次后台检查，此后每 **6 小时**检查一次；发现严格大于当前版本的新 Release 后，后台下载到 `data/update/qingtie-new.exe` 并校验 SHA-256，通过后保存配置与粘贴队列、由独立 `--apply-update` 进程替换并重启本程序。全程不弹窗，失败只写设置页状态（`QINGTIE_DEBUG=1` 时才写 `debug.log`）。
- **SemVer 比较与绝不降级**：新增 `src/update.rs` 纯 Rust SemVer 解析比较（预发布标识按 semver 规则：数字标识符按数值、数字标识符 < 字母标识符、`0.12.0-beta.7 > 0.12.0-beta.6`、正式版 `0.12.0 > 0.12.0-beta.x`、忽略 `+build`）。过滤 `draft` 与不含 `qingtie.exe` 资产的 Release；`update_include_prerelease` 默认 `true`（当前处于 beta 预发布阶段且 Release 以 `--prerelease` 创建，故默认开启；设为 `false` 时跳过 prerelease 只升正式版）。即使 GitHub Latest 仍是 `v0.11.1` 也绝不降级回 0.11。
- **网络与代理（WinHTTP）**：使用系统 `winhttp.dll`（windows crate `Win32_Networking_WinHttp` feature，无新增第三方 crate），跟随重定向并禁止 HTTPS 降级跳 HTTP，请求带 `User-Agent` 与 `Accept` 头。代理顺序：`config.update_proxy`（非空）→ 环境变量 `HTTPS_PROXY`/`https_proxy` → 系统代理注册表 `HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings`（`ProxyEnable`/`ProxyServer`，兼容分段串）→ 直连；显式代理连接失败自动回退直连重试一次。连接/收发超时 15–30 秒、下载总时限 180 秒、大小上限 100 MB。**不使用任何 token/凭据**。
- **SHA-256 强校验**：新增纯 Rust `src/sha256.rs`（含 FIPS/NIST 已知向量与边界单测，无新增依赖）。期望哈希优先取 GitHub asset API `digest`（`sha256:...`），缺失时解析 Release body 中 SHA-256 行的 64 位十六进制串；两者皆无或哈希不一致均拒绝安装并清理临时 `.part` 文件。下载通过 asset API URL + `Accept: application/octet-stream`（回退 `browser_download_url`）跟随 302 重定向下载。
- **自替换与重启**：独立 `--apply-update --pid <pid> --target <exe> --data-dir <dir>` 参数在 `main()` 最开头（单实例检测、`ensure_data_dir`、剪贴板监听与全局热键注册之前）拦截执行并退出，不读改历史/队列/设置文件。updater 持有 `Local\QingTieApplyUpdateMutex` 防并发更新：等待旧 PID 退出（最多 30 秒，超时放弃不覆盖运行中文件）→ `CopyFileW` 备份旧 exe 到 `data/update/qingtie.prev.exe` → 同卷暂存副本 + 宽字符 `MoveFileExW` 原子替换目标 → **不带 `--autostart`** 以 target 目录为工作目录启动新 `qingtie.exe`（更新后前台弹出主面板）→ 若新进程 1.5 秒内退出或启动失败则自动回滚备份并重启旧版。`data/update/qingtie-new.exe` 在新进程启动约 15 秒后自动清理。重启前主线程先 `config.save` 与 `queue_save`（`history.json` 原本每次变更即时落盘），再走 `WM_DESTROY` 正常卸载热键/监听与托盘图标退出。

### 新增：启动来源区分与开机自启 `--autostart`（Owner 追加需求）

- 手动正常启动（双击 exe、不带 `--autostart` 启动、退出后重启、自动更新完成重启、`--show`）→ 启动完成后在主线程复用 `show_panel` 呼出逻辑（增加 `BringWindowToTop`）把主面板在前台显示并激活，满足「每次重启软件要在前台显示」。
- 开机自启动注册表 Run 键 `QingTie` 改为写入 `"<exe>" --autostart`；带 `--autostart` 启动保持后台/托盘驻留，不弹主窗口、不抢前台。启动时若开关为开但旧 Run 命令缺少 `--autostart`，静默纠正为当前 exe 路径 + `--autostart`（不改变开关状态，也不修正用户其它手动参数；快照模式不改注册表）。
- 单实例分支调整：已存在主窗口时，不带 `--autostart` 的二次启动投递 `WM_ACTIVATE_SECOND` 通知已运行实例前台呼出面板后退出；带 `--autostart` 的二次启动静默退出，不通知、不弹窗。

### 新增：浮窗鼠标拖动（Owner 追加需求，仅浮窗模式）

- 仅当窗口形态为「浮窗」（`window_mode == 0`）可拖动，左/右侧边栏贴边模式行为不变（不可拖）；「屏幕中心」与「鼠标指针」两种 `panel_pos` 下均可拖动。
- 热区：`panel_drag_zone` 选定三条纯壳层非交互空白带（顶部搜索/工具栏上方、搜索底边与过滤条之间、过滤条底边与列表内容面之间），避开 6 逻辑像素边缘缩放热区、原生搜索框、顶部按钮、过滤分段、卡片、空态按钮与右侧滚动条；命中时 `WM_NCHITTEST` 返回 `HTCAPTION` 走系统原生无边框拖动，`WM_SETCURSOR` 给 `IDC_SIZEALL` 四向移动光标。
- 位置语义：打开期间保持拖动后的位置；隐藏后再次呼出仍按「浮窗位置」（屏幕中心/鼠标指针）定位（`show_panel` 原有 `reposition`），拖动位置不覆盖设置语义。`WM_MOVING` 中用纯函数 `clamp_drag_position` 将窗口夹在显示器工作区内（横向至少露出 80 逻辑像素、顶部不低于工作区顶边、底部至少露出 40 逻辑像素）；拖完 `WM_EXITSIZEMOVE` 复用原有玻璃刷新。

### 修复：设置窗/自绘圆角窗四角外侧残留方块（Owner 追加需求）

- **根因实证**：设置窗同时设置了 `DWMWCP_ROUND`（DWM 系统默认约 8~13 逻辑像素小圆角）与 `SetWindowRgn`（22 逻辑像素大圆角）及 GDI+ `clip_round`。实测离屏快照左上角可见**外圈细弧 + 内圈大圆角弧的双弧结构**，两弧之间残留一圈外角扇区（在浅色背景下呈白块/外角矩形残留，深色背景下呈灰圈）；`paint_content` 还在圆角裁剪前对全矩形铺了 `window_bg` 白底。
- **修复**：新增 `src/corner.rs`，对所有自绘圆角 HRGN 窗口（苹果风设置窗、主面板、`menu.rs`、`preview.rs`、`rulesdlg.rs`）统一调用 `disable_dwm_rounding` 设置 `DWMWCP_DONOTROUND` 与 `DWMWA_BORDER_COLOR = DWMWA_COLOR_NONE`，并由 `corner::apply_round_region` 统一 `round_region_spec` 计算并设置 HRGN（HRGN = 玻璃裁剪 = 描边 = DWM 裁剪同一半径，外角外侧完全透出下层画面）；`settings.rs` `paint_content` 去掉圆角裁剪前的全矩形白底填充。`apply_panel_region` 在切到 0.11 极简风时恢复清空 HRGN 并恢复 `DWMWCP_ROUND`。

### 界面与文档

- 两套设置 UI（`src/settings.rs` 苹果风与 `src/legacy/settings.rs` 极简风）「通用」页都加入「自动更新」开关与「检查更新」行（右侧按钮 + 副标题实时状态 `app.update_status`，错误状态用 `danger_text`，`DT_END_ELLIPSIS` 防溢出）。苹果风卡 1 扩为 5 行（快捷键/自启/暂停/自动更新/检查更新），极简风单卡扩为 10 行，`group_content_h(0)` 同步更新，超视口由现有自绘滚动条与滚轮承接。
- 「关于」页原「离线运行」更新为「数据本地化」：「剪贴板只存本机不上云；仅更新检查/下载访问 GitHub」，准确反映自动更新的联网边界。
- 修复苹果风设置窗侧栏底部版本号硬编码 `"v0.12.0-beta.6"`，改为 `env!("CARGO_PKG_VERSION")`（与「关于」页版本一致自动更新）；`Cargo.toml` / `Cargo.lock` 版本号升至 `0.12.0-beta.7`，release profile 保持不变。
- 新增 `src/update.rs`、`src/sha256.rs`、`src/corner.rs`；更新 README、本文与 `docs/HANDOFF_V0.12.md`（记录自本版起自动更新访问 GitHub 是 Owner 于 2027-01-02 明确要求的联网例外，原「纯本地离线」指剪贴板数据不上云/不联网）。

### 已知限制

- **首次从旧版升级需要手动替换一次**：`0.12.0-beta.6` 及更早版本没有自动更新代码，必须手动替换到 `0.12.0-beta.7` 后，后续 GitHub Release 才会被自动下载与替换。
- **GitHub 未认证限额与网络环境**：Releases API 未认证限额为每 IP 每小时 60 次（本程序每实例每 6 小时 1 次 + 手动点击，正常使用不会触发；手动频繁点「检查更新」或共享同一公网 IP 大量用户可能遇到 HTTP 403，状态栏会提示）。仅支持公开仓库 Release 的未认证下载（当前仓库为 Public）。
- **直连速度**：国内网络直连 GitHub 资产 CDN 可能较慢（实测直连下载 2.9 MB 约 80 秒、走本地代理约 2.4 秒），自动更新在后台线程下载不影响剪贴板使用，下载总时限 180 秒。
- **临时副本清理**：updater 以 `data/update/qingtie-new.exe` 自身运行，Windows 不允许进程删除自身 exe，因此该文件在新版本启动约 15 秒后由新主程序延迟删除；若提前退出可手动删除，不影响功能。

## [0.12.0-beta.6] — 2026-12-30（预发布，未推送 GitHub）

> 主题：修复空态（如筛选「图片」0 条）下「清除筛选」胶囊按钮压盖标题/副文案的重叠问题，并统一空态绘制、命中与自动高度几何。保留 beta.3（开关整行可点、无阴影）、beta.4（四角 HRGN/玻璃/描边同半径）、beta.5（原始 SVG 1:1 图标与主窗几何）。

### 根因

- **两套互不相干的垂直锚点**：空态图标/标题/副文案按内容区居中计算，而 `empty_clear_rect` 按窗口底边锚定（`client_h - px(FOOTER_H + 96)`）。空列表窗口自适应收缩（自动高度 `LIST_TOP + 126 + FOOTER_H = 320` 逻辑像素）时内容面上移，底边锚定的按钮正好压进标题与副文案中间。
- **命中尺寸来源不一致**：`hit_empty_clear` 用 `panel_dimensions` 反推宽高，paint 用真实客户区 `w, h`，存在「看着在按钮上、点了没反应」风险；且未判断 `filtered.is_empty()`。

### 变更

- 新增 `ui::content_surface_rect(client_w, client_h, scale, dy)` 与 `ui::empty_state_layout(surface, can_clear, scale)`：paint、空态排版、按钮命中全部共用同一份内容面矩形与流式布局。垂直顺序（逻辑像素）：40×40 图标砖 → 14 → 24 标题 → 6 → 20 副文案 →（14 → 32 高「清除筛选」胶囊，宽 120，仅 `can_clear` 时占高度，不显示不留空隙）。整组在实际绘制的白色内容面内水平、垂直居中。
- `hit_empty_clear` 改用 `GetClientRect(app.hwnd)` 取真实客户区宽高，并仅在 `filtered.is_empty() && can_clear` 时命中。
- 空态高度下限与自动高度：`panel_height_for` 空态自动高度改为 `LIST_TOP(120) + EMPTY_SURFACE_H(230) + FOOTER_H(74) = 424` 逻辑像素（按钮版整组 150，上下各留 40）；新增 `EMPTY_MIN_PANEL_H = 400`，浮窗空态时 `panel_dimensions` 与 `WM_GETMINMAXINFO` 的最小高度均不低于 400 逻辑像素（内容面至少 206，上下留白 >= 28），手动拖矮也不顶边。
- 文案与图标：显示「清除筛选」按钮的分类空态副文案精简为「复制新内容后自动归入对应分类」（去掉与按钮重复的「点全部返回」）；空态图标砖里的手画圆+线（`px(1.8)` 粗线）换成原稿 `SvgIcon::Search`（22×22 逻辑像素居中于 40×40 砖内，颜色用次级灰 `pal.text_secondary`）。
- 单测：新增 2 个测试（`440/500/640/424` 高度 × `1.0/1.25/1.5/2.0` 缩放 × 有无按钮矩阵断言按钮 `top >= sub.bottom + 12`、`bottom <= surface.bottom - 8` 及居中性；空态自动高度/最小高度留白断言），共 **48 个单测全部通过**；`cargo check` 0 error 0 warning；对比度审计 `failures=0`。
- 实机快照（仅 `SW_SHOWNOACTIVATE` + 消息投递 + BitBlt，不碰真实鼠标键盘剪贴板）存于 `C:\Users\MechRevo\qtest\v012_beta6_snap\`：图片分类 0 条、搜索无结果、完全无记录、正常列表、记忆短高 440 共 5 张，另有 `empty_snapshot_report.txt` 记录实测矩形与端到端 PostMessage 点击「清除筛选」恢复列表验证。

## [0.12.0-beta.5] — 2026-12-30（预发布，未推送 GitHub）

> 主题：不再手工近似画图标，改为从定稿 HTML 的原始 `<symbol>` / 内联 `<svg>` 离线生成矢量路径，用 GDI+ 原生 `GpPath`（椭圆弧 + 三次贝塞尔 + 圆角矩形）1:1 渲染；同时按定稿 CSS 对齐主浮窗几何与色板。保留 beta.3（开关整行可点、无窗外/内阴影、无 `CS_DROPSHADOW`）与 beta.4（HRGN / 玻璃裁剪 / 描边同半径修复）。

### 根因（为什么 beta.4 图标粗一圈、齿轮变尖刺星）

- **线宽把 viewBox 单位误当屏幕像素并四舍五入**：SVG `stroke-width="1.8"` 是 `0..24` viewBox 坐标单位。定稿工具栏渲染尺寸为 19×19 逻辑像素，屏幕逻辑线宽应为 `19/24 × 1.8 = 1.425`（齿轮 sw=1.75 → 1.385），scale=1.5 时物理线宽 = `19/24×1.8×1.5 = 2.1375` 物理像素。beta.4 直接 `px(1.8, sc)` 取整成整数物理像素（scale=1.5 时 `round(2.7)=3px`），比定稿 `1.5` 档放大后的线宽更粗，且 `Gfx` 绘制在 HDC 物理像素坐标下，取整误差被进一步放大；同时手绘用 `polyline` 折线模拟圆弧齿轮，必然画成尖角星芒；`ic-expand` 两段箭头结构未完整还原。
- **修复**：线宽改为纯 `f32` 计算 `pen_width_phys = (box_phys / 24.0) * sw`（不经过 `ui::px()` 取整），`GdipCreatePen1(color, width, UnitPixel)` + 圆头线帽 `LineCapRound` + 圆角连接 `LineJoinRound`；坐标按 `left + vx * box_phys / 24` 浮点映射到 `GpPath`。图标颜色统一用定稿 CSS：工具栏默认 `#6E6E73` 透明底（仅真正 active 才 `rgba(0,122,255,0.12)` + `#0071E3`），搜索放大镜 `#6E6E73`、占位 `#86868B`（14.5px），行图标砖 `rgba(118,118,128,0.105)` + `#5E5E64`（选中 `rgba(0,122,255,0.125)` + `#0066CC`）。

### 变更

- 新增 `tools/gen_icons.py`（离线 SVG→Rust 生成器，完整解析 `M/m L/l H/h V/v C/c S/s Q/q T/t A/a Z/z`，`s` 反射控制点、`q/t` 转三次贝塞尔、`a` 按 SVG 规范 endpoint→center 转 `GpPath` 椭圆弧；`<circle>`/`<ellipse>` 转两段 180° 弧；`stroke="none"` 实心小圆点单独走 `GdipFillEllipse`；多 `M` 用 `GdipStartPathFigure` 分段，不画子路径间连线）。生成 `src/svg_icons.rs`（31 个图标常量与 `draw()`，无第三方 crate、单文件 EXE；用后正确 `GdipDeletePath` / `GdipDeletePen`）。
- 全量替换位置：顶部工具栏 4 图标（`ic-density`/`ic-columns`/`ic-expand`/`ic-gear`，侧边栏 `ic-pin`）、搜索放大镜 `ic-search`、搜索清除 `×`、8 类行图标砖（`ic-doc`/`ic-files`/`ic-code`/`ic-shield`/`ic-bubble`/`ic-link`/`ic-memo`/`Image`，图片条目保留缩略图）、行内 4 操作图标（Pin/Eye/Copy/Trash 同 viewBox 24 细线 SVG）、设置窗品牌白剪贴板（17×17）、5 个导航图标（18×18）、关闭 `×`（16×16），以及右键菜单全部工具图标（`menu.rs`）。
- 主浮窗几何与色值对齐 `index.html` CSS（逻辑像素）：`PAD=16`、`SEARCH_TOP=20`/`SEARCH_H=42`、工具栏按钮 34×34 间距 6、搜索与工具栏间距 16、`FILTER_TOP=74`/`FILTER_H=34`（轨道圆角 10、滑块圆角 8、内缩 2、分段字 13px）、`LIST_TOP=120`、内容面圆角 18 + 内 padding `SURFACE_PAD=6`（选中行距内容面左右各 6px）、舒适档行高 `ROW_H=62`、默认 7 行面板高 640 逻辑像素、图标砖 34×34 圆角 9 + 20×20 SVG、文字起点 `12+34+10=56`、分隔线 `left:56` / `right:12`（最后一行不画）、标题 15px/500 单行省略 + 副行 12.5px `#6E6E73`、tag 11.5px、序号 12px `#8E8E93`、页脚 12px `#8E8E93` 距底 14（去掉页脚顶部横线）。
- 配置迁移：`ui_revision` 升到 3，将 beta.4 及更早保存的旧面板/设置窗记忆尺寸作废一次（旧 `panel_h` 会挤压新的 62px 行与页脚），迁移后手动调整仍正常记忆。
- 色板对齐 `:root`（`--track` 0.13、`--blue-sel` 0.10、图标灰 `#5E5E64`、`--ink3` `#8E8E93`、warn `#9A5B00` 等）；重跑对比度审计 `pairs=25 text=6 graphic=4 exempt=15 failures=0`。
- 测试：46 个单测全部通过（含新增 `svg_icons` 6 个线宽/弧参数化/多子路径分离数值单测、更新主浮窗几何与 `ui_revision=3` 迁移断言）；`cargo check` 0 error 0 warning。

### 验证与交付

- 线宽像素积分实测（定稿 PNG vs release 实机快照，均为 2 物理 px/逻辑 px）：分栏竖线 1.425 vs 1.451 逻辑像素、齿轮中心圆环壁 1.408 vs 1.416 逻辑像素，最大线宽误差 0.077 逻辑像素（标准 <0.4）。300% 放大核对：齿轮为 8 个圆润齿瓣、扩展为左上外扩两组分离箭头（↗ / ↙ 不相连）、7 个行图标与定稿逐一对应。
- 本地构建提交到 `v0.12-beta` 分支（不 push）；beta.4 EXE 备份为 `dist\qingtie_v0.12.0-beta.4.exe`，`dist\qingtie.exe` 已覆盖为 beta.5。快照与对比图存于 `C:\Users\MechRevo\qtest\v012_beta5_snap\`。

## [0.12.0-beta.4] — 2026-12-30（预发布，未推送 GitHub）

> 一次合并两件事：① 修用户实测 beta.3 的「窗口四角双层圆角 / 蓝灰月牙缝」；② 按 `docs\design\v012\` 视觉定稿对齐 UI。保留 beta.3 的「开关整行可点、无窗外投影与控件内阴影、无 `CS_DROPSHADOW`、1px 淡描边」。

### 修复

- **窗口四角双层圆角 / 蓝灰月牙缝**（用户实测截图 @150%：外层灰色圆弧 ≈14px + 内侧玻璃圆角 ≈42–46px + 中间蓝灰楔形）。**根因**：`src/main.rs` 的 `WM_SIZE` 把 `SetWindowRgn` 包在 `if w != app.client_w || h != app.client_h` 里，而 `relayout()` 先同步 `client_w/client_h` 再 `SetWindowPos` → WM_SIZE 到达时条件恒假 → 圆角 HRGN 在正常流程中**从未生效**，窗口是矩形，只被 DWM 系统圆角（`DWMWP_ROUND`，约 8dip）硬裁；同时 `glass::paint_full` 把矩形玻璃位图铺满整个客户区、外壳描边按矩形画，被裁后圆角外露矩形玻璃形成月牙。**修复**：
  - `src/main.rs`：新增 `PANEL_SHELL_R = 26.0` 与 `apply_panel_region(app, w, h)`；`WM_SIZE` 改为 `w>0 && h>0` 时**无条件**重设 region；`relayout()` / `reposition()` 在 `SetWindowPos` 后各调一次；快照场景也改走同一个 `apply_panel_region`（不再在快照里特判 `SetWindowRgn`，截图即真实路径）。
  - `src/glass.rs`：新增 `paint_full_round(hwnd, hdc, w, h, radius)` —— GDI+ 抗锯齿圆角路径裁剪 + `GdipDrawImageRectRectI` 绘制玻璃位图，GDI+ 不可用时退回原矩形 `paint`；删除旧 `paint_full`。
  - `src/visual.rs`：`ensure_started` / `build_round_path` 提升为 `pub(crate)`；`Gfx` 新增 `clip_round(x, y, w, h, r)`（`GdipSetClipPath` + `CombineModeReplace`）与 `reset_clip()`。
  - `src/ui.rs`：新增 `SHELL_STROKE_INSET = 0.75`；`paint()` 顺序改为 GDI 铺底 → `glass::paint_full_round(hwnd, hdc, w, h, px(26, sc))` → `Gfx::new` → `clip_round(0, 0, w, h, shell_r)` 内画顶部高光 / 折射横线 / 内缩 0.75 逻辑像素描边 → `reset_clip()`。
  - `src/menu.rs` / `src/preview.rs` / `src/rulesdlg.rs` / `src/settings.rs`：玻璃先画再取 `Gfx`，统一走 `paint_full_round` + 同半径 `clip_round` + 内缩描边；`settings.rs` 新增 `SETTINGS_SHELL_R = 22.0`（原描边硬编码 18、HRGN 用 `22*scale` 不一致），`preview` / `rulesdlg` 描边改用缩放后的 `CARD_RADIUS`（原用未缩放常量）。至此 **HRGN 半径 = 玻璃裁剪半径 = 描边半径**（主浮窗 26 / 设置·预览·规则 22 / 菜单 16 逻辑像素）。四角数值校验：四角边界点到理论圆心距离 50.2–54.7px（理论 52px，scale=2.0），角点外 3px 为桌面背景。

### 变更（按 `docs\design\v012\` 视觉定稿对齐 UI）

- **搜索胶囊**：占位文案改为定稿原文「搜索内容、拼音首字母、来源或标签」（`main.rs` 的 `edit_proc` 叠绘与 `ui.rs::paint_edit_placeholder` 同步）；圆角改为跟随高度 `h/2`（完整胶囊，原固定 21 逻辑像素）；仅聚焦（`GetFocus() == app.edit`）时显示极淡外环（宽 1.25 逻辑像素、半径 +1），未聚焦不画蓝圈；1px 描边改用 `field_border`。
- **顶部工具栏 4 图标重绘**（`ui.rs::draw_toolbar_button`，线宽统一 1.8 逻辑像素圆头圆角）：密度 = 三层叠卡（顶菱形 + 两层错位折线，替换原三条横杠）；分栏 = 圆角外框 14×12 + 中间竖线（不再随 `grid_cols` 变 1–3 栏）；扩展 = 对角双向箭头（跨度 14×14）；设置 = 封闭 8 齿齿轮轮廓（齿顶 r7.5 / 齿根 r5.2 / 中心孔 r2.6，不再是圆 + 放射线）。`active` 参数语义逐处核对无误未改。
- **侧边栏固定按钮 / 行内置顶**：改为同一枚斜 45° 经典图钉（`draw_pin_glyph`：钉头圆盘 + 梯形钉身 + 钉尖），替代原空心图钉 / 竖直图钉。
- **iOS 分段条**：滑块圆角 `thumb_h/2`（跟随轨道高度），选中标签改用 semibold，未选中 `meta` 灰；保留 1px 发丝描边与 `K_SLIDER` 动画。
- **列表行图标按语义分 8 类**（`ui.rs` 新增 `GlyphKind{Doc, Files, Code, Shield, Chat, Link, Memo, Image}` 与纯函数 `glyph_kind_for_entry`）：优先级 Image → Shield（`sensitive` 非空 / 标签含 敏感·已遮罩·遮罩 / 文本含 `*` 掩码）→ Chat（验证码）→ Link（标签含 链接·已净化 / `http(s)://` 开头）→ Code（标签含 代码 / `code_like`：select、npm、curl、irm、`<div` 等命令前缀、尖括号、JSON 花括号）→ Memo（来源或标签含 备忘录·便签·待办·notes·todo）→ Files（`is_file()` / 标签含 文件）→ Doc。图形重绘：文档 = 圆角折角页 + 两行线；文件 = 前后两张错位叠放圆角纸（前页遮出层次，去掉 TXT 字母块）；代码 = 细窄 `< >` 圆角尖括号（中间留 6 逻辑像素空隙，不再糊成菱形）；盾牌 = 圆润盾形 + 勾；验证码 = 圆角气泡 + 左下小尾 + 两行横线（长 / 短）；链接 = 两枚同向 45° 倾斜相扣椭圆链环（替换左右反向张开的"心形"）；备忘录 = 圆角记事本 + 顶部两枚装订短线 + 三行线。新增单测 `ui::tests::glyph_classifier_matches_design_rows`、`ui::tests::glyph_classifier_priority_counterexamples`（含 `138****8000`→Shield、`curl -N 'https://…'`→Code、纯 `https://…`→Link、敏感优先于链接/代码 等反例）。
- **设置窗**（`settings.rs`）：5 个导航图标重绘（8 齿齿轮 / 折角文档 / 盾牌 + 勾 / 数据库圆柱 / 圆圈 i，19 逻辑像素、1.8px 线）；新增 `draw_brand`：28×28 圆角 7 蓝底方块内白色剪贴板 + 右侧「轻贴设置」semibold；通用页拆为**两张白卡**（`CARD_GAP0 = 19`，卡 1：呼出快捷键 / 开机自启动 / 暂停监听；卡 2：快捷键方案 / 窗口形态 / 浮窗位置 / 列表分栏），7 行全部 two_line 并配说明文案：呼出快捷键「按一下快速打开剪贴板」、开机自启动「登录 Windows 后自动运行」、暂停监听「暂停记录新的复制内容」、快捷键方案「切换呼出与唤起的按键组合」、窗口形态「剪贴板面板出现的位置与形态」、浮窗位置「浮窗出现时参照的屏幕位置」、列表分栏「剪贴板记录在面板中的排布方式」；分段文案：窗口形态 `["浮窗","左侧栏","右侧栏"]`、浮窗位置 `["屏幕中心","鼠标指针"]`；列表分栏保留三态 `["单栏","双栏","自动"]`（自动模式功能已存在、外部脚本依赖三态，未降为定稿稿面的两态）；分组说明改「呼出方式、快捷键、窗口形态与列表布局」；`activate()` 提示条文案同步。新增测试 `general_group_two_cards_split`、`general_group_content_height_fits_second_card`。版本文字 `v0.12.0-beta.4`。
- **页脚**：主浮窗保持「↑↓ 选择 · Enter 粘贴 · Ctrl+E 预览 · F1 语法」+「共 N 条」；侧边栏固定态「已固定 · 点顶部取消」、未固定态「Esc 关闭 · 鼠标移开自动收起」（逐字核对定稿图修正）。选中行确认为圆角浅蓝底、无左竖条、无投影。

### 已知未做 / 保持不变

- 清除按钮 `×` 的 hover 圆底未接通（`hover_action` 在 `main.rs` 的 `WM_MOUSEMOVE` 映射里没有清除按钮序号，`ui.rs` 拿不到鼠标坐标）；本轮跳过，不影响功能。
- `tests/automation/test_position_v08.py` / `test_v10_features.py` / `test_settings_v06.py` / `test_hotkey_v08.py` 里仍有旧几何与旧分段文案的硬编码断言（外部桌面自动化脚本，本轮未同步，也未运行）。
- 色板令牌未改，`python tools\contrast_audit.py --check` → `pairs=25 text=6 graphic=4 exempt=15 failures=0`。

### 验证

- `cargo check --message-format short`：0 error / 0 warning
- `cargo test --bin qingtie`：**40 passed / 0 failed**（beta.3 基线 36 + 新增 ui 2 个 + settings 2 个）
- `cargo build --release`：成功
- 实机快照（release 版 `dist\qingtie.exe`，`QINGTIE_SNAPSHOT_DIR` + `QINGTIE_GLASS=1`，11 张）与对比图（5 张）+ `corner_check.txt`：`C:\Users\MechRevo\qtest\v012_beta4_snap\`

### 发布制品（本地）

- 文件：`dist\qingtie.exe`（release 构建，未签名）；旧版备份为 `dist\qingtie_v0.12.0-beta.3.exe`
- 大小：2,839,552 字节（约 2.71 MiB）
- SHA-256：`89e30681267a5bb9fb8ce844d79a74d8ea1ad7efa0024993ffe0c1884a7d2962`
- 分支：`v0.12-beta`（基于 `d5c1502` beta.3），未改 `main`、未动 v0.11.1 Release、未 push
- 截图：`C:\Users\MechRevo\qtest\v012_beta4_snap\`（11 张 `v012b4_*.png` + 5 张 `compare_0*.png` + `corner_check.txt`）

## [0.12.0-beta.3] — 2026-12-30（预发布，未推送 GitHub）

### 修复

- **设置窗开关点不动**：「开机自启动」「暂停监听」（以及「自动规则」「链接净化」「敏感遮罩」三个开关和「自定义规则」「打开目录」「清空历史」「恢复默认」四个按钮）鼠标点击、Tab 焦点均无响应。根因是 `settings.rs` 的 `targets()` 用 `hits(r, 0, 0)` 判断矩形是否有效——`hits` 在「矩形非空」之外还要求包含坐标 `(0,0)`，而所有开关/按钮矩形都远离原点，于是这些目标从未进入命中表，点击落到「点空白处」分支只清焦点。改为仅判断矩形非空，并补可判定的命中单测（开关中心、标题文字区、按钮、反向不误命中等，scale 1.0 / 1.5 双跑）。
- **设置窗整行可点**：开关目标矩形从「只有开关本体」扩大到整行（iOS 设置手感，点标题或副标题也能切换），每行只保留一个目标，开关本体仍可点。

### 变更

- **去掉阴影**：按用户实测反馈「阴影强度太大，直接去掉阴影」，停用窗外分层投影（删除 `src/shadow.rs` 及其在主浮窗 / 侧边栏 / 设置窗 / 菜单 / 预览窗 / 规则窗的全部 `sync` / `hide` / `remove` 调用），并删除全部控件内阴影（`Gfx::shadow_round` 及其 15 处调用：卡片、选中行、分段滑块、开关圆点、按钮、胶囊、工具提示、TXT 块等）。
- **边界改用淡描边**：窗口、卡片、白色滑块、开关圆点在白色桌面上靠 1px separator 级极淡描边与 1px 顶部高光区分层次，无黑边、无发光；圆角与真毛玻璃保持不变。
- **行内态反馈**：设置窗开关行新增整行 hover / 按压 / 焦点环反馈。

### 发布制品（本地）

- 文件：`dist\qingtie.exe`（release 构建，未签名）
- 大小：2,833,408 字节（约 2.70 MiB）
- SHA-256：`09911a9326f33f572ee41341237c6d70ac5e3e854e932631b6722ef1e5588e01`
- 分支：`v0.12-beta`（基于 `77aa1d5` beta.2），未改 `main`
- 截图：`C:\Users\MechRevo\qtest\v012_beta3_snap\`（真实桌面带壁纸，11 张）

## [0.12.0-beta.2] — 2026-12-29（预发布，未推送 GitHub）

### 发布制品（本地）

- 文件：`dist\qingtie.exe`（release 构建，未签名）
- 大小：2,843,648 字节（约 2.71 MiB）
- SHA-256：`62b59f48c5009be13c2ab1edd4eb76861ee306c945c73bc7df3f19fa7e3f25d9`
- 分支：`v0.12-beta`（基于 `5dfc1bc` beta.1），未改 `main`

### 新增

- **真背景毛玻璃**：显示前抓屏（排除自身）→ 降采样盒式模糊 → 饱和度 1.3–1.4 / 提亮 → 玻璃底色（浅色叠白约 50%、深色叠冷深灰约 76%）→ ±3 细颗粒；按窗口缓存，仅在显示、移动结束、缩放结束、主题切换、DPI 变化时重算。
- **窗外双层柔和投影**：独立逐像素透明分层窗，外层大范围环境影 + 贴窗接触影；覆盖主浮窗、侧边栏、设置窗、菜单、预览窗、规则窗。
- **圆角 region**：主浮窗约 26 逻辑像素，设置 / 预览 / 规则窗约 20–22，菜单约 16。
- **搜索框占位提示**：由 `edit_proc` 在原生 `WM_PAINT` 后叠绘「搜索内容 · 拼音首字母 · @来源 · #标签」（`EM_SETCUEBANNER` 在深色/自定义背景兼容性差已弃用）；`WM_CTLCOLOREDIT` 修正为取 `wParam` 作 HDC，底色按玻璃顶部平均色 + 叠层动态计算（`edit_brush`），`WM_ERASEBKGND` 同步接管，深色下不再出现白底；仅聚焦时显示克制 focus ring。
- **设置窗键盘焦点**：`Tab` / `Shift+Tab` 遍历，`Enter` / `Space` 激活，焦点元素显示 focus ring；导航 / 按钮具备 hover / pressed / focus 态；导航分组淡入。
- **侧边栏窄宽排版**：标题最多两行折行省略、副行单行省略，胶囊不遮标题、放不下另起一行，行高自适应，底部留白收紧。

### 变更

- **设置窗尺寸迁移**：新默认 1100×720、侧栏 238、断点 640；旧 660×540 配置在 `config.ui_revision < 2` 时一次性重置到新默认并写回 `ui_revision=2`，之后手动调整仍正常记忆。
- **主浮窗细化**：26 圆角外壳 + 1px 描边 + 顶部高光；内容面 18 圆角高不透明；选中行 12 圆角浅蓝、左右内缩 6–8px、无左侧蓝条；工具栏 34×34 圆形按钮；iOS 分段控件（轨道 + 白色浮起滑块）。
- **图标统一**：1.75–1.9 逻辑像素圆头圆角细线；图钉 / 齿轮重绘为明确的推图钉与齿轮（不再像准星 / 太阳）；行 kind 图标、文件类型块（TXT）、工具栏、行内、菜单图标同一套规格。
- **动效**：呼出位移 + 淡入；Esc / 点击外部 / 失焦快速淡出 + 轻微下移回缩；侧边栏从屏幕边缘滑入带回弹；工具提示为玻璃小胶囊；滚动条悬停加粗。
- **菜单 / 预览 / 规则窗**：玻璃底 + 阴影 + 圆角 region；菜单 hover 胶囊支持 `↑↓` / `Enter` / `Esc`；预览 / 规则按钮 hover / pressed / focus；深色输入框底色统一。
- **面板几何**：默认宽 600、行高 60、工具栏按钮 34、搜索框高 42、筛选高 34、底栏高 38、列表顶距 98、行内按钮 28、按钮间距 4、操作区宽 124。
- **对比度审计**：令牌改以 `src/visual.rs` 的 L / D Palette 为准；审计 25 组（文字 6、图形 4、豁免 15），WCAG AA 0 失败，见 `docs/CONTRAST.md`。

### 降级与无障碍

- 抓屏失败、远程桌面、系统关闭透明效果或高对比度模式开启时，外壳自动退回渐变玻璃。
- 尊重系统「减少动画 / 减少透明 / 高对比度」设置：减少动画时改为 80ms 淡入淡出或直接切换；减少透明时变不透明纯色并保留描边。

### 未变更

- 核心交互与 beta.1 定稿一致：单击整行只选中，双击整行或 `Enter` 粘贴，按下拖出该行松开 = 取消，双击行内按钮 / 筛选段不触发粘贴；`Esc` 逐层（清搜索 → 重置筛选 → 收起）。
- 粘贴队列、富文本原格式粘贴、敏感遮罩、自动规则、历史加密等核心流程保持不变。

## [0.12.0-beta.1] — 未发布（提交 `5dfc1bc`）

### 新增

- **界面整体重绘（Apple / iOS 质感）**：主浮窗圆角外壳 + 1px 描边与顶部高光、18 圆角内容面、选中行 12 圆角浅蓝底（移除左侧竖蓝条）、低饱和胶囊彩字、34×34 圆形工具栏按钮、iOS 分段控件带浮起滑块、细滚动条、空态「清除筛选」胶囊。
- 左侧 / 右侧边栏、设置窗（1100×720、左侧 238 导航、圆角卡片、iOS 开关、分段与主 / 次 / 危险按钮）、右键与托盘菜单（圆角 16 卡片）、预览窗与自动规则窗同步换肤。
- 弹簧动效引擎 `src/anim.rs`：呼出位移淡入、选中条流动、筛选滑块、状态胶囊、工具提示、按压反馈；键盘操作零等待。
- Finder 式点击交互：单击整行只选中，双击整行或 `Enter` 粘贴；按下拖出该行松开 = 取消；行内按钮与胶囊点击不触发粘贴。

### 变更

- 面板默认宽由 v0.11.1 的 560 调整为 600；顶部工具栏按钮由 28×28 改为 34×34 圆形。
- 设置窗默认尺寸由 v0.11.1 的 660×540 调整为 1100×720；窄于 640 逻辑像素导航改为顶部标签。
- 图标线条改为 GDI+ 抗锯齿细线；类型图标块与胶囊配色低饱和化。
- 新增依赖特性 `Win32_Graphics_GdiPlus`（系统自带 GDI+，仍离线运行、无第三方库）。

### 已知限制

- 该版本为内部预发布构建，未生成对外 Release 制品；旧版回退请使用 GitHub v0.11.1 Release。
