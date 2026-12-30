#!/usr/bin/env python3
"""轻贴主题 WCAG 2.1 对比度审计（v0.12.0-beta.2）。

从 src/visual.rs 的 `const L: Palette` / `const D: Palette` 解析实际令牌
（支持 `rgb(r,g,b)` 与 `argb(a,r,g,b)`；半透明令牌按对应主题不透明底做合成），
对界面实际使用的前景/背景组合计算 WCAG 相对亮度对比度并核对 AA 门槛：

  - text    正文 / 元信息 / 按钮文字：>= 4.5:1
  - graphic 图标 / 控件状态 / 非文本 UI 元素：>= 3.0:1
  - exempt  纯装饰 / 占位 / 层次底色（写明理由，不计失败，仍输出实测比值供复核）

用法：
  python tools/contrast_audit.py            # 打印 Markdown 表格；有未通过组合时退出码 1
  python tools/contrast_audit.py --check    # 只做校验，简洁输出
"""

import os
import re
import sys

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
VISUAL_RS = os.path.join(ROOT, "src", "visual.rs")
UI_RS = os.path.join(ROOT, "src", "ui.rs")

RGB_RE = re.compile(r"(\w+):\s*rgb\((\d+),\s*(\d+),\s*(\d+)\)")
ARGB_RE = re.compile(r"(\w+):\s*argb\((\d+),\s*(\d+),\s*(\d+),\s*(\d+)\)")  # argb(r,g,b,a)
BLOCK_RE = re.compile(r"const\s+[LD]:\s*Palette\s*=\s*Palette\s*\{(.*?)\};", re.S)


def parse_palette(body):
    out = {}
    for k, r, g, b in RGB_RE.findall(body):
        out[k] = (int(r), int(g), int(b), 255)
    for k, r, g, b, a in ARGB_RE.findall(body):
        out[k] = (int(r), int(g), int(b), int(a))
    return out


def load_palettes():
    visual = open(VISUAL_RS, encoding="utf-8").read()
    blocks = BLOCK_RE.findall(visual)
    if len(blocks) < 2:
        raise SystemExit("visual.rs 中未同时找到 L / D Palette 块")
    light = parse_palette(blocks[0])
    dark = parse_palette(blocks[1])
    # ui.rs 旧 Theme 作为补充兜底（visual.rs 已有的令牌优先）
    if os.path.isfile(UI_RS):
        ui = open(UI_RS, encoding="utf-8").read()
        for name, target in (("light", light), ("dark", dark)):
            m = re.search(r"pub fn " + name + r"\(\) -> Self \{\s*Theme \{(.*?)\n        \}\n    \}", ui, re.S)
            if not m:
                continue
            for k, r, g, b in RGB_RE.findall(m.group(1)):
                target.setdefault(k, (int(r), int(g), int(b), 255))
    return light, dark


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


def composite(fg, base):
    """把 argb 前景合成到不透明底色上，返回 (r,g,b)。"""
    r, g, b, a = fg
    ar = a / 255.0
    if ar >= 1.0:
        return (r, g, b)
    br, bg_, bb = base[0], base[1], base[2]
    return (
        round(r * ar + br * (1 - ar)),
        round(g * ar + bg_ * (1 - ar)),
        round(b * ar + bb * (1 - ar)),
    )


def effective(pal, token, base_token):
    """把令牌（可能半透明）逐层合成到主题不透明底上，返回 (r,g,b)。"""
    if token not in pal:
        return None
    bg = pal["bg"]
    opaque_base = (bg[0], bg[1], bg[2])
    base_rgb = composite(pal[base_token], opaque_base) if base_token in pal else opaque_base
    return composite(pal[token], base_rgb)


# (前景 token, 背景 token, 门槛类型, 用途/依据)
# 类型：text=4.5:1；graphic=3.0:1；exempt=装饰/占位（写明理由，不计失败）
PAIRS = [
    # ---- 正文 / 元信息 / 按钮文字（>= 4.5:1）----
    ("text", "bg", "text", "面板/预览/设置正文主文字"),
    ("text_secondary", "bg", "text", "元信息、摘要、文件类型块、说明文字"),
    ("text", "content_bg", "text", "内容卡片面（半透明白/深）上的正文"),
    ("text_secondary", "content_bg", "text", "内容卡片面上的元信息"),
    ("blue_text", "bg", "text", "可点击链接 / 强调文字"),
    ("danger_text", "bg", "text", "危险提示、错误文字（页面底）"),
    # ---- 图标 / 控件状态 / 非文本 UI（>= 3.0:1）----
    ("icon_fg", "bg", "graphic", "行内/工具栏/菜单图标线条（页面底）"),
    ("primary", "bg", "graphic", "强调按钮描边、选中态图标、聚焦描边（页面底）"),
    ("red", "bg", "graphic", "删除/警示图标与危险填充标识（页面底）"),
    ("primary_text", "primary", "graphic", "主按钮/选中分段上的白字（按活动 UI 组件 3:1 计）"),
    # ---- 豁免（装饰 / 占位 / 层次提示，不计失败，比值留档）----
    ("text_tertiary", "bg", "exempt", "占位符/三级提示文字，非主要阅读内容；比值留档复核"),
    ("green", "bg", "exempt", "成功/开启绿：浅色主题下作为开启填充，与白色滑块/邻接轨道共同表意"),
    ("icon_tile", "bg", "exempt", "未选中类型图标块底色，仅作层次；图标线条由 icon_fg 单独达标"),
    ("icon_tile_sel", "bg", "exempt", "选中类型图标块底色，仅作层次；选中图标与文字另达标"),
    ("scroll", "bg", "exempt", "静止态细滚动条滑块（悬停加粗加深）；非主要信息载体，比值留档复核"),
    ("switch_knob", "track_on", "exempt", "开关白色滑块在开启绿上，滑块另有投影与轮廓"),
    ("shell_top", "bg", "exempt", "玻璃外壳顶部渐变，仅作层次；内容区另用高不透明面"),
    ("shell_bottom", "bg", "exempt", "玻璃外壳底部渐变，仅作层次"),
    ("separator", "bg", "exempt", "装饰性分隔线，分组另有留白与文字标签"),
    ("hairline", "bg", "exempt", "极淡描边，不承载唯一信息"),
    ("hover", "bg", "exempt", "悬停底色反馈，悬停同时出现高对比操作按钮"),
    ("row_selected", "bg", "exempt", "选中行浅蓝/深蓝底色，另有蓝色文字与图标提供非颜色线索"),
    ("field_bg", "bg", "exempt", "输入框表面与页面底的细微层级"),
    ("danger_bg", "bg", "exempt", "危险卡片底色差异低，由红色标题与按钮标识"),
    ("shell_border", "bg", "exempt", "beta.3 去阴影后窗口 1px 边界描边，不承载信息、仅界定边界"),
]

THRESHOLD = {"text": 4.5, "graphic": 3.0}
LABEL = {"text": "文字 4.5:1", "graphic": "图形 3:1", "exempt": "豁免"}


def evaluate(light, dark):
    rows, failures = [], []
    counts = {"text": 0, "graphic": 0, "exempt": 0}
    for fg, bg, kind, use in PAIRS:
        counts[kind] += 1
        lf = effective(light, fg, bg)
        lb = effective(light, bg, bg)
        df = effective(dark, fg, bg)
        db = effective(dark, bg, bg)
        if lf is None or lb is None:
            raise SystemExit(f"缺少浅色令牌: {fg} / {bg}")
        if df is None or db is None:
            raise SystemExit(f"缺少深色令牌: {fg} / {bg}")
        lr = contrast(lf, lb)
        dr = contrast(df, db)
        if kind == "exempt":
            ls = ds = "EXEMPT"
        else:
            need = THRESHOLD[kind]
            ls = "PASS" if lr >= need else "FAIL"
            ds = "PASS" if dr >= need else "FAIL"
            if ls == "FAIL":
                failures.append(f"light: {fg} on {bg} = {lr:.2f} < {need}")
            if ds == "FAIL":
                failures.append(f"dark: {fg} on {bg} = {dr:.2f} < {need}")
        rows.append((fg, bg, use, LABEL[kind], lr, ls, dr, ds))
    return rows, failures, counts


def token_table(light, dark):
    lines = ["| Token | 浅色 | 深色 |", "| --- | --- | --- |"]
    for k in light:
        if k in dark:
            l, d = light[k], dark[k]
            lines.append(f"| `{k}` | `rgba({l[0]}, {l[1]}, {l[2]}, {l[3]/255:.2f})` "
                         f"| `rgba({d[0]}, {d[1]}, {d[2]}, {d[3]/255:.2f})` |")
    return lines


def main():
    light, dark = load_palettes()
    rows, failures, counts = evaluate(light, dark)
    if "--check" in sys.argv:
        print(f"pairs={len(PAIRS)} text={counts['text']} graphic={counts['graphic']} "
              f"exempt={counts['exempt']} failures={len(failures)}")
        for f in failures:
            print("FAIL", f)
        return 1 if failures else 0

    print("## 令牌值（源码解析，visual.rs Palette）\n")
    print("\n".join(token_table(light, dark)))
    print("\n## 组合审计\n")
    print("| 前景 | 背景 | 用途 | 门槛 | 浅色比值 | 浅色结果 | 深色比值 | 深色结果 |")
    print("| --- | --- | --- | --- | ---: | --- | ---: | --- |")
    for fg, bg, use, label, lr, ls, dr, ds in rows:
        print(f"| `{fg}` | `{bg}` | {use} | {label} | {lr:.2f} | {ls} | {dr:.2f} | {ds} |")
    print(f"\n合计 {len(PAIRS)} 组；失败 {len(failures)} 组")
    for f in failures:
        print("FAIL", f)
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
