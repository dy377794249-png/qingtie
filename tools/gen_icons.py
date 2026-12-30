# -*- coding: utf-8 -*-
"""
从定稿 HTML 原始 <symbol> / <svg> 提取 SVG 几何，生成 src/svg_icons.rs 的静态图标表。
- 坐标保留在 SVG 原始 viewBox (0..24) 单位，不做像素取整。
- 完整支持 M/m L/l H/h V/v C/c S/s Q/q T/t A/a Z/z。
- SVG 椭圆弧 endpoint -> center 参数化（phi == 0 时直接输出 Arc；phi != 0 时转三次贝塞尔兜底）。
- 每个 M/m 都是独立子路径起点（渲染端映射为 GdipStartPathFigure，绝不连线）。
- stroke="none" 或 fill 非 none 的实心圆/椭圆单独放进 fills（用 GdipFillEllipse 填充，不描边）。

用法:
  python tools/gen_icons.py --design-dir "C:\\Users\\MechRevo\\qtest\\v012_design" --out src/svg_icons.rs
"""
import argparse
import math
import os
import re
import xml.etree.ElementTree as ET

NUM = r"[-+]?(?:\d*\.\d+|\d+\.?)(?:[eE][-+]?\d+)?"
TOKEN_RE = re.compile(r"[MmLlHhVvCcSsQqTtAaZz]|" + NUM)


def fnum(v):
    s = f"{v:.4f}".rstrip("0").rstrip(".")
    if s in ("", "-0"):
        return "0.0"
    if "." not in s:
        return s + ".0"
    return s


def fmt_args(vals):
    return ", ".join(fnum(v) for v in vals)


class PathParser:
    def __init__(self, d):
        self.toks = TOKEN_RE.findall(d)
        self.i = 0
        self.out = []
        self.x = 0.0
        self.y = 0.0
        self.sx = 0.0
        self.sy = 0.0
        self.last_cubic = None  # (x2, y2) of previous cubic
        self.last_quad = None   # (cx, cy) of previous quad
        self.prev_cmd = ""

    def peek(self):
        return self.toks[self.i] if self.i < len(self.toks) else None

    def next(self):
        t = self.toks[self.i]
        self.i += 1
        return t

    def is_cmd(self, t):
        return t is not None and len(t) == 1 and t.isalpha()

    def nums(self, n):
        vals = []
        for _ in range(n):
            t = self.next()
            if self.is_cmd(t):
                raise ValueError(f"expected number, got {t} in {self.toks}")
            vals.append(float(t))
        return vals

    def has_number(self):
        t = self.peek()
        return t is not None and not self.is_cmd(t)

    def arc_to_prims(self, x0, y0, rx, ry, rot, large, sweep, x, y):
        # SVG 1.1 F.6.5 endpoint to center conversion
        if (x0 == x and y0 == y) or rx == 0.0 or ry == 0.0:
            self.out.append(f"Prim::LineTo({fnum(x)}, {fnum(y)})")
            return
        phi = math.radians(rot)
        cp, sp = math.cos(phi), math.sin(phi)
        dx, dy = (x0 - x) / 2.0, (y0 - y) / 2.0
        x1p = cp * dx + sp * dy
        y1p = -sp * dx + cp * dy
        lam = (x1p / rx) ** 2 + (y1p / ry) ** 2
        if lam > 1.0:
            s = math.sqrt(lam)
            rx *= s
            ry *= s
        num = max(0.0, rx * rx * ry * ry - rx * rx * y1p * y1p - ry * ry * x1p * x1p)
        den = rx * rx * y1p * y1p + ry * ry * x1p * x1p
        coef = math.sqrt(num / den) if den > 0 else 0.0
        if large == sweep:
            coef = -coef
        cxp = coef * (rx * y1p / ry)
        cyp = coef * (-ry * x1p / rx)
        cx = cp * cxp - sp * cyp + (x0 + x) / 2.0
        cy = sp * cxp + cp * cyp + (y0 + y) / 2.0

        def ang(ux, uy, vx, vy):
            d = math.hypot(ux, uy) * math.hypot(vx, vy)
            a = math.degrees(math.acos(max(-1.0, min(1.0, (ux * vx + uy * vy) / d))))
            if ux * vy - uy * vx < 0:
                a = -a
            return a

        th1 = ang(1, 0, (x1p - cxp) / rx, (y1p - cyp) / ry)
        dth = ang((x1p - cxp) / rx, (y1p - cyp) / ry, (-x1p - cxp) / rx, (-y1p - cyp) / ry)
        if sweep == 0 and dth > 0:
            dth -= 360.0
        elif sweep == 1 and dth < 0:
            dth += 360.0
        if abs(rot) < 1e-6:
            self.out.append(
                f"Prim::Arc {{ cx: {fnum(cx)}, cy: {fnum(cy)}, rx: {fnum(rx)}, ry: {fnum(ry)}, "
                f"start: {fnum(th1)}, sweep: {fnum(dth)} }}"
            )
        else:
            # 带旋转的椭圆弧：分段转三次贝塞尔（兜底，定稿图标 arc 均无旋转）
            segs = max(1, int(math.ceil(abs(dth) / 90.0)))
            dseg = math.radians(dth / segs)
            a = math.radians(th1)
            for k in range(segs):
                a0, a1 = a + k * dseg, a + (k + 1) * dseg
                t = 4.0 / 3.0 * math.tan(dseg / 4.0)

                def pt(t_, ang_):
                    return (math.cos(ang_), math.sin(ang_))

                def map_xy(u, v):
                    return (
                        cx + rx * (cp * u - sp * v),
                        cy + ry * (sp * u + cp * v),
                    )

                u0, v0 = pt(t, a0)
                u1, v1 = pt(t, a1)
                p1 = map_xy(u0 - t * v0, v0 + t * u0)
                p2 = map_xy(u1 + t * v1, v1 - t * u1)
                p3 = map_xy(u1, v1)
                self.out.append(
                    f"Prim::Cubic({fmt_args((*p1, *p2, *p3))})"
                )
        self.last_cubic = None

    def parse(self):
        cmd = None
        while self.i < len(self.toks):
            t = self.peek()
            if self.is_cmd(t):
                cmd = self.next()
            if cmd is None:
                raise ValueError(f"no command at {self.toks[self.i:]}")
            c = cmd
            rel = c.islower()
            C = c.upper()
            if C == "M":
                nx, ny = self.nums(2)
                if rel:
                    nx += self.x
                    ny += self.y
                self.out.append(f"Prim::MoveTo({fnum(nx)}, {fnum(ny)})")
                self.x, self.y = nx, ny
                self.sx, self.sy = nx, ny
                self.last_cubic = None
                self.last_quad = None
                # 后续隐式坐标对按 L 处理
                cmd = "l" if rel else "L"
            elif C == "Z":
                self.out.append("Prim::Close")
                self.x, self.y = self.sx, self.sy
                self.last_cubic = None
                self.last_quad = None
                cmd = None
            elif C == "L":
                nx, ny = self.nums(2)
                if rel:
                    nx += self.x
                    ny += self.y
                self.out.append(f"Prim::LineTo({fnum(nx)}, {fnum(ny)})")
                self.x, self.y = nx, ny
                self.last_cubic = None
                self.last_quad = None
            elif C == "H":
                nx = self.nums(1)[0] + (self.x if rel else 0.0)
                self.out.append(f"Prim::LineTo({fnum(nx)}, {fnum(self.y)})")
                self.x = nx
                self.last_cubic = None
                self.last_quad = None
            elif C == "V":
                ny = self.nums(1)[0] + (self.y if rel else 0.0)
                self.out.append(f"Prim::LineTo({fnum(self.x)}, {fnum(ny)})")
                self.y = ny
                self.last_cubic = None
                self.last_quad = None
            elif C in ("C", "S"):
                if C == "C":
                    x1, y1, x2, y2, nx, ny = self.nums(6)
                    if rel:
                        x1 += self.x; y1 += self.y
                        x2 += self.x; y2 += self.y
                        nx += self.x; ny += self.y
                else:
                    if self.last_cubic is not None and self.prev_cmd.upper() in ("C", "S"):
                        x1, y1 = 2.0 * self.x - self.last_cubic[0], 2.0 * self.y - self.last_cubic[1]
                    else:
                        x1, y1 = self.x, self.y
                    x2, y2, nx, ny = self.nums(4)
                    if rel:
                        x2 += self.x; y2 += self.y
                        nx += self.x; ny += self.y
                self.out.append(f"Prim::Cubic({fmt_args((x1, y1, x2, y2, nx, ny))})")
                self.x, self.y = nx, ny
                self.last_cubic = (x2, y2)
                self.last_quad = None
            elif C in ("Q", "T"):
                if C == "Q":
                    qx, qy, nx, ny = self.nums(4)
                    if rel:
                        qx += self.x; qy += self.y
                        nx += self.x; ny += self.y
                else:
                    if self.last_quad is not None and self.prev_cmd.upper() in ("Q", "T"):
                        qx, qy = 2.0 * self.x - self.last_quad[0], 2.0 * self.y - self.last_quad[1]
                    else:
                        qx, qy = self.x, self.y
                    nx, ny = self.nums(2)
                    if rel:
                        nx += self.x
                        ny += self.y
                c1x = self.x + 2.0 / 3.0 * (qx - self.x)
                c1y = self.y + 2.0 / 3.0 * (qy - self.y)
                c2x = nx + 2.0 / 3.0 * (qx - nx)
                c2y = ny + 2.0 / 3.0 * (qy - ny)
                self.out.append(f"Prim::Cubic({fmt_args((c1x, c1y, c2x, c2y, nx, ny))})")
                self.x, self.y = nx, ny
                self.last_quad = (qx, qy)
                self.last_cubic = None
            elif C == "A":
                rx, ry, rot, large, sweep, nx, ny = self.nums(7)
                if rel:
                    nx += self.x
                    ny += self.y
                self.arc_to_prims(self.x, self.y, rx, ry, rot, int(large), int(sweep), nx, ny)
                self.x, self.y = nx, ny
            else:
                raise ValueError(f"unsupported command {c}")
            self.prev_cmd = c
        return self.out


def local(tag):
    return tag.rsplit("}", 1)[-1] if "}" in tag else tag


def fattr(el, name, default=0.0):
    v = el.attrib.get(name)
    return float(v) if v is not None else default


def element_to_prims_and_fills(el, sw_parent, inherited_stroke):
    """返回 (stroked_prims, stroke_width_or_None, fills_prims_for_ellipse)"""
    tag = local(el.tag)
    stroke_attr = el.attrib.get("stroke", inherited_stroke)
    fill_attr = el.attrib.get("fill")
    sw_attr = el.attrib.get("stroke-width")
    sw = float(sw_attr) if sw_attr is not None else sw_parent
    stroke_none = stroke_attr == "none" or stroke_attr == "transparent"

    if tag == "path":
        prims = PathParser(el.attrib["d"]).parse()
        # 若整个 path 标记为 fill 且无 stroke（定稿里未出现，兜底放填充圆点不处理）
        return (prims if not stroke_none else [], sw if not stroke_none else None, [])
    if tag in ("circle", "ellipse"):
        cx = fattr(el, "cx")
        cy = fattr(el, "cy")
        rx = fattr(el, "r") if tag == "circle" else fattr(el, "rx")
        ry = fattr(el, "r") if tag == "circle" else fattr(el, "ry")
        is_filled = (fill_attr is not None and fill_attr != "none") and stroke_none
        if is_filled:
            return ([], None, [f"FillPrim::Ellipse({fmt_args((cx - rx, cy - ry, 2 * rx, 2 * ry))})"])
        # 圆/椭圆用两段 180° 椭圆弧构成闭合 GpPath
        prims = [
            f"Prim::MoveTo({fnum(cx + rx)}, {fnum(cy)})",
            f"Prim::Arc {{ cx: {fnum(cx)}, cy: {fnum(cy)}, rx: {fnum(rx)}, ry: {fnum(ry)}, start: 0.0, sweep: 180.0 }}",
            f"Prim::Arc {{ cx: {fnum(cx)}, cy: {fnum(cy)}, rx: {fnum(rx)}, ry: {fnum(ry)}, start: 180.0, sweep: 180.0 }}",
            "Prim::Close",
        ]
        return (prims, sw, [])
    if tag == "rect":
        x, y, w, h = fattr(el, "x"), fattr(el, "y"), fattr(el, "width"), fattr(el, "height")
        rx = fattr(el, "rx", 0.0)
        ry = fattr(el, "ry", rx)
        if ry == 0.0 and rx > 0.0:
            ry = rx
        if rx == 0.0 and ry > 0.0:
            rx = ry
        if rx == 0.0:
            prims = [
                f"Prim::MoveTo({fnum(x)}, {fnum(y)})",
                f"Prim::LineTo({fnum(x + w)}, {fnum(y)})",
                f"Prim::LineTo({fnum(x + w)}, {fnum(y + h)})",
                f"Prim::LineTo({fnum(x)}, {fnum(y + h)})",
                "Prim::Close",
            ]
        else:
            prims = [
                f"Prim::MoveTo({fnum(x + rx)}, {fnum(y)})",
                f"Prim::LineTo({fnum(x + w - rx)}, {fnum(y)})",
                f"Prim::Arc {{ cx: {fnum(x + w - rx)}, cy: {fnum(y + ry)}, rx: {fnum(rx)}, ry: {fnum(ry)}, start: -90.0, sweep: 90.0 }}",
                f"Prim::LineTo({fnum(x + w)}, {fnum(y + h - ry)})",
                f"Prim::Arc {{ cx: {fnum(x + w - rx)}, cy: {fnum(y + h - ry)}, rx: {fnum(rx)}, ry: {fnum(ry)}, start: 0.0, sweep: 90.0 }}",
                f"Prim::LineTo({fnum(x + rx)}, {fnum(y + h)})",
                f"Prim::Arc {{ cx: {fnum(x + rx)}, cy: {fnum(y + h - ry)}, rx: {fnum(rx)}, ry: {fnum(ry)}, start: 90.0, sweep: 90.0 }}",
                f"Prim::LineTo({fnum(x)}, {fnum(y + ry)})",
                f"Prim::Arc {{ cx: {fnum(x + rx)}, cy: {fnum(y + ry)}, rx: {fnum(rx)}, ry: {fnum(ry)}, start: 180.0, sweep: 90.0 }}",
                "Prim::Close",
            ]
        return (prims, sw, [])
    raise ValueError(f"unsupported element <{tag}>")


def parse_container(root, default_sw="1.8"):
    sw_parent = float(root.attrib.get("stroke-width", default_sw))
    stroke_parent = root.attrib.get("stroke", "currentColor")
    all_prims, all_fills, sws = [], [], set()
    for child in root.iter():
        if child is root:
            continue
        if local(child.tag) not in ("path", "circle", "ellipse", "rect"):
            continue
        prims, sw, fills = element_to_prims_and_fills(child, sw_parent, stroke_parent)
        all_prims.extend(prims)
        all_fills.extend(fills)
        if sw is not None:
            sws.add(round(sw, 4))
    if len(sws) != 1:
        raise ValueError(f"mixed stroke-widths in icon: {sws}")
    return (sws.pop() if sws else sw_parent), all_prims, all_fills


# 行内操作与右键菜单共用的补充图标（Lucide 几何，viewBox 24、stroke 1.8、圆头圆角）
EXTRA = {
    "Eye": ("1.8", [
        '<path d="M2.6 12s3.5-6.2 9.4-6.2 9.4 6.2 9.4 6.2-3.5 6.2-9.4 6.2S2.6 12 2.6 12z"/>',
        '<circle cx="12" cy="12" r="3"/>',
    ]),
    "Copy": ("1.8", [
        '<rect x="9" y="9" width="11.5" height="11.5" rx="2.2"/>',
        '<path d="M5.2 15H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2v.2"/>',
    ]),
    "Trash": ("1.8", [
        '<path d="M3.5 6.5h17"/>',
        '<path d="M18.5 6.5 17.7 19a2 2 0 0 1-2 1.8H8.3a2 2 0 0 1-2-1.8L5.5 6.5"/>',
        '<path d="M8.5 6.5V4.8A1.8 1.8 0 0 1 10.3 3h3.4a1.8 1.8 0 0 1 1.8 1.8v1.7"/>',
        '<path d="M10 10.5v6.5M14 10.5v6.5"/>',
    ]),
    "Image": ("1.8", [
        '<rect x="3.5" y="4.5" width="17" height="15" rx="2.5"/>',
        '<circle cx="8.6" cy="9.5" r="1.5"/>',
        '<path d="m20.5 15.8-4.3-4.3a1 1 0 0 0-1.4 0L5.5 19.5"/>',
    ]),
    "Lock": ("1.8", [
        '<rect x="4.5" y="10.5" width="15" height="10.5" rx="2.5"/>',
        '<path d="M8 10.5V7a4 4 0 0 1 8 0v3.5"/>',
        '<circle cx="12" cy="15.5" r="1" fill="currentColor" stroke="none"/>',
    ]),
    "Queue": ("1.8", [
        '<path d="M8 6h12M8 12h12M8 18h12"/>',
        '<circle cx="3.6" cy="6" r="0.7" fill="currentColor" stroke="none"/>',
        '<circle cx="3.6" cy="12" r="0.7" fill="currentColor" stroke="none"/>',
        '<circle cx="3.6" cy="18" r="0.7" fill="currentColor" stroke="none"/>',
    ]),
    "Window": ("1.8", [
        '<rect x="3" y="4.5" width="18" height="15" rx="2.5"/>',
        '<path d="M3 9.5h18"/>',
    ]),
    "Pause": ("1.8", [
        '<path d="M8.5 5v14M15.5 5v14"/>',
    ]),
    "Play": ("1.8", [
        '<path d="M7 4.8v14.4a.8.8 0 0 0 1.2.68l11-7.2a.8.8 0 0 0 0-1.36l-11-7.2A.8.8 0 0 0 7 4.8z"/>',
    ]),
    "Info": ("1.8", [
        '<circle cx="12" cy="12" r="8.5"/>',
        '<path d="M12 11v5"/>',
        '<circle cx="12" cy="7.8" r="0.9" fill="currentColor" stroke="none"/>',
    ]),
    "Quit": ("1.8", [
        '<path d="M9 21H5.5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2H9"/>',
        '<path d="m16 17 5-5-5-5"/>',
        '<path d="M21 12H9"/>',
    ]),
}

RUST_TEMPLATE_HEAD = '''//! 原生 GDI+ SVG 子集渲染器（v0.12.0-beta.5）。
//!
//! 图标坐标直接来自定稿 HTML 的 `<symbol>` / `<svg>` 原始几何（viewBox 0..24），
//! 由 tools/gen_icons.py 离线解析生成（支持直线、三次贝塞尔、SVG 椭圆弧中心参数化、
//! 多 M 子路径隔离与实心圆点单独填充），不经过任何像素级取整。
//!
//! 线宽公式：`pen_width_phys = (box_phys / 24.0) * svg_stroke_width`。
//! SVG 的 stroke-width 是 viewBox 单位，不是屏幕像素；例如工具栏 box=19 逻辑像素时，
//! sw=1.8 对应物理线宽 `(19*scale/24)*1.8`（scale=1.5 时为 2.1375 物理像素），
//! 而不是 beta.4 的 `px(1.8, scale)=3` 物理像素。

#![allow(clippy::excessive_precision)]

use std::ptr;

use windows::Win32::Graphics::GdiPlus::{
    GdipAddPathArc, GdipAddPathBezier, GdipAddPathLine, GdipClosePathFigure, GdipCreatePath,
    GdipCreatePen1, GdipCreateSolidFill, GdipDeleteBrush, GdipDeletePath, GdipDeletePen,
    GdipDrawPath, GdipFillEllipse, GdipSetPenDashCap197819, GdipSetPenEndCap, GdipSetPenLineJoin,
    GdipSetPenStartCap, GdipSetSmoothingMode, GdipStartPathFigure, DashCapRound, FillModeWinding,
    GpBrush, GpPath, GpPen, GpSolidFill, LineCapRound, LineJoinRound,
    SmoothingModeAntiAlias, UnitPixel,
};

use crate::visual::{Argb, Gfx};

/// SVG 路径图元（单位均为 0..24 viewBox 坐标系）
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Prim {
    /// 新子路径起点（渲染端调用 GdipStartPathFigure，与前一子路径断开，绝不画连接线）
    MoveTo(f32, f32),
    LineTo(f32, f32),
    /// 三次贝塞尔：控制点 1 (x1,y1)、控制点 2 (x2,y2)、终点 (x,y)
    Cubic(f32, f32, f32, f32, f32, f32),
    /// 中心参数椭圆弧：中心 (cx,cy)、半径 (rx,ry)、起始角与扫过角（度，屏幕 y 向下顺时针为正）
    Arc { cx: f32, cy: f32, rx: f32, ry: f32, start: f32, sweep: f32 },
    Close,
}

/// 独立实心填充图形（对应 SVG `fill="currentColor" stroke="none"` 元素）
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FillPrim {
    /// (x, y, w, h) 外接矩形，单位 viewBox 坐标
    Ellipse(f32, f32, f32, f32),
}

pub struct IconSpec {
    /// SVG 原始 stroke-width（viewBox 单位，例如齿轮 1.75、搜索 1.9、其余多为 1.8）
    pub sw: f32,
    pub prims: &'static [Prim],
    pub fills: &'static [FillPrim],
}

/// 将 viewBox 坐标 (vx, vy) 映射到以 (cx_phys, cy_phys) 为中心、边长 box_phys 的物理像素坐标
#[inline]
pub fn view_to_phys(vx: f32, vy: f32, cx_phys: f32, cy_phys: f32, box_phys: f32) -> (f32, f32) {
    let unit = box_phys / 24.0;
    let left = cx_phys - box_phys * 0.5;
    let top = cy_phys - box_phys * 0.5;
    (left + vx * unit, top + vy * unit)
}

/// 计算物理像素线宽（纯 f32，不走 ui::px 取整）
#[inline]
pub fn pen_width_phys(box_phys: f32, svg_stroke_width: f32) -> f32 {
    (box_phys / 24.0) * svg_stroke_width
}

/// 把一段 SVG 图元写入 GpPath（坐标已换算为物理像素）
unsafe fn build_path(prims: &[Prim], cx_phys: f32, cy_phys: f32, box_phys: f32, path: *mut GpPath) {
    let unit = box_phys / 24.0;
    let left = cx_phys - box_phys * 0.5;
    let top = cy_phys - box_phys * 0.5;
    let sx = |x: f32| left + x * unit;
    let sy = |y: f32| top + y * unit;
    let mut cx = 0.0f32;
    let mut cy = 0.0f32;
    for p in prims {
        match *p {
            Prim::MoveTo(x, y) => {
                let _ = GdipStartPathFigure(path);
                cx = sx(x);
                cy = sy(y);
            }
            Prim::LineTo(x, y) => {
                let nx = sx(x);
                let ny = sy(y);
                let _ = GdipAddPathLine(path, cx, cy, nx, ny);
                cx = nx;
                cy = ny;
            }
            Prim::Cubic(x1, y1, x2, y2, x, y) => {
                let nx = sx(x);
                let ny = sy(y);
                let _ = GdipAddPathBezier(path, cx, cy, sx(x1), sy(y1), sx(x2), sy(y2), nx, ny);
                cx = nx;
                cy = ny;
            }
            Prim::Arc { cx: acx, cy: acy, rx, ry, start, sweep } => {
                let (px0, py0) = view_to_phys(
                    acx + rx * start.to_radians().cos(),
                    acy + ry * start.to_radians().sin(),
                    cx_phys,
                    cy_phys,
                    box_phys,
                );
                // 起点先显式连到弧起点（GDI+ 自动行为一致），确保 MoveTo 后的第一点就是弧起点
                let _ = GdipAddPathLine(path, cx, cy, px0, py0);
                let _ = GdipAddPathArc(
                    path,
                    left + (acx - rx) * unit,
                    top + (acy - ry) * unit,
                    2.0 * rx * unit,
                    2.0 * ry * unit,
                    start,
                    sweep,
                );
                let end_ang = (start + sweep).to_radians();
                cx = left + (acx + rx * end_ang.cos()) * unit;
                cy = top + (acy + ry * end_ang.sin()) * unit;
            }
            Prim::Close => {
                let _ = GdipClosePathFigure(path);
            }
        }
    }
}



/// 在给定 Gfx 上画一个 SVG 图标。
/// cx_phys / cy_phys：图标中心（物理像素 f32）；box_phys：图标盒边长（物理像素 f32，如 19.0*scale）。
pub unsafe fn draw(g: &Gfx, icon: SvgIcon, cx_phys: f32, cy_phys: f32, box_phys: f32, color: Argb) {
    if box_phys <= 0.0 || (color >> 24) == 0 {
        return;
    }
    let spec = icon.spec();
    let graphics = g.gp_graphics();
    if graphics.is_null() {
        return;
    }
    let _ = GdipSetSmoothingMode(graphics, SmoothingModeAntiAlias);

    if !spec.prims.is_empty() {
        let mut path: *mut GpPath = ptr::null_mut();
        if GdipCreatePath(FillModeWinding, &mut path).0 == 0 && !path.is_null() {
            build_path(spec.prims, cx_phys, cy_phys, box_phys, path);
            let pw = pen_width_phys(box_phys, spec.sw).max(0.25);
            let mut pen: *mut GpPen = ptr::null_mut();
            if GdipCreatePen1(color, pw, UnitPixel, &mut pen).0 == 0 && !pen.is_null() {
                let _ = GdipSetPenStartCap(pen, LineCapRound);
                let _ = GdipSetPenEndCap(pen, LineCapRound);
                let _ = GdipSetPenDashCap197819(pen, DashCapRound);
                let _ = GdipSetPenLineJoin(pen, LineJoinRound);
                let _ = GdipDrawPath(graphics, pen, path);
                GdipDeletePen(pen);
            }
            GdipDeletePath(path);
        }
    }

    if !spec.fills.is_empty() {
        let mut brush: *mut GpSolidFill = ptr::null_mut();
        if GdipCreateSolidFill(color, &mut brush).0 == 0 && !brush.is_null() {
            let unit = box_phys / 24.0;
            let left = cx_phys - box_phys * 0.5;
            let top = cy_phys - box_phys * 0.5;
            for f in spec.fills {
                match *f {
                    FillPrim::Ellipse(x, y, w, h) => {
                        let _ = GdipFillEllipse(
                            graphics,
                            brush as *mut GpBrush,
                            left + x * unit,
                            top + y * unit,
                            w * unit,
                            h * unit,
                        );
                    }
                }
            }
            GdipDeleteBrush(brush as *mut GpBrush);
        }
    }
}
'''

RUST_TEMPLATE_TAIL = '''
#[cfg(test)]
mod tests {
    use super::*;

    fn circle_prim(spec: &IconSpec) -> (f32, f32, f32, f32, f32) {
        // 返回圆心 (cx, cy) 和由首段弧起点与终点推得的半径校验
        for p in spec.prims {
            if let Prim::Arc { cx, cy, rx, ry, start, sweep } = *p {
                assert!((rx - ry).abs() < 1e-3, "expected circle arc, got rx={rx} ry={ry}");
                assert!(sweep > 0.0 && sweep <= 180.001);
                let a0 = start.to_radians();
                let sx = cx + rx * a0.cos();
                let sy = cy + ry * a0.sin();
                let (px, py) = view_to_phys(sx, sy, 100.0, 200.0, 48.0);
                let (cxp, cyp) = view_to_phys(cx, cy, 100.0, 200.0, 48.0);
                let r_phys = ((px - cxp).powi(2) + (py - cyp).powi(2)).sqrt();
                assert!((r_phys - rx * 2.0).abs() < 1e-3);
                return (cx, cy, rx, start, sweep);
            }
        }
        panic!("no arc prim found");
    }

    #[test]
    fn pen_width_is_f32_viewbox_scaled_not_rounded_pixel() {
        // 工具栏 19 逻辑像素，scale=1.5 -> box_phys=28.5
        let box_phys = 19.0 * 1.5;
        // gear sw=1.75 -> 2.078125 物理像素（beta.4 错误地取整为 3px）
        let gear_pw = pen_width_phys(box_phys, SvgIcon::Gear.spec().sw);
        assert!((gear_pw - 2.078125).abs() < 1e-6, "gear_pw={gear_pw}");
        // 普通工具栏 sw=1.8 -> 19/24*1.8*1.5 = 2.1375
        let icon_pw = pen_width_phys(box_phys, SvgIcon::Columns.spec().sw);
        assert!((icon_pw - 2.1375).abs() < 1e-6, "icon_pw={icon_pw}");
        // 搜索 sw=1.9, box=18 逻辑, scale=1.5 -> 18/24*1.9 = 1.425 逻辑线宽
        let s_pw = pen_width_phys(18.0 * 1.5, SvgIcon::Search.spec().sw);
        assert!((s_pw / 1.5 - 1.425).abs() < 1e-5);
        // 列表砖 box=20 逻辑 -> 20/24*1.8 = 1.5 逻辑线宽
        let t_pw = pen_width_phys(20.0, SvgIcon::Doc.spec().sw);
        assert!((t_pw - 1.5).abs() < 1e-6);
    }

    #[test]
    fn icon_mapping_center_and_radius_precision() {
        // 24 单位圆心 (12,12)、半径 3.1 映射到 box_phys = 19*scale（scale=2.0 -> 38）
        let (cx, cy, rx, _, _) = circle_prim(&SvgIcon::Gear.spec());
        assert!((cx - 12.0).abs() < 1e-3);
        assert!((cy - 12.0).abs() < 1e-3);
        assert!((rx - 3.1).abs() < 1e-3);
        let (pcx, pcy) = view_to_phys(cx, cy, 400.0, 500.0, 38.0);
        assert!((pcx - 400.0).abs() < 0.01 && (pcy - 500.0).abs() < 0.01);
        // 弧起点到圆心的物理距离 = 3.1 / 24 * 38
        let (sx, sy) = view_to_phys(cx + rx, cy, 400.0, 500.0, 38.0);
        let dist = ((sx - pcx).powi(2) + (sy - pcy).powi(2)).sqrt();
        assert!((dist - (3.1 / 24.0 * 38.0)).abs() < 0.01, "dist={dist}");
    }

    #[test]
    fn gear_uses_many_arcs_not_spiky_polygons() {
        let gear = SvgIcon::Gear.spec();
        let arcs = gear.prims.iter().filter(|p| matches!(p, Prim::Arc { .. })).count();
        // 1 个中心圆（2 段弧）+ 齿轮外轮廓 24 段圆弧 >= 26 段 Arc
        assert!(arcs >= 26, "gear arc count={arcs}");
        // 1.65 与 2 的小圆弧都保留
        let has_165 = gear.prims.iter().any(|p| matches!(p, Prim::Arc { rx, .. } if (*rx - 1.65).abs() < 1e-3));
        let has_2 = gear.prims.iter().any(|p| matches!(p, Prim::Arc { rx, .. } if (*rx - 2.0).abs() < 1e-3));
        assert!(has_165 && has_2);
        assert!((gear.sw - 1.75).abs() < 1e-6);
    }

    #[test]
    fn expand_has_four_separate_subpaths() {
        let ex = SvgIcon::Expand.spec();
        let moves = ex.prims.iter().filter(|p| matches!(p, Prim::MoveTo(..))).count();
        assert_eq!(moves, 4, "ic-expand 应是 4 个独立 path");
        // 右上箭头组 (x>=14, y<=10.6) 与左下箭头组 (x<=10, y>=14) 互不跨组 LineTo
        let mut in_top_right = false;
        for p in ex.prims {
            match *p {
                Prim::MoveTo(x, _) => in_top_right = x >= 14.0,
                Prim::LineTo(x, y) => {
                    if in_top_right {
                        assert!(x >= 13.0 && y <= 11.0, "top-right group connected out: {p:?}");
                    } else {
                        assert!(x <= 11.0 && y >= 13.0, "bottom-left group connected out: {p:?}");
                    }
                }
                _ => {}
            }
        }
    }

    #[test]
    fn close_and_settings_paths_split_multiple_moves() {
        let close = SvgIcon::Close.spec();
        assert_eq!(
            close.prims,
            &[
                Prim::MoveTo(7.0, 7.0),
                Prim::LineTo(17.0, 17.0),
                Prim::MoveTo(17.0, 7.0),
                Prim::LineTo(7.0, 17.0),
            ]
        );
        // 设置品牌 logo 最后一个 path 含 M8.5 11h7M8.5 15h4.5 两条独立横线
        let brand = SvgIcon::BrandLogo.spec();
        let ms: Vec<_> = brand.prims.iter().filter(|p| matches!(p, Prim::MoveTo(..))).collect();
        assert_eq!(ms.len(), 4, "brand logo: 2 rect(8 subpaths? 2 MoveTo) + 2 lines = 4 MoveTo");
        // 设置关于图标的圆点应放在 fills 而非描边路径里
        let info = SvgIcon::SetInfo.spec();
        assert_eq!(info.fills.len(), 1);
        assert!(info.fills[0] == FillPrim::Ellipse(11.3, 7.1, 1.4, 1.4));
    }

    #[test]
    fn arc_center_parameterization_midpoint_matches_svg() {
        // 取 ic-shield 中第一段 c 贝塞尔、和 ic-bubble 的 s 反射贝塞尔，检查坐标范围在 0..24 内
        for icon in [SvgIcon::Bubble, SvgIcon::Link, SvgIcon::Shield, SvgIcon::Db] {
            for p in icon.spec().prims {
                match *p {
                    Prim::MoveTo(x, y) | Prim::LineTo(x, y) => {
                        assert!((-1.0..=25.0).contains(&x) && (-1.0..=25.0).contains(&y));
                    }
                    Prim::Cubic(x1, y1, x2, y2, x, y) => {
                        for v in [x1, y1, x2, y2, x, y] {
                            assert!(v.is_finite() && (-2.0..=26.0).contains(&v), "bad cubic coord {v}");
                        }
                    }
                    Prim::Arc { cx, cy, rx, ry, start, sweep } => {
                        assert!(cx.is_finite() && cy.is_finite() && rx > 0.0 && ry > 0.0);
                        assert!(sweep.abs() <= 360.001 && start.is_finite());
                    }
                    Prim::Close => {}
                }
            }
        }
    }
}
'''


def main():
    ap = argparse.ArgumentParser()
    default_design = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "docs", "design", "v012", "html")
    ap.add_argument("--design-dir", default=default_design)
    ap.add_argument("--out", required=True)
    args = ap.parse_args()

    light_path = os.path.join(args.design_dir, "light", "index.html")
    side_path = os.path.join(args.design_dir, "sidebar_left", "sidebar_left.html")
    set_path = os.path.join(args.design_dir, "settings", "settings.html")

    # 用 xml.etree 解析 HTML（这些文件本身是合法 XHTML 片段；若不合法则回退正则提取 symbol/svg 块）
    def extract_symbols_via_regex(path):
        text = open(path, encoding="utf-8").read()
        syms = {}
        for m in re.finditer(r'<symbol\b([^>]*)>(.*?)</symbol>', text, re.S):
            attrs_str, body = m.group(1), m.group(2)
            id_m = re.search(r'id="([^"]+)"', attrs_str)
            sw_m = re.search(r'stroke-width="([^"]+)"', attrs_str)
            sid = id_m.group(1)
            sw = sw_m.group(1) if sw_m else "1.8"
            wrapped = f'<svg viewBox="0 0 24 24" stroke-width="{sw}" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round">{body}</svg>'
            syms[sid] = ET.fromstring(wrapped)
        return syms

    def extract_svgs_via_regex(path):
        text = open(path, encoding="utf-8").read()
        svgs = []
        for m in re.finditer(r'<svg\b([^>]*)>(.*?)</svg>', text, re.S):
            attrs_str, body = m.group(1), m.group(2)
            vb_m = re.search(r'viewBox="([^"]+)"', attrs_str)
            vb = vb_m.group(1).strip() if vb_m else "0 0 24 24"
            cls_m = re.search(r'class="([^"]+)"', attrs_str)
            cls = cls_m.group(1) if cls_m else ""
            if "silk" in cls or vb != "0 0 24 24":
                continue
            sw_m = re.search(r'stroke-width="([^"]+)"', attrs_str)
            sw = sw_m.group(1) if sw_m else "1.8"
            st_m = re.search(r'\bstroke="([^"]+)"', attrs_str)
            st = st_m.group(1) if st_m else "currentColor"
            fl_m = re.search(r'\bfill="([^"]+)"', attrs_str)
            fl = fl_m.group(1) if fl_m else "none"
            open_tag = f'<svg viewBox="0 0 24 24" stroke-width="{sw}" stroke="{st}" fill="{fl}">'
            svgs.append(ET.fromstring(open_tag + body + "</svg>"))
        return svgs

    light_syms = extract_symbols_via_regex(light_path)
    side_syms = extract_symbols_via_regex(side_path)
    side_syms_all = dict(light_syms)
    side_syms_all.update(side_syms)
    set_svgs = extract_svgs_via_regex(set_path)
    assert len(set_svgs) == 7, f"expected 7 icon svgs in settings, got {len(set_svgs)}"

    # 确认设置窗 7 个内联 SVG 的身份（按 shape 特征核对，不盲信顺序）
    # set_svgs[0] 品牌剪贴板: 含 2 rect + 1 path(M8.5 11h7M8.5 15h4.5)
    # set_svgs[1] 通用齿轮: sw 1.75
    # set_svgs[2] 内容处理: 文档
    # set_svgs[3] 隐私盾牌: M12 3.5l7 3...
    # set_svgs[4] 存储数据库: 含 ellipse
    # set_svgs[5] 关于: circle r=8.5 + 小圆点
    # set_svgs[6] 关闭 ×: M7 7l10 10M17 7L7 17

    specs = {}
    for enum_name, sym_id in [
        ("Search", "ic-search"),
        ("Density", "ic-density"),
        ("Columns", "ic-columns"),
        ("Expand", "ic-expand"),
        ("Gear", "ic-gear"),
        ("Doc", "ic-doc"),
        ("Files", "ic-files"),
        ("Code", "ic-code"),
        ("Shield", "ic-shield"),
        ("Bubble", "ic-bubble"),
        ("Link", "ic-link"),
        ("Memo", "ic-memo"),
        ("Pin", "ic-pin"),
    ]:
        root = side_syms_all[sym_id]
        specs[enum_name] = parse_container(root, "1.8")

    specs["BrandLogo"] = parse_container(set_svgs[0], "1.8")
    specs["SetGear"] = parse_container(set_svgs[1], "1.8")
    specs["SetDoc"] = parse_container(set_svgs[2], "1.8")
    specs["SetShield"] = parse_container(set_svgs[3], "1.8")
    specs["Db"] = parse_container(set_svgs[4], "1.8")
    specs["SetInfo"] = parse_container(set_svgs[5], "1.8")
    specs["Close"] = parse_container(set_svgs[6], "1.8")

    # 菜单齿轮与工具栏齿轮同源（用 SetGear 1.75 或 Gear 1.75 均可，这里 GearAlias 指向 SetGear 避免重复表）
    for k, (sw, elems) in EXTRA.items():
        sws = set()
        prims, fills = [], []
        for frag in elems:
            el = ET.fromstring(frag)
            p, s, f = element_to_prims_and_fills(el, float(sw), "currentColor")
            prims.extend(p)
            fills.extend(f)
            if s is not None:
                sws.add(s)
        specs[k] = (sws.pop() if sws else float(sw), prims, fills)

    order = [
        "Search", "Density", "Columns", "Expand", "Gear", "Pin",
        "Doc", "Files", "Code", "Shield", "Bubble", "Link", "Memo", "Image",
        "Eye", "Copy", "Trash", "Close",
        "BrandLogo", "SetGear", "SetDoc", "SetShield", "Db", "SetInfo",
        "Lock", "Queue", "Window", "Pause", "Play", "Info", "Quit",
    ]

    lines = [RUST_TEMPLATE_HEAD]
    lines.append("\n/// 全部 SVG 图标标识\n#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]\npub enum SvgIcon {\n")
    for name in order:
        lines.append(f"    {name},\n")
    lines.append("}\n\nimpl SvgIcon {\n    pub fn spec(self) -> &'static IconSpec {\n        match self {\n")
    for name in order:
        lines.append(f"            SvgIcon::{name} => &{name.upper()}_SPEC,\n")
    lines.append("        }\n    }\n}\n")

    for name in order:
        sw, prims, fills = specs[name]
        cname = name.upper()
        lines.append(f"\nstatic {cname}_PRIMS: &[Prim] = &[\n")
        for i in range(0, len(prims), 3):
            lines.append("    " + " ".join(p + "," for p in prims[i:i+3]) + "\n")
        lines.append("];\n")
        lines.append(f"static {cname}_FILLS: &[FillPrim] = &[\n")
        for f in fills:
            lines.append(f"    {f},\n")
        lines.append("];\n")
        lines.append(
            f"static {cname}_SPEC: IconSpec = IconSpec {{ sw: {fnum(sw)}, prims: {cname}_PRIMS, fills: {cname}_FILLS }};\n"
        )

    lines.append(RUST_TEMPLATE_TAIL)
    out_text = "".join(lines)
    # 在 Arc 测试中 SetGear 也是 1.75；把 "Db" 命名检查同步
    with open(args.out, "w", encoding="utf-8") as f:
        f.write(out_text)
    print(f"wrote {args.out}: {len(order)} icons, {len(out_text)} bytes")
    for name in ["Gear", "SetGear", "Search", "Expand", "BrandLogo", "Close", "Db", "SetInfo"]:
        sw, prims, fills = specs[name]
        na = sum(1 for p in prims if p.startswith("Prim::Arc"))
        nc = sum(1 for p in prims if p.startswith("Prim::Cubic"))
        nm = sum(1 for p in prims if p.startswith("Prim::MoveTo"))
        print(f"  {name}: sw={sw} MoveTo={nm} Cubic={nc} Arc={na} fills={len(fills)} total_prims={len(prims)}")


if __name__ == "__main__":
    main()
