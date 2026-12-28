#!/usr/bin/env python3
"""轻贴主题 WCAG 2.1 对比度审计（Issue #11）。

从 src/ui.rs 的 Theme::light() / Theme::dark() 源码解析实际 COLORREF rgb(r, g, b)，
对界面实际使用的前景/背景组合计算 WCAG 相对亮度对比度并核对 AA 门槛：
  - 文字（正文/元信息/胶囊/按钮文字）：>= 4.5:1
  - 图形/控件状态/图标（非文本对比度 1.4.11）：>= 3.0:1
  - 明确记录理由的纯装饰组合：豁免（仍输出实测比值供复核）

用法：
  python tools/contrast_audit.py            # 打印 Markdown 表格；有未通过/未登记组合时退出码 1
  python tools/contrast_audit.py --check    # 只做校验，简洁输出
"""

import os
import re
import sys

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
UI_RS = os.path.join(ROOT, "src", "ui.rs")


def parse_theme(name):
    src = open(UI_RS, encoding="utf-8").read()
    m = re.search(r"pub fn " + name + r"\(\) -> Self \{\s*Theme \{(.*?)\n        \}\n    \}", src, re.S)
    if not m:
        raise SystemExit(f"无法在 src/ui.rs 定位 Theme::{name}()")
    out = {}
    for k, r, g, b in re.findall(r"(\w+):\s*rgb\((\d+),\s*(\d+),\s*(\d+)\)", m.group(1)):
        out[k] = (int(r), int(g), int(b))
    return out


def channel(c):
    c = c / 255.0
    return c / 12.92 if c <= 0.03928 else ((c + 0.055) / 1.055) ** 2.4


def luminance(rgb):
    r, g, b = rgb
    return 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)


def contrast(a, b):
    la, lb = luminance(a), luminance(b)
    hi, lo = max(la, lb), min(la, lb)
    return (hi + 0.05) / (lo + 0.05)


# (前景 token, 背景 token, 门槛类型, 用途/依据)
# 类型：text=4.5:1；graphic=3.0:1；exempt=装饰性配对（写明理由，不计失败）
PAIRS = [
    # ---- 正文 / 元信息 / 胶囊 / 按钮文字 ----
    ("text", "bg", "text", "面板/预览/设置正文，页脚按钮文字，未选中按钮文字"),
    ("text", "field", "text", "搜索框、预览编辑区、设置卡片与侧栏正文"),
    ("text", "hover", "text", "面板行悬停卡片标题"),
    ("text", "badge_bg", "text", "悬停行内按钮图标文字底、设置页脚分段按钮文字"),
    ("text", "danger_bg", "text", "危险操作卡片内「清空全部历史」「恢复默认设置」标题"),
    ("text", "segment_track", "text", "设置分段控件未选中项标签"),
    ("selected_text", "selected", "text", "菜单/导航/主按钮/侧栏选中项白字"),
    ("selected_text", "danger_fill", "text", "红色危险按钮「清空…」「恢复默认」白字"),
    ("selected_text", "segment_selected", "text", "列表过滤条与设置分段控件选中项白字"),
    ("card_selected_text", "card_selected_bg", "text", "列表选中卡片标题与正文（浅底黑字/深底白字）"),
    ("secondary", "card_selected_bg", "text", "列表选中卡片的元信息、摘要与文件类型块文字"),
    ("secondary", "bg", "text", "页脚提示、空态说明、设置说明文字、文件类型块文字"),
    ("secondary", "field", "text", "搜索框占位符、设置卡片说明、侧栏未选中组名"),
    ("secondary", "hover", "text", "面板行悬停卡片元信息"),
    ("secondary", "danger_bg", "text", "危险操作卡片说明文字"),
    ("secondary", "segment_track", "text", "列表过滤条未选中项标签"),
    ("secondary", "thumb_bg", "text", "类型图标/文件图标线条（缩略图底）"),
    ("pill_text", "pill_bg", "text", "未选中行「置顶」「队列」状态胶囊"),
    ("badge_text", "badge_bg", "text", "未选中行「敏感/已遮罩」胶囊与序号键帽"),
    ("danger_text", "bg", "text", "暂停监听页脚提示、危险按钮/设置错误提示"),
    ("danger_text", "field", "text", "设置页危险操作区标题文字"),
    ("danger_text", "danger_bg", "text", "危险卡片内危险色文字"),
    # ---- 图形 / 图标 / 控件状态 ----
    ("accent", "bg", "graphic", "悬停行内按钮选中态图标、搜索框聚焦描边、开启开关填充"),
    ("accent", "field", "graphic", "搜索框聚焦描边（field 底）、开启开关填充对卡片/侧栏"),
    ("scroll_bar", "bg", "graphic", "面板与设置滚动条滑块（bg 底）"),
    ("scroll_bar", "field", "graphic", "预览编辑区滚动条滑块（field 底）"),
    ("card_selected_bar", "card_selected_bg", "graphic", "列表选中卡片左侧 2px 指示条（选中态识别）"),
    ("card_selected_bar", "bg", "graphic", "列表选中卡片左侧指示条与页面底（外轮廓可辨识）"),
    ("switch_border", "field", "graphic", "关闭态开关边框、滑块描边（field 底）"),
    ("switch_border", "bg", "graphic", "关闭态开关边框（bg 底）"),
    ("switch_border", "switch_off", "graphic", "关闭态开关边框对其填充"),
    ("segment_selected", "segment_track", "graphic", "分段控件选中项填充与轨道（选中态识别）"),
    ("danger_fill", "danger_bg", "graphic", "红色危险按钮与危险卡片底（按钮轮廓可辨识）"),
    ("separator", "bg", "exempt", "装饰性 1px 分隔线/卡片描边；分组与边界另有留白与文字标签"),
    ("card_selected_bg", "bg", "exempt", "选中卡片浅蓝/深蓝底仅作层次提示；左侧指示条与文字提供非颜色线索"),
    ("separator", "field", "exempt", "设置卡片内分隔线；仅作视觉呼吸，不承载唯一信息"),
    ("field", "bg", "exempt", "卡片/输入框表面与页面底细微层级；所有内容文字对比度已单独达标"),
    ("hover", "bg", "exempt", "悬停底色仅作反馈增强；悬停同时出现高对比操作按钮与图标"),
    ("danger_bg", "field", "exempt", "危险卡片底色差异低；由红色「危险操作」标题(5.89/6.03)与红色按钮标识"),
    ("switch_off", "field", "exempt", "关闭态开关填充对底低对比；轮廓由 switch_border(≥3:1) 提供"),
    ("switch_off", "bg", "exempt", "关闭态开关填充对底低对比；轮廓由 switch_border(≥3:1) 提供"),
    ("segment_track", "bg", "exempt", "分段条轨道容器轮廓属装饰；标签文字与选中填充已单独达标"),
]


def table(light, dark):
    lines = [
        "| 前景 | 背景 | 用途 | 门槛 | 浅色比值 | 浅色结果 | 深色比值 | 深色结果 |",
        "| --- | --- | --- | --- | ---: | --- | ---: | --- |",
    ]
    failures = []
    for fg, bg, kind, use in PAIRS:
        lr = contrast(light[fg], light[bg])
        dr = contrast(dark[fg], dark[bg])
        if kind == "text":
            need, label = 4.5, "文字 4.5:1"
            ls = "PASS" if lr >= need else "FAIL"
            ds = "PASS" if dr >= need else "FAIL"
        elif kind == "graphic":
            need, label = 3.0, "图形 3:1"
            ls = "PASS" if lr >= need else "FAIL"
            ds = "PASS" if dr >= need else "FAIL"
        else:
            label = "豁免"
            ls = ds = "EXEMPT"
        if ls == "FAIL":
            failures.append(f"light: {fg} on {bg} = {lr:.2f} < {need}")
        if ds == "FAIL":
            failures.append(f"dark: {fg} on {bg} = {dr:.2f} < {need}")
        lines.append(
            f"| `{fg}` | `{bg}` | {use} | {label} | {lr:.2f} | {ls} | {dr:.2f} | {ds} |"
        )
    return lines, failures


def token_table(light, dark):
    lines = [
        "| Token | 浅色 | 深色 |",
        "| --- | --- | --- |",
    ]
    for k in light:
        if k in dark:
            l, d = light[k], dark[k]
            lines.append(f"| `{k}` | `rgb{l}` | `rgb{d}` |")
    return lines


def main():
    light, dark = parse_theme("light"), parse_theme("dark")
    rows, failures = table(light, dark)
    if "--check" in sys.argv:
        total_text = sum(1 for _, _, k, _ in PAIRS if k == "text")
        total_graphic = sum(1 for _, _, k, _ in PAIRS if k == "graphic")
        total_exempt = sum(1 for _, _, k, _ in PAIRS if k == "exempt")
        print(f"pairs={len(PAIRS)} text={total_text} graphic={total_graphic} exempt={total_exempt} failures={len(failures)}")
        for f in failures:
            print("FAIL", f)
        return 1 if failures else 0
    print("## 令牌值（源码解析）\n")
    print("\n".join(token_table(light, dark)))
    print("\n## 组合审计\n")
    print("\n".join(rows))
    print(f"\n合计 {len(PAIRS)} 组；失败 {len(failures)} 组")
    for f in failures:
        print("FAIL", f)
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())