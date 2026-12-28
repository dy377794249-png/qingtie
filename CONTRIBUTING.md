# 贡献与开发规范

接手开发前请先读 `HANDOFF.md`。本文件规定环境、构建、测试、提交与发布的具体做法。

## 一、开发环境

已验证配置（原开发机，2026-12-23）：

| 项 | 值 |
| --- | --- |
| 系统 | Windows 11 x64 |
| Rust | 1.100.1，host `x86_64-pc-windows-gnu`（default） |
| 备用工具链 | `stable-x86_64-pc-windows-msvc` 已安装，但本机缺 MSVC 链接器，暂不可用 |
| Python | 3.13.14（自动化验收脚本用） |
| Pillow | 13.0.0（截图用） |
| Git | 2.55.0.windows.3 |
| GitHub CLI | 2.108.0，已登录账号 `dy377794249-png` |

### 1.1 工具链选择

优先 GNU（`stable-x86_64-pc-windows-gnu`），这是本机唯一验证可用的路径。

MSVC 需要 Visual Studio Build Tools 提供 `link.exe`。原开发机未安装，直接 `rustup run stable-x86_64-pc-windows-msvc cargo build` 会把 Git 自带的 GNU `link.exe` 当成 MSVC 链接器，报 `link: extra operand`。若要用 MSVC，先装 Build Tools 的「使用 C++ 的桌面开发」工作负载，并确认 `link.exe` 解析到 VS 目录而非 `Git\usr\bin`。

CI 使用 `windows-latest` + MSVC，与本地 GNU 路径不同，两条都要能过。工作流在 `.github/workflows/build.yml`（已启用，见 `docs/ci/README.md`）。

### 1.2 中文路径问题

仓库位于含中文的路径时，GNU 链接器会失败。把构建输出指到纯英文路径：

```bash
export CARGO_TARGET_DIR=C:/Users/<你>/qingtie-target
```

原开发机用的是 `C:/Users/ASUS/qingtie-target`。克隆到纯英文路径也可绕过，但 `CARGO_TARGET_DIR` 更省事。

### 1.3 GNU 工具链缺件修复

rustup 的 GNU 工具链自带 `dlltool.exe`，但缺 `as.exe` 与若干运行库，构建含资源/导入库的 crate 时会失败。需要把下列文件补进：

```
C:\Users\<你>\.rustup\toolchains\stable-x86_64-pc-windows-gnu\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained\
```

| 文件 | 来源 |
| --- | --- |
| `as.exe` | MSYS2 `mingw-w64-x86_64-binutils` 包 |
| `libintl-8.dll` | MSYS2 `mingw-w64-x86_64-gettext-runtime` |
| `libzstd.dll` | MSYS2 `mingw-w64-x86_64-zstd` |
| `libz-1.dll` / `zlib1.dll` | MSYS2 `mingw-w64-x86_64-zlib` |

做法：从 https://repo.msys2.org/mingw/mingw64/ 下载对应 `.pkg.tar.zst`，解压取 `mingw64/bin/` 下的文件，拷入上述目录。原开发机已补齐，换机器需重做。

### 1.4 cargo 不在 PATH

Git Bash 下若 `cargo` 找不到，用完整路径：

```bash
/c/Users/<你>/.cargo/bin/cargo.exe build --release
```

## 二、构建与运行

```bash
export CARGO_TARGET_DIR=C:/Users/<你>/qingtie-target
cargo build --release
cp "$CARGO_TARGET_DIR/release/qingtie.exe" dist/qingtie.exe
./dist/qingtie.exe
```

`dist/` 与 `target/` 均已 gitignore，发布件只通过 GitHub Releases 分发，不入库。

运行数据在 exe 同目录 `data\`：`history.json`（DPAPI 密文，文件头 `QTHISTE1`，含文本与富文本 base64）、`queue.json`（粘贴队列有序 id 引用，不含文本）、`images\`、`config.json`（含 `custom_rules`、`window_mode`、`sidebar_w`）。设 `QINGTIE_DEBUG=1` 会额外写 `debug.log`。测试前建议清掉 `dist/data` 保证可复现，测试后必须清掉再发布。

release profile 为体积优先：`opt-level = "z"`、`lto = true`、`codegen-units = 1`、`panic = "abort"`、`strip = true`。不要为了调试方便改这些值后直接发布。

## 三、测试

除少量 Rust 单测（v0.9.0 起：DPAPI 加密 4、自定义规则 6、敏感识别语料库 2、富文本 base64 2；v0.11.0 新增 UI 几何/密度/自适应分栏/内容预览/工具提示 9 项与视图快捷键 3 项，共 26 项；v0.11.1 把顶部工具栏几何（28×28、间距 4、与搜索框间隔 8、最小宽搜索框 176/304/404）纳入既有 2 项 UI 单测，数量仍为 26 项）外，核心行为验收靠 Python + ctypes 驱动真实窗口与剪贴板。脚本在 `tests/automation/`，方法与踩坑见 `docs/TESTING.md`。

```bash
pip install pillow
python tests/automation/test_panel_v05.py     # 主回归，15 项断言（v0.11.0 新增文本卡 3 行高度断言）
python tests/automation/test_settings_v06.py  # 设置窗口，68 项断言
python tests/automation/test_panel_v06.py     # 面板缩放/扩展视图，14 项断言
python tests/automation/test_preview_v06.py   # 预览窗口高度自适应与文案，9 项断言
python tests/automation/test_hotkey_v08.py    # 快捷键预设与 Win+V 接管，14 项断言
python tests/automation/test_columns_v08.py   # 面板单栏/双栏/自动与 1/2/3 列，17 项断言
python tests/automation/test_position_v08.py  # 面板呼出位置，13 项断言
python tests/automation/test_scrollbar_v07.py # 自绘滚动条，21 项断言
python tests/automation/test_menu_v07.py      # 自绘上下文/托盘菜单，31 项断言
python tests/automation/test_blindspots_v13.py # 验收盲区（管理员窗口/真实资源管理器/JPEG/保留天数），28 项断言，需管理员终端
python tests/automation/test_v09_features.py  # v0.9.0 加密/队列持久化/自定义规则，41 项断言
python tests/automation/test_v10_features.py  # v0.10.0 富文本与左/右侧边栏，46 项断言
python tests/automation/test_dark_theme.py    # 深色主题截图
python tools/contrast_audit.py --check        # 42 组对比度（文字 22 / 图形 11 / 豁免 9），0 失败
cargo test -- --nocapture                     # 26 项 Rust 单测（DPAPI 4 / 自定义规则 6 / 敏感语料 2 / 富文本 2 / UI 与视图快捷键 12）
```

合计 317 项断言 + 26 项 Rust 单测 + 42 组对比度审计（`test_blindspots_v13.py` 的 28 项含真实管理员窗口与真实资源管理器，需在管理员/高完整性终端运行）。脚本按当前机器 DPI 动态计算逻辑坐标（v0.11.0 #34 已在 125% / 逻辑 1536×816 环境全量通过；旧文档中的 200% 坐标说明为 v0.10.2 历史记录）。脚本之间先结束 `qingtie.exe` 并等待 ≥1 秒再跑下一个，减少焦点/剪贴板竞态（见 `docs/TESTING.md` 4.7）。注意本机后台工具可能占用 `F1` / `Alt+Q` / `Ctrl+Alt+C` 等全局热键或抢占前台焦点（见 4.13；`test_columns_v08.py` 在易源 YiYuan 运行时可能因前台被抢导致直贴断言失败，临时停掉易源即通过），跑快捷键/主回归前先关闭占用程序。自动化读 `history.json` 需用 `tests/automation/qt_history.py` 的 DPAPI 解密辅助，不要直接 `json.loads`。

规则：

- 改 UI 几何、命中判定、快捷键、粘贴链路，必须跑主回归并核对截图；改双栏布局必跑 `test_columns_v08.py`，改快捷键预设必跑 `test_hotkey_v08.py`，改呼出位置必跑 `test_position_v08.py`，改滚动条或面板缩放必跑 `test_scrollbar_v07.py` 与 `test_panel_v06.py`，改右键/托盘菜单必跑 `test_menu_v07.py`，改窗口形态/侧边栏/富文本胶囊必跑 `test_v10_features.py` 与 `test_settings_v06.py`（通用组 7 行布局）；v0.11.0 起改卡片密度、内容预览、工具提示或自适应列数，必跑 `cargo test`、`test_columns_v08.py`、`test_panel_v05.py` 与 `test_settings_v06.py`；v0.11.1 起改顶部工具栏/底栏/侧边栏按钮几何，必跑 `cargo test`、`test_panel_v05.py`、`test_panel_v06.py`、`test_columns_v08.py`、`test_settings_v06.py`、`test_v10_features.py`（测试点击坐标：顶部工具栏中心 y=32*sc，浮窗设置/扩展/分栏/密度 x=w-26/58/90/122*sc，侧边栏设置/固定/密度 x=w-26/58/90*sc）。
- 改 `history.json` / 队列 / 自动规则 / 敏感识别，必跑 `cargo test -- --nocapture` 与 `test_v09_features.py`；改富文本捕获/存储/粘贴必跑 `cargo test` 与 `test_v10_features.py`；改落盘格式或敏感语料需同步更新 `qt_history.py`、旧脚本读取历史的 helper 与 `tests/fixtures/sensitive_corpus.json` 指标。
- 改主题令牌，必须跑 `python tools/contrast_audit.py --check` 并同步 `docs/CONTRAST.md`，再跑深色脚本，浅色深色都要看。
- 新增交互必须补断言，不能只靠肉眼。
- 脚本会真实操作剪贴板与前台窗口，运行期间不要动鼠标键盘。

## 四、代码规范

- 模块职责见 `docs/ARCHITECTURE.md`，不要跨层塞逻辑：绘制归 `ui.rs`，状态与消息归 `main.rs`，数据与策略归 `model.rs`。
- 颜色一律走 `ui::Theme` 令牌，禁止在绘制代码里硬编码 RGB。
- 尺寸常量集中在 `ui.rs` 顶部，改布局必须同步改对应的 `hit_*` / `*_at` 命中函数，否则鼠标点击会错位。
- 所有 Win32 调用包在 `unsafe` 块内，返回值该检查的检查，不要无脑 `let _ =` 吞掉关键错误。
- 面向用户的文案用简体中文，术语与 README 保持一致（「仅复制」「复制并粘贴」「置顶」「队列」）。
- 注释解释"为什么"，不解释"做了什么"。

## 五、提交与分支

- 主分支 `main`，直接推送适用于当前单人/小团队阶段；多人并行后改走 feature 分支 + PR。
- 提交信息格式：`feat: 轻贴 vX.Y.Z — 要点一、要点二`，修复用 `fix:`，文档用 `docs:`，重构用 `refactor:`。
- 一次提交对应一个可验收的改动集，不要把无关改动混在一起。
- 提交前确认 `git status` 中没有 `dist/data`、`debug.log`、临时脚本。

## 六、发布流程

```bash
# 1. 升版本号
#    Cargo.toml 的 version，README 若有版本相关描述一并更新

# 2. 构建并替换发布件
export CARGO_TARGET_DIR=C:/Users/<你>/qingtie-target
cargo build --release
taskkill //IM qingtie.exe //F            # 占用时无法覆盖
cp "$CARGO_TARGET_DIR/release/qingtie.exe" dist/qingtie.exe

# 3. 跑回归（全部脚本）与对比度检查
python tools/contrast_audit.py --check
python tests/automation/test_panel_v05.py
python tests/automation/test_settings_v06.py
python tests/automation/test_panel_v06.py
python tests/automation/test_preview_v06.py
python tests/automation/test_hotkey_v08.py
python tests/automation/test_columns_v08.py
python tests/automation/test_position_v08.py
python tests/automation/test_scrollbar_v07.py
python tests/automation/test_menu_v07.py

# 4. 清测试残留、记录校验和
rm -rf dist/data
sha256sum dist/qingtie.exe

# 5. 提交推送
git add -A
git commit -m "feat: 轻贴 vX.Y.Z — ..."
git push origin main

# 6. 发布（说明写清新增、修复、已知限制、SHA-256）
gh release create vX.Y.Z dist/qingtie.exe --title "轻贴 vX.Y.Z" --notes-file <说明文件>

# 7. 校验
gh release view vX.Y.Z --json tagName,assets
```

发布说明必含：新增功能、行为变更、修复、已知限制、`qingtie.exe` 字节数与 SHA-256。

发布后清理临时说明文件与一次性诊断脚本，不要留在仓库或系统临时目录。

## 七、Issue 与里程碑

- 每个待办对应一个 Issue，规格取自 `ROADMAP.md`，认领时把自己设为 assignee。
- 标签：`P0`/`P1`/`P2` 表优先级，`ui`/`accessibility`/`privacy`/`tech-debt`/`testing` 表方向，`handoff` 标交接相关。
- 里程碑 `v0.6.0`、`v0.7.0` 对应第二、三批。
- 关闭 Issue 时在评论里写明验收结果（断言通过数、截图结论），不要只写"已完成"。