//! v0.7.0 #8：自绘上下文菜单与托盘菜单。
//!
//! 独立弹出窗口（类名 `QingTieMenu`），复用 `ui` 字体与命中几何；形状 / 颜色走
//! `crate::visual` 的 Apple 令牌：圆角 16 浮层卡片、内嵌圆角胶囊选中/悬停项、细线图标、
//! 危险项红色着色；外壳挂真背景毛玻璃（`crate::glass`）。
//! 出场动效读取 `anim::K_MENU`，动画值缺失时静态兜底 t=1。

use std::mem::size_of;
use std::ptr;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWM_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateRoundRectRgn, EndPaint, GetDC, GetMonitorInfoW, InvalidateRect, MonitorFromPoint,
    ReleaseDC, SetWindowRgn, UpdateWindow, DT_LEFT, DT_RIGHT, DT_VCENTER, HDC,
    MONITORINFO, MONITOR_DEFAULTTONEAREST, PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetClientRect, GetWindowLongPtrW, GetWindowRect, IsWindowVisible,
    PostMessageW, RegisterClassW, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, GWLP_USERDATA, HICON, HWND_TOPMOST,
    IDC_ARROW, LoadCursorW, SWP_NOACTIVATE, SWP_NOZORDER, SW_HIDE, SW_SHOW, WINDOW_EX_STYLE,
    WINDOW_STYLE, WM_ACTIVATE, WM_CHAR, WM_DESTROY, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOVE, WM_NCHITTEST, WM_PAINT, WM_RBUTTONDOWN, WM_SIZE,
    WNDCLASSW, WNDCLASS_STYLES,
};

const WM_MOUSELEAVE: u32 = 0x02A3;

use crate::anim::{ease_out_back, K_MENU};
use crate::model::Entry;
use crate::ui;
use crate::visual::{colorref, fade, Argb, Gfx, Palette};
use crate::{glass, App};

pub const WM_MENU_DONE: u32 = crate::WM_MENU_DONE;

const ITEM_H: f32 = 34.0;
const PAD_Y: f32 = 6.0;
const PAD_X: f32 = 6.0;
const PAD_L: f32 = 12.0;
const PAD_R: f32 = 12.0;
const ICON_SIZE: f32 = 16.0;
const ICON_GAP: f32 = 9.0;
const SHORTCUT_GAP: f32 = 22.0;
const SEP_H: f32 = 9.0;
const CARD_RADIUS: f32 = 16.0;
const CAPSULE_R: f32 = 8.0;
const STROKE: f32 = 1.75;

// 鼠标悬停项（App 字段尚未落地，模块内线程本地保存，避免改动 main.rs）
thread_local! {
    static HOVER: std::cell::RefCell<Option<usize>> = std::cell::RefCell::new(None);
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Pin,
    Preview,
    Copy,
    Trash,
    Lock,
    Queue(bool),
    Window,
    Density,
    Pause,
    Play,
    Gear,
    Info,
    Quit,
}

#[derive(Clone)]
pub struct MenuItem {
    pub cmd: u32,
    pub label: String,
    pub shortcut: String,
    pub icon: Icon,
    pub danger: bool,
    pub separator_before: bool,
}

impl MenuItem {
    pub fn new(cmd: u32, label: &str, shortcut: &str, icon: Icon) -> Self {
        MenuItem {
            cmd,
            label: label.to_string(),
            shortcut: shortcut.to_string(),
            icon,
            danger: false,
            separator_before: false,
        }
    }

    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    pub fn separated(mut self) -> Self {
        self.separator_before = true;
        self
    }
}

/// 计算各菜单项在窗口客户区内的矩形（分隔线间距计入前一项之前）
fn item_rect(app: &App, idx: usize, w: i32) -> RECT {
    let s = app.scale;
    let mut y = ui::px(PAD_Y, s);
    for (i, it) in app.menu_items.iter().enumerate() {
        if it.separator_before {
            y += ui::px(SEP_H, s);
        }
        let h = ui::px(ITEM_H, s);
        if i == idx {
            return RECT {
                left: ui::px(PAD_X, s),
                top: y,
                right: w - ui::px(PAD_X, s),
                bottom: y + h,
            };
        }
        y += h;
    }
    RECT::default()
}

fn separator_y(app: &App, idx: usize) -> Option<i32> {
    let s = app.scale;
    let mut y = ui::px(PAD_Y, s);
    for (i, it) in app.menu_items.iter().enumerate() {
        if i == idx {
            return if it.separator_before { Some(y + ui::px(SEP_H, s) / 2) } else { None };
        }
        if it.separator_before {
            y += ui::px(SEP_H, s);
        }
        y += ui::px(ITEM_H, s);
    }
    None
}

fn menu_height(app: &App) -> i32 {
    let s = app.scale;
    let mut h = ui::px(PAD_Y, s) * 2;
    for it in &app.menu_items {
        if it.separator_before {
            h += ui::px(SEP_H, s);
        }
        h += ui::px(ITEM_H, s);
    }
    h
}

fn hit_item(app: &App, hwnd: HWND, x: i32, y: i32) -> Option<usize> {
    let mut rc = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut rc);
    }
    for i in 0..app.menu_items.len() {
        let r = item_rect(app, i, rc.right - rc.left);
        if x >= r.left && x < r.right && y >= r.top && y < r.bottom {
            return Some(i);
        }
    }
    None
}

fn first_item(app: &App) -> usize {
    app.menu_items.iter().position(|_| true).unwrap_or(0)
}

/// 圆角客户区裁剪区域（物理像素）。
unsafe fn apply_region(hwnd: HWND, w: i32, h: i32, radius: f32, scale: f32) {
    if w <= 0 || h <= 0 {
        return;
    }
    let r = (radius * scale).round() as i32;
    let rgn = CreateRoundRectRgn(0, 0, w + 1, h + 1, r * 2, r * 2);
    let _ = SetWindowRgn(hwnd, Some(rgn), true);
}

/// 刷新玻璃抓屏缓存（调用时窗口应尚未显示，避免抓到自己）。
unsafe fn refresh_surface(app: &App, hwnd: HWND) {
    let mut rc = RECT::default();
    let _ = GetWindowRect(hwnd, &mut rc);
    let _ = glass::refresh(hwnd, rc, app.theme.dark, app.scale);
}

/// 细线菜单图标（Gfx 折线 / 圆头圆角）；颜色由调用方按主题 / 危险态决定。
unsafe fn draw_menu_icon(g: &Option<Gfx>, ir: RECT, icon: Icon, color: Argb, s: f32) {
    let Some(g) = g else { return };
    let cx = (ir.left + ir.right) as f32 / 2.0;
    let cy = (ir.top + ir.bottom) as f32 / 2.0;
    let px = |v: f32| ui::px(v, s) as f32;
    let w = px(STROKE).max(1.0);
    match icon {
        Icon::Pin => {
            let hx = cx - px(3.6);
            let hy = cy - px(7.2);
            let hw = px(7.2);
            let hh = px(2.3);
            g.stroke_round(hx, hy, hw, hh, px(1.0), w, color);
            let body = [
                (cx - px(2.4), cy - px(4.9)),
                (cx - px(4.6), cy + px(1.7)),
                (cx - px(4.6), cy + px(3.4)),
                (cx + px(4.6), cy + px(3.4)),
                (cx + px(4.6), cy + px(1.7)),
                (cx + px(2.4), cy - px(4.9)),
            ];
            g.polyline(&body, w, color, true);
            g.line(cx, cy + px(3.4), cx, cy + px(7.3), w, color);
        }
        Icon::Preview => {
            g.stroke_circle(cx, cy, px(7.0), w, color);
            g.fill_circle(cx, cy, px(2.0), color);
        }
        Icon::Copy => {
            let d = px(5.0);
            let bx0 = cx - d - px(2.0);
            let by0 = cy - d - px(2.0);
            let bw = d * 2.0;
            let bh = d * 2.0;
            g.stroke_round(bx0, by0, bw, bh, px(2.0), w, color);
            let fx0 = cx - d + px(2.0);
            let fy0 = cy - d + px(2.0);
            g.stroke_round(fx0, fy0, bw, bh, px(2.0), w, color);
        }
        Icon::Trash => {
            let top = cy - px(4.0);
            let bot = cy + px(6.0);
            let w0 = px(5.0);
            g.line(cx - w0 - px(1.0), top, cx + w0 + px(1.0), top, w, color);
            g.line(cx - px(2.0), top - px(2.0), cx + px(2.0), top - px(2.0), w, color);
            let body = [
                (cx - w0, top),
                (cx - w0 + px(1.0), bot),
                (cx + w0 - px(1.0), bot),
                (cx + w0, top),
            ];
            g.polyline(&body, w, color, true);
            g.line(cx, top + px(2.0), cx, bot - px(1.0), w, color);
        }
        Icon::Lock => {
            let bx = cx - px(5.0);
            let by = cy - px(1.0);
            let bw = px(10.0);
            let bh = px(7.0);
            g.stroke_round(bx, by, bw, bh, px(2.0), w, color);
            let shackle = [
                (cx - px(3.0), cy - px(1.0)),
                (cx - px(3.0), cy - px(5.0)),
                (cx + px(3.0), cy - px(5.0)),
                (cx + px(3.0), cy - px(1.0)),
            ];
            g.polyline(&shackle, w, color, false);
            g.fill_circle(cx, cy + px(2.0), px(1.2), color);
        }
        Icon::Queue(in_queue) => {
            for i in 0..3 {
                let y = cy - px(4.0) + i as f32 * px(4.0);
                g.line(cx - px(6.0), y, cx + px(1.0), y, w, color);
            }
            let bx0 = cx + px(3.0);
            let bx1 = cx + px(8.0);
            let by = cy;
            g.stroke_round(bx0, by - px(3.0), bx1 - bx0, px(6.0), px(1.5), w, color);
            if !in_queue {
                g.line(bx0, by, bx1, by, w, color);
            }
        }
        Icon::Window => {
            let rx = cx - px(6.0);
            let ry = cy - px(5.0);
            let rw = px(12.0);
            let rh = px(10.0);
            g.stroke_round(rx, ry, rw, rh, px(2.0), w, color);
            g.line(rx + px(2.0), ry + px(3.0), rx + rw - px(2.0), ry + px(3.0), w, color);
        }
        Icon::Density => {
            let x0 = cx - px(6.0);
            let x1 = cx + px(6.0);
            let mut y = cy - px(5.5);
            for h in [3.5f32, 2.5, 1.5] {
                let hh = px(h).max(1.0);
                g.fill_round(x0, y, x1 - x0, hh, px(1.0), color);
                y += hh + px(1.5).max(1.0);
            }
        }
        Icon::Pause => {
            for dx in [-3.0f32, 1.5] {
                let l = cx + px(dx);
                g.fill_rect(l, cy - px(5.0), px(2.0).max(2.0), px(10.0), color);
            }
        }
        Icon::Play => {
            let pts = [
                (cx - px(3.0), cy - px(5.0)),
                (cx + px(5.0), cy),
                (cx - px(3.0), cy + px(5.0)),
            ];
            g.fill_polygon(&pts, color);
        }
        Icon::Gear => {
            g.stroke_circle(cx, cy, px(4.0), w, color);
            for k in 0..8 {
                let a = (k as f32) * std::f32::consts::PI / 4.0;
                let r0 = px(4.5);
                let r1 = px(6.5);
                g.line(
                    cx + (a.cos() * r0), cy + (a.sin() * r0),
                    cx + (a.cos() * r1), cy + (a.sin() * r1),
                    w, color,
                );
            }
            g.fill_circle(cx, cy, px(1.2), color);
        }
        Icon::Info => {
            g.stroke_circle(cx, cy, px(6.0), w, color);
            g.fill_circle(cx, cy - px(3.0), px(1.2), color);
            g.fill_rect(cx - px(0.8), cy - px(1.0), px(1.6).max(1.0), px(5.0), color);
        }
        Icon::Quit => {
            let dx = cx - px(5.0);
            let dy = cy - px(5.0);
            let dw = px(6.0);
            let dh = px(10.0);
            g.stroke_round(dx, dy, dw, dh, px(1.5), w, color);
            g.line(cx + px(1.0), cy, cx + px(7.0), cy, w, color);
            let head = [
                (cx + px(4.0), cy - px(3.0)),
                (cx + px(7.0), cy),
                (cx + px(4.0), cy + px(3.0)),
            ];
            g.polyline(&head, w, color, false);
        }
    }
}

unsafe fn paint(app: &App, hwnd: HWND, hdc: HDC) {
    let pal = Palette::of(app.theme.dark);
    let s = app.scale;
    let mut rc = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut rc);
    }
    let w = rc.right;
    let h = rc.bottom;

    // 出场进度：动画值缺失时兜底 t=1（静态全显）
    let t = app.anim.get_or(K_MENU, 1.0).clamp(0.0, 1.0);
    let ease = ease_out_back(t, 1.35);
    let dy = (1.0 - ease) * 4.0 * s;

    // v0.12.0-beta.4：外壳圆角半径 = ui::px(CARD_RADIUS, scale)，与 apply_region 的
    // CreateRoundRectRgn(0,0,w+1,h+1,2r,2r) 完全一致；玻璃按同一圆角用 GDI+ 抗锯齿裁剪。
    let shell_r = ui::px(CARD_RADIUS, s).max(1) as f32;

    // 外壳：真毛玻璃铺底（圆角裁剪）；无缓存时退回渐变不透明壳。
    // 玻璃先画，再创建常驻 Gfx，避免同一 HDC 上同时存在两个 GDI+ Graphics。
    let glass_ok = unsafe { glass::paint_full_round(hwnd, hdc, w, h, shell_r) };
    let g = Gfx::new(hdc);
    if !glass_ok {
        if let Some(g) = &g {
            g.fill_round_grad_v(0.0, 0.0, w as f32, h as f32, shell_r, pal.shell_top, pal.shell_bottom);
        } else {
            ui::fill_rect(hdc, RECT { left: 0, top: 0, right: w, bottom: h }, colorref(pal.shell_top));
        }
    }

    // 描边 + 顶部内高光 + 底部内暗边，增强玻璃浮层感；统一裁剪在圆弧内，描边内缩完整可见
    if let Some(g) = &g {
        g.clip_round(0.0, 0.0, w as f32, h as f32, shell_r);
        let inset = ui::SHELL_STROKE_INSET;
        g.stroke_round(
            inset,
            inset,
            w as f32 - inset * 2.0,
            h as f32 - inset * 2.0,
            (shell_r - inset).max(0.0),
            1.0,
            pal.shell_border,
        );
        g.line(10.0, 1.0, w as f32 - 10.0, 1.0, 1.0, pal.shell_highlight);
        g.line(10.0, h as f32 - 1.0, w as f32 - 10.0, h as f32 - 1.0, 1.0, pal.separator);
        g.reset_clip();
    }

    let mut max_short = 0;
    unsafe {
        for it in &app.menu_items {
            let tw = ui::text_width(hdc, &it.shortcut, &app.fonts.meta);
            if tw > max_short {
                max_short = tw;
            }
        }
    }

    let hover_i = HOVER.with(|c| *c.borrow());

    for (i, it) in app.menu_items.iter().enumerate() {
        if let Some(sy) = separator_y(app, i) {
            if let Some(g) = &g {
                g.line(
                    ui::px(8.0, s) as f32,
                    sy as f32 + dy,
                    (w - ui::px(8.0, s)) as f32,
                    sy as f32 + dy,
                    1.0,
                    pal.separator,
                );
            }
        }
        let r = item_rect(app, i, w);
        let selected = i == app.menu_selected || Some(i) == hover_i;
        if selected {
            if let Some(g) = &g {
                let rr = RECT {
                    left: r.left + ui::px(2.0, s),
                    top: r.top + ui::px(2.0, s) + dy as i32,
                    right: r.right - ui::px(2.0, s),
                    bottom: r.bottom - ui::px(2.0, s) + dy as i32,
                };
                g.fill_round(
                    rr.left as f32, rr.top as f32,
                    (rr.right - rr.left) as f32, (rr.bottom - rr.top) as f32,
                    CAPSULE_R, pal.selected_soft,
                );
            }
        }
        let fg = if it.danger { pal.danger_text } else { pal.text };
        let icon_fg = if it.danger { pal.danger_text } else { pal.text_secondary };
        let sc_fg = if it.danger { pal.danger_text } else { pal.text_tertiary };
        let fg_c = colorref(fade(fg, ease));
        let sc_c = colorref(fade(sc_fg, ease));

        let isz = ui::px(ICON_SIZE, s);
        let ir = RECT {
            left: r.left + ui::px(9.0, s),
            top: ((r.top + r.bottom) / 2) - isz / 2 + dy as i32,
            right: r.left + ui::px(9.0, s) + isz,
            bottom: ((r.top + r.bottom) / 2) + isz / 2 + dy as i32,
        };
        unsafe { draw_menu_icon(&g, ir, it.icon, icon_fg, s) };
        let label_l = ir.right + ui::px(ICON_GAP, s);
        let short_r = w - ui::px(PAD_R, s);
        let short_l = short_r - max_short;
        let label_r = short_l - if max_short > 0 { ui::px(10.0, s) } else { 0 };
        let lr = RECT {
            left: label_l,
            top: r.top + dy as i32,
            right: label_r,
            bottom: r.bottom + dy as i32,
        };
        unsafe {
            ui::draw_text(hdc, &it.label, lr, &app.fonts.body, fg_c, DT_LEFT | DT_VCENTER);
            if !it.shortcut.is_empty() {
                ui::draw_text(
                    hdc,
                    &it.shortcut,
                    RECT { left: short_l, top: r.top + dy as i32, right: short_r, bottom: r.bottom + dy as i32 },
                    &app.fonts.meta,
                    sc_c,
                    DT_RIGHT | DT_VCENTER,
                );
            }
        }
    }
}

unsafe fn activate(app: &mut App, idx: usize) {
    let Some(it) = app.menu_items.get(idx) else {
        return;
    };
    let cmd = it.cmd;
    app.menu_pending = Some(cmd);
    let restore_panel = app.menu_entry.is_some() && IsWindowVisible(app.hwnd).as_bool();
    app.in_menu = false;
    HOVER.with(|c| *c.borrow_mut() = None);
    let _ = ReleaseCapture();
    if !app.menu_hwnd.0.is_null() {
        let _ = ShowWindow(app.menu_hwnd, SW_HIDE);
    }
    if restore_panel {
        let _ = SetForegroundWindow(app.hwnd);
        let _ = SetFocus(Some(app.edit));
    }
    let _ = PostMessageW(Some(app.hwnd), WM_MENU_DONE, WPARAM(cmd as usize), LPARAM(0));
}

pub unsafe fn dismiss(app: &mut App) {
    let visible = !app.menu_hwnd.0.is_null() && IsWindowVisible(app.menu_hwnd).as_bool();
    let restore_panel = app.menu_entry.take().is_some() && IsWindowVisible(app.hwnd).as_bool();
    app.in_menu = false;
    app.menu_pending = None;
    HOVER.with(|c| *c.borrow_mut() = None);
    if visible {
        let _ = ReleaseCapture();
        let _ = ShowWindow(app.menu_hwnd, SW_HIDE);
    }
    if restore_panel {
        let _ = SetForegroundWindow(app.hwnd);
        let _ = SetFocus(Some(app.edit));
    }
}

unsafe extern "system" fn menu_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut App;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let app = &mut *ptr;
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            paint(app, hwnd, hdc);
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            if let Some(idx) = hit_item(app, hwnd, x, y) {
                let changed = idx != app.menu_selected || HOVER.with(|c| *c.borrow()) != Some(idx);
                app.menu_selected = idx;
                HOVER.with(|c| *c.borrow_mut() = Some(idx));
                if changed {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            }
            let mut tme = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            let _ = TrackMouseEvent(&mut tme);
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            HOVER.with(|c| *c.borrow_mut() = None);
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            if x < 0 || y < 0 || x >= rc.right || y >= rc.bottom {
                dismiss(app);
                return LRESULT(0);
            }
            if let Some(idx) = hit_item(app, hwnd, x, y) {
                activate(app, idx);
            }
            LRESULT(0)
        }
        WM_RBUTTONDOWN => {
            dismiss(app);
            LRESULT(0)
        }
        WM_LBUTTONUP => LRESULT(0),
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            match vk {
                0x26 => {
                    // ↑
                    if !app.menu_items.is_empty() {
                        let n = app.menu_items.len();
                        app.menu_selected = (app.menu_selected + n - 1) % n;
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                }
                0x28 => {
                    // ↓
                    if !app.menu_items.is_empty() {
                        let n = app.menu_items.len();
                        app.menu_selected = (app.menu_selected + 1) % n;
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                }
                0x24 => {
                    app.menu_selected = 0;
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                0x23 => {
                    if !app.menu_items.is_empty() {
                        app.menu_selected = app.menu_items.len() - 1;
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                }
                0x0D => {
                    let idx = app.menu_selected;
                    activate(app, idx);
                }
                0x1B => {
                    dismiss(app);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_CHAR => {
            // 吞掉键盘操作产生的字符/提示音
            let ch = wparam.0 as u32;
            if matches!(ch, 0x0D | 0x1B | 0x20) {
                LRESULT(0)
            } else {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
        WM_ACTIVATE => {
            if (wparam.0 & 0xFFFF) == 0 && app.in_menu && IsWindowVisible(hwnd).as_bool() {
                dismiss(app);
            }
            LRESULT(0)
        }
        WM_MOVE => {
            // 跟随移动：重抓玻璃
            refresh_surface(app, hwnd);
            LRESULT(0)
        }
        WM_SIZE => {
            let w = (lparam.0 & 0xFFFF) as i32;
            let h = ((lparam.0 >> 16) & 0xFFFF) as i32;
            apply_region(hwnd, w, h, CARD_RADIUS, app.scale);
            refresh_surface(app, hwnd);
            LRESULT(0)
        }
        WM_NCHITTEST => LRESULT(1), // HTCLIENT
        WM_DESTROY => {
            glass::invalidate(hwnd);
            app.menu_hwnd = HWND(ptr::null_mut());
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn create_window(app_ptr: *mut App) -> HWND {
    let app = &*app_ptr;
    let hmodule = GetModuleHandleW(None).unwrap_or_default();
    let hinstance = HINSTANCE(hmodule.0);
    let class_name = w!("QingTieMenu");
    let wc = WNDCLASSW {
        style: WNDCLASS_STYLES(0),
        lpfnWndProc: Some(menu_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinstance,
        hIcon: HICON(ptr::null_mut()),
        hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
        hbrBackground: windows::Win32::Graphics::Gdi::HBRUSH(ptr::null_mut()),
        lpszMenuName: PCWSTR::null(),
        lpszClassName: class_name,
    };
    let _ = RegisterClassW(&wc);
    let hwnd = match CreateWindowExW(
        WINDOW_EX_STYLE(0x0000_0080 | 0x0000_0008), // WS_EX_TOOLWINDOW | WS_EX_TOPMOST
        class_name,
        w!("轻贴菜单"),
        WINDOW_STYLE(0x8000_0000), // WS_POPUP
        0,
        0,
        ui::px(200.0, app.scale),
        ui::px(120.0, app.scale),
        None,
        None,
        Some(hinstance),
        None,
    ) {
        Ok(h) => h,
        Err(_) => return HWND(ptr::null_mut()),
    };
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, app_ptr as isize);
    let pref = DWMWCP_ROUND;
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_WINDOW_CORNER_PREFERENCE,
        &pref as *const _ as *const core::ffi::c_void,
        size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
    );
    hwnd
}

/// 打开自绘菜单并接管键盘/鼠标。`entry` 为 `Some` 表示行右键菜单（动作执行时使用该条目），托盘菜单传 `None`。
pub fn open(app: &mut App, items: Vec<MenuItem>, entry: Option<Entry>, x: i32, y: i32) {
    if items.is_empty() {
        return;
    }
    unsafe {
        if app.menu_hwnd.0.is_null() {
            app.menu_hwnd = create_window(app as *mut App);
            if app.menu_hwnd.0.is_null() {
                return;
            }
        }
        app.menu_items = items;
        app.menu_entry = entry;
        app.menu_selected = first_item(app);
        app.menu_pending = None;
        HOVER.with(|c| *c.borrow_mut() = None);

        let s = app.scale;
        let hdc = GetDC(Some(app.hwnd));
        let mut max_label = 0;
        let mut max_short = 0;
        if !hdc.0.is_null() {
            for it in &app.menu_items {
                let tw = ui::text_width(hdc, &it.label, &app.fonts.body);
                if tw > max_label {
                    max_label = tw;
                }
                let sw = ui::text_width(hdc, &it.shortcut, &app.fonts.meta);
                if sw > max_short {
                    max_short = sw;
                }
            }
            let _ = ReleaseDC(Some(app.hwnd), hdc);
        }
        let w = (ui::px(PAD_L + ICON_SIZE + ICON_GAP, s)
            + max_label
            + ui::px(SHORTCUT_GAP, s)
            + max_short
            + ui::px(PAD_R, s))
            .max(ui::px(196.0, s));
        let h = menu_height(app);

        // 收敛到鼠标所在显示器的工作区
        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let mon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let (mut nx, mut ny) = (x, y);
        if GetMonitorInfoW(mon, &mut mi).as_bool() {
            let wa = mi.rcWork;
            if nx + w > wa.right {
                nx = wa.right - w;
            }
            if ny + h > wa.bottom {
                ny = wa.bottom - h;
            }
            if nx < wa.left {
                nx = wa.left;
            }
            if ny < wa.top {
                ny = wa.top;
            }
        }
        app.in_menu = true;
        // 先定位但不显示：抓玻璃时不会抓到自己
        let _ = SetWindowPos(
            app.menu_hwnd,
            Some(HWND_TOPMOST),
            nx,
            ny,
            w,
            h,
            SWP_NOACTIVATE | SWP_NOZORDER,
        );
        apply_region(app.menu_hwnd, w, h, CARD_RADIUS, s);
        refresh_surface(app, app.menu_hwnd);
        let _ = ShowWindow(app.menu_hwnd, SW_SHOW);
        let _ = SetForegroundWindow(app.menu_hwnd);
        let _ = SetFocus(Some(app.menu_hwnd));
        SetCapture(app.menu_hwnd);
        let _ = InvalidateRect(Some(app.menu_hwnd), None, false);
        let _ = UpdateWindow(app.menu_hwnd);
    }
}

/// 关闭菜单（不触发动作），供外部销毁/切换时使用。
pub fn close(app: &mut App) {
    unsafe {
        dismiss(app);
    }
}
