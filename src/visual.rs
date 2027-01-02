//! 轻贴 v0.12 视觉基础层
//!
//! 1. `Palette`：Apple / iOS 风格浅色、深色令牌（ARGB），供主面板、设置窗、菜单、
//!    预览窗、规则窗共用，避免各处再手写散落色值。
//! 2. `Gfx`：一层极薄的 GDI+ 抗锯齿绘制封装（圆角矩形、胶囊、圆、渐变、折线图标、
//!    柔和阴影/光晕），专治 GDI `RoundRect` 锯齿与无 alpha 混合的问题。
//!    GDI 文字绘制（`DrawTextW`）与 GDI+ 可以混用：GDI+ 只负责画形状，文字照旧走 GDI。
//!
//! 约定：
//! - 所有几何坐标为物理像素 f32；`Gfx` 绑定到某个 HDC 的生命周期内使用。
//! - 颜色统一用 `Argb = 0xAARRGGBB`；`fade()` 做整体透明度缩放，`mix()` 做插值。
//! - GDI+ 首次使用时懒初始化；`shutdown()` 在进程退出时调用（可选）。

#![allow(dead_code)]

use std::ptr;
use std::sync::atomic::{AtomicUsize, Ordering};

use windows::Win32::Foundation::COLORREF;
use windows::Win32::Graphics::Gdi::HDC;
use windows::Win32::Graphics::GdiPlus::{
    CombineModeIntersect, CombineModeReplace, GdipAddPathArc, GdipAddPathLine, GdipClosePathFigure,
    GdipCreateFromHDC, GdipCreateLineBrush, GdipCreatePath, GdipCreatePen1, GdipCreateSolidFill,
    GdipDeleteBrush, GdipDeleteGraphics, GdipDeletePath, GdipDeletePen, GdipDrawEllipse, GdipDrawLine,
    GdipDrawPath, GdipFillEllipse, GdipFillPath, GdipResetClip, GdipRestoreGraphics, GdipSaveGraphics,
    GdipSetClipPath, GdipSetClipRect, GdipSetPathFillMode,
    GdipSetPenEndCap, GdipSetPenLineJoin, GdipSetPenStartCap, GdipSetPixelOffsetMode,
    GdipSetSmoothingMode, GdiplusShutdown, GdiplusStartup, GdiplusStartupInput, FillModeWinding,
    GpBrush, GpGraphics, GpLineGradient, GpPath, GpPen, GpSolidFill, LineCapRound, LineJoinRound,
    PixelOffsetModeHighQuality, PointF, SmoothingModeAntiAlias, UnitPixel, WrapModeTile,
};

/// 0xAARRGGBB
pub type Argb = u32;

/// 不透明颜色
pub const fn rgb(r: u8, g: u8, b: u8) -> Argb {
    ((r as u32) << 16) | ((g as u32) << 8) | (b as u32) | 0xFF00_0000
}

/// 带透明度颜色（a: 0..=255）
pub const fn argb(r: u8, g: u8, b: u8, a: u8) -> Argb {
    ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

/// 按比例缩放颜色透明度（t: 0..=1）
pub fn fade(c: Argb, t: f32) -> Argb {
    let t = t.clamp(0.0, 1.0);
    let a = ((c >> 24) & 0xFF) as f32 * t;
    let a = a.round().clamp(0.0, 255.0) as u32;
    (c & 0x00FF_FFFF) | (a << 24)
}

/// 线性插值两个颜色（含 alpha），t=0 取 a，t=1 取 b
pub fn mix(a: Argb, b: Argb, t: f32) -> Argb {
    let t = t.clamp(0.0, 1.0);
    let ch = |sh: u32| {
        let x = ((a >> sh) & 0xFF) as f32;
        let y = ((b >> sh) & 0xFF) as f32;
        ((x + (y - x) * t).round().clamp(0.0, 255.0) as u32) << sh
    };
    ch(24) | ch(16) | ch(8) | ch(0)
}

/// ARGB → GDI COLORREF（用于仍需走 GDI 的文字/画刷）
pub const fn colorref(c: Argb) -> COLORREF {
    let r = (c >> 16) & 0xFF;
    let g = (c >> 8) & 0xFF;
    let b = c & 0xFF;
    COLORREF(r | (g << 8) | (b << 16))
}

/// 把带透明度前景 `fg` 叠在不透明底 `bg` 上，返回不透明颜色（给 GDI 画刷 / 控件底色用）
pub fn over(bg: Argb, fg: Argb) -> Argb {
    let a = ((fg >> 24) & 0xFF) as f32 / 255.0;
    let ch = |sh: u32| {
        let b = ((bg >> sh) & 0xFF) as f32;
        let f = ((fg >> sh) & 0xFF) as f32;
        ((b * (1.0 - a) + f * a).round().clamp(0.0, 255.0) as u32) << sh
    };
    0xFF00_0000 | ch(16) | ch(8) | ch(0)
}

/// RGB 分量
pub fn channels(c: Argb) -> (u8, u8, u8, u8) {
    (
        ((c >> 16) & 0xFF) as u8,
        ((c >> 8) & 0xFF) as u8,
        (c & 0xFF) as u8,
        ((c >> 24) & 0xFF) as u8,
    )
}

// ---------------------------------------------------------------------------
// Apple 令牌
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    /// 窗口不透明底（浅 #F5F5F7 / 深 #1C1C1E）
    pub bg: Argb,
    /// 外层玻璃壳渐变起止色（不透明模拟：窗口不可透视桌面）
    pub shell_top: Argb,
    pub shell_bottom: Argb,
    pub shell_border: Argb,
    /// 顶部 1px 内高光
    pub shell_highlight: Argb,
    /// 内层内容面
    pub content_bg: Argb,
    pub content_border: Argb,
    // 文本
    pub text: Argb,
    pub text_secondary: Argb,
    pub text_tertiary: Argb,
    /// 列表行内缩分隔线
    pub separator: Argb,
    /// 卡片 / 控件 1px 极淡描边
    pub hairline: Argb,
    // 交互
    pub hover: Argb,
    pub row_selected: Argb,
    pub row_pressed: Argb,
    /// 强调蓝（文字 / 图标）
    pub accent: Argb,
    /// 主按钮填充
    pub primary: Argb,
    pub primary_text: Argb,
    /// 淡蓝选中底（侧栏导航、固定按钮、浅蓝胶囊）
    pub selected_soft: Argb,
    // 控件
    /// 分段 / 开关关闭轨道
    pub track: Argb,
    /// 开关开启绿 #34C759
    pub track_on: Argb,
    /// 分段选中滑块（浅色白 / 深色半透明灰）
    pub thumb: Argb,
    /// 开关圆形滑块
    pub switch_knob: Argb,
    /// 搜索框 / 输入框底
    pub field_bg: Argb,
    pub field_border: Argb,
    pub focus_ring: Argb,
    /// 键帽 / 中性胶囊
    pub keycap_bg: Argb,
    pub keycap_border: Argb,
    // 状态色
    pub green: Argb,
    pub red: Argb,
    pub red_soft: Argb,
    pub orange: Argb,
    pub orange_soft: Argb,
    pub blue_soft: Argb,
    pub blue_text: Argb,
    // 行图标与杂项
    pub icon_tile: Argb,
    pub icon_tile_sel: Argb,
    pub icon_fg: Argb,
    pub scroll: Argb,
    pub danger_bg: Argb,
    pub danger_text: Argb,
    pub danger_fill: Argb,
    /// 设置右侧内容区
    pub window_bg: Argb,
    /// 设置左侧栏
    pub sidebar_bg: Argb,
}

const L: Palette = Palette {
    dark: false,
    bg: rgb(245, 245, 247),
    shell_top: rgb(252, 252, 254),
    shell_bottom: rgb(232, 235, 243),
    // beta.3 去阴影后，浅色外壳描边改用 separator 级极淡灰（纯白在白色桌面上不可见）
    shell_border: argb(58, 60, 68, 34),
    shell_highlight: argb(255, 255, 255, 230),
    content_bg: argb(255, 255, 255, 222),
    content_border: argb(255, 255, 255, 205),
    text: rgb(29, 29, 31),
    text_secondary: rgb(110, 110, 115),
    text_tertiary: rgb(142, 142, 147),
    separator: argb(60, 60, 67, 26),
    hairline: argb(60, 60, 67, 24),
    hover: argb(60, 60, 67, 16),
    row_selected: argb(0, 122, 255, 26),
    row_pressed: argb(0, 122, 255, 46),
    accent: rgb(0, 102, 204),
    primary: rgb(0, 113, 227),
    primary_text: rgb(255, 255, 255),
    selected_soft: argb(0, 122, 255, 30),
    track: argb(118, 118, 128, 33),
    track_on: rgb(52, 199, 89),
    thumb: rgb(255, 255, 255),
    switch_knob: rgb(255, 255, 255),
    field_bg: argb(255, 255, 255, 196),
    field_border: argb(60, 60, 67, 26),
    focus_ring: argb(0, 122, 255, 64),
    keycap_bg: rgb(242, 242, 247),
    keycap_border: argb(60, 60, 67, 30),
    green: rgb(52, 199, 89),
    red: rgb(255, 59, 48),
    red_soft: argb(255, 59, 48, 30),
    orange: rgb(154, 91, 0),
    orange_soft: argb(255, 149, 0, 33),
    blue_soft: argb(0, 102, 204, 27),
    blue_text: rgb(0, 102, 204),
    icon_tile: argb(118, 118, 128, 27),
    icon_tile_sel: argb(0, 122, 255, 32),
    icon_fg: rgb(94, 94, 100),
    scroll: argb(60, 60, 67, 76),
    danger_bg: argb(255, 59, 48, 22),
    danger_text: rgb(215, 0, 21),
    danger_fill: rgb(255, 59, 48),
    window_bg: rgb(245, 245, 247),
    sidebar_bg: rgb(238, 239, 244),
};

const D: Palette = Palette {
    dark: true,
    bg: rgb(28, 28, 30),
    shell_top: rgb(44, 44, 50),
    shell_bottom: rgb(26, 26, 31),
    shell_border: argb(255, 255, 255, 30),
    shell_highlight: argb(255, 255, 255, 24),
    content_bg: argb(31, 31, 35, 244),
    content_border: argb(255, 255, 255, 20),
    text: rgb(245, 245, 247),
    text_secondary: rgb(161, 161, 166),
    text_tertiary: rgb(142, 142, 147),
    separator: argb(255, 255, 255, 24),
    hairline: argb(255, 255, 255, 22),
    hover: argb(255, 255, 255, 18),
    row_selected: argb(10, 132, 255, 46),
    row_pressed: argb(10, 132, 255, 70),
    accent: rgb(10, 132, 255),
    primary: rgb(10, 132, 255),
    primary_text: rgb(255, 255, 255),
    selected_soft: argb(64, 156, 255, 56),
    track: argb(118, 118, 128, 61),
    track_on: rgb(48, 209, 88),
    thumb: argb(118, 118, 128, 133),
    switch_knob: rgb(255, 255, 255),
    field_bg: argb(255, 255, 255, 16),
    field_border: argb(255, 255, 255, 24),
    focus_ring: argb(10, 132, 255, 96),
    keycap_bg: rgb(58, 58, 62),
    keycap_border: argb(255, 255, 255, 28),
    green: rgb(48, 209, 88),
    red: rgb(255, 69, 58),
    red_soft: argb(255, 69, 58, 44),
    orange: rgb(255, 179, 64),
    orange_soft: argb(255, 159, 10, 52),
    blue_soft: argb(10, 132, 255, 46),
    blue_text: rgb(77, 163, 255),
    icon_tile: argb(255, 255, 255, 18),
    icon_tile_sel: argb(10, 132, 255, 46),
    icon_fg: rgb(184, 184, 190),
    scroll: argb(255, 255, 255, 90),
    danger_bg: argb(255, 69, 58, 40),
    danger_text: rgb(255, 105, 97),
    danger_fill: rgb(255, 69, 58),
    window_bg: rgb(28, 28, 30),
    sidebar_bg: rgb(36, 36, 41),
};

impl Palette {
    pub fn of(dark: bool) -> &'static Palette {
        if dark {
            &D
        } else {
            &L
        }
    }
    pub fn light() -> &'static Palette {
        &L
    }
    pub fn dark() -> &'static Palette {
        &D
    }
}

// ---------------------------------------------------------------------------
// GDI+ 生命周期
// ---------------------------------------------------------------------------

static TOKEN: AtomicUsize = AtomicUsize::new(0);

pub(crate) unsafe fn ensure_started() {
    if TOKEN.load(Ordering::Relaxed) != 0 {
        return;
    }
    let input = GdiplusStartupInput {
        GdiplusVersion: 1,
        DebugEventCallback: 0,
        SuppressBackgroundThread: Default::default(),
        SuppressExternalCodecs: Default::default(),
    };
    let mut token = 0usize;
    let st = GdiplusStartup(&mut token, &input, ptr::null_mut());
    if st.0 == 0 {
        TOKEN.store(token, Ordering::Relaxed);
    }
}

/// 进程退出时调用（可选；不调用也会随进程回收）
pub fn shutdown() {
    let t = TOKEN.swap(0, Ordering::Relaxed);
    if t != 0 {
        unsafe { GdiplusShutdown(t) };
    }
}

pub fn started() -> bool {
    TOKEN.load(Ordering::Relaxed) != 0
}

// ---------------------------------------------------------------------------
// Gfx：抗锯齿形状绘制
// ---------------------------------------------------------------------------

/// 绑定到某个 HDC 的 GDI+ 绘制上下文；用完即 drop。
pub struct Gfx {
    g: *mut GpGraphics,
}

impl Gfx {
    /// 为一个 HDC 创建抗锯齿绘制上下文；失败（GDI+ 不可用）返回 None，
    /// 调用方应降级到 GDI 旧路径或直接跳过形状绘制（文字不受影响）。
    pub unsafe fn new(hdc: HDC) -> Option<Gfx> {
        ensure_started();
        if !started() {
            return None;
        }
        let mut g: *mut GpGraphics = ptr::null_mut();
        if GdipCreateFromHDC(hdc, &mut g).0 != 0 || g.is_null() {
            return None;
        }
        let _ = GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        let _ = GdipSetPixelOffsetMode(g, PixelOffsetModeHighQuality);
        Some(Gfx { g })
    }

    #[inline]
    fn valid(&self) -> bool {
        !self.g.is_null()
    }

    /// 暴露底层 GpGraphics 给 crate 内原生 GDI+ 扩展（如 `svg_icons`）使用；调用方不得释放该句柄。
    #[inline]
    pub(crate) unsafe fn gp_graphics(&self) -> *mut GpGraphics {
        self.g
    }

    /// 圆角矩形（四角同半径），填充
    pub unsafe fn fill_round(&self, x: f32, y: f32, w: f32, h: f32, r: f32, color: Argb) {
        if !self.valid() || w <= 0.0 || h <= 0.0 || (color >> 24) == 0 {
            return;
        }
        let r = r.max(0.0).min(w * 0.5).min(h * 0.5);
        let path = build_round_path(x, y, w, h, [r, r, r, r]);
        if path.is_null() {
            return;
        }
        self.fill_path(path, color);
        GdipDeletePath(path);
    }

    /// 四角独立半径圆角矩形，填充（顺序：左上、右上、右下、左下）
    pub unsafe fn fill_round4(&self, x: f32, y: f32, w: f32, h: f32, radii: [f32; 4], color: Argb) {
        if !self.valid() || w <= 0.0 || h <= 0.0 || (color >> 24) == 0 {
            return;
        }
        let r = [
            radii[0].clamp(0.0, w * 0.5).clamp(0.0, h * 0.5),
            radii[1].clamp(0.0, w * 0.5).clamp(0.0, h * 0.5),
            radii[2].clamp(0.0, w * 0.5).clamp(0.0, h * 0.5),
            radii[3].clamp(0.0, w * 0.5).clamp(0.0, h * 0.5),
        ];
        let path = build_round_path(x, y, w, h, r);
        if path.is_null() {
            return;
        }
        self.fill_path(path, color);
        GdipDeletePath(path);
    }

    /// 圆角矩形描边（描边居中于路径上）
    pub unsafe fn stroke_round(&self, x: f32, y: f32, w: f32, h: f32, r: f32, width: f32, color: Argb) {
        if !self.valid() || w <= 0.0 || h <= 0.0 || width <= 0.0 || (color >> 24) == 0 {
            return;
        }
        let r = r.max(0.0).min(w * 0.5).min(h * 0.5);
        let path = build_round_path(x, y, w, h, [r, r, r, r]);
        if path.is_null() {
            return;
        }
        self.draw_path(path, width, color);
        GdipDeletePath(path);
    }

    /// 四角独立半径圆角矩形描边（顺序：左上、右上、右下、左下）
    pub unsafe fn stroke_round4(&self, x: f32, y: f32, w: f32, h: f32, radii: [f32; 4], width: f32, color: Argb) {
        if !self.valid() || w <= 0.0 || h <= 0.0 || width <= 0.0 || (color >> 24) == 0 {
            return;
        }
        let r = [
            radii[0].clamp(0.0, w * 0.5).clamp(0.0, h * 0.5),
            radii[1].clamp(0.0, w * 0.5).clamp(0.0, h * 0.5),
            radii[2].clamp(0.0, w * 0.5).clamp(0.0, h * 0.5),
            radii[3].clamp(0.0, w * 0.5).clamp(0.0, h * 0.5),
        ];
        let path = build_round_path(x, y, w, h, r);
        if path.is_null() {
            return;
        }
        self.draw_path(path, width, color);
        GdipDeletePath(path);
    }

    /// 圆角矩形垂直渐变填充（top → bottom）
    pub unsafe fn fill_round_grad_v(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        top: Argb,
        bottom: Argb,
    ) {
        if !self.valid() || w <= 0.0 || h <= 0.0 {
            return;
        }
        let r = r.max(0.0).min(w * 0.5).min(h * 0.5);
        let path = build_round_path(x, y, w, h, [r, r, r, r]);
        if path.is_null() {
            return;
        }
        self.fill_path_grad(path, x, y, x, y + h, top, bottom);
        GdipDeletePath(path);
    }

    /// 圆角矩形水平渐变填充（left → right）
    pub unsafe fn fill_round_grad_h(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        left: Argb,
        right: Argb,
    ) {
        if !self.valid() || w <= 0.0 || h <= 0.0 {
            return;
        }
        let r = r.max(0.0).min(w * 0.5).min(h * 0.5);
        let path = build_round_path(x, y, w, h, [r, r, r, r]);
        if path.is_null() {
            return;
        }
        self.fill_path_grad(path, x, y, x + w, y, left, right);
        GdipDeletePath(path);
    }

    /// 直角矩形填充
    pub unsafe fn fill_rect(&self, x: f32, y: f32, w: f32, h: f32, color: Argb) {
        if !self.valid() || w <= 0.0 || h <= 0.0 || (color >> 24) == 0 {
            return;
        }
        let mut b: *mut GpSolidFill = ptr::null_mut();
        if GdipCreateSolidFill(color, &mut b).0 != 0 || b.is_null() {
            return;
        }
        GdipFillRectangle_(self.g, b as *mut GpBrush, x, y, w, h);
        GdipDeleteBrush(b as *mut GpBrush);
    }

    /// 实心圆（cx, cy 圆心，r 半径）
    pub unsafe fn fill_circle(&self, cx: f32, cy: f32, r: f32, color: Argb) {
        if !self.valid() || r <= 0.0 || (color >> 24) == 0 {
            return;
        }
        let mut b: *mut GpSolidFill = ptr::null_mut();
        if GdipCreateSolidFill(color, &mut b).0 != 0 || b.is_null() {
            return;
        }
        let _ = GdipFillEllipse(self.g, b as *mut GpBrush, cx - r, cy - r, r * 2.0, r * 2.0);
        GdipDeleteBrush(b as *mut GpBrush);
    }

    /// 椭圆填充
    pub unsafe fn fill_ellipse(&self, x: f32, y: f32, w: f32, h: f32, color: Argb) {
        if !self.valid() || w <= 0.0 || h <= 0.0 || (color >> 24) == 0 {
            return;
        }
        let mut b: *mut GpSolidFill = ptr::null_mut();
        if GdipCreateSolidFill(color, &mut b).0 != 0 || b.is_null() {
            return;
        }
        let _ = GdipFillEllipse(self.g, b as *mut GpBrush, x, y, w, h);
        GdipDeleteBrush(b as *mut GpBrush);
    }

    /// 圆环描边
    pub unsafe fn stroke_circle(&self, cx: f32, cy: f32, r: f32, width: f32, color: Argb) {
        if !self.valid() || r <= 0.0 || width <= 0.0 || (color >> 24) == 0 {
            return;
        }
        let mut p: *mut GpPen = ptr::null_mut();
        if GdipCreatePen1(color, width, UnitPixel, &mut p).0 != 0 || p.is_null() {
            return;
        }
        let _ = GdipSetPenLineJoin(p, LineJoinRound);
        let _ = GdipDrawEllipse(self.g, p, cx - r, cy - r, r * 2.0, r * 2.0);
        GdipDeletePen(p);
    }

    /// 直线段
    pub unsafe fn line(&self, x1: f32, y1: f32, x2: f32, y2: f32, width: f32, color: Argb) {
        if !self.valid() || width <= 0.0 || (color >> 24) == 0 {
            return;
        }
        let mut p: *mut GpPen = ptr::null_mut();
        if GdipCreatePen1(color, width, UnitPixel, &mut p).0 != 0 || p.is_null() {
            return;
        }
        let _ = GdipSetPenStartCap(p, LineCapRound);
        let _ = GdipSetPenEndCap(p, LineCapRound);
        let _ = GdipDrawLine(self.g, p, x1, y1, x2, y2);
        GdipDeletePen(p);
    }

    /// 折线描边（圆头圆角）；`closed` 为 true 时首尾相连
    pub unsafe fn polyline(&self, pts: &[(f32, f32)], width: f32, color: Argb, closed: bool) {
        if !self.valid() || pts.len() < 2 || width <= 0.0 || (color >> 24) == 0 {
            return;
        }
        let mut path: *mut GpPath = ptr::null_mut();
        if GdipCreatePath(FillModeWinding, &mut path).0 != 0 || path.is_null() {
            return;
        }
        let _ = GdipAddPathLine(path, pts[0].0, pts[0].1, pts[1].0, pts[1].1);
        for w in pts.windows(2).skip(1) {
            let _ = GdipAddPathLine(path, w[0].0, w[0].1, w[1].0, w[1].1);
        }
        if closed {
            let last = pts[pts.len() - 1];
            let _ = GdipAddPathLine(path, last.0, last.1, pts[0].0, pts[0].1);
            let _ = GdipClosePathFigure(path);
        }
        self.draw_path(path, width, color);
        GdipDeletePath(path);
    }

    /// 多边形填充（自动闭合）
    pub unsafe fn fill_polygon(&self, pts: &[(f32, f32)], color: Argb) {
        if !self.valid() || pts.len() < 3 || (color >> 24) == 0 {
            return;
        }
        let mut path: *mut GpPath = ptr::null_mut();
        if GdipCreatePath(FillModeWinding, &mut path).0 != 0 || path.is_null() {
            return;
        }
        let _ = GdipAddPathLine(path, pts[0].0, pts[0].1, pts[1].0, pts[1].1);
        for w in pts.windows(2).skip(1) {
            let _ = GdipAddPathLine(path, w[0].0, w[0].1, w[1].0, w[1].1);
        }
        let last = pts[pts.len() - 1];
        let _ = GdipAddPathLine(path, last.0, last.1, pts[0].0, pts[0].1);
        let _ = GdipClosePathFigure(path);
        self.fill_path(path, color);
        GdipDeletePath(path);
    }

    /// 柔光斑：椭圆径向光斑（中心亮、边缘透明）
    pub unsafe fn glow_ellipse(&self, cx: f32, cy: f32, rx: f32, ry: f32, color: Argb, strength: f32) {
        if !self.valid() || rx <= 0.0 || ry <= 0.0 {
            return;
        }
        let layers = 9;
        for i in 0..layers {
            let t = (i as f32 + 1.0) / layers as f32;
            let a = (1.0 - t).powf(2.0) * strength;
            let c = fade(color, a);
            self.fill_ellipse(cx - rx * t, cy - ry * t, rx * t * 2.0, ry * t * 2.0, c);
        }
    }

    // --- 裁剪 ---

    /// 把之后的 GDI+ 绘制裁剪到 (x,y,w,h) 圆角半径 r 的矩形内（抗锯齿）。
    /// 用于让外壳装饰（高光、光晕、折射线、描边）与窗口区域圆角保持同一条边。
    pub unsafe fn clip_round(&self, x: f32, y: f32, w: f32, h: f32, r: f32) {
        if !self.valid() || w <= 0.0 || h <= 0.0 {
            return;
        }
        let r = r.max(0.0).min(w * 0.5).min(h * 0.5);
        let path = build_round_path(x, y, w, h, [r, r, r, r]);
        if path.is_null() {
            return;
        }
        let _ = GdipSetClipPath(self.g, path, CombineModeReplace);
        GdipDeletePath(path);
    }

    /// 取消裁剪（恢复为整个 surface）
    pub unsafe fn reset_clip(&self) {
        if !self.valid() {
            return;
        }
        let _ = GdipResetClip(self.g);
    }

    /// 与当前裁剪（如外壳圆角）取交集，把后续 GDI+ 绘制限制在矩形 `(x,y,w,h)` 内。
    pub unsafe fn clip_rect(&self, x: f32, y: f32, w: f32, h: f32) {
        if !self.valid() || w <= 0.0 || h <= 0.0 {
            return;
        }
        let _ = GdipSetClipRect(self.g, x, y, w, h, CombineModeIntersect);
    }

    /// 保存 GDI+ Graphics 状态（含当前裁剪），用于列表局部绘制裁剪后精确恢复外壳圆角裁剪。
    pub unsafe fn save_clip_state(&self) -> Option<u32> {
        if !self.valid() {
            return None;
        }
        let mut st = 0u32;
        if GdipSaveGraphics(self.g, &mut st).0 != 0 {
            None
        } else {
            Some(st)
        }
    }

    /// 恢复由 `save_clip_state` 保存的状态；传入 None 时不做操作。
    pub unsafe fn restore_clip_state(&self, state: Option<u32>) {
        if let Some(st) = state {
            if self.valid() {
                let _ = GdipRestoreGraphics(self.g, st);
            }
        }
    }

    // --- 内部 ---

    unsafe fn fill_path(&self, path: *mut GpPath, color: Argb) {
        let mut b: *mut GpSolidFill = ptr::null_mut();
        if GdipCreateSolidFill(color, &mut b).0 != 0 || b.is_null() {
            return;
        }
        let _ = GdipFillPath(self.g, b as *mut GpBrush, path);
        GdipDeleteBrush(b as *mut GpBrush);
    }

    unsafe fn fill_path_grad(&self, path: *mut GpPath, x1: f32, y1: f32, x2: f32, y2: f32, c1: Argb, c2: Argb) {
        let p1 = PointF { X: x1, Y: y1 };
        let p2 = PointF { X: x2, Y: y2 };
        let mut br: *mut GpLineGradient = ptr::null_mut();
        if GdipCreateLineBrush(&p1, &p2, c1, c2, WrapModeTile, &mut br).0 != 0 || br.is_null() {
            return;
        }
        let _ = GdipFillPath(self.g, br as *mut GpBrush, path);
        GdipDeleteBrush(br as *mut GpBrush);
    }

    unsafe fn draw_path(&self, path: *mut GpPath, width: f32, color: Argb) {
        let mut p: *mut GpPen = ptr::null_mut();
        if GdipCreatePen1(color, width, UnitPixel, &mut p).0 != 0 || p.is_null() {
            return;
        }
        let _ = GdipSetPenLineJoin(p, LineJoinRound);
        let _ = GdipSetPenStartCap(p, LineCapRound);
        let _ = GdipSetPenEndCap(p, LineCapRound);
        let _ = GdipDrawPath(self.g, p, path);
        GdipDeletePen(p);
    }
}

impl Drop for Gfx {
    fn drop(&mut self) {
        if !self.g.is_null() {
            unsafe {
                GdipDeleteGraphics(self.g);
            }
            self.g = ptr::null_mut();
        }
    }
}

/// 构造圆角矩形路径：radii = [左上, 右上, 右下, 左下]
pub(crate) unsafe fn build_round_path(x: f32, y: f32, w: f32, h: f32, radii: [f32; 4]) -> *mut GpPath {
    let mut p: *mut GpPath = ptr::null_mut();
    if GdipCreatePath(FillModeWinding, &mut p).0 != 0 || p.is_null() {
        return ptr::null_mut();
    }
    let _ = GdipSetPathFillMode(p, FillModeWinding);
    let [tl, tr, br, bl] = radii;
    let seg = |p: *mut GpPath, a: (f32, f32), b: (f32, f32)| {
        if (a.0 - b.0).abs() > 0.01 || (a.1 - b.1).abs() > 0.01 {
            let _ = GdipAddPathLine(p, a.0, a.1, b.0, b.1);
        }
    };
    let mut cur = (x + tl, y); // 顶边左端
    seg(p, cur, (x + w - tr, y));
    if tr > 0.0 {
        let _ = GdipAddPathArc(p, x + w - tr * 2.0, y, tr * 2.0, tr * 2.0, 270.0, 90.0);
        cur = (x + w, y + tr);
    } else {
        cur = (x + w, y);
    }
    seg(p, cur, (x + w, y + h - br));
    if br > 0.0 {
        let _ = GdipAddPathArc(p, x + w - br * 2.0, y + h - br * 2.0, br * 2.0, br * 2.0, 0.0, 90.0);
        cur = (x + w - br, y + h);
    } else {
        cur = (x + w, y + h);
    }
    seg(p, cur, (x + bl, y + h));
    if bl > 0.0 {
        let _ = GdipAddPathArc(p, x, y + h - bl * 2.0, bl * 2.0, bl * 2.0, 90.0, 90.0);
        cur = (x, y + h - bl);
    } else {
        cur = (x, y + h);
    }
    seg(p, cur, (x, y + tl));
    if tl > 0.0 {
        let _ = GdipAddPathArc(p, x, y, tl * 2.0, tl * 2.0, 180.0, 90.0);
    }
    let _ = GdipClosePathFigure(p);
    p
}

// GdipFillRectangle 在 windows 0.61 绑定中名为 GdipFillRectangle（brush 为 *mut GpBrush）
use windows::Win32::Graphics::GdiPlus::GdipFillRectangle as GdipFillRectangle_;