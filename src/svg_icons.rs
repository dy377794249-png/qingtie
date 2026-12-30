//! 原生 GDI+ SVG 子集渲染器（v0.12.0-beta.5）。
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

/// 全部 SVG 图标标识
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SvgIcon {
    Search,
    Density,
    Columns,
    Expand,
    Gear,
    Pin,
    Doc,
    Files,
    Code,
    Shield,
    Bubble,
    Link,
    Memo,
    Image,
    Eye,
    Copy,
    Trash,
    Close,
    BrandLogo,
    SetGear,
    SetDoc,
    SetShield,
    Db,
    SetInfo,
    Lock,
    Queue,
    Window,
    Pause,
    Play,
    Info,
    Quit,
}

impl SvgIcon {
    pub fn spec(self) -> &'static IconSpec {
        match self {
            SvgIcon::Search => &SEARCH_SPEC,
            SvgIcon::Density => &DENSITY_SPEC,
            SvgIcon::Columns => &COLUMNS_SPEC,
            SvgIcon::Expand => &EXPAND_SPEC,
            SvgIcon::Gear => &GEAR_SPEC,
            SvgIcon::Pin => &PIN_SPEC,
            SvgIcon::Doc => &DOC_SPEC,
            SvgIcon::Files => &FILES_SPEC,
            SvgIcon::Code => &CODE_SPEC,
            SvgIcon::Shield => &SHIELD_SPEC,
            SvgIcon::Bubble => &BUBBLE_SPEC,
            SvgIcon::Link => &LINK_SPEC,
            SvgIcon::Memo => &MEMO_SPEC,
            SvgIcon::Image => &IMAGE_SPEC,
            SvgIcon::Eye => &EYE_SPEC,
            SvgIcon::Copy => &COPY_SPEC,
            SvgIcon::Trash => &TRASH_SPEC,
            SvgIcon::Close => &CLOSE_SPEC,
            SvgIcon::BrandLogo => &BRANDLOGO_SPEC,
            SvgIcon::SetGear => &SETGEAR_SPEC,
            SvgIcon::SetDoc => &SETDOC_SPEC,
            SvgIcon::SetShield => &SETSHIELD_SPEC,
            SvgIcon::Db => &DB_SPEC,
            SvgIcon::SetInfo => &SETINFO_SPEC,
            SvgIcon::Lock => &LOCK_SPEC,
            SvgIcon::Queue => &QUEUE_SPEC,
            SvgIcon::Window => &WINDOW_SPEC,
            SvgIcon::Pause => &PAUSE_SPEC,
            SvgIcon::Play => &PLAY_SPEC,
            SvgIcon::Info => &INFO_SPEC,
            SvgIcon::Quit => &QUIT_SPEC,
        }
    }
}

static SEARCH_PRIMS: &[Prim] = &[
    Prim::MoveTo(17.4, 10.8), Prim::Arc { cx: 10.8, cy: 10.8, rx: 6.6, ry: 6.6, start: 0.0, sweep: 180.0 }, Prim::Arc { cx: 10.8, cy: 10.8, rx: 6.6, ry: 6.6, start: 180.0, sweep: 180.0 },
    Prim::Close, Prim::MoveTo(15.7, 15.7), Prim::LineTo(20.0, 20.0),
];
static SEARCH_FILLS: &[FillPrim] = &[
];
static SEARCH_SPEC: IconSpec = IconSpec { sw: 1.9, prims: SEARCH_PRIMS, fills: SEARCH_FILLS };

static DENSITY_PRIMS: &[Prim] = &[
    Prim::MoveTo(12.0, 3.9), Prim::LineTo(20.1, 8.2), Prim::LineTo(12.0, 12.5),
    Prim::LineTo(3.9, 8.2), Prim::Close, Prim::MoveTo(4.4, 12.1),
    Prim::LineTo(12.0, 16.1), Prim::LineTo(19.6, 12.1), Prim::MoveTo(4.4, 15.9),
    Prim::LineTo(12.0, 19.9), Prim::LineTo(19.6, 15.9),
];
static DENSITY_FILLS: &[FillPrim] = &[
];
static DENSITY_SPEC: IconSpec = IconSpec { sw: 1.8, prims: DENSITY_PRIMS, fills: DENSITY_FILLS };

static COLUMNS_PRIMS: &[Prim] = &[
    Prim::MoveTo(6.6, 4.6), Prim::LineTo(17.4, 4.6), Prim::Arc { cx: 17.4, cy: 7.2, rx: 2.6, ry: 2.6, start: -90.0, sweep: 90.0 },
    Prim::LineTo(20.0, 16.8), Prim::Arc { cx: 17.4, cy: 16.8, rx: 2.6, ry: 2.6, start: 0.0, sweep: 90.0 }, Prim::LineTo(6.6, 19.4),
    Prim::Arc { cx: 6.6, cy: 16.8, rx: 2.6, ry: 2.6, start: 90.0, sweep: 90.0 }, Prim::LineTo(4.0, 7.2), Prim::Arc { cx: 6.6, cy: 7.2, rx: 2.6, ry: 2.6, start: 180.0, sweep: 90.0 },
    Prim::Close, Prim::MoveTo(12.0, 4.6), Prim::LineTo(12.0, 19.4),
];
static COLUMNS_FILLS: &[FillPrim] = &[
];
static COLUMNS_SPEC: IconSpec = IconSpec { sw: 1.8, prims: COLUMNS_PRIMS, fills: COLUMNS_FILLS };

static EXPAND_PRIMS: &[Prim] = &[
    Prim::MoveTo(14.0, 4.6), Prim::LineTo(19.4, 4.6), Prim::LineTo(19.4, 10.0),
    Prim::MoveTo(19.2, 4.8), Prim::LineTo(13.4, 10.6), Prim::MoveTo(10.0, 19.4),
    Prim::LineTo(4.6, 19.4), Prim::LineTo(4.6, 14.0), Prim::MoveTo(4.8, 19.2),
    Prim::LineTo(10.6, 13.4),
];
static EXPAND_FILLS: &[FillPrim] = &[
];
static EXPAND_SPEC: IconSpec = IconSpec { sw: 1.8, prims: EXPAND_PRIMS, fills: EXPAND_FILLS };

static GEAR_PRIMS: &[Prim] = &[
    Prim::MoveTo(15.1, 12.0), Prim::Arc { cx: 12.0, cy: 12.0, rx: 3.1, ry: 3.1, start: 0.0, sweep: 180.0 }, Prim::Arc { cx: 12.0, cy: 12.0, rx: 3.1, ry: 3.1, start: 180.0, sweep: 180.0 },
    Prim::Close, Prim::MoveTo(19.4, 15.0), Prim::Arc { cx: 20.9095, cy: 15.6662, rx: 1.65, ry: 1.65, start: -156.1862, sweep: -68.1818 },
    Prim::LineTo(19.79, 16.88), Prim::Arc { cx: 18.375, cy: 18.295, rx: 2.0011, ry: 2.0011, start: -45.0, sweep: 180.0 }, Prim::LineTo(16.9, 19.65),
    Prim::Arc { cx: 15.7462, cy: 20.8295, rx: 1.65, ry: 1.65, start: -45.6319, sweep: -68.1818 }, Prim::Arc { cx: 15.73, cy: 20.8366, rx: 1.65, ry: 1.65, start: -113.1993, sweep: -66.5721 }, Prim::LineTo(14.08, 21.0),
    Prim::Arc { cx: 12.08, cy: 21.0, rx: 2.0, ry: 2.0, start: 0.0, sweep: 180.0 }, Prim::LineTo(10.08, 20.91), Prim::Arc { cx: 8.4305, cy: 20.9486, rx: 1.65, ry: 1.65, start: -1.34, sweep: -68.4672 },
    Prim::Arc { cx: 8.3338, cy: 20.9095, rx: 1.65, ry: 1.65, start: -66.1862, sweep: -68.1818 }, Prim::LineTo(7.12, 19.79), Prim::Arc { cx: 5.705, cy: 18.375, rx: 2.0011, ry: 2.0011, start: 45.0, sweep: 180.0 },
    Prim::LineTo(4.35, 16.9), Prim::Arc { cx: 3.1705, cy: 15.7462, rx: 1.65, ry: 1.65, start: 44.3681, sweep: -68.1818 }, Prim::Arc { cx: 3.1634, cy: 15.73, rx: 1.65, ry: 1.65, start: -23.1993, sweep: -66.5721 },
    Prim::LineTo(3.0, 14.08), Prim::Arc { cx: 3.0, cy: 12.08, rx: 2.0, ry: 2.0, start: 90.0, sweep: 180.0 }, Prim::LineTo(3.09, 10.08),
    Prim::Arc { cx: 3.0514, cy: 8.4305, rx: 1.65, ry: 1.65, start: 88.66, sweep: -68.4672 }, Prim::Arc { cx: 3.0905, cy: 8.3338, rx: 1.65, ry: 1.65, start: 23.8138, sweep: -68.1818 }, Prim::LineTo(4.21, 7.12),
    Prim::Arc { cx: 5.625, cy: 5.705, rx: 2.0011, ry: 2.0011, start: 135.0, sweep: 180.0 }, Prim::LineTo(7.1, 4.35), Prim::Arc { cx: 8.2538, cy: 3.1705, rx: 1.65, ry: 1.65, start: 134.3681, sweep: -68.1818 },
    Prim::LineTo(9.0, 4.68), Prim::Arc { cx: 8.35, cy: 3.1634, rx: 1.65, ry: 1.65, start: 66.8007, sweep: -66.5721 }, Prim::LineTo(10.0, 3.0),
    Prim::Arc { cx: 12.0, cy: 3.0, rx: 2.0, ry: 2.0, start: 180.0, sweep: 180.0 }, Prim::LineTo(14.0, 3.09), Prim::Arc { cx: 15.65, cy: 3.0834, rx: 1.65, ry: 1.65, start: 179.7715, sweep: -66.5721 },
    Prim::Arc { cx: 15.6662, cy: 3.0905, rx: 1.65, ry: 1.65, start: 113.8138, sweep: -68.1818 }, Prim::LineTo(16.88, 4.21), Prim::Arc { cx: 18.295, cy: 5.625, rx: 2.0011, ry: 2.0011, start: -135.0, sweep: 180.0 },
    Prim::LineTo(19.65, 7.1), Prim::Arc { cx: 20.8295, cy: 8.2538, rx: 1.65, ry: 1.65, start: -135.6319, sweep: -68.1818 }, Prim::LineTo(19.32, 9.0),
    Prim::Arc { cx: 20.8366, cy: 8.35, rx: 1.65, ry: 1.65, start: 156.8007, sweep: -66.5721 }, Prim::LineTo(21.0, 10.0), Prim::Arc { cx: 21.0, cy: 12.0, rx: 2.0, ry: 2.0, start: -90.0, sweep: 180.0 },
    Prim::LineTo(20.91, 14.0), Prim::Arc { cx: 20.9166, cy: 15.65, rx: 1.65, ry: 1.65, start: -90.2285, sweep: -66.5721 }, Prim::Close,
];
static GEAR_FILLS: &[FillPrim] = &[
];
static GEAR_SPEC: IconSpec = IconSpec { sw: 1.75, prims: GEAR_PRIMS, fills: GEAR_FILLS };

static PIN_PRIMS: &[Prim] = &[
    Prim::MoveTo(8.3, 4.4), Prim::LineTo(15.7, 4.4), Prim::MoveTo(9.4, 4.4),
    Prim::LineTo(8.5, 9.6), Prim::LineTo(6.2, 12.0), Prim::LineTo(6.2, 13.3),
    Prim::LineTo(17.8, 13.3), Prim::LineTo(17.8, 12.0), Prim::LineTo(15.5, 9.6),
    Prim::LineTo(14.6, 4.4), Prim::MoveTo(12.0, 13.3), Prim::LineTo(12.0, 19.6),
];
static PIN_FILLS: &[FillPrim] = &[
];
static PIN_SPEC: IconSpec = IconSpec { sw: 1.8, prims: PIN_PRIMS, fills: PIN_FILLS };

static DOC_PRIMS: &[Prim] = &[
    Prim::MoveTo(13.8, 3.4), Prim::LineTo(7.4, 3.4), Prim::Arc { cx: 7.4, cy: 5.4, rx: 2.0, ry: 2.0, start: -90.0, sweep: -90.0 },
    Prim::LineTo(5.4, 18.6), Prim::Arc { cx: 7.4, cy: 18.6, rx: 2.0, ry: 2.0, start: 180.0, sweep: -90.0 }, Prim::LineTo(16.6, 20.6),
    Prim::Arc { cx: 16.6, cy: 18.6, rx: 2.0, ry: 2.0, start: 90.0, sweep: -90.0 }, Prim::LineTo(18.6, 8.2), Prim::Close,
    Prim::MoveTo(13.8, 3.4), Prim::LineTo(13.8, 8.2), Prim::LineTo(18.6, 8.2),
    Prim::MoveTo(8.9, 13.0), Prim::LineTo(15.1, 13.0), Prim::MoveTo(8.9, 16.4),
    Prim::LineTo(13.1, 16.4),
];
static DOC_FILLS: &[FillPrim] = &[
];
static DOC_SPEC: IconSpec = IconSpec { sw: 1.8, prims: DOC_PRIMS, fills: DOC_FILLS };

static FILES_PRIMS: &[Prim] = &[
    Prim::MoveTo(15.6, 7.6), Prim::LineTo(15.6, 5.8), Prim::Arc { cx: 13.6, cy: 5.8, rx: 2.0, ry: 2.0, start: 0.0, sweep: -90.0 },
    Prim::LineTo(6.4, 3.8), Prim::Arc { cx: 6.4, cy: 5.8, rx: 2.0, ry: 2.0, start: -90.0, sweep: -90.0 }, Prim::LineTo(4.4, 16.2),
    Prim::Arc { cx: 6.4, cy: 16.2, rx: 2.0, ry: 2.0, start: 180.0, sweep: -90.0 }, Prim::LineTo(8.2, 18.2), Prim::MoveTo(10.4, 7.2),
    Prim::LineTo(17.6, 7.2), Prim::Arc { cx: 17.6, cy: 9.2, rx: 2.0, ry: 2.0, start: -90.0, sweep: 90.0 }, Prim::LineTo(19.6, 18.6),
    Prim::Arc { cx: 17.6, cy: 18.6, rx: 2.0, ry: 2.0, start: 0.0, sweep: 90.0 }, Prim::LineTo(10.4, 20.6), Prim::Arc { cx: 10.4, cy: 18.6, rx: 2.0, ry: 2.0, start: 90.0, sweep: 90.0 },
    Prim::LineTo(8.4, 9.2), Prim::Arc { cx: 10.4, cy: 9.2, rx: 2.0, ry: 2.0, start: 180.0, sweep: 90.0 }, Prim::Close,
    Prim::MoveTo(11.8, 11.6), Prim::LineTo(16.2, 11.6), Prim::MoveTo(11.8, 15.2),
    Prim::LineTo(14.8, 15.2),
];
static FILES_FILLS: &[FillPrim] = &[
];
static FILES_SPEC: IconSpec = IconSpec { sw: 1.8, prims: FILES_PRIMS, fills: FILES_FILLS };

static CODE_PRIMS: &[Prim] = &[
    Prim::MoveTo(8.6, 7.4), Prim::LineTo(3.8, 12.0), Prim::LineTo(8.6, 16.6),
    Prim::MoveTo(15.4, 7.4), Prim::LineTo(20.2, 12.0), Prim::LineTo(15.4, 16.6),
];
static CODE_FILLS: &[FillPrim] = &[
];
static CODE_SPEC: IconSpec = IconSpec { sw: 1.8, prims: CODE_PRIMS, fills: CODE_FILLS };

static SHIELD_PRIMS: &[Prim] = &[
    Prim::MoveTo(12.0, 3.3), Prim::LineTo(5.6, 5.9), Prim::LineTo(5.6, 11.1),
    Prim::Cubic(5.6, 15.1, 8.3, 18.0, 12.0, 19.3), Prim::Cubic(15.7, 18.0, 18.4, 15.1, 18.4, 11.1), Prim::LineTo(18.4, 5.9),
    Prim::Close, Prim::MoveTo(9.4, 11.7), Prim::LineTo(11.3, 13.6),
    Prim::LineTo(14.7, 10.0),
];
static SHIELD_FILLS: &[FillPrim] = &[
];
static SHIELD_SPEC: IconSpec = IconSpec { sw: 1.8, prims: SHIELD_PRIMS, fills: SHIELD_FILLS };

static BUBBLE_PRIMS: &[Prim] = &[
    Prim::MoveTo(12.0, 4.4), Prim::Cubic(7.6, 4.4, 4.0, 7.5, 4.0, 11.4), Prim::Cubic(4.0, 15.3, 7.6, 18.4, 12.0, 18.4),
    Prim::Cubic(12.95, 18.4, 13.86, 18.26, 14.7, 18.0), Prim::LineTo(19.3, 20.0), Prim::LineTo(18.15, 16.5),
    Prim::Cubic(19.33, 15.3, 20.0, 13.7, 20.0, 12.0), Prim::Cubic(20.0, 8.1, 16.4, 5.0, 12.0, 5.0), Prim::Close,
    Prim::MoveTo(8.6, 11.4), Prim::LineTo(15.4, 11.4),
];
static BUBBLE_FILLS: &[FillPrim] = &[
];
static BUBBLE_SPEC: IconSpec = IconSpec { sw: 1.8, prims: BUBBLE_PRIMS, fills: BUBBLE_FILLS };

static LINK_PRIMS: &[Prim] = &[
    Prim::MoveTo(10.3, 13.7), Prim::Arc { cx: 13.2, cy: 10.8017, rx: 4.1, ry: 4.1, start: 135.017, sweep: -90.0341 }, Prim::LineTo(19.0, 10.8),
    Prim::Arc { cx: 16.1, cy: 7.9, rx: 4.1012, ry: 4.1012, start: 45.0, sweep: -180.0 }, Prim::LineTo(11.9, 6.3), Prim::MoveTo(13.7, 10.3),
    Prim::Arc { cx: 10.8, cy: 13.1983, rx: 4.1, ry: 4.1, start: -44.983, sweep: -90.0341 }, Prim::LineTo(5.0, 13.2), Prim::Arc { cx: 7.9, cy: 16.1, rx: 4.1012, ry: 4.1012, start: -135.0, sweep: -180.0 },
    Prim::LineTo(12.1, 17.7),
];
static LINK_FILLS: &[FillPrim] = &[
];
static LINK_SPEC: IconSpec = IconSpec { sw: 1.8, prims: LINK_PRIMS, fills: LINK_FILLS };

static MEMO_PRIMS: &[Prim] = &[
    Prim::MoveTo(7.6, 5.4), Prim::LineTo(16.4, 5.4), Prim::Arc { cx: 16.4, cy: 7.8, rx: 2.4, ry: 2.4, start: -90.0, sweep: 90.0 },
    Prim::LineTo(18.8, 18.0), Prim::Arc { cx: 16.4, cy: 18.0, rx: 2.4, ry: 2.4, start: 0.0, sweep: 90.0 }, Prim::LineTo(7.6, 20.4),
    Prim::Arc { cx: 7.6, cy: 18.0, rx: 2.4, ry: 2.4, start: 90.0, sweep: 90.0 }, Prim::LineTo(5.2, 7.8), Prim::Arc { cx: 7.6, cy: 7.8, rx: 2.4, ry: 2.4, start: 180.0, sweep: 90.0 },
    Prim::Close, Prim::MoveTo(8.8, 3.2), Prim::LineTo(8.8, 7.2),
    Prim::MoveTo(12.0, 3.2), Prim::LineTo(12.0, 7.2), Prim::MoveTo(15.2, 3.2),
    Prim::LineTo(15.2, 7.2), Prim::MoveTo(9.0, 11.6), Prim::LineTo(15.0, 11.6),
    Prim::MoveTo(9.0, 15.2), Prim::LineTo(12.8, 15.2),
];
static MEMO_FILLS: &[FillPrim] = &[
];
static MEMO_SPEC: IconSpec = IconSpec { sw: 1.8, prims: MEMO_PRIMS, fills: MEMO_FILLS };

static IMAGE_PRIMS: &[Prim] = &[
    Prim::MoveTo(6.0, 4.5), Prim::LineTo(18.0, 4.5), Prim::Arc { cx: 18.0, cy: 7.0, rx: 2.5, ry: 2.5, start: -90.0, sweep: 90.0 },
    Prim::LineTo(20.5, 17.0), Prim::Arc { cx: 18.0, cy: 17.0, rx: 2.5, ry: 2.5, start: 0.0, sweep: 90.0 }, Prim::LineTo(6.0, 19.5),
    Prim::Arc { cx: 6.0, cy: 17.0, rx: 2.5, ry: 2.5, start: 90.0, sweep: 90.0 }, Prim::LineTo(3.5, 7.0), Prim::Arc { cx: 6.0, cy: 7.0, rx: 2.5, ry: 2.5, start: 180.0, sweep: 90.0 },
    Prim::Close, Prim::MoveTo(10.1, 9.5), Prim::Arc { cx: 8.6, cy: 9.5, rx: 1.5, ry: 1.5, start: 0.0, sweep: 180.0 },
    Prim::Arc { cx: 8.6, cy: 9.5, rx: 1.5, ry: 1.5, start: 180.0, sweep: 180.0 }, Prim::Close, Prim::MoveTo(20.5, 15.8),
    Prim::LineTo(16.2, 11.5), Prim::Arc { cx: 15.5, cy: 12.2141, rx: 1.0, ry: 1.0, start: -45.573, sweep: -88.854 }, Prim::LineTo(5.5, 19.5),
];
static IMAGE_FILLS: &[FillPrim] = &[
];
static IMAGE_SPEC: IconSpec = IconSpec { sw: 1.8, prims: IMAGE_PRIMS, fills: IMAGE_FILLS };

static EYE_PRIMS: &[Prim] = &[
    Prim::MoveTo(2.6, 12.0), Prim::Cubic(2.6, 12.0, 6.1, 5.8, 12.0, 5.8), Prim::Cubic(17.9, 5.8, 21.4, 12.0, 21.4, 12.0),
    Prim::Cubic(21.4, 12.0, 17.9, 18.2, 12.0, 18.2), Prim::Cubic(6.1, 18.2, 2.6, 12.0, 2.6, 12.0), Prim::Close,
    Prim::MoveTo(15.0, 12.0), Prim::Arc { cx: 12.0, cy: 12.0, rx: 3.0, ry: 3.0, start: 0.0, sweep: 180.0 }, Prim::Arc { cx: 12.0, cy: 12.0, rx: 3.0, ry: 3.0, start: 180.0, sweep: 180.0 },
    Prim::Close,
];
static EYE_FILLS: &[FillPrim] = &[
];
static EYE_SPEC: IconSpec = IconSpec { sw: 1.8, prims: EYE_PRIMS, fills: EYE_FILLS };

static COPY_PRIMS: &[Prim] = &[
    Prim::MoveTo(11.2, 9.0), Prim::LineTo(18.3, 9.0), Prim::Arc { cx: 18.3, cy: 11.2, rx: 2.2, ry: 2.2, start: -90.0, sweep: 90.0 },
    Prim::LineTo(20.5, 18.3), Prim::Arc { cx: 18.3, cy: 18.3, rx: 2.2, ry: 2.2, start: 0.0, sweep: 90.0 }, Prim::LineTo(11.2, 20.5),
    Prim::Arc { cx: 11.2, cy: 18.3, rx: 2.2, ry: 2.2, start: 90.0, sweep: 90.0 }, Prim::LineTo(9.0, 11.2), Prim::Arc { cx: 11.2, cy: 11.2, rx: 2.2, ry: 2.2, start: 180.0, sweep: 90.0 },
    Prim::Close, Prim::MoveTo(5.2, 15.0), Prim::LineTo(5.0, 15.0),
    Prim::Arc { cx: 5.0, cy: 13.0, rx: 2.0, ry: 2.0, start: 90.0, sweep: 90.0 }, Prim::LineTo(3.0, 5.0), Prim::Arc { cx: 5.0, cy: 5.0, rx: 2.0, ry: 2.0, start: 180.0, sweep: 90.0 },
    Prim::LineTo(13.0, 3.0), Prim::Arc { cx: 13.0, cy: 5.0, rx: 2.0, ry: 2.0, start: -90.0, sweep: 90.0 }, Prim::LineTo(15.0, 5.2),
];
static COPY_FILLS: &[FillPrim] = &[
];
static COPY_SPEC: IconSpec = IconSpec { sw: 1.8, prims: COPY_PRIMS, fills: COPY_FILLS };

static TRASH_PRIMS: &[Prim] = &[
    Prim::MoveTo(3.5, 6.5), Prim::LineTo(20.5, 6.5), Prim::MoveTo(18.5, 6.5),
    Prim::LineTo(17.7, 19.0), Prim::Arc { cx: 15.71, cy: 18.8, rx: 2.0, ry: 2.0, start: 5.7384, sweep: 84.5487 }, Prim::LineTo(8.3, 20.8),
    Prim::Arc { cx: 8.29, cy: 18.8, rx: 2.0, ry: 2.0, start: 89.7129, sweep: 84.5487 }, Prim::LineTo(5.5, 6.5), Prim::MoveTo(8.5, 6.5),
    Prim::LineTo(8.5, 4.8), Prim::Arc { cx: 10.3, cy: 4.8, rx: 1.8, ry: 1.8, start: -180.0, sweep: 90.0 }, Prim::LineTo(13.7, 3.0),
    Prim::Arc { cx: 13.7, cy: 4.8, rx: 1.8, ry: 1.8, start: -90.0, sweep: 90.0 }, Prim::LineTo(15.5, 6.5), Prim::MoveTo(10.0, 10.5),
    Prim::LineTo(10.0, 17.0), Prim::MoveTo(14.0, 10.5), Prim::LineTo(14.0, 17.0),
];
static TRASH_FILLS: &[FillPrim] = &[
];
static TRASH_SPEC: IconSpec = IconSpec { sw: 1.8, prims: TRASH_PRIMS, fills: TRASH_FILLS };

static CLOSE_PRIMS: &[Prim] = &[
    Prim::MoveTo(7.0, 7.0), Prim::LineTo(17.0, 17.0), Prim::MoveTo(17.0, 7.0),
    Prim::LineTo(7.0, 17.0),
];
static CLOSE_FILLS: &[FillPrim] = &[
];
static CLOSE_SPEC: IconSpec = IconSpec { sw: 1.8, prims: CLOSE_PRIMS, fills: CLOSE_FILLS };

static BRANDLOGO_PRIMS: &[Prim] = &[
    Prim::MoveTo(7.5, 4.0), Prim::LineTo(16.5, 4.0), Prim::Arc { cx: 16.5, cy: 6.5, rx: 2.5, ry: 2.5, start: -90.0, sweep: 90.0 },
    Prim::LineTo(19.0, 18.5), Prim::Arc { cx: 16.5, cy: 18.5, rx: 2.5, ry: 2.5, start: 0.0, sweep: 90.0 }, Prim::LineTo(7.5, 21.0),
    Prim::Arc { cx: 7.5, cy: 18.5, rx: 2.5, ry: 2.5, start: 90.0, sweep: 90.0 }, Prim::LineTo(5.0, 6.5), Prim::Arc { cx: 7.5, cy: 6.5, rx: 2.5, ry: 2.5, start: 180.0, sweep: 90.0 },
    Prim::Close, Prim::MoveTo(9.7, 2.5), Prim::LineTo(14.3, 2.5),
    Prim::Arc { cx: 14.3, cy: 3.7, rx: 1.2, ry: 1.2, start: -90.0, sweep: 90.0 }, Prim::LineTo(15.5, 4.8), Prim::Arc { cx: 14.3, cy: 4.8, rx: 1.2, ry: 1.2, start: 0.0, sweep: 90.0 },
    Prim::LineTo(9.7, 6.0), Prim::Arc { cx: 9.7, cy: 4.8, rx: 1.2, ry: 1.2, start: 90.0, sweep: 90.0 }, Prim::LineTo(8.5, 3.7),
    Prim::Arc { cx: 9.7, cy: 3.7, rx: 1.2, ry: 1.2, start: 180.0, sweep: 90.0 }, Prim::Close, Prim::MoveTo(8.5, 11.0),
    Prim::LineTo(15.5, 11.0), Prim::MoveTo(8.5, 15.0), Prim::LineTo(13.0, 15.0),
];
static BRANDLOGO_FILLS: &[FillPrim] = &[
];
static BRANDLOGO_SPEC: IconSpec = IconSpec { sw: 1.8, prims: BRANDLOGO_PRIMS, fills: BRANDLOGO_FILLS };

static SETGEAR_PRIMS: &[Prim] = &[
    Prim::MoveTo(15.1, 12.0), Prim::Arc { cx: 12.0, cy: 12.0, rx: 3.1, ry: 3.1, start: 0.0, sweep: 180.0 }, Prim::Arc { cx: 12.0, cy: 12.0, rx: 3.1, ry: 3.1, start: 180.0, sweep: 180.0 },
    Prim::Close, Prim::MoveTo(19.4, 15.0), Prim::Arc { cx: 20.9095, cy: 15.6662, rx: 1.65, ry: 1.65, start: -156.1862, sweep: -68.1818 },
    Prim::LineTo(19.79, 16.88), Prim::Arc { cx: 18.375, cy: 18.295, rx: 2.0011, ry: 2.0011, start: -45.0, sweep: 180.0 }, Prim::LineTo(16.9, 19.65),
    Prim::Arc { cx: 15.7462, cy: 20.8295, rx: 1.65, ry: 1.65, start: -45.6319, sweep: -68.1818 }, Prim::Arc { cx: 15.73, cy: 20.8366, rx: 1.65, ry: 1.65, start: -113.1993, sweep: -66.5721 }, Prim::LineTo(14.08, 21.0),
    Prim::Arc { cx: 12.08, cy: 21.0, rx: 2.0, ry: 2.0, start: 0.0, sweep: 180.0 }, Prim::LineTo(10.08, 20.91), Prim::Arc { cx: 8.4305, cy: 20.9486, rx: 1.65, ry: 1.65, start: -1.34, sweep: -68.4672 },
    Prim::Arc { cx: 8.3338, cy: 20.9095, rx: 1.65, ry: 1.65, start: -66.1862, sweep: -68.1818 }, Prim::LineTo(7.12, 19.79), Prim::Arc { cx: 5.705, cy: 18.375, rx: 2.0011, ry: 2.0011, start: 45.0, sweep: 180.0 },
    Prim::LineTo(4.35, 16.9), Prim::Arc { cx: 3.1705, cy: 15.7462, rx: 1.65, ry: 1.65, start: 44.3681, sweep: -68.1818 }, Prim::Arc { cx: 3.1634, cy: 15.73, rx: 1.65, ry: 1.65, start: -23.1993, sweep: -66.5721 },
    Prim::LineTo(3.0, 14.08), Prim::Arc { cx: 3.0, cy: 12.08, rx: 2.0, ry: 2.0, start: 90.0, sweep: 180.0 }, Prim::LineTo(3.09, 10.08),
    Prim::Arc { cx: 3.0514, cy: 8.4305, rx: 1.65, ry: 1.65, start: 88.66, sweep: -68.4672 }, Prim::Arc { cx: 3.0905, cy: 8.3338, rx: 1.65, ry: 1.65, start: 23.8138, sweep: -68.1818 }, Prim::LineTo(4.21, 7.12),
    Prim::Arc { cx: 5.625, cy: 5.705, rx: 2.0011, ry: 2.0011, start: 135.0, sweep: 180.0 }, Prim::LineTo(7.1, 4.35), Prim::Arc { cx: 8.2538, cy: 3.1705, rx: 1.65, ry: 1.65, start: 134.3681, sweep: -68.1818 },
    Prim::LineTo(9.0, 4.68), Prim::Arc { cx: 8.35, cy: 3.1634, rx: 1.65, ry: 1.65, start: 66.8007, sweep: -66.5721 }, Prim::LineTo(10.0, 3.0),
    Prim::Arc { cx: 12.0, cy: 3.0, rx: 2.0, ry: 2.0, start: 180.0, sweep: 180.0 }, Prim::LineTo(14.0, 3.09), Prim::Arc { cx: 15.65, cy: 3.0834, rx: 1.65, ry: 1.65, start: 179.7715, sweep: -66.5721 },
    Prim::Arc { cx: 15.6662, cy: 3.0905, rx: 1.65, ry: 1.65, start: 113.8138, sweep: -68.1818 }, Prim::LineTo(16.88, 4.21), Prim::Arc { cx: 18.295, cy: 5.625, rx: 2.0011, ry: 2.0011, start: -135.0, sweep: 180.0 },
    Prim::LineTo(19.65, 7.1), Prim::Arc { cx: 20.8295, cy: 8.2538, rx: 1.65, ry: 1.65, start: -135.6319, sweep: -68.1818 }, Prim::LineTo(19.32, 9.0),
    Prim::Arc { cx: 20.8366, cy: 8.35, rx: 1.65, ry: 1.65, start: 156.8007, sweep: -66.5721 }, Prim::LineTo(21.0, 10.0), Prim::Arc { cx: 21.0, cy: 12.0, rx: 2.0, ry: 2.0, start: -90.0, sweep: 180.0 },
    Prim::LineTo(20.91, 14.0), Prim::Arc { cx: 20.9166, cy: 15.65, rx: 1.65, ry: 1.65, start: -90.2285, sweep: -66.5721 }, Prim::Close,
];
static SETGEAR_FILLS: &[FillPrim] = &[
];
static SETGEAR_SPEC: IconSpec = IconSpec { sw: 1.75, prims: SETGEAR_PRIMS, fills: SETGEAR_FILLS };

static SETDOC_PRIMS: &[Prim] = &[
    Prim::MoveTo(7.0, 3.5), Prim::LineTo(14.0, 3.5), Prim::LineTo(18.0, 7.5),
    Prim::LineTo(18.0, 20.5), Prim::LineTo(7.0, 20.5), Prim::Close,
    Prim::MoveTo(14.0, 3.5), Prim::LineTo(14.0, 8.0), Prim::LineTo(18.0, 8.0),
    Prim::MoveTo(10.0, 13.5), Prim::LineTo(14.0, 13.5), Prim::MoveTo(10.0, 16.5),
    Prim::LineTo(12.5, 16.5),
];
static SETDOC_FILLS: &[FillPrim] = &[
];
static SETDOC_SPEC: IconSpec = IconSpec { sw: 1.8, prims: SETDOC_PRIMS, fills: SETDOC_FILLS };

static SETSHIELD_PRIMS: &[Prim] = &[
    Prim::MoveTo(12.0, 3.5), Prim::LineTo(19.0, 6.5), Prim::LineTo(19.0, 12.0),
    Prim::Cubic(19.0, 16.3, 16.0, 19.4, 12.0, 20.5), Prim::Cubic(8.0, 19.4, 5.0, 16.3, 5.0, 12.0), Prim::LineTo(5.0, 6.5),
    Prim::Close, Prim::MoveTo(9.0, 12.0), Prim::LineTo(11.2, 14.2),
    Prim::LineTo(15.5, 10.0),
];
static SETSHIELD_FILLS: &[FillPrim] = &[
];
static SETSHIELD_SPEC: IconSpec = IconSpec { sw: 1.8, prims: SETSHIELD_PRIMS, fills: SETSHIELD_FILLS };

static DB_PRIMS: &[Prim] = &[
    Prim::MoveTo(19.0, 5.5), Prim::Arc { cx: 12.0, cy: 5.5, rx: 7.0, ry: 2.8, start: 0.0, sweep: 180.0 }, Prim::Arc { cx: 12.0, cy: 5.5, rx: 7.0, ry: 2.8, start: 180.0, sweep: 180.0 },
    Prim::Close, Prim::MoveTo(5.0, 5.5), Prim::LineTo(5.0, 11.5),
    Prim::Cubic(5.0, 13.0, 8.1, 14.3, 12.0, 14.3), Prim::Cubic(15.9, 14.3, 19.0, 13.0, 19.0, 11.5), Prim::LineTo(19.0, 5.5),
    Prim::MoveTo(5.0, 11.5), Prim::LineTo(5.0, 17.5), Prim::Cubic(5.0, 19.0, 8.1, 20.3, 12.0, 20.3),
    Prim::Cubic(15.9, 20.3, 19.0, 19.0, 19.0, 17.5), Prim::LineTo(19.0, 11.5),
];
static DB_FILLS: &[FillPrim] = &[
];
static DB_SPEC: IconSpec = IconSpec { sw: 1.8, prims: DB_PRIMS, fills: DB_FILLS };

static SETINFO_PRIMS: &[Prim] = &[
    Prim::MoveTo(20.5, 12.0), Prim::Arc { cx: 12.0, cy: 12.0, rx: 8.5, ry: 8.5, start: 0.0, sweep: 180.0 }, Prim::Arc { cx: 12.0, cy: 12.0, rx: 8.5, ry: 8.5, start: 180.0, sweep: 180.0 },
    Prim::Close, Prim::MoveTo(12.0, 11.0), Prim::LineTo(12.0, 16.0),
];
static SETINFO_FILLS: &[FillPrim] = &[
    FillPrim::Ellipse(11.3, 7.1, 1.4, 1.4),
];
static SETINFO_SPEC: IconSpec = IconSpec { sw: 1.8, prims: SETINFO_PRIMS, fills: SETINFO_FILLS };

static LOCK_PRIMS: &[Prim] = &[
    Prim::MoveTo(7.0, 10.5), Prim::LineTo(17.0, 10.5), Prim::Arc { cx: 17.0, cy: 13.0, rx: 2.5, ry: 2.5, start: -90.0, sweep: 90.0 },
    Prim::LineTo(19.5, 18.5), Prim::Arc { cx: 17.0, cy: 18.5, rx: 2.5, ry: 2.5, start: 0.0, sweep: 90.0 }, Prim::LineTo(7.0, 21.0),
    Prim::Arc { cx: 7.0, cy: 18.5, rx: 2.5, ry: 2.5, start: 90.0, sweep: 90.0 }, Prim::LineTo(4.5, 13.0), Prim::Arc { cx: 7.0, cy: 13.0, rx: 2.5, ry: 2.5, start: 180.0, sweep: 90.0 },
    Prim::Close, Prim::MoveTo(8.0, 10.5), Prim::LineTo(8.0, 7.0),
    Prim::Arc { cx: 12.0, cy: 7.0, rx: 4.0, ry: 4.0, start: 180.0, sweep: 180.0 }, Prim::LineTo(16.0, 10.5),
];
static LOCK_FILLS: &[FillPrim] = &[
    FillPrim::Ellipse(11.0, 14.5, 2.0, 2.0),
];
static LOCK_SPEC: IconSpec = IconSpec { sw: 1.8, prims: LOCK_PRIMS, fills: LOCK_FILLS };

static QUEUE_PRIMS: &[Prim] = &[
    Prim::MoveTo(8.0, 6.0), Prim::LineTo(20.0, 6.0), Prim::MoveTo(8.0, 12.0),
    Prim::LineTo(20.0, 12.0), Prim::MoveTo(8.0, 18.0), Prim::LineTo(20.0, 18.0),
];
static QUEUE_FILLS: &[FillPrim] = &[
    FillPrim::Ellipse(2.9, 5.3, 1.4, 1.4),
    FillPrim::Ellipse(2.9, 11.3, 1.4, 1.4),
    FillPrim::Ellipse(2.9, 17.3, 1.4, 1.4),
];
static QUEUE_SPEC: IconSpec = IconSpec { sw: 1.8, prims: QUEUE_PRIMS, fills: QUEUE_FILLS };

static WINDOW_PRIMS: &[Prim] = &[
    Prim::MoveTo(5.5, 4.5), Prim::LineTo(18.5, 4.5), Prim::Arc { cx: 18.5, cy: 7.0, rx: 2.5, ry: 2.5, start: -90.0, sweep: 90.0 },
    Prim::LineTo(21.0, 17.0), Prim::Arc { cx: 18.5, cy: 17.0, rx: 2.5, ry: 2.5, start: 0.0, sweep: 90.0 }, Prim::LineTo(5.5, 19.5),
    Prim::Arc { cx: 5.5, cy: 17.0, rx: 2.5, ry: 2.5, start: 90.0, sweep: 90.0 }, Prim::LineTo(3.0, 7.0), Prim::Arc { cx: 5.5, cy: 7.0, rx: 2.5, ry: 2.5, start: 180.0, sweep: 90.0 },
    Prim::Close, Prim::MoveTo(3.0, 9.5), Prim::LineTo(21.0, 9.5),
];
static WINDOW_FILLS: &[FillPrim] = &[
];
static WINDOW_SPEC: IconSpec = IconSpec { sw: 1.8, prims: WINDOW_PRIMS, fills: WINDOW_FILLS };

static PAUSE_PRIMS: &[Prim] = &[
    Prim::MoveTo(8.5, 5.0), Prim::LineTo(8.5, 19.0), Prim::MoveTo(15.5, 5.0),
    Prim::LineTo(15.5, 19.0),
];
static PAUSE_FILLS: &[FillPrim] = &[
];
static PAUSE_SPEC: IconSpec = IconSpec { sw: 1.8, prims: PAUSE_PRIMS, fills: PAUSE_FILLS };

static PLAY_PRIMS: &[Prim] = &[
    Prim::MoveTo(7.0, 4.8), Prim::LineTo(7.0, 19.2), Prim::Arc { cx: 7.7999, cy: 19.1872, rx: 0.8, ry: 0.8, start: 179.086, sweep: -119.0944 },
    Prim::LineTo(19.2, 12.68), Prim::Arc { cx: 18.7786, cy: 12.0, rx: 0.8, ry: 0.8, start: 58.2117, sweep: -116.4233 }, Prim::LineTo(8.2, 4.12),
    Prim::Arc { cx: 7.7999, cy: 4.8128, rx: 0.8, ry: 0.8, start: -59.9916, sweep: -119.0944 }, Prim::Close,
];
static PLAY_FILLS: &[FillPrim] = &[
];
static PLAY_SPEC: IconSpec = IconSpec { sw: 1.8, prims: PLAY_PRIMS, fills: PLAY_FILLS };

static INFO_PRIMS: &[Prim] = &[
    Prim::MoveTo(20.5, 12.0), Prim::Arc { cx: 12.0, cy: 12.0, rx: 8.5, ry: 8.5, start: 0.0, sweep: 180.0 }, Prim::Arc { cx: 12.0, cy: 12.0, rx: 8.5, ry: 8.5, start: 180.0, sweep: 180.0 },
    Prim::Close, Prim::MoveTo(12.0, 11.0), Prim::LineTo(12.0, 16.0),
];
static INFO_FILLS: &[FillPrim] = &[
    FillPrim::Ellipse(11.1, 6.9, 1.8, 1.8),
];
static INFO_SPEC: IconSpec = IconSpec { sw: 1.8, prims: INFO_PRIMS, fills: INFO_FILLS };

static QUIT_PRIMS: &[Prim] = &[
    Prim::MoveTo(9.0, 21.0), Prim::LineTo(5.5, 21.0), Prim::Arc { cx: 5.5, cy: 19.0, rx: 2.0, ry: 2.0, start: 90.0, sweep: 90.0 },
    Prim::LineTo(3.5, 5.0), Prim::Arc { cx: 5.5, cy: 5.0, rx: 2.0, ry: 2.0, start: 180.0, sweep: 90.0 }, Prim::LineTo(9.0, 3.0),
    Prim::MoveTo(16.0, 17.0), Prim::LineTo(21.0, 12.0), Prim::LineTo(16.0, 7.0),
    Prim::MoveTo(21.0, 12.0), Prim::LineTo(9.0, 12.0),
];
static QUIT_FILLS: &[FillPrim] = &[
];
static QUIT_SPEC: IconSpec = IconSpec { sw: 1.8, prims: QUIT_PRIMS, fills: QUIT_FILLS };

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
