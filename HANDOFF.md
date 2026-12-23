# 轻贴 QingTie · 任务交接书

交接日期：2026-12-23　　交接版本：v0.5.0（commit `dd9fd24`）；main 已继续合入 v0.6.0 第二批与 v0.8.0（未打 tag/Release）　　仓库：https://github.com/dy377794249-png/qingtie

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
| 最新版本 | v0.5.0 为最新 Release；main 已合入 v0.6.0 第二批（#2–#7）与 v0.8.0（#18/#19/#20，未打 tag/Release） |
| 发布件 | Release v0.5.0 `qingtie.exe`，2,597,888 字节；当前 `dist/qingtie.exe`（含 #2–#7、#18–#20）2,649,088 字节 |
| SHA-256 | Release v0.5.0：`046e79221a3f8773706fdbb24d88937c30e4a3401cd89a3009ec2505838a8821`；当前 dist（含 v0.8.0）：`1274488f7577039316b3b0ad64757109c67e347c10d88beea40c24fbcdbb9a8e` |
| 源码规模 | 9 个模块，约 8,830 行 Rust |
| 依赖 | windows 0.61.3、serde/serde_json、pinyin 0.11、winreg 0.56、image 0.25（png+jpeg）、regex 1 |
| 工作区状态 | v0.8.0 改动与文档已提交（见 git log 最新提交） |
| 自动化验收 | 148 项断言全通过：主回归 14 + 设置窗口 68 + 面板缩放/扩展视图 14 + 预览窗口 9 + 快捷键预设/Win+V 14 + 双栏 16 + 呼出位置 13（2026-12-23，200% 缩放 2880×1800） |
| 未完成任务 | 第三批 v0.7.0（#8、#9、#11），见 Issues 与 `ROADMAP.md`（#10 无障碍已按产品决策取消）；工程基建 #13、待产品决策 #14–#17 未动 |

版本演进：

| 版本 | commit | 内容 |
| --- | --- | --- |
| v0.1 | 未单独发布 | 面板、热键、文本/图片、拼音搜索、点击直贴、置顶、深浅色、托盘 |
| v0.2.0 | `c559d34` | 右键菜单、仅复制、删除与撤销、暂停监听、设置窗口、自启与热键冲突检测 |
| v0.3.0 | `6d21b0d` | 文件复制（CF_HDROP）、透明图片（DIBV5/PNG/JPEG）、管理员窗口 UIPI 提示、README |
| v0.4.0 | `31c5d7c` | 粘贴队列、链接净化、敏感遮罩与阅后即焚、预览编辑、搜索语法与正则、自动规则、清理上限 |
| v0.5.0 | `dd9fd24` | 行内操作按钮、分类过滤分段、类型图标列、状态胶囊、键盘导航补全、footer 设置入口、F1 语法帮助 |
| v0.6.0 第二批 | `39aaddc` | 面板拖拽缩放与扩展视图（#6）、预览窗口高度自适应与文案统一（#7）；#10 已取消（`fba5641`） |
| v0.8.0 | 见 `git log` 最新 feat 提交 | 快捷键三预设 Alt+V/Alt+Q/Win+V（#18）、面板单栏/双栏（#19）、呼出位置居中/鼠标/左/右（#20） |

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
| `src/main.rs` | 2667 | App 状态、窗口过程、热键（三预设、Win+V `RegisterHotKey` 接管、自定义录制）、托盘、菜单、粘贴链路、队列、计时清理、`clear_all_with_confirm` / `restore_defaults_with_confirm`、面板尺寸计算/缩放命中/扩展视图、双栏网格（`grid_cols`/`capacity`/`toggle_cols_view`/`set_panel_cols`/`move_selection_vertical`/`move_selection_horizontal`）、呼出定位（`reposition`/`work_rect_of_monitor`/`set_panel_pos`） | 高 |
| `src/ui.rs` | 1512 | 主面板自绘、可变行数与扩展视图、双栏网格（`cell_rect`/`cell_at`/`action_rect_cell`/`content_right`/`cols_btn_rect`/`hit_cols`）、主题令牌（含 `danger_bg`）、字体、几何命中、缩略图、遮罩显示 | 高 |
| `src/model.rs` | 1069 | 历史存储、配置（含 `panel_w`/`panel_h`/`panel_ext`/`panel_cols`/`panel_pos`）、去重、搜索解析、淘汰策略 | 中 |
| `src/settings.rs` | 1806 | 设置窗口（#2 滚动/缩放、#3 五组导航、#4 危险操作分区与恢复默认、#5「关闭」语义、v0.8 通用组快捷键方案/面板位置/列表分栏：`layout`/`seg_preset`/`seg_pos`/`seg_cols`/`paint_body`/`paint_content`/`handle_click`/`handle_keydown`/`settings_proc`） | 中 |
| `src/preview.rs` | 723 | 预览/编辑窗口（#7 `estimate_lines`/`desired_height` 高度自适应、「仅复制」「复制并粘贴」按钮与提示文案） | 中 |
| `src/clipboard.rs` | 352 | 剪贴板读写：文本 / CF_HDROP / DIB / PNG / JPEG | 低 |
| `src/sensitive.rs` | 319 | 敏感信息识别与打码 | 低 |
| `src/img.rs` | 294 | 图片解码、缩略图、DIBV5 与 24 位 DIB 生成 | 低 |
| `src/rules.rs` | 88 | 自动规则：来源标签、链接、源码片段、验证码 | 低 |

关键入口（行号以 v0.5.0 为准，改动后会漂移，按函数名检索更可靠）：

| 函数 | 位置 | 说明 |
| --- | --- | --- |
| `wnd_proc` | main.rs:1812 | 主面板消息处理，鼠标/键盘/绘制全在这里 |
| `edit_proc` | main.rs:1670 | 搜索框子类化，拦截导航键与快捷键 |
| `App::restore_target` | main.rs:581 | 直贴核心：还原前台窗口与焦点后 SendInput Ctrl+V |
| `App::clipboard_put` | main.rs:503 | 按条目类型写回剪贴板 |
| `App::row_action` | main.rs:323 | 行内四个操作按钮的分发 |
| `App::on_clipboard_update` | main.rs:914 | 剪贴板监听入口 |
| `ui::paint_window` | ui.rs | 面板全部绘制（列表行高随 `client_w/client_h` 实时重排，#6 起可变行数与扩展视图） |
| `ui::row_action_at` / `hit_filter` / `hit_settings` / `hit_ext` / `hit_cols` | ui.rs | 鼠标命中判定，改布局必须同步改这里（`hit_ext` 为右下角「扩展 / 标准」按钮，`hit_cols` 为其左侧「单栏 / 双栏」按钮，双栏行内操作走 `action_rect_cell`） |
| `ui::rows_for_height` / `panel_height` / `panel_dimensions` / `cell_rect` | ui.rs / main.rs | 可见行数由高度与栏数推导（`DEFAULT_ROWS=7`、`MAX_ROWS=30`；单栏最小宽 460，双栏最小宽 `PANEL_MIN_W_COL2=760`、默认宽 920、列间隙 `COL_GAP=8`） |
| `App::hotkey_presets` / `HOTKEY_PRESETS` / `apply_hotkey` | main.rs | v0.8 #18：快捷键预设 Alt+V/Alt+Q/Win+V 与自定义录制；Win+V 用 `RegisterHotKey(MOD_WIN,'V')` 运行期接管，退出或切回后系统恢复，不使用低级键盘钩子 |
| `App::reposition` / `work_rect_of_monitor` / `set_panel_pos` | main.rs | v0.8 #20：呼出位置 0=居中（垂直约 18%）、1=指针右下 12 逻辑像素并钳制在工作区、2/3=目标屏左右贴边 16 逻辑像素垂直居中 |
| `App::panel_dimensions` / `on_client_resized` / `toggle_extended_view` / `panel_resize_hit` | main.rs | 面板目标尺寸（宽度/高度记忆与约束）、`WM_SIZE` 后重排、扩展/标准视图切换、6px 边缘缩放命中（#6） |
| `preview::desired_height` / `estimate_lines` | preview.rs | 预览窗口高度自适应：文本行数/文件项数/图片原始像素折算并钳制 240–560（#7） |
| `model::Store::visible_indices` | model.rs | 搜索语法解析与过滤排序 |
| `settings::paint_window` / `settings::layout` | settings.rs | 设置窗口绘制与布局（`layout(w, h, s, scroll, group)`，按客户区宽高 + 滚动偏移 + 当前分组推导；v0.6.0 #2 起可滚动/可缩放，不再固定 500×712；#3 起五组导航，宽 ≥600 左侧栏、<600 顶部标签；#4 起组 3 含独立危险操作区；#5 起底部按钮为「关闭」） |
| `App::clear_all_with_confirm` / `App::restore_defaults_with_confirm` | main.rs | 两个危险操作的二次确认与执行（`restore_defaults_with_confirm` 会取消录制、恢复暂停、`Config::default()` + `save`、重注册热键、`store.configure` 按默认上限 prune、刷新面板与托盘，不改开机自启） |

窗口类名（自动化测试靠它找窗口，改名会打断测试）：`QingTiePanel`、`QingTieSettings`、`QingTiePreview`。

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
- 呼出位置四选项（#20）：屏幕居中（默认）/ 鼠标指针右下 / 左侧贴边 / 右侧贴边；重启保持，恢复默认回居中。验收 `test_position_v08.py` 13 项。

### 第三批 · v0.7.0（风格统一与对比度）

7. 右键菜单与托盘菜单仍是原生 Win32 灰菜单，与自绘面板割裂，无快捷键列、无图标、删除项无危险色。
8. 滚动条为系统原生样式，与自绘界面不一致。
9. ~~纯自绘无 MSAA/UIA 暴露，屏幕阅读器读不到任何内容，键盘-only 之外的无障碍路径缺失。~~ —— 已取消（#10）：产品决策不考虑视障用户，不做屏幕阅读器适配。
10. 深浅色对比度需按 WCAG 复核并留核算记录（当前按源码 hex 核算，未做系统化审计）。

### 已知限制中可转为任务的项

11. 粘贴队列仅存内存，退出即失；是否持久化需产品决策。
12. `history.json` 明文存储，敏感遮罩只影响显示。落盘加密是隐私方向的最大缺口。
13. 自动规则为内置，不支持自定义规则。
14. 敏感识别基于正则，存在漏报误报，无回归语料库。

### 工程基建

15. ~~CI 工作流已备好但未启用~~ —— 2026-12-23 已启用：当前 `gh` 令牌带 `workflow` 范围，工作流已从 `docs/ci/build.yml` 移回 `.github/workflows/build.yml`，首次 MSVC 构建见 Issue #12；说明见 `docs/ci/README.md`。

## 六、必须知道的坑

构建类：

- 仓库路径含中文时 GNU 链接器失败。用 `CARGO_TARGET_DIR` 指向纯英文路径，或改用 MSVC 工具链。
- 本机 GNU 工具链曾缺 `as.exe` 与 `libintl-8.dll`、`libzstd.dll`、`libz-1.dll`、`zlib1.dll`，导致 dlltool 报错。已从 MSYS2 binutils 补齐到 rustup 的 `self-contained` 目录。换机器需重做，详见 `CONTRIBUTING.md`。
- `cargo` 不在 PATH 时用完整路径 `C:/Users/<你>/.cargo/bin/cargo.exe`。
- 原开发机网络环境曾阻断 `github.com:443` 的 git 传输（`git push` 报 SSL unexpected eof / CONNECT 502），但 `api.github.com` 可达。备用发布路径是 `tools/publish_via_api.py`，走 Git Data API 逐文件建 blob、tree、commit 再更新 ref，产物 SHA 与本地一致。2026-12-23 接手机器实测：走系统代理（`HTTPS_PROXY=http://127.0.0.1:7168`）`git push` 可直接成功，且当前 `gh` 令牌已带 `workflow` 范围。

Win32 类：

- `windows` crate 0.61 的 API 签名与旧版差异大：`ClientToScreen` 在 Gdi 模块、`HOT_KEY_MODIFIERS` 是位标志、`HWND` 判空用 `.0.is_null()`。改代码前先查当前版本文档，别照抄网上旧示例。
- 右键菜单坐标必须 `ClientToScreen` 转换，直接用客户区坐标会错位。
- 跨进程 `SetFocus` 不可靠，还原焦点要 `SetForegroundWindow` + `AttachThreadInput`。
- 全局热键触发模拟 Ctrl+V 前必须等修饰键物理释放（`wait_hotkey_released`），否则 Ctrl+Alt+V 会贴成别的东西。
- 管理员窗口受 UIPI 限制无法自动粘贴，这是系统边界，不是 bug，走托盘提示分支。
- Win+V 接管只能用 `RegisterHotKey(MOD_WIN,'V')`，不要换回低级键盘钩子：吞掉 Win 抬起会让系统 Win 状态卡住（后续按 Alt+V 会变成 Win+Alt+V）。`RegisterHotKey` 若被其他程序占用会失败，此时按冲突提示回退，不弹系统剪贴板历史。

测试类：

- 桌面右下角常有系统输入法悬浮工具条（置顶）。面板位于右下角时它的 footer 按钮可能被浮条遮住导致点击被拦截；测试先移指针到屏幕中部再呼出，或用 `Ctrl+,` 打开设置，勿误判为按钮失效。
- 多脚本连续运行时每轮结束先杀进程并等 ≥1 秒；偶发首条粘贴/预览竞态多为焦点未稳，单跑复验。

- 跨进程 `GetWindowTextW` 读 Notepad 编辑区返回空。验收脚本改用自建带消息泵的 EDIT 窗口 + `WM_GETTEXT`。
- x64 下 `INPUT` 结构体必须 40 字节，pad 用 32 字节；写成 24 字节会导致 SendInput 静默失败，热键像"没生效"。
- 截图整体偏暖可能是系统色彩设置所致，对比度以源码 hex 核算，不要以截图判定。

完整清单见 `docs/ARCHITECTURE.md` 与 `docs/TESTING.md`。

## 七、设计约束

UI 必须遵守 apple-design skill 的规则，来源 https://github.com/dickwu/apple-design-skill 。本机已安装在 `~/.workbuddy/skills/apple-design/`，参考文档在 `references/hig/`（`settings.md`、`lists-and-tables.md`、`accessibility.md`、`windows.md` 与本项目最相关）。

已落地的硬性约定，改 UI 时不要破坏：

- 正文 15px、元信息 13px、行高 60px（卡片 56px）、行内操作按钮 24px、清除按钮 28px。
- 设计约束（v0.8 起）：单栏默认 560×556（7 行）、最小 460×220、宽上限 1100、扩展 920 宽最多 20 行；双栏默认 920×556（7 行×2 列）、最小宽 760、列间隙 8、双栏扩展 920×828（11 行×2 列）；预览窗宽 740、高 240–560 自适应；按钮名统一「仅复制」「复制并粘贴」「关闭」。
- 无入场动画；不透明表面 + 1px 描边 + 圆角，不用毛玻璃。
- 状态一律用文字胶囊，不能只靠颜色区分。
- 主题令牌集中在 `ui::Theme::light()` / `dark()`，不要在绘制代码里散落硬编码颜色。
- 设置窗口重构须按 `references/hig/settings.md` 的桌面端分组导航范式，不是简单加几个标题。
- 窗口须随尺寸流畅适配（`references/hig/windows.md`），固定尺寸不可滚动的做法已被判定为缺陷。

## 八、验收与发布

改完任何 UI 或交互，必须跑 `tests/automation/` 下的回归脚本并核对截图，方法见 `docs/TESTING.md`。发布流程（构建 → 替换 dist → commit/push → `gh release create`）见 `CONTRIBUTING.md`。

发布前检查：`dist/data` 测试残留已清、版本号已升、README 功能与快捷键表已同步、已知限制已更新、SHA-256 已记录进 Release 说明（当前 dist 含 v0.8.0：2,649,088 字节，sha256 `1274488f7577039316b3b0ad64757109c67e347c10d88beea40c24fbcdbb9a8e`）。

## 九、接手人第一天 checklist

- [ ] 克隆仓库，按第三节跑通构建与直贴
- [ ] 读 `docs/ARCHITECTURE.md`，重点看粘贴链路与消息处理
- [ ] 跑一遍 `tests/automation/test_panel_v05.py`（主回归 14 项），再跑 `test_settings_v06.py`、`test_panel_v06.py`、`test_preview_v06.py`、`test_hotkey_v08.py`、`test_columns_v08.py`、`test_position_v08.py` 确认 148 项断言全通过
- [ ] 读 `ROADMAP.md` 与 GitHub 里程碑 v0.7.0，认领第一个 Issue（建议从自绘滚动条 #9 或对比度审计 #11 入手，改动面可控）
- [ ] 在交接总览 Issue 下留言确认接手，并更新自己的开发环境信息

## 十、资料索引

| 资料 | 位置 |
| --- | --- |
| 路线图与分批规格 | `ROADMAP.md` |
| 开发、构建、提交、发布规范 | `CONTRIBUTING.md` |
| 架构、数据结构、决策记录、坑清单 | `docs/ARCHITECTURE.md` |
| 自动化验收方法与踩坑 | `docs/TESTING.md` |
| 回归脚本 | `tests/automation/` |
| CI 工作流（已启用） | `.github/workflows/build.yml`、`docs/ci/README.md` |
| API 备用发布工具 | `tools/publish_via_api.py` |
| 用户可见功能与快捷键 | `README.md` |
| 历史 Release 与发布件 | https://github.com/dy377794249-png/qingtie/releases |
| 任务看板 | https://github.com/dy377794249-png/qingtie/issues |