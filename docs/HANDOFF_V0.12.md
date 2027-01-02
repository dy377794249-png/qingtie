# 轻贴 QingTie · v0.12 分支交接书

> 交接日期：2026-12-30（2027-01-02 更新顶部说明）  
> 当前版本：`0.12.0-beta.9`（已合入 `main` 并发布 GitHub 预发布 Release；下方正文中的分支地图与版本演进写于 2026-12-30 的 v0.12-beta 分支时期，`main` 后来已合入 v0.12 系列不再是 `421a2a5`，`v0.11` 分支与 tag `v0.11.1` 仍保持 `421a2a5` 未动）  
> 稳定旧版入口：`v0.11` 分支与 tag `v0.11.1`（GitHub Latest 仍为 v0.11.1）  
> 仓库：https://github.com/dy377794249-png/qingtie

> **联网边界的重要更新（Owner 于 2027-01-02 明确拍板）**：自 **`0.12.0-beta.7`** 起，轻贴新增**自动更新**功能，会在后台访问 **`https://api.github.com`** 与 GitHub Release 资产下载地址（`github.com` 重定向到 GitHub 资产 CDN）。这是 Owner 在 2027-01-02 明确要求的联网例外（原话：「我希望它能在我发布新版本后自动更新，而不是每次都提醒你一遍」）。原产品红线「纯本地离线 / 不联网」现在的准确含义是：**剪贴板历史、图片、队列、设置等用户数据永远只保存在本机、不上云、不同步，剪贴板功能本身不访问任何网络**；联网仅发生在版本检查与更新包下载（且可在「设置 → 通用 → 自动更新」关闭）。正文第 8 行与第三节第 4 条中「纯本地离线、不联网」按此口径理解。

**新接手的 Agent 请先读这一份，再读根目录 `HANDOFF.md`。** 根目录 `HANDOFF.md` 正文是 v0.11.1 时代写的交接书，里面写的产品红线（不做云同步、不做无障碍、纯本地离线、单文件 EXE 等）继续有效，但“当前版本、默认窗口尺寸、点击行为、图标实现”等以本文和 `CHANGELOG.md` 顶部为准。

---

## 一、分支地图：11 和 12 怎么并存、互不干扰

| 分支 / 标签 | 指向 | 用途 | 规则 |
| --- | --- | --- | --- |
| `main` | `421a2a5`（v0.11.1） | GitHub 默认分支，保持 v11 稳定版 | 未经验收和用户同意，不要往 `main` 推送或合并 |
| `v0.11` | `421a2a5`（与 `main`、`tag v0.11.1` 完全同一提交） | 给 11 版本单独挂的固定分支入口 | 不在上面开发新功能；和 `main` 不会互相冲突 |
| `tag v0.11.1` | `421a2a5` + Release 资产 `qingtie.exe` | 用户回退 11 版的官方下载入口 | 不删、不改名、不覆盖 Release 资产 |
| `v0.12-beta` | `v0.12.0-beta.6` 及后续提交 | 12 版本 Apple 风大改版的开发主线 | 12 版所有工作都在这个分支上做，日常小步提交 |

为什么不会冲突：Git 分支是各自独立的提交快照。`v0.12-beta` 是从 `421a2a5` 切出来的，在它上面改代码、改文档、提交，不会碰 `main` 或 `v0.11` 指针。将来 12 版验收通过、用户同意合并时，因为 `main` 没动，普通合并（或 PR merge）就是干净合入，不会产生分支打架。

常用命令：

```powershell
git switch v0.11          # 查看/构建 11 版代码（切分支前确保工作区已提交或 stash）
git switch main           # main 也是 11 版（421a2a5）
git switch v0.12-beta     # 回到 12 版开发分支
```

本机 `dist/` 被 `.gitignore` 忽略，所以本地备份的各版本 EXE（`qingtie_v0.11.1.exe`、`qingtie_v0.12.0-beta.*.exe`）只在本机 `E:\工作区\豆包工作区\qingtie\dist\` 里，不在 git 里。

---

## 二、v0.12 全过程与每版结果（为什么现在长这样）

### 1. 设计定稿与交互拍板（动手写代码前）

- 用户先确认了 5 张视觉定稿 PNG（在 `docs/design/v012/`：`v012_01_floating_light.png`、`v012_02_floating_dark.png`、`v012_03_sidebar_left.png`、`v012_04_sidebar_right.png`、`v012_05_settings_light.png`），评价“看着还不错”。
- 渲染这 5 张图的原始 HTML + SVG 源码已收进 **`docs/design/v012/html/`**（详见该目录 `README.md`）。**这是图标 1:1 复原的数据源。**
- 设计规范与交互说明见 `docs/design/v012/VISUAL_BRIEF.md` 和 `docs/design/v012/INTERACTION_SPEC.md`。用户拍板的三项交互：
  1. **更明显的 iOS 弹性动效**（键盘上下选择零等待，不能被动画拖慢）；
  2. **单击只选中，双击或按 `Enter` 才粘贴**（Finder 式，与 v11 的“单击直接贴”不同）；
  3. **旧界面不留切换开关**（想回旧版就下 GitHub `v0.11.1` Release）。

### 2. beta.1 → beta.6 演进表

| 版本 | commit（前缀） | 做了什么 | 用户实测反馈与修正 |
| --- | --- | --- | --- |
| beta.1 | `5dfc1bc` | 引入 GDI+（`src/visual.rs` 的 `Gfx` 抗锯齿封装 + Apple 浅/深 Palette）、弹簧动画引擎 `src/anim.rs`；实现单击选中/双击粘贴、圆角/iOS 开关初版 | 玻璃质感不够、没有阴影 |
| beta.2 | `77aa1d5` | 新增 `src/glass.rs`（排除自身抓后方屏幕→降采样→盒式模糊→饱和度/提亮/色调/颗粒，按 HWND 缓存，失败回退渐变）和 `src/shadow.rs`（窗外逐像素双层投影窗）；设置窗默认迁到 1100×720 | ① 设置窗「开机自启动」「暂停监听」**点不动**；② **阴影太大，直接去掉** |
| beta.3 | `d5c1502` | 修开关命中：根因是 `settings.rs` 的 `add()` 闭包里写了 `if hits(r, 0, 0)`（判断控件矩形是否包含屏幕原点 (0,0)），导致 9 个目标没进命中表；改为整行矩形并加测试。**彻底删除阴影**：删 `shadow.rs` 及全部调用、删 `CS_DROPSHADOW` 和 `Gfx::shadow_round`，改 1px 淡描边 | 四角出现“双层圆角 / 蓝灰月牙缝”（外层灰弧、里面白玻璃、中间露底色） |
| beta.4 | `ea897e9` | 修四角月牙根因：`WM_SIZE` 里 `SetWindowRgn` 被 `if w != client_w || h != client_h` 包住，而 `relayout()` 已先改 `client_w/h` 导致条件恒假。改为 `apply_panel_region()` 无条件设 HRGN + `glass::paint_full_round()` 同半径裁剪玻璃 + `clip_round` 内画描边（HRGN、玻璃、描边三者同半径：主浮窗 26、设置/预览/规则 22、菜单 16）。同时**手绘**了一版近似图标 | 四角通过；**图标不行**：笔画粗黑、齿轮像尖刺星、扩展箭头连成粗斜线，用户要求“完全复原定稿，图标体现软件完整度” |
| beta.5 | `ee225f5` | **不再手绘图标**：新增原生 GDI+ SVG 渲染器 `src/svg_icons.rs` + 生成脚本 `tools/gen_icons.py`，直接解析定稿 HTML 里的原始 SVG（`a` 椭圆弧转 `GdipAddPathArc`，贝塞尔转 `GdipAddPathBezier`，每个 `M` 独立子路径不连线），线宽按 `box_phys/24*stroke-width` 用 **f32 不取整**。替换工具栏、放大镜、8 类行图标、行内 4 按钮、设置导航/品牌/关闭×、右键菜单。主浮窗几何按定稿 CSS 对齐（PAD=16、工具栏按钮 34 间距 6、分段轨道 r10/滑块 r8、内容面内 padding 6、行高 62、文字起点 56），`ui_revision=3` 迁移掉旧记忆窗口高 | 图标 1:1 对齐通过（线宽实测误差最大 0.077 逻辑像素）；但在「图片」0 条等筛选空态下，**「清除筛选」按钮和标题重叠** |
| beta.6 | `50f5b29` | 修空态重叠根因：以前文字按内容区居中、按钮按窗口底边锚定，空列表窗口自动变矮就叠上了。改为统一 `content_surface_rect()` + `empty_state_layout()` 流式排版（图标 40 → 14 → 标题 24 → 6 → 副文案 20 → 14 → 按钮 32 高，无按钮时不留空），`hit_empty_clear` 用 `GetClientRect` 真实客户区算同一矩形；空态自动高 424、最小高 400；空态放大镜换 `ic-search` SVG（22×22） | **当前最新版本，待用户对新版做整体日常体验确认** |

### 3. 为什么 beta.4 手绘图标会显得粗——新 Agent 千万别踩回去

SVG 的 `stroke-width="1.8"` 是 **24×24 viewBox 内部单位**，不是屏幕像素。定稿 CSS 把工具栏图标显示成 19×19，所以屏幕上的真实线宽是 `19/24 × 1.8 ≈ 1.425` 逻辑像素。beta.4 直接 `px(1.8, sc)` 又四舍五入成整数物理像素，150% DPI 下变成 3px，比定稿粗约 40%。

**硬规则**：改图标、换图标、新增图标，一律改 `tools/gen_icons.py` 或在 `docs/design/v012/html/` 的 SVG 源码里改后重新生成 `src/svg_icons.rs`，或在 `src/svg_icons.rs` 里用同规范路径常量，禁止回到 `ui.rs` 手画折线多边形。

---

## 三、用户明确拍板的硬规则（覆盖早期设计稿/旧经验，不许擅自改回）

1. **绝对不加阴影**：不要窗外投影窗、不要控件内阴影、不要 `CS_DROPSHADOW`、不要卡片滑块阴影。定稿 PNG 里画的阴影以用户“直接去掉阴影”的决定为准；层次只用 1px 淡描边/hairline 和毛玻璃本身。这条覆盖了 `VISUAL_BRIEF.md` 或早期经验里“阴影要足”的说法。
2. **图标必须 1:1 对齐定稿原始 SVG**：不能“画个差不多的苹果风图标”。
3. **单击选中、双击或 Enter 粘贴**，旧界面不留切换开关。
4. **保留原生 EDIT 中文输入框**（搜索框输入体验依赖原生 EDIT），保留单文件免安装、剪贴板数据纯本地离线（不上云、不联网），不引入 WebView/Electron/Tauri 或重型第三方库（GDI+ 与 WinHTTP 均为 Windows 系统自带 DLL）。**自动更新访问 GitHub 是 Owner 2027-01-02 授权的联网例外**（见顶部声明），不要因旧「不联网」字面表述删掉自动更新；除更新检查/下载外不得引入其它联网行为。
5. **桌面测试纪律**（用户明确要求）：
   - 绝不在用户真实桌面运行 `taskkill /IM qingtie.exe /F` 去杀正在跑的轻贴实例（本机可能有用户旧实例一直在后台跑）。
   - 任何会抢占真实鼠标、键盘、剪贴板或前台焦点的自动化测试，**必须先告诉用户预计耗时并征得同意**；不静默跑、不频繁全量回归。
   - 优先用不碰键鼠的离屏快照和投递消息测试（见下节）。

---

## 四、构建、快照与常用工具

### Rust 与 Git 环境（本机 Windows）

- 仓库路径：`E:\工作区\豆包工作区\qingtie`
- Git 不在默认 PATH：`C:\Users\MechRevo\AppData\Local\Programs\Git\cmd\git.exe`
- Rust cargo：`C:\Users\MechRevo\.cargo\bin`；本机默认 toolchain 是 `stable-x86_64-pc-windows-gnu`，gcc 链接器自包含目录：`C:\Users\MechRevo\.rustup\toolchains\stable-x86_64-pc-windows-gnu\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained`
- 建议 `CARGO_TARGET_DIR` 用仓库外目录（如 `C:/Users/MechRevo/qingtie-target`），避免锁文件和仓库目录混杂；多 Agent 并行时各自用独立 target dir。

### 不抢键鼠的离屏快照（最常用验收手段）

设置环境变量 `QINGTIE_SNAPSHOT_DIR=<输出目录>` 后运行编译好的 `qingtie.exe`，程序会跳过单实例检查、把主浮窗浅/深、侧边栏、设置窗浅/深、预览、规则、右键菜单等渲染成 PNG 后自行退出。不会抢占鼠标键盘、不抢前台，也不会污染用户真实剪贴板历史。代码在 `src/main.rs`（搜 `QINGTIE_SNAPSHOT_DIR`）。

### 验证三件套

```powershell
cargo check --all-targets        # 要求 0 error 0 warning
cargo test                       # beta.6 为 48 个单测全过
python tools/contrast_audit.py --check   # 对比度审计 0 失败
```

改图标后重新生成并核对：

```powershell
python tools/gen_icons.py --out src/svg_icons.rs
```

---

## 五、当前状态与接手后的待办清单（按优先级）

beta.6 已经通过：编译 0/0、48 个 Rust 单测、对比度审计 0 失败、离屏快照实测无重叠且「清除筛选」投递消息模拟点击能正确把筛选重置为「全部」。用户已确认 beta.5 的图标精细度方向（原话是要求 1:1 复原，beta.5/6 已是同源路径），对 beta.6 的空态修复图尚未回复新的意见。

**还没做完或没实测的债（接手后优先核对，别对用户宣称已全量验证）：**

1. **自动化 UI 回归脚本过时**：`tests/automation/` 下的 `test_position_v08.py`、`test_v10_features.py`、`test_settings_v06.py`、`test_hotkey_v08.py` 等脚本仍是 v0.11 的旧坐标、旧分段文案（如旧按钮尺寸/位置）和“单击直接粘贴”预期，**在 v0.12 上没跑过**。若要做全量回归，必须先更新断言，并在隔离桌面（或先征得用户同意占用桌面的方案）下运行，不要直接在用户正在用的桌面上跑。
2. **设置窗右侧卡片与定稿细节差异**：设置窗通用页右侧沿用了 beta.4 的“两张白卡 + 每行说明文案”结构，和定稿图整体接近但不是逐像素同版式；其中「列表分栏」保留了 3 段「单栏 / 双栏 / 自动」（定稿图画了 2 段），保留理由是“自动分栏”是已有功能。已向用户说明，未要求改。
3. **图片条目图标**：图片类剪贴板条目在图标砖里显示真实缩略图，而不是相框 SVG（有意保留的功能，定稿示意行是文本）。
4. **输入法与 DPI 实机覆盖**：搜索框中文原生 IME 实机打字未专门回归；缩放只实机验证过当前屏幕的 150% DPI，125% / 100% 和多屏混合 DPI 只过了数学公式与单测。
5. **小交互尾项**：搜索框右侧清除 `×` 图标的 hover 浅灰圆底还没接（图形本身已是 SVG）；行内悬停 4 操作图标（置顶/预览/复制/删除）是补充设计（定稿图没画悬停态），如用户对造型有意见可继续用同规范 SVG 微调。
6. **文档里 v11 叙述残留**：`README.md` 的“功能”长条目里保留了 v0.11.1 按钮尺寸、坐标距离等历史描述（同一条目后半段追加了 v0.12 更新）。将来合并 `main` 发正式版前，建议把 README 整理干净，按最终 v0.12 行为写成一份清晰的说明，而不是叠补丁式长句。

### 将来合并回 `main` 并发布 v0.12 正式版的步骤（需用户明确同意后再做）

1. 用户确认 12 版日常体验通过，自动化测试脚本适配 v0.12 并在隔离环境跑通。
2. 确认 `main` 仍停在 `421a2a5`（若用户没让 11 版继续发补丁，`git merge v0.12-beta` 就是干净的）。
3. 更新根目录 `HANDOFF.md` 使其以 v0.12 为当前版本（届时不再把本文当临时分支文档，可直接把本文内容并入 `HANDOFF.md`）。
4. 打 tag `v0.12.0` 并创建新的 GitHub Release。**保留 `v0.11` 分支、`main` 历史提交、`tag v0.11.1` 和现有 v0.11.1 Release 资产不动**，用户随时可以回退。

---

## 五之二、v0.12.0-beta.7 交付摘要（2027-01-02）

本版在双 UI 基础上合并交付四项改动（详见 `CHANGELOG.md` 顶部与 `README.md` 对应专节）：

1. **自动更新（`src/update.rs` + `src/sha256.rs`）**：
   - `Config` 新增 `auto_update`（默认 true）、`update_proxy`（默认空）、`update_include_prerelease`（默认 true，因当前发布 beta 预发布）。`main.rs` 用 `TIMER_UPDATE`（5s 一次轻量 tick）在启动约 20s 首检、之后每 6h 检查；后台线程用 WinHTTP 拉 `releases?per_page=30`（UA 与 Accept 头），自写 SemVer 严格 `>` 当前版本才选，绝不被 Latest v0.11.1 降级。
   - 代理解析顺序：`update_proxy` → `HTTPS_PROXY`/`https_proxy` → 注册表系统代理（`Internet Settings` ProxyEnable/ProxyServer）→ 直连；显式代理连接失败回退直连一次。资产下载优先 API asset `url` + `Accept: application/octet-stream`，回退 `browser_download_url`。SHA-256 先查 asset `digest`（`sha256:...`），再查 Release body 的 64 hex，缺失或不匹配拒绝安装（`src/sha256.rs` 纯 Rust 实现）。
   - 自替换用新下载的 `data/update/qingtie-new.exe` 自己作为 updater：`--apply-update --pid <pid> --target <exe> --data-dir <dir>` 在 `main()` 最开头拦截（早于单实例/互斥体/热键/剪贴板监听），等旧 PID 退出（≤30s）→ 备份 `data/update/qingtie.prev.exe` → 同卷暂存 + `MoveFileExW` 原子覆盖 → **不带 `--autostart`** 启动 target 并在 1.5s 内早退时回滚备份重启。主线程退出前先保存 config 与 queue 再 `DestroyWindow(hwnd)` 正常清理托盘/热键。
2. **启动来源与单实例行为**：Run 键 `QingTie` 写 `"<exe>" --autostart`，启动时静默纠正缺参旧命令（快照模式不改注册表）。`--autostart` 启动后台托盘不弹窗；手动正常启动（含更新重启）启动完成调用 `app.show_panel()` 前台显示主面板（复用 `HWND_TOPMOST`/`SetForegroundWindow`/`BringWindowToTop`，遵循 Windows 前台锁限制）。已有实例时，手动二次启动投 `WM_ACTIVATE_SECOND` 后退出，`--autostart` 二次启动直接静默退出。
3. **两套设置窗「通用」页新增行**：苹果风卡 1 变 5 行（新增 `row_update_auto`/`toggle_update_auto`、`row_update_check`/`btn_update_check`），极简风单卡变 10 行；`group_content_h(0)` 已同步增大，超视口走现有自绘滚动条。改动相关 UI 几何单测与 legacy 快照中 `seg_style` 点击坐标（先滚动到可见区再按 `app.settings_scroll` 计算，避免行新增后 `seg_style` 落到视口底部之外被 `handle_click` 视口守卫忽略）。苹果风设置窗左下硬编码 `v0.12.0-beta.6` 已改为 `env!("CARGO_PKG_VERSION")`。
4. **浮窗拖动与四角修复**：
   - 浮窗拖动只在 `window_mode == 0` 生效（`panel_drag_zone` 三条纯壳层水平空白带，`WM_NCHITTEST` 返回 `HTCAPTION`，光标 `IDC_SIZEALL`），`WM_MOVING` 用 `clamp_drag_position` 夹在 `rcWork` 内；位置只在本次打开期间保持，再次呼出按 `panel_pos` 重定位（不记忆任意坐标）。
   - 四角白块根因：`DWMWCP_ROUND` 让 Win11 DWM 按系统约 8~13px 小半径合成边框/背景，与 `SetWindowRgn` 的 22/26px HRGN 形成双弧夹心外角残留。修复在 `src/corner.rs`：自绘圆角窗统一 `DWMWCP_DONOTROUND` + `DWMWA_BORDER_COLOR = DWMWA_COLOR_NONE` + `apply_round_region`；`settings.rs` 去掉圆角裁剪前的全矩形白底填充。极简风窗口保持原 `DWMWCP_ROUND`（无自绘整窗 HRGN，未改坏）。

本版验证基线：`cargo check --all-targets` 0 error 0 warning；`cargo test` **77 个单测全过**（另有 1 个 `real_network_download_and_verify` 标 `#[ignore]` 的真实网络测试，`cargo test real_network_download_and_verify -- --ignored --nocapture` 单独跑，覆盖走代理与直连下载 beta.6 资产并校验 SHA-256）；`python tools/contrast_audit.py --check` 0 失败。

---

## 五之三、v0.12.0-beta.8 交付摘要（2027-01-02）

修复 Owner 反馈「鼠标在下面滑动可复制内容栏时，上方搜索栏外框不停闪（蓝框与灰框交替）」：

- **根因代码证据**：`src/ui.rs` `paint()` 搜索胶囊分支原来直接 `let focused = GetFocus() == app.edit;` 决定画 `focus_ring` 还是只画 `field_border` 灰框；而 `main.rs` `WM_MOUSEMOVE`/`WM_MOUSELEAVE` 每次列表悬停变化都 `app.invalidate()`（`InvalidateRect(hwnd, NULL, false)` 全窗失效）并 `anim_kick()`，16ms `anim_tick` 也全窗失效。搜索栏被以动画帧频率反复重画，一旦 `WM_PAINT` 在系统焦点/激活/非客户区（含 beta.7 新加的 `HTCAPTION` 拖动带）派发间隙读到瞬时 `GetFocus() != app.edit` 就画一帧灰框，下一帧又恢复蓝框。另主窗 `WM_SETFOCUS` 未处理，点到非客户区拖动带会让焦点停在主窗 `hwnd` 而不回 `edit`。
- **修复（新模块 `src/search_focus.rs`）**：`App.search_focus: SearchFocusState` 只在 `edit_proc` 的 `WM_SETFOCUS`/`WM_KILLFOCUS` 更新（`WM_KILLFOCUS` 且 `wParam == app.hwnd` 面板内部转移保持 true），`ui.rs` 只读 `app.search_focused()`，不再在 `WM_PAINT` 调 `GetFocus()`；焦点状态真变化只失效搜索胶囊外扩区。列表悬停走 `hover_dirty_rects` 局部脏矩形（旧行 ∪ 新行 ∪ 附加区扣除搜索保护区），`anim_tick` 非面板开合弹簧只失效搜索保护区以下区域；主窗 `WM_SETFOCUS` 把焦点交回 `app.edit`。绘制双缓冲和 `WM_ERASEBKGND=1` 保持不动。极简风搜索框本身是无条件画蓝框（`legacy/ui.rs` 固定 `theme.accent` 2px 描边，无蓝/灰分支），无需改配色逻辑。
- **验证纪律**：不要注入真实鼠标键盘来测这个 bug（投 `PostMessageW` 消息 + `PrintWindow`/只读像素采样即可）。本版单测 **81 项全过**（新增 `src/search_focus.rs` 4 个测试），`cargo check --all-targets` 0 警告。本版发布后用运行中的 `0.12.0-beta.7` 客户端实测自动更新升级到 `0.12.0-beta.8`（真机端到端验证 `update.rs` 自替换链路，切勿手动覆盖 `dist/qingtie.exe` 冒充自动更新）。

---

## 五之四、v0.12.0-beta.9 交付摘要（2027-01-02）

修 Owner 反馈「鼠标滑动（悬停）不闪了，但鼠标滚轮上下翻页还是会闪」：

- **根因**：beta.8 只把 `WM_MOUSEMOVE`/`WM_MOUSELEAVE` 改成了局部脏矩形，滚轮链路 `WM_MOUSEWHEEL` → `scroll_by` → `set_scroll_index`（及滚动条拖动/轨道翻页 `scroll_page`）仍在 `set_scroll_index` 末尾调用 `self.invalidate()`（`InvalidateRect(hwnd, NULL, false)` 全窗失效）。而且 `set_scroll_index` 每次把 `hover` 清 None，真实硬件滚轮后系统会按静止光标位置再合成 `WM_MOUSEMOVE`，导致 hover 反复置空/恢复并叠加失效；同时列表行绘制缺视口裁剪（只有 `rows_for_view` 的 `+2px` 容差估算）。所以纯悬停不闪了、滚轮仍闪。
- **修复**：新增 `App::invalidate_scroll_area()` 与 `search_focus::scroll_dirty_rects` 纯函数（列表视口 ∪ 滚动条轨道等附加区 ∩ 客户区 − 搜索保护区），`set_scroll_index`、滚动条点击与 `anim_tick` 非面板弹簧分支统一改用它；提示气泡不活跃时悬停不再 `anim_kick` 空转定时器。新增 `ui::list_viewport_rect` / `legacy::ui::list_viewport_rect` 与 `Gfx::clip_rect`/`save_clip_state`/`restore_clip_state`（`visual.rs`），两套 `paint` 列表行循环包上 GDI `SaveDC`+`IntersectClipRect`+`RestoreDC`（苹果风叠加 GDI+ clip 保存恢复），保证局部重绘时行内容严格裁在列表视口内不外溢。`search_focus` 焦点语义、拖动带、四角 `DONOTROUND`、自动更新均不动。
- **测试基线**：单测 **83 项全过**（81 + 2 新增），`cargo check --all-targets` 0 警告。隔离 release 投递 `WM_MOUSEWHEEL`（±120，双 UI 各 96 次滚轮 + 10 次结束采样 = 106 次），`PrintWindow` 与屏幕 `ImageGrab` 搜索胶囊哈希均为 **106/106 恒定**。本版同样通过 beta.8 客户端自动更新升级到 beta.9 验证（切勿手改 `dist/qingtie.exe`）。

---

## 六、建议阅读顺序

1. 本文（`docs/HANDOFF_V0.12.md`）
2. 根目录 `HANDOFF.md`（看产品边界、架构原则、11 版以来积累的经验；版本与状态以本文为准）
3. `CHANGELOG.md` 顶部 beta.1–beta.6 条目
4. `docs/ARCHITECTURE.md`、`docs/TESTING.md`、`CONTRIBUTING.md`
5. `docs/design/v012/INTERACTION_SPEC.md`、`VISUAL_BRIEF.md`、`docs/design/v012/html/README.md`
