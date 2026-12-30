# v0.12 视觉定稿原始 HTML 源文件

这 5 个文件是 2026-12-28 用来渲染出 `docs/design/v012/` 下 5 张视觉定稿 PNG（3200×2000）的原始 HTML + CSS + SVG `<symbol>` 源文件。放在仓库里的目的有两个：

1. **图标 1:1 矢量复原的唯一源头**：定稿图里的图标都是 `viewBox="0 0 24 24"`、`stroke-width="1.8"`（齿轮 1.75、放大镜 1.9）的 SVG 路径。`src/svg_icons.rs` 就是由 `tools/gen_icons.py` 从这些 HTML 中解析 `<symbol>` 和设置窗内联 `<svg>` 自动生成的，不要凭肉眼手绘替代图标。
2. **CSS 几何与色值核对依据**：主浮窗圆角、边距、工具栏图标尺寸（`.iconbtn svg` 19×19）、图标砖（34×34 内嵌 20×20 svg）、分段条（轨道 r10 / 滑块 r8）等都写在这些 HTML 的 `<style>` 里。

重新生成图标表（默认就读当前目录）：

```powershell
python tools/gen_icons.py --out src/svg_icons.rs
```

对应关系：

| 文件 | 对应的定稿 PNG | 包含的图标 |
| --- | --- | --- |
| `light/index.html` | `../v012_01_floating_light.png` | 主浮窗 CSS 与 12 个 `<symbol>`（搜索、密度、分栏、扩展、齿轮、文档、叠页、代码、盾牌、气泡、链环、记事本） |
| `dark/floating_dark.html` | `../v012_02_floating_dark.png` | 深色浮窗配色与材质参数 |
| `sidebar_left/sidebar_left.html` | `../v012_03_sidebar_left.png` | 左侧边栏与 `ic-pin` 图钉 symbol |
| `sidebar_right/index.html` | `../v012_04_sidebar_right.png` | 右侧边栏参数 |
| `settings/settings.html` | `../v012_05_settings_light.png` | 设置窗内联 SVG（品牌剪贴板、齿轮、文档、盾牌、圆柱数据库、圆圈 i、关闭 ×） |

注意：HTML 里的壁纸渐变和阴影只是为了在静态设计稿里展示毛玻璃效果；实际软件按用户要求**去掉了所有阴影**，毛玻璃透出的是真实桌面。
