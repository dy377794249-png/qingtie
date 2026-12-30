# 更新日志（Changelog）

本文件记录轻贴（QingTie）各版本的变更，格式遵循 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)，
版本号遵循 [语义化版本](https://semver.org/lang/zh-CN/)。

> 说明：`0.12.0-beta.x` 为预发布版本，**尚未推送 GitHub**（未新建 Release，也未覆盖 v0.11.1 Release）；
> 旧版回退请使用 GitHub 上的 v0.11.1 Release。

## [Unreleased]

- 待办：推送 GitHub 并在发布时补 Release 链接（本地 `dist\qingtie.exe` 已更新为 beta.4）。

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
