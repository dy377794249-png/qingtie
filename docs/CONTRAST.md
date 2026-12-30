# 深浅色对比度审计（v0.12.0-beta.6）

审计日期：2026-12-30 · 适用版本：v0.12.0-beta.6（沿用 beta.5 色板对齐定稿 `:root`：浅色 `row_selected` alpha 0.10、`track` 0.13、`icon_fg #5E5E64`、warn `#9A5B00` 等；beta.6 重跑结果 pairs=25 text=6 graphic=4 exempt=15 failures=0，无对比度失败）

轻贴的浅色/深色主题令牌集中在 `src/visual.rs` 的 `const L: Palette` / `const D: Palette`
（`src/ui.rs` 旧 `Theme` 作为兜底补充）。本审计从源码解析实际 `rgb(r,g,b)` 与 `argb(r,g,b,a)`
令牌，半透明令牌先合成到主题不透明底上，再按 WCAG 2.1 公式核算对比度：

- 文字（正文、说明、链接、按钮文字）：**≥ 4.5:1**（AA 正文）
- 图形/图标/控件边界与状态（WCAG 1.4.11 非文本对比度）：**≥ 3.0:1**
- 纯装饰性配对（分隔线、表面层级、悬停底色、投影等）：**豁免**，逐项写明不承载唯一信息的理由并保留实测值

计算脚本：[`tools/contrast_audit.py`](../tools/contrast_audit.py)，直接读取源码 Palette，避免文档与代码令牌漂移。

## 复核方式

```powershell
python tools/contrast_audit.py --check
# pairs=25 text=6 graphic=4 exempt=15 failures=0

python tools/contrast_audit.py
# 输出下方完整令牌表与 25 组审计表
```

## 审计结论（25 组，0 失败）

- **文字类 6 组全部 PASS**：浅色最低 4.66（`text_secondary` on `bg`），深色最低 5.07（`text_secondary` on `content_bg`）。
- **图形类 4 组全部 PASS**：图标线条 `icon_fg` 浅色 10.42 / 深色 11.18；主色 `primary` 4.31 / 4.66；
  危险红 `red` 3.26 / 4.99；主按钮白字 `primary_text` on `primary` 4.70 / 3.65。
- **豁免 15 组**：三级占位文字、成功绿、类型图标块底、静止态细滚动条、开关滑块、玻璃外壳渐变、
  分隔线、描边、悬停/选中底色、输入框表面、危险卡片浅底、投影。每项在表中列明替代识别线索。

### 需要组长知晓的边界项

- 深色主按钮白字 `primary_text` on `primary`（`#0A84FF`）为 **3.65:1**：满足活动 UI 组件 3:1，
  但低于正文 4.5:1。若要求按钮标签也按正文 4.5:1，需要把深色主色再调深一档（会同时影响选中态图标识别）。
- 浅色主题成功绿 `green`（`#34C759`）对页面底仅 2.04:1，白色滑块在开启绿上 2.22:1；
  开启态由滑块位置、邻接轨道共同表意，未按图形 3:1 强制。
- 静止态滚动条滑块在浅色底 1.70:1，属辅助控件；按规格「悬停加粗加深」，静止态不计入失败。
- 玻璃外壳（`shell_top`/`shell_bottom`/`content_bg`）为半透明材质，实际观感取决于桌面壁纸；
  内容区保持高不透明面，正文/图标对比度按内容面单独核算。

## 审计明细

> 下列表格由 `tools/contrast_audit.py` 生成；更新令牌后请重新生成并替换此节，保证文档和源码一致。

<!-- BEGIN CONTRAST TABLE -->
## 组合审计

| 前景 | 背景 | 用途 | 门槛 | 浅色比值 | 浅色结果 | 深色比值 | 深色结果 |
| --- | --- | --- | --- | ---: | --- | ---: | --- |
| `text` | `bg` | 面板/预览/设置正文主文字 | 文字 4.5:1 | 15.46 | PASS | 15.63 | PASS |
| `text_secondary` | `bg` | 元信息、摘要、文件类型块、说明文字 | 文字 4.5:1 | 4.66 | PASS | 6.61 | PASS |
| `text` | `content_bg` | 内容卡片面（半透明白/深）上的正文 | 文字 4.5:1 | 16.83 | PASS | 15.08 | PASS |
| `text_secondary` | `content_bg` | 内容卡片面上的元信息 | 文字 4.5:1 | 5.07 | PASS | 6.39 | PASS |
| `blue_text` | `bg` | 可点击链接 / 强调文字 | 文字 4.5:1 | 5.11 | PASS | 6.48 | PASS |
| `danger_text` | `bg` | 危险提示、错误文字（页面底） | 文字 4.5:1 | 4.94 | PASS | 6.03 | PASS |
| `icon_fg` | `bg` | 行内/工具栏/菜单图标线条（页面底） | 图形 3:1 | 10.42 | PASS | 11.18 | PASS |
| `primary` | `bg` | 强调按钮描边、选中态图标、聚焦描边（页面底） | 图形 3:1 | 4.31 | PASS | 4.66 | PASS |
| `red` | `bg` | 删除/警示图标与危险填充标识（页面底） | 图形 3:1 | 3.26 | PASS | 4.99 | PASS |
| `primary_text` | `primary` | 主按钮/选中分段上的白字（按活动 UI 组件 3:1 计） | 图形 3:1 | 4.70 | PASS | 3.65 | PASS |
| `text_tertiary` | `bg` | 占位符/三级提示文字，非主要阅读内容；比值留档复核 | 豁免 | 2.99 | EXEMPT | 5.22 | EXEMPT |
| `green` | `bg` | 成功/开启绿：浅色主题下作为开启填充，与白色滑块/邻接轨道共同表意 | 豁免 | 2.04 | EXEMPT | 8.42 | EXEMPT |
| `icon_tile` | `bg` | 未选中类型图标块底色，仅作层次；图标线条由 icon_fg 单独达标 | 豁免 | 1.11 | EXEMPT | 1.29 | EXEMPT |
| `icon_tile_sel` | `bg` | 选中类型图标块底色，仅作层次；选中图标与文字另达标 | 豁免 | 1.17 | EXEMPT | 1.40 | EXEMPT |
| `scroll` | `bg` | 静止态细滚动条滑块（悬停加粗加深）；非主要信息载体，比值留档复核 | 豁免 | 1.70 | EXEMPT | 3.24 | EXEMPT |
| `switch_knob` | `track_on` | 开关白色滑块在开启绿上，滑块另有 1px 极淡轮廓（beta.3 已无投影） | 豁免 | 2.22 | EXEMPT | 2.02 | EXEMPT |
| `shell_top` | `bg` | 玻璃外壳顶部渐变，仅作层次；内容区另用高不透明面 | 豁免 | 1.06 | EXEMPT | 1.23 | EXEMPT |
| `shell_bottom` | `bg` | 玻璃外壳底部渐变，仅作层次 | 豁免 | 1.10 | EXEMPT | 1.02 | EXEMPT |
| `separator` | `bg` | 装饰性分隔线，分组另有留白与文字标签 | 豁免 | 1.19 | EXEMPT | 1.31 | EXEMPT |
| `hairline` | `bg` | 极淡描边，不承载唯一信息 | 豁免 | 1.17 | EXEMPT | 1.29 | EXEMPT |
| `hover` | `bg` | 悬停底色反馈，悬停同时出现高对比操作按钮 | 豁免 | 1.11 | EXEMPT | 1.22 | EXEMPT |
| `row_selected` | `bg` | 选中行浅蓝/深蓝底色，另有蓝色文字与图标提供非颜色线索 | 豁免 | 1.15 | EXEMPT | 1.26 | EXEMPT |
| `field_bg` | `bg` | 输入框表面与页面底的细微层级 | 豁免 | 1.07 | EXEMPT | 1.19 | EXEMPT |
| `danger_bg` | `bg` | 危险卡片底色差异低，由红色标题与按钮标识 | 豁免 | 1.12 | EXEMPT | 1.19 | EXEMPT |
| `shell_border` | `bg` | beta.3 去阴影后窗口 1px 边界描边，不承载信息、仅界定边界 | 豁免 | 1.26 | EXEMPT | 1.43 | EXEMPT |

合计 25 组；失败 0 组
<!-- END CONTRAST TABLE -->

## 关键令牌（visual.rs Palette）

| 用途 | 浅色 | 深色 |
| --- | --- | --- |
| 页面底 `bg` / `window_bg` | `#F5F5F7` | `#1C1C1E` |
| 正文 `text` | `#1D1D1F` | `#F5F5F7` |
| 次级文字 `text_secondary` | `#6E6E73` | `#A1A1A6` |
| 三级文字 `text_tertiary` | `#8E8E93` | `#8E8E93` |
| 主色 `primary` / `accent` | `#0071E3` / `#0066CC` | `#0A84FF` |
| 链接文字 `blue_text` | `#0066CC` | `#4DA3FF` |
| 成功 `green` / `track_on` | `#34C759` | `#30D158` |
| 危险 `red` / `danger_fill` | `#FF3B30` | `#FF453A` |
| 危险文字 `danger_text` | `#D70015` | `#FF6961` |
| 图标线条 `icon_fg` | `#3A3A3C` | `#D1D1D6` |
| 选中行底色 `row_selected` | `rgba(0,122,255,0.11)` | `rgba(10,132,255,0.20)` |

## 已知边界

- 对比度按 sRGB 相对亮度计算（WCAG 2.1 定义），不模拟 Windows「高对比度」主题、夜间护眼滤色或显示器硬件校准。
- 渐变/图片缩略图、半透明阴影不参与文字承载，未列入配对。
- 焦点/悬停描边、按钮图标按非文本 3:1 门槛检查；本机无屏幕阅读器自动化，不包含读屏软件的人工听测记录。
- 系统关闭透明效果、远程桌面或高对比度模式下，外壳自动退回渐变玻璃（见 INTERACTION_SPEC 降级说明），本审计按其不透明内容面核算。
