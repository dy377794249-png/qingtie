//! v0.7.0 #8：自绘上下文菜单与托盘菜单。
//!
//! 独立弹出窗口（类名 `QingTieMenu`），复用 `ui::Theme` 令牌与字体；
//! 支持图标、快捷键列、危险项着色、键盘 ↑/↓/Home/End/Enter/Esc 与鼠标点击/点击外部关闭。

use std::mem::size_of;
use std::ptr;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWM_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreatePen, CreateSolidBrush, DeleteObject, EndPaint, GetDC, GetMonitorInfoW,
    GetStockObject, InvalidateRect, LineTo, MonitorFromPoint, MoveToEx, Polygon, ReleaseDC,
    SelectObject, UpdateWindow, DT_LEFT, DT_RIGHT, DT_VCENTER, HDC, HGDIOBJ, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, NULL_BRUSH, NULL_PEN, PAINTSTRUCT, PS_SOLID,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetClientRect, GetWindowLongPtrW, IsWindowVisible,
    PostMessageW, RegisterClassW, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, CS_DROPSHADOW, GWLP_USERDATA, HICON, HWND_TOPMOST, IDC_ARROW, LoadCursorW,
    SWP_SHOWWINDOW, SW_HIDE, SW_SHOW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_ACTIVATE, WM_CHAR,
    WM_DESTROY, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_NCHITTEST, WM_PAINT, WM_RBUTTONDOWN, WNDCLASSW,
};

use crate::model::Entry;
use crate::ui;
use crate::App;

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

fn draw_menu_icon(hdc: HDC, r: RECT, icon: Icon, color: COLORREF, s: f32) {
    let cx = (r.left + r.right) / 2;
    let cy = (r.top + r.bottom) / 2;
    match icon {
        Icon::Pin => unsafe { ui::draw_action_icon(hdc, r, 0, color, s) },
        Icon::Preview => unsafe { ui::draw_action_icon(hdc, r, 1, color, s) },
        Icon::Copy => unsafe { ui::draw_action_icon(hdc, r, 2, color, s) },
        Icon::Trash => unsafe { ui::draw_action_icon(hdc, r, 3, color, s) },
        Icon::Lock => unsafe {
            let body = RECT {
                left: cx - ui::px(5.0, s),
                top: cy - ui::px(1.0, s),
                right: cx + ui::px(5.0, s),
                bottom: cy + ui::px(6.0, s),
            };
            ui::stroke_round(hdc, body, ui::px(2.0, s), color, ui::px(1.4, s).max(1));
            let pen = CreatePen(PS_SOLID, ui::px(1.4, s).max(1), color);
            let old_p = SelectObject(hdc, HGDIOBJ(pen.0));
            let old_b = SelectObject(hdc, GetStockObject(NULL_BRUSH));
            let l = cx - ui::px(3.0, s);
            let rr = cx + ui::px(3.0, s);
            let top = cy - ui::px(5.0, s);
            let _ = MoveToEx(hdc, l, cy - ui::px(1.0, s), None);
            let _ = LineTo(hdc, l, top);
            let _ = LineTo(hdc, rr, top);
            let _ = LineTo(hdc, rr, cy - ui::px(1.0, s));
            SelectObject(hdc, old_p);
            SelectObject(hdc, old_b);
            let _ = DeleteObject(HGDIOBJ(pen.0));
            ui::fill_circle(hdc, cx, cy + ui::px(2.0, s), ui::px(1.2, s).max(1), color);
        },
        Icon::Queue(in_queue) => unsafe {
            let x0 = cx - ui::px(6.0, s);
            let x1 = cx + ui::px(1.0, s);
            for i in 0..3 {
                let y = cy - ui::px(4.0, s) + i * ui::px(4.0, s);
                ui::fill_rect(
                    hdc,
                    RECT { left: x0, top: y, right: x1, bottom: y + ui::px(1.4, s).max(1) },
                    color,
                );
            }
            let bx0 = cx + ui::px(3.0, s);
            let bx1 = cx + ui::px(8.0, s);
            let by = cy;
            let t = ui::px(1.4, s).max(1);
            ui::fill_rect(hdc, RECT { left: bx0, top: by - t / 2, right: bx1, bottom: by - t / 2 + t }, color);
            if !in_queue {
                ui::fill_rect(
                    hdc,
                    RECT {
                        left: (bx0 + bx1) / 2 - t / 2,
                        top: by - ui::px(2.5, s),
                        right: (bx0 + bx1) / 2 - t / 2 + t,
                        bottom: by + ui::px(2.5, s),
                    },
                    color,
                );
            }
        },
        Icon::Window => unsafe {
            let w = RECT {
                left: cx - ui::px(6.0, s),
                top: cy - ui::px(5.0, s),
                right: cx + ui::px(6.0, s),
                bottom: cy + ui::px(5.0, s),
            };
            ui::stroke_round(hdc, w, ui::px(2.0, s), color, ui::px(1.4, s).max(1));
            ui::fill_rect(
                hdc,
                RECT { left: w.left + ui::px(2.0, s), top: w.top + ui::px(3.0, s), right: w.right - ui::px(2.0, s), bottom: w.top + ui::px(4.0, s).max(1) },
                color,
            );
        },
        Icon::Density => unsafe {
            let x0 = cx - ui::px(6.0, s);
            let x1 = cx + ui::px(6.0, s);
            let mut y = cy - ui::px(5.5, s);
            for h in [3.5f32, 2.5, 1.5] {
                let hh = ui::px(h, s).max(1);
                ui::fill_round(
                    hdc,
                    RECT { left: x0, top: y, right: x1, bottom: y + hh },
                    ui::px(1.0, s),
                    color,
                );
                y += hh + ui::px(1.5, s).max(1);
            }
        },
        Icon::Pause => unsafe {
            for dx in [-3.0f32, 1.5] {
                let l = cx + ui::px(dx, s);
                ui::fill_rect(
                    hdc,
                    RECT {
                        left: l,
                        top: cy - ui::px(5.0, s),
                        right: l + ui::px(2.0, s).max(2),
                        bottom: cy + ui::px(5.0, s),
                    },
                    color,
                );
            }
        },
        Icon::Play => unsafe {
            let pts = [
                POINT { x: cx - ui::px(3.0, s), y: cy - ui::px(5.0, s) },
                POINT { x: cx + ui::px(5.0, s), y: cy },
                POINT { x: cx - ui::px(3.0, s), y: cy + ui::px(5.0, s) },
            ];
            let brush = CreateSolidBrush(color);
            let old_b = SelectObject(hdc, HGDIOBJ(brush.0));
            let old_p = SelectObject(hdc, GetStockObject(NULL_PEN));
            let _ = Polygon(hdc, &pts);
            SelectObject(hdc, old_b);
            SelectObject(hdc, old_p);
            let _ = DeleteObject(HGDIOBJ(brush.0));
        },
        Icon::Gear => unsafe {
            ui::stroke_circle(hdc, cx, cy, ui::px(4.0, s), color, ui::px(1.4, s).max(1));
            let pen = CreatePen(PS_SOLID, ui::px(1.4, s).max(1), color);
            let old_p = SelectObject(hdc, HGDIOBJ(pen.0));
            for k in 0..8 {
                let a = (k as f32) * std::f32::consts::PI / 4.0;
                let r0 = ui::px(4.5, s) as f32;
                let r1 = ui::px(6.5, s) as f32;
                let _ = MoveToEx(hdc, cx + (a.cos() * r0) as i32, cy + (a.sin() * r0) as i32, None);
                let _ = LineTo(hdc, cx + (a.cos() * r1) as i32, cy + (a.sin() * r1) as i32);
            }
            SelectObject(hdc, old_p);
            let _ = DeleteObject(HGDIOBJ(pen.0));
            ui::fill_circle(hdc, cx, cy, ui::px(1.2, s).max(1), color);
        },
        Icon::Info => unsafe {
            ui::stroke_circle(hdc, cx, cy, ui::px(6.0, s), color, ui::px(1.4, s).max(1));
            ui::fill_circle(hdc, cx, cy - ui::px(3.0, s), ui::px(1.2, s).max(1), color);
            ui::fill_rect(
                hdc,
                RECT {
                    left: cx - ui::px(0.8, s),
                    top: cy - ui::px(1.0, s),
                    right: cx + ui::px(1.2, s).max(1),
                    bottom: cy + ui::px(4.0, s),
                },
                color,
            );
        },
        Icon::Quit => unsafe {
            let door = RECT {
                left: cx - ui::px(5.0, s),
                top: cy - ui::px(5.0, s),
                right: cx + ui::px(1.0, s),
                bottom: cy + ui::px(5.0, s),
            };
            ui::stroke_round(hdc, door, ui::px(1.5, s), color, ui::px(1.4, s).max(1));
            let pen = CreatePen(PS_SOLID, ui::px(1.5, s).max(1), color);
            let old_p = SelectObject(hdc, HGDIOBJ(pen.0));
            let _ = MoveToEx(hdc, cx + ui::px(1.0, s), cy, None);
            let _ = LineTo(hdc, cx + ui::px(7.0, s), cy);
            let _ = MoveToEx(hdc, cx + ui::px(4.0, s), cy - ui::px(3.0, s), None);
            let _ = LineTo(hdc, cx + ui::px(7.0, s), cy);
            let _ = LineTo(hdc, cx + ui::px(4.0, s), cy + ui::px(3.0, s));
            SelectObject(hdc, old_p);
            let _ = DeleteObject(HGDIOBJ(pen.0));
        },
    }
}

fn paint(app: &App, hwnd: HWND, hdc: HDC) {
    let th = &app.theme;
    let s = app.scale;
    let mut rc = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut rc);
        ui::fill_rect(hdc, RECT { left: 0, top: 0, right: rc.right, bottom: rc.bottom }, th.bg);
        let outer = RECT { left: 0, top: 0, right: rc.right - 1, bottom: rc.bottom - 1 };
        ui::stroke_round(hdc, outer, ui::px(10.0, s), th.separator, 1);
    }
    let w = rc.right;
    let mut max_short = 0;
    unsafe {
        for it in &app.menu_items {
            let tw = ui::text_width(hdc, &it.shortcut, &app.fonts.meta);
            if tw > max_short {
                max_short = tw;
            }
        }
    }
    for (i, it) in app.menu_items.iter().enumerate() {
        if let Some(sy) = separator_y(app, i) {
            unsafe {
                ui::fill_rect(
                    hdc,
                    RECT { left: ui::px(10.0, s), top: sy, right: w - ui::px(10.0, s), bottom: sy + 1 },
                    th.separator,
                );
            }
        }
        let r = item_rect(app, i, w);
        let selected = i == app.menu_selected;
        if selected {
            unsafe {
                ui::fill_round(hdc, r, ui::px(6.0, s), th.selected);
            }
        }
        let fg = if selected {
            th.selected_text
        } else if it.danger {
            th.danger_text
        } else {
            th.text
        };
        let icon_fg = if selected {
            th.selected_text
        } else if it.danger {
            th.danger_text
        } else {
            th.secondary
        };
        let shortcut_fg = if selected {
            th.selected_text
        } else if it.danger {
            th.danger_text
        } else {
            th.secondary
        };
        let isz = ui::px(ICON_SIZE, s);
        let ir = RECT {
            left: r.left + ui::px(9.0, s),
            top: (r.top + r.bottom) / 2 - isz / 2,
            right: r.left + ui::px(9.0, s) + isz,
            bottom: (r.top + r.bottom) / 2 + isz / 2,
        };
        draw_menu_icon(hdc, ir, it.icon, icon_fg, s);
        let label_l = ir.right + ui::px(ICON_GAP, s);
        let short_r = w - ui::px(PAD_R, s);
        let short_l = short_r - max_short;
        let label_r = short_l - if max_short > 0 { ui::px(10.0, s) } else { 0 };
        let lr = RECT { left: label_l, top: r.top, right: label_r, bottom: r.bottom };
        unsafe {
            ui::draw_text(hdc, &it.label, lr, &app.fonts.body, fg, DT_LEFT | DT_VCENTER);
            if !it.shortcut.is_empty() {
                ui::draw_text(
                    hdc,
                    &it.shortcut,
                    RECT { left: short_l, top: r.top, right: short_r, bottom: r.bottom },
                    &app.fonts.meta,
                    shortcut_fg,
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
                if idx != app.menu_selected {
                    app.menu_selected = idx;
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            }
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
        WM_NCHITTEST => LRESULT(1), // HTCLIENT
        WM_DESTROY => {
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
        style: CS_DROPSHADOW,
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
        let _ = SetWindowPos(
            app.menu_hwnd,
            Some(HWND_TOPMOST),
            nx,
            ny,
            w,
            h,
            SWP_SHOWWINDOW,
        );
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

