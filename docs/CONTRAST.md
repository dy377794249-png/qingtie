# 深浅色对比度审计（Issue #11）

审计日期：2026-12-28 · 适用版本：v0.11.0（#32 更新）

轻贴的浅色/深色主题的所有颜色都集中在 `src/ui.rs` 的 `Theme::light()` 与 `Theme::dark()`。本审计从源码解析实际 `rgb(r, g, b)` 令牌，对界面真实使用的前景/背景组合按 WCAG 2.1 公式核算对比度：

- 文字（正文、说明、胶囊、按钮文字）：**≥ 4.5:1**（AA 正文）
- 图形/图标/控件边界与状态（WCAG 1.4.11 非文本对比度）：**≥ 3.0:1**
- 纯装饰性配对（分隔线、表面层级、悬停底色等）：**豁免**，但逐项写明不承载唯一信息的理由并保留实测值

计算脚本：[`tools/contrast_audit.py`](../tools/contrast_audit.py)。它直接读取 `Theme::light()/dark()`，避免文档与代码令牌漂移。

## 复核方式

```powershell
python tools/contrast_audit.py --check
# pairs=42 text=22 graphic=11 exempt=9 failures=0

python tools/contrast_audit.py
# 输出下方完整令牌表与 42 组审计表
```

## 本轮为达标调整的令牌（v0.7.0 #9 / #11）

| 令牌 | 调整前（浅 / 深） | 调整后（浅 / 深） | 原因与结果 |
| --- | --- | --- | --- |
| `scroll_bar` | `rgb(198,198,203)` / `rgb(72,72,74)` | `rgb(130,130,134)` / `rgb(135,135,140)` | 旧值对 `bg` 仅 1.70/1.86、对 `field` 1.48/1.53，不满足 #9 要求的「深色对比度达标」与 1.4.11 的 3:1。新值对 `bg` 3.83/4.76、对 `field` 3.33/3.90，全部 PASS |
| `segment_track` | `rgb(224,224,226)` / `rgb(58,58,60)` | `rgb(236,236,238)` / `rgb(44,44,46)` | 旧轨道上未选中过滤标签 `secondary` 仅 4.08/3.95 < 4.5；新轨道上为 4.56/4.85 PASS |
| `segment_selected` | `rgb(255,255,255)` / `rgb(99,99,102)` | `rgb(0,113,236)` / `rgb(9,116,223)` | 旧白色/浅灰选中胶囊对轨道仅 1.32/1.90，选中态难以辨认（1.4.11）。改为与 `selected` 同色的主色填充后，对轨道 3.89/3.04 PASS；选中项文字同时改用 `selected_text`（白字 4.59 PASS），未选中设置项保持 `text`（17.80/13.94 PASS） |

> 视觉影响：设置页与面板过滤条的「选中段」由浅色胶囊变为蓝色胶囊 + 白字，与列表选中行、侧栏选中项统一。涉及绘制点：`src/ui.rs` 过滤分段条、`src/settings.rs` `draw_segment`。

## 本轮为达标调整的令牌（v0.11 #32）

| 令牌 | 调整前（浅 / 深） | 调整后（浅 / 深） | 原因与结果 |
| --- | --- | --- | --- |
| `selected` / `segment_selected` | `rgb(0,113,236)`，深 `rgb(9,116,223)` | 浅 `rgb(0,104,216)`，深保持 `rgb(9,116,223)` | 浅色主色收深一档：白字 5.29:1（原 4.59），过滤条选中段对轨道 4.48:1。深色保持 `0974DF`：白字 4.59:1、对轨道 3.04:1 同时达标，再调深会跌破 3:1 |
| `secondary`（仅浅色） | `rgb(106,106,111)` | `rgb(99,99,104)` | 收深一档让次级文字更稳：对 `bg` 5.97（原 5.70）、对 `hover` 5.35（原 5.10）、对新增 `card_selected_bg` 5.34/5.10 PASS；深色保持 `rgb(152,152,157)` 不变 |
| 新增 `card_selected_bg` / `card_selected_text` / `card_selected_bar` | 无（选中行原为实心 `selected` 蓝底白字，胶囊反白） | 浅 `#EAF3FF` / `#000000` / `#0068D8`；深 `#102A43` / `#FFFFFF` / `#0A84FF` | 列表选中行由实心蓝改为浅底深字/深底白字，左侧加 2px 指示条；胶囊保留原色。标题 18.76/14.64、元信息 5.34/5.10、指示条对卡片底 4.72/4.01、对外轮廓 5.29/4.66，全部 PASS |

> 选中态的非颜色线索：左侧指示条与未选中行形成固定位置/形状差异，不只依赖底色深浅；浅色/深色截图与像素断言由 `smoke_task3.py` 验证。

## 审计结论（42 组，0 失败）

- 文字类 22 组：浅色最低 4.55（`selected_text` on `danger_fill`），深色最低 4.58；其余正文/次级文字在 4.56–21.00 之间。
- 图形类 11 组：最低为深色 `segment_selected` on `segment_track` 3.04，浅色最低 3.33（`scroll_bar` on `field`），全部 ≥ 3:1。
- 装饰豁免 9 组：`separator`、`field`/`hover`/`danger_bg`/`segment_track`、`card_selected_bg` 选中底色等表面层级、`switch_off` 填充。每项在表中列明替代识别线索（如选中卡片由左侧指示条与文字提供识别，关闭态开关由 `switch_border` 3.62/3.48 提供边界）。

### 审计明细

> 下列表格由 `tools/contrast_audit.py` 生成；更新令牌后请重新生成并替换此节，保证文档和源码一致。

<!-- BEGIN CONTRAST TABLE -->
## 令牌值（源码解析）

| Token | 浅色 | 深色 |
| --- | --- | --- |
| `bg` | `rgb(255, 255, 255)` | `rgb(28, 28, 30)` |
| `field` | `rgb(239, 239, 240)` | `rgb(44, 44, 46)` |
| `hover` | `rgb(242, 242, 247)` | `rgb(44, 44, 46)` |
| `selected` | `rgb(0, 104, 216)` | `rgb(9, 116, 223)` |
| `selected_text` | `rgb(255, 255, 255)` | `rgb(255, 255, 255)` |
| `card_selected_bg` | `rgb(234, 243, 255)` | `rgb(16, 42, 67)` |
| `card_selected_text` | `rgb(0, 0, 0)` | `rgb(255, 255, 255)` |
| `card_selected_bar` | `rgb(0, 104, 216)` | `rgb(10, 132, 255)` |
| `text` | `rgb(0, 0, 0)` | `rgb(255, 255, 255)` |
| `secondary` | `rgb(99, 99, 104)` | `rgb(152, 152, 157)` |
| `separator` | `rgb(209, 209, 214)` | `rgb(58, 58, 60)` |
| `accent` | `rgb(0, 122, 255)` | `rgb(10, 132, 255)` |
| `pill_bg` | `rgb(224, 238, 252)` | `rgb(24, 51, 80)` |
| `pill_text` | `rgb(0, 98, 206)` | `rgb(63, 158, 255)` |
| `badge_bg` | `rgb(236, 236, 240)` | `rgb(58, 58, 60)` |
| `badge_text` | `rgb(95, 95, 100)` | `rgb(199, 199, 204)` |
| `thumb_bg` | `rgb(242, 242, 247)` | `rgb(44, 44, 46)` |
| `scroll_bar` | `rgb(130, 130, 134)` | `rgb(135, 135, 140)` |
| `danger_fill` | `rgb(222, 51, 42)` | `rgb(216, 59, 49)` |
| `danger_text` | `rgb(193, 38, 30)` | `rgb(255, 105, 97)` |
| `danger_bg` | `rgb(254, 242, 241)` | `rgb(58, 32, 31)` |
| `switch_off` | `rgb(233, 233, 235)` | `rgb(58, 58, 60)` |
| `switch_border` | `rgb(120, 120, 126)` | `rgb(142, 142, 147)` |
| `segment_track` | `rgb(236, 236, 238)` | `rgb(44, 44, 46)` |
| `segment_selected` | `rgb(0, 104, 216)` | `rgb(9, 116, 223)` |

## 组合审计

| 前景 | 背景 | 用途 | 门槛 | 浅色比值 | 浅色结果 | 深色比值 | 深色结果 |
| --- | --- | --- | --- | ---: | --- | ---: | --- |
| `text` | `bg` | 面板/预览/设置正文，页脚按钮文字，未选中按钮文字 | 文字 4.5:1 | 21.00 | PASS | 17.01 | PASS |
| `text` | `field` | 搜索框、预览编辑区、设置卡片与侧栏正文 | 文字 4.5:1 | 18.27 | PASS | 13.94 | PASS |
| `text` | `hover` | 面板行悬停卡片标题 | 文字 4.5:1 | 18.82 | PASS | 13.94 | PASS |
| `text` | `badge_bg` | 悬停行内按钮图标文字底、设置页脚分段按钮文字 | 文字 4.5:1 | 17.82 | PASS | 11.35 | PASS |
| `text` | `danger_bg` | 危险操作卡片内「清空全部历史」「恢复默认设置」标题 | 文字 4.5:1 | 19.19 | PASS | 14.93 | PASS |
| `text` | `segment_track` | 设置分段控件未选中项标签 | 文字 4.5:1 | 17.80 | PASS | 13.94 | PASS |
| `selected_text` | `selected` | 菜单/导航/主按钮/侧栏选中项白字 | 文字 4.5:1 | 5.29 | PASS | 4.59 | PASS |
| `selected_text` | `danger_fill` | 红色危险按钮「清空…」「恢复默认」白字 | 文字 4.5:1 | 4.55 | PASS | 4.58 | PASS |
| `selected_text` | `segment_selected` | 列表过滤条与设置分段控件选中项白字 | 文字 4.5:1 | 5.29 | PASS | 4.59 | PASS |
| `card_selected_text` | `card_selected_bg` | 列表选中卡片标题与正文（浅底黑字/深底白字） | 文字 4.5:1 | 18.76 | PASS | 14.64 | PASS |
| `secondary` | `card_selected_bg` | 列表选中卡片的元信息、摘要与文件类型块文字 | 文字 4.5:1 | 5.34 | PASS | 5.10 | PASS |
| `secondary` | `bg` | 页脚提示、空态说明、设置说明文字、文件类型块文字 | 文字 4.5:1 | 5.97 | PASS | 5.93 | PASS |
| `secondary` | `field` | 搜索框占位符、设置卡片说明、侧栏未选中组名 | 文字 4.5:1 | 5.20 | PASS | 4.85 | PASS |
| `secondary` | `hover` | 面板行悬停卡片元信息 | 文字 4.5:1 | 5.35 | PASS | 4.85 | PASS |
| `secondary` | `danger_bg` | 危险操作卡片说明文字 | 文字 4.5:1 | 5.46 | PASS | 5.20 | PASS |
| `secondary` | `segment_track` | 列表过滤条未选中项标签 | 文字 4.5:1 | 5.06 | PASS | 4.85 | PASS |
| `secondary` | `thumb_bg` | 类型图标/文件图标线条（缩略图底） | 文字 4.5:1 | 5.35 | PASS | 4.85 | PASS |
| `pill_text` | `pill_bg` | 未选中行「置顶」「队列」状态胶囊 | 文字 4.5:1 | 4.89 | PASS | 4.63 | PASS |
| `badge_text` | `badge_bg` | 未选中行「敏感/已遮罩」胶囊与序号键帽 | 文字 4.5:1 | 5.39 | PASS | 6.74 | PASS |
| `danger_text` | `bg` | 暂停监听页脚提示、危险按钮/设置错误提示 | 文字 4.5:1 | 5.89 | PASS | 6.03 | PASS |
| `danger_text` | `field` | 设置页危险操作区标题文字 | 文字 4.5:1 | 5.13 | PASS | 4.94 | PASS |
| `danger_text` | `danger_bg` | 危险卡片内危险色文字 | 文字 4.5:1 | 5.38 | PASS | 5.29 | PASS |
| `accent` | `bg` | 悬停行内按钮选中态图标、搜索框聚焦描边、开启开关填充 | 图形 3:1 | 4.02 | PASS | 4.66 | PASS |
| `accent` | `field` | 搜索框聚焦描边（field 底）、开启开关填充对卡片/侧栏 | 图形 3:1 | 3.50 | PASS | 3.82 | PASS |
| `scroll_bar` | `bg` | 面板与设置滚动条滑块（bg 底） | 图形 3:1 | 3.83 | PASS | 4.76 | PASS |
| `scroll_bar` | `field` | 预览编辑区滚动条滑块（field 底） | 图形 3:1 | 3.33 | PASS | 3.90 | PASS |
| `card_selected_bar` | `card_selected_bg` | 列表选中卡片左侧 2px 指示条（选中态识别） | 图形 3:1 | 4.72 | PASS | 4.01 | PASS |
| `card_selected_bar` | `bg` | 列表选中卡片左侧指示条与页面底（外轮廓可辨识） | 图形 3:1 | 5.29 | PASS | 4.66 | PASS |
| `switch_border` | `field` | 关闭态开关边框、滑块描边（field 底） | 图形 3:1 | 3.82 | PASS | 4.27 | PASS |
| `switch_border` | `bg` | 关闭态开关边框（bg 底） | 图形 3:1 | 4.39 | PASS | 5.22 | PASS |
| `switch_border` | `switch_off` | 关闭态开关边框对其填充 | 图形 3:1 | 3.62 | PASS | 3.48 | PASS |
| `segment_selected` | `segment_track` | 分段控件选中项填充与轨道（选中态识别） | 图形 3:1 | 4.48 | PASS | 3.04 | PASS |
| `danger_fill` | `danger_bg` | 红色危险按钮与危险卡片底（按钮轮廓可辨识） | 图形 3:1 | 4.16 | PASS | 3.26 | PASS |
| `separator` | `bg` | 装饰性 1px 分隔线/卡片描边；分组与边界另有留白与文字标签 | 豁免 | 1.52 | EXEMPT | 1.50 | EXEMPT |
| `card_selected_bg` | `bg` | 选中卡片浅蓝/深蓝底仅作层次提示；左侧指示条与文字提供非颜色线索 | 豁免 | 1.12 | EXEMPT | 1.16 | EXEMPT |
| `separator` | `field` | 设置卡片内分隔线；仅作视觉呼吸，不承载唯一信息 | 豁免 | 1.32 | EXEMPT | 1.23 | EXEMPT |
| `field` | `bg` | 卡片/输入框表面与页面底细微层级；所有内容文字对比度已单独达标 | 豁免 | 1.15 | EXEMPT | 1.22 | EXEMPT |
| `hover` | `bg` | 悬停底色仅作反馈增强；悬停同时出现高对比操作按钮与图标 | 豁免 | 1.12 | EXEMPT | 1.22 | EXEMPT |
| `danger_bg` | `field` | 危险卡片底色差异低；由红色「危险操作」标题(5.89/6.03)与红色按钮标识 | 豁免 | 1.05 | EXEMPT | 1.07 | EXEMPT |
| `switch_off` | `field` | 关闭态开关填充对底低对比；轮廓由 switch_border(≥3:1) 提供 | 豁免 | 1.06 | EXEMPT | 1.23 | EXEMPT |
| `switch_off` | `bg` | 关闭态开关填充对底低对比；轮廓由 switch_border(≥3:1) 提供 | 豁免 | 1.21 | EXEMPT | 1.50 | EXEMPT |
| `segment_track` | `bg` | 分段条轨道容器轮廓属装饰；标签文字与选中填充已单独达标 | 豁免 | 1.18 | EXEMPT | 1.22 | EXEMPT |

合计 42 组；失败 0 组
<!-- END CONTRAST TABLE -->

## 已知边界

- 对比度按 sRGB 相对亮度计算（WCAG 2.1 定义），不模拟 Windows「高对比度」主题、夜间护眼滤色或显示器硬件校准。
- 渐变/图片缩略图、半透明阴影不参与文字承载，未列入配对。
- 焦点/悬停描边、按钮图标均按非文本 3:1 门槛检查；本机无屏幕阅读器自动化，不包含读屏软件的人工听测记录。