# 轻贴 · QingTie

面向中文 Windows 10/11 的轻量剪贴板工具。纯 Rust + Win32 原生实现，单文件、免安装、纯本地离线，不联网、无账号。

核心动作只有一个：按 `Alt+V` 呼出面板，**点一下或按回车，内容直接贴回刚才的输入框**，不用再切换窗口或按 Ctrl+V。

## 功能

- **全局呼出**：默认 `Alt+V`，可在设置里自定义任意 Alt/Ctrl/Shift/Win 组合，带占用冲突检测
- **文本与图片历史**：监听系统剪贴板，保存文本、图片（DIB / DIBV5 / PNG / JPEG），自动去重
- **文件复制**：在资源管理器里复制文件/文件夹，面板里保留记录，粘贴时还原为 `CF_HDROP`
- **点击直贴**：记住呼出前的窗口与输入焦点，选完后还原焦点并自动粘贴
- **搜索筛选**：全文匹配、拼音首字母（输入 `gc` 命中「古萃…」）、来源应用名；输入即筛，带清除按钮
- **置顶 / 删除 / 撤销**：`Ctrl+P` 置顶，`Ctrl+D` 删除，5 秒内 `Ctrl+Z` 恢复
- **透明图片**：PNG 保留 alpha；粘贴时同时写入 PNG、CF_DIBV5（含 alpha）与 CF_DIB（24 位合成）
- **自绘界面**：跟随系统浅色/深色，DPI 感知，无 WebView 依赖
- **托盘常驻**：单击打开，右键菜单含暂停监听、清空历史、设置、关于、退出

## 快捷键

| 操作 | 快捷键 |
| --- | --- |
| 呼出 / 隐藏面板 | `Alt+V` |
| 选择 | `↑` `↓` 或鼠标 |
| 直接粘贴 | `Enter` 或点击整行 |
| 纯文本粘贴 | `Shift+Enter` |
| 仅复制不粘贴 | `Ctrl+Enter` |
| 快速粘贴第 1–9 条 | `Ctrl+1` … `Ctrl+9` |
| 置顶 / 取消置顶 | `Ctrl+P` |
| 删除当前条目 | `Ctrl+D` |
| 撤销删除（5 秒内） | `Ctrl+Z` |
| 清空搜索 / 关闭 | `Esc` |
| 打开设置 | `Ctrl+,` |

## 下载与使用

从 [Releases](https://github.com/dy377794249-png/qingtie/releases) 下载 `qingtie.exe`，双击运行即可，无窗口，托盘出现图标。

数据保存在程序同目录的 `data\` 下：`history.json`（历史记录）、`images\`（图片与缩略图源）、`config.json`（设置）。删除该目录即可彻底清空。

## 已知限制

- 以管理员权限运行的窗口（如管理员身份的终端、安装程序）受 Windows UIPI 限制，无法自动粘贴；此时内容已进入剪贴板，同时托盘弹出提示，按 `Ctrl+V` 手动粘贴即可
- 不做跨设备同步、账号体系、团队共享、OCR、插件
- 仅支持 Windows 10/11 x64

## 构建

要求 Rust stable（GNU 或 MSVC 工具链均可），Windows 目标：

```bash
cargo build --release
# 产物：target/release/qingtie.exe
```

## 目录

```
src/
  main.rs       窗口、热键、托盘、菜单、粘贴流程、设置入口
  ui.rs         主面板自绘、主题令牌、字体、缩略图与文件图标
  settings.rs   设置窗口（热键录制、历史上限、开机自启、暂停、清空）
  clipboard.rs  剪贴板读写（文本 / 文件 CF_HDROP / DIB / PNG / JPEG）
  img.rs        DIB/DIBV5/PNG/JPEG 解码、缩略图、DIBV5 与 24 位 DIB 生成
  model.rs      历史存储、配置、去重、拼音首字母、时间格式化
assets/
  icon.ico      应用与托盘图标（运行时解析加载）
```
