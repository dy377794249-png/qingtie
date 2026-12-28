//! 自定义自动规则编辑窗口（Issue #16）
//!
//! 轻量自绘窗口：上半部分是规则列表（支持滚轮翻页与点击选中），下半部分是
//! 关键词 / 标签输入框与「自动置顶」「启用」两个 iOS 开关，底部提供新建、删除、
//! 保存与关闭。输入框使用原生 EDIT 子控件以支持中文输入法。
//!
//! v0.12 材质与主面板 / 设置窗同一套 Apple 令牌：外壳挂真背景毛玻璃（`crate::glass`）与
//! 窗外柔和投影（`crate::shadow`）；圆角 20 浮层卡片、圆角 10 字段、淡蓝胶囊选中行、
//! 绿轨 iOS 开关、主次 / 危险按钮，hover / pressed / focus 态补齐。

use std::cell::{Cell, RefCell};
use std::ptr;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWM_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateRoundRectRgn, EndPaint, GetMonitorInfoW, InvalidateRect,
    MonitorFromPoint, MonitorFromWindow, ScreenToClient, SetBkColor, SetTextColor, SetWindowRgn,
    HBRUSH, HDC, MONITORINFO, MONITOR_DEFAULTTONEAREST, PAINTSTRUCT,
    DT_CENTER, DT_LEFT, DT_RIGHT, DT_VCENTER, DT_END_ELLIPSIS,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, CreateWindowExW, DefWindowProcW, GetCursorPos, GetWindowLongPtrW,
    GetWindowRect, GetWindowTextLengthW, GetWindowTextW, IsWindowVisible, LoadCursorW,
    RegisterClassW, SendMessageW, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos,
    SetWindowTextW, ShowWindow, CS_DROPSHADOW, GWLP_USERDATA, GWLP_WNDPROC,
    HWND_TOPMOST, IDC_ARROW, SWP_NOACTIVATE, SWP_NOZORDER, SW_HIDE, SW_SHOW, WINDOW_EX_STYLE,
    WINDOW_STYLE, WM_CLOSE, WM_CTLCOLOREDIT, WM_DESTROY, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_MOVE, WM_NCHITTEST, WM_PAINT,
    WM_SETFONT, WM_SIZE, WNDCLASSW, WNDPROC,
};

use crate::model::{
    CustomRule, MAX_CUSTOM_RULES, MAX_RULE_KEYWORD_CHARS, MAX_RULE_TAG_CHARS,
};
use crate::ui;
use crate::visual::{colorref, mix, over, rgb, Gfx, Palette};
use crate::{glass, shadow, App};

const WIN_W: f32 = 540.0;
const WIN_H: f32 = 520.0;
const LIST_TOP: f32 = 80.0;
const LIST_ROWS: usize = 5;
const LIST_ROW_H: f32 = 40.0;
const LIST_H: f32 = 200.0;
const FORM_TOP: f32 = 304.0;
const FORM_BOTTOM: f32 = 448.0;
const KEY_EDIT: (f32, f32, f32, f32) = (120.0, 318.0, 506.0, 346.0);
const TAG_EDIT: (f32, f32, f32, f32) = (120.0, 362.0, 506.0, 390.0);
const CHK_PIN: (f32, f32, f32, f32) = (40.0, 406.0, 184.0, 434.0);
const CHK_ENABLED: (f32, f32, f32, f32) = (196.0, 406.0, 300.0, 434.0);
const BTN_NEW: (f32, f32, f32, f32) = (24.0, 462.0, 88.0, 494.0);
const BTN_DEL: (f32, f32, f32, f32) = (96.0, 462.0, 160.0, 494.0);
const BTN_SAVE: (f32, f32, f32, f32) = (338.0, 462.0, 434.0, 494.0);
const BTN_CLOSE: (f32, f32, f32, f32) = (444.0, 462.0, 516.0, 494.0);
const BTN_CLOSE_X: (f32, f32, f32, f32) = (488.0, 16.0, 516.0, 44.0);

/// iOS 开关：轨道 51×31，白色圆形滑块带轻阴影
const SW_W: f32 = 51.0;
const SW_H: f32 = 31.0;
const SW_KNOB: f32 = 27.0;
/// 窗口圆角半径（逻辑像素）
const CARD_RADIUS: f32 = 20.0;

const EM_SETLIMITTEXT: u32 = 0x00C5;
const EM_SETCUEBANNER: u32 = 0x1501;
const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_EXITSIZEMOVE: u32 = 0x0232;
const WM_DPICHANGED: u32 = 0x02E0;

// 控件编号：0 关闭× / 1 新建 / 2 删除 / 3 保存 / 4 关闭 / 5 置顶开关 / 6 启用开关
thread_local! {
    static HOVER: RefCell<Option<u8>> = RefCell::new(None);
    static PRESSED: RefCell<Option<u8>> = RefCell::new(None);
    static ROW_HOVER: RefCell<Option<usize>> = RefCell::new(None);
    static FOCUS: Cell<u8> = Cell::new(3);
}

fn rect_px(r: (f32, f32, f32, f32), s: f32) -> RECT {
    RECT {
        left: ui::px(r.0, s),
        top: ui::px(r.1, s),
        right: ui::px(r.2, s),
        bottom: ui::px(r.3, s),
    }
}

fn contains(r: RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

fn edit_rect(kind: u8, s: f32) -> RECT {
    let r = if kind == 0 {
        KEY_EDIT
    } else {
        TAG_EDIT
    };
    // 输入框在绘制边框内缩 2px，避免压到描边
    let d = ui::px(2.0, s);
    let mut out = rect_px(r, s);
    out.left += d;
    out.top += d;
    out.right -= d;
    out.bottom -= d;
    out
}

fn row_rect(i: usize, s: f32) -> RECT {
    rect_px(
        (32.0, LIST_TOP + i as f32 * LIST_ROW_H, WIN_W - 32.0, LIST_TOP + (i as f32 + 1.0) * LIST_ROW_H),
        s,
    )
}

fn list_scroll_max(app: &App) -> usize {
    app.config.custom_rules.len().saturating_sub(LIST_ROWS)
}

fn clamp_rules_scroll(app: &mut App) {
    let max = list_scroll_max(app);
    if app.rules_scroll > max {
        app.rules_scroll = max;
    }
}

fn set_edit(hwnd: HWND, text: &str) {
    let w: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let _ = SetWindowTextW(hwnd, PCWSTR(w.as_ptr()));
    }
}

unsafe fn get_edit_text(hwnd: HWND) -> String {
    let len = GetWindowTextLengthW(hwnd).max(0) as usize;
    if len == 0 {
        return String::new();
    }
    let mut buf = vec![0u16; len + 1];
    let n = GetWindowTextW(hwnd, &mut buf).max(0) as usize;
    String::from_utf16_lossy(&buf[..n.min(buf.len())])
}

unsafe fn sync_edit_positions(app: &App) {
    let s = app.scale;
    for (hwnd, kind) in [(app.rules_key_edit, 0u8), (app.rules_tag_edit, 1u8)] {
        if hwnd.0.is_null() {
            continue;
        }
        let r = edit_rect(kind, s);
        let _ = SetWindowPos(
            hwnd,
            None,
            r.left,
            r.top,
            (r.right - r.left).max(1),
            (r.bottom - r.top).max(1),
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

fn invalidate(app: &App) {
    if !app.rules_hwnd.0.is_null() {
        unsafe {
            let _ = InvalidateRect(Some(app.rules_hwnd), None, false);
        }
    }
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

/// 刷新玻璃抓屏缓存并同步窗外投影（调用时窗口应尚未显示，避免抓到自己）。
unsafe fn refresh_surface(app: &App, hwnd: HWND) {
    let mut rc = RECT::default();
    let _ = GetWindowRect(hwnd, &mut rc);
    let _ = glass::refresh(hwnd, rc, app.theme.dark, app.scale);
    shadow::sync(hwnd, CARD_RADIUS, app.theme.dark);
}

fn load_form(app: &mut App, idx: Option<usize>) {
    app.rules_sel = idx;
    let (kw, tag, pin, en) = if let Some(i) = idx {
        app.config
            .custom_rules
            .get(i)
            .map(|r| (r.keyword.clone(), r.tag.clone(), r.auto_pin, r.enabled))
            .unwrap_or_default()
    } else {
        (String::new(), String::new(), true, true)
    };
    app.rules_pin = pin;
    app.rules_enabled = en;
    set_edit(app.rules_key_edit, &kw);
    set_edit(app.rules_tag_edit, &tag);
}

fn new_form(app: &mut App) {
    app.rules_sel = None;
    app.rules_pin = true;
    app.rules_enabled = true;
    app.rules_msg = None;
    set_edit(app.rules_key_edit, "");
    set_edit(app.rules_tag_edit, "");
    invalidate(app);
}

pub fn hide(app: &mut App) {
    if !app.rules_hwnd.0.is_null() {
        unsafe {
            let _ = ShowWindow(app.rules_hwnd, SW_HIDE);
            shadow::hide(app.rules_hwnd);
            glass::invalidate(app.rules_hwnd);
        }
    }
    HOVER.with(|c| *c.borrow_mut() = None);
    PRESSED.with(|c| *c.borrow_mut() = None);
    ROW_HOVER.with(|c| *c.borrow_mut() = None);
    crate::settings::invalidate(app);
}

fn close(app: &mut App) {
    hide(app);
    if !app.settings_hwnd.0.is_null()
        && unsafe { IsWindowVisible(app.settings_hwnd).as_bool() }
    {
        unsafe {
            let _ = SetForegroundWindow(app.settings_hwnd);
        }
    }
}

pub fn open(app: &mut App) {
    unsafe {
        if app.rules_hwnd.0.is_null() {
            app.rules_hwnd = create_window(app as *mut App);
            if app.rules_hwnd.0.is_null() {
                return;
            }
        }
        app.rules_sel = None;
        app.rules_scroll = 0;
        app.rules_msg = None;
        clamp_rules_scroll(app);
        new_form(app);
        sync_edit_positions(app);
        HOVER.with(|c| *c.borrow_mut() = None);
        PRESSED.with(|c| *c.borrow_mut() = None);
        ROW_HOVER.with(|c| *c.borrow_mut() = None);
        FOCUS.with(|c| c.set(3));

        let s = app.scale;
        let w = ui::px(WIN_W, s);
        let h = ui::px(WIN_H, s);
        let owner = if !app.settings_hwnd.0.is_null() {
            app.settings_hwnd
        } else {
            app.hwnd
        };
        let mut wr = RECT::default();
        let _ = GetWindowRect(owner, &mut wr);
        let mon = if wr.right > wr.left {
            MonitorFromWindow(owner, MONITOR_DEFAULTTONEAREST)
        } else {
            let mut pt = windows::Win32::Foundation::POINT::default();
            let _ = GetCursorPos(&mut pt);
            MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST)
        };
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let (mut ml, mut mt, mut mr, mut mb) = (0, 0, 1920, 1080);
        if GetMonitorInfoW(mon, &mut mi).as_bool() {
            ml = mi.rcWork.left;
            mt = mi.rcWork.top;
            mr = mi.rcWork.right;
            mb = mi.rcWork.bottom;
        }
        let x = if wr.right > wr.left {
            (wr.left + wr.right - w) / 2
        } else {
            ml + (mr - ml - w) / 2
        };
        let y = if wr.bottom > wr.top {
            (wr.top + wr.bottom - h) / 2
        } else {
            mt + (mb - mt - h) / 2
        };
        let x = x.clamp(ml, (mr - w).max(ml));
        let y = y.clamp(mt, (mb - h).max(mt));
        // 先定位但不显示：抓玻璃时不会抓到自己
        let _ = SetWindowPos(
            app.rules_hwnd,
            Some(HWND_TOPMOST),
            x,
            y,
            w,
            h,
            SWP_NOACTIVATE | SWP_NOZORDER,
        );
        apply_region(app.rules_hwnd, w, h, CARD_RADIUS, s);
        refresh_surface(app, app.rules_hwnd);
        let _ = ShowWindow(app.rules_hwnd, SW_SHOW);
        shadow::sync(app.rules_hwnd, CARD_RADIUS, app.theme.dark);
        let _ = SetForegroundWindow(app.rules_hwnd);
        let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(app.rules_key_edit));
        let _ = InvalidateRect(Some(app.rules_hwnd), None, false);
    }
}

fn save_rule(app: &mut App) {
    let kw = unsafe { get_edit_text(app.rules_key_edit) }.trim().to_string();
    let tag = unsafe { get_edit_text(app.rules_tag_edit) }.trim().to_string();
    if kw.is_empty() || tag.is_empty() {
        app.rules_msg = Some(("请填写关键词和标签".into(), true));
        invalidate(app);
        return;
    }
    if kw.chars().count() > MAX_RULE_KEYWORD_CHARS {
        app.rules_msg = Some((format!("关键词最多 {MAX_RULE_KEYWORD_CHARS} 个字"), true));
        invalidate(app);
        return;
    }
    if tag.chars().count() > MAX_RULE_TAG_CHARS {
        app.rules_msg = Some((format!("标签最多 {MAX_RULE_TAG_CHARS} 个字"), true));
        invalidate(app);
        return;
    }
    let rule = CustomRule {
        keyword: kw,
        tag,
        auto_pin: app.rules_pin,
        enabled: app.rules_enabled,
    };
    let new_sel;
    if let Some(i) = app.rules_sel {
        if i >= app.config.custom_rules.len() {
            app.rules_sel = None;
            app.rules_msg = Some(("请重新选择要修改的规则".into(), true));
            invalidate(app);
            return;
        }
        app.config.custom_rules[i] = rule;
        new_sel = i;
        app.rules_msg = Some(("已保存修改，之后的复制按新规则处理".into(), false));
    } else {
        if app.config.custom_rules.len() >= MAX_CUSTOM_RULES {
            app.rules_msg = Some((format!("最多保存 {MAX_CUSTOM_RULES} 条自定义规则"), true));
            invalidate(app);
            return;
        }
        app.config.custom_rules.push(rule);
        new_sel = app.config.custom_rules.len() - 1;
        app.rules_msg = Some(("已新增规则，之后的复制按新规则处理".into(), false));
    }
    app.config.save(&app.store.data_dir);
    app.rules_sel = Some(new_sel);
    let max = app.config.custom_rules.len().saturating_sub(LIST_ROWS);
    if new_sel >= app.rules_scroll + LIST_ROWS {
        app.rules_scroll = new_sel.saturating_sub(LIST_ROWS - 1).min(max);
    }
    clamp_rules_scroll(app);
    crate::settings::invalidate(app);
    invalidate(app);
}

fn delete_rule(app: &mut App) {
    let Some(i) = app.rules_sel else {
        app.rules_msg = Some(("请先点击列表选中一条规则".into(), true));
        invalidate(app);
        return;
    };
    if i >= app.config.custom_rules.len() {
        return;
    }
    app.config.custom_rules.remove(i);
    app.config.save(&app.store.data_dir);
    clamp_rules_scroll(app);
    new_form(app);
    app.rules_msg = Some(("已删除规则".into(), false));
    crate::settings::invalidate(app);
    invalidate(app);
}

/// 命中控件编号；返回 None 表示空白处
fn control_hit(app: &App, x: i32, y: i32) -> Option<u8> {
    let s = app.scale;
    if contains(rect_px(BTN_CLOSE_X, s), x, y) {
        Some(0)
    } else if contains(rect_px(BTN_NEW, s), x, y) {
        Some(1)
    } else if contains(rect_px(BTN_DEL, s), x, y) {
        Some(2)
    } else if contains(rect_px(BTN_SAVE, s), x, y) {
        Some(3)
    } else if contains(rect_px(BTN_CLOSE, s), x, y) {
        Some(4)
    } else if contains(rect_px(CHK_PIN, s), x, y) {
        Some(5)
    } else if contains(rect_px(CHK_ENABLED, s), x, y) {
        Some(6)
    } else {
        None
    }
}

fn handle_click(app: &mut App, x: i32, y: i32) {
    let s = app.scale;
    if contains(rect_px(BTN_CLOSE_X, s), x, y) || contains(rect_px(BTN_CLOSE, s), x, y) {
        close(app);
        return;
    }
    // 规则列表：点击选中并回填表单
    let n = app.config.custom_rules.len();
    for vis in 0..LIST_ROWS.min(n.saturating_sub(app.rules_scroll)) {
        let idx = app.rules_scroll + vis;
        if contains(row_rect(vis, s), x, y) {
            load_form(app, Some(idx));
            app.rules_msg = None;
            invalidate(app);
            return;
        }
    }
    if contains(rect_px(CHK_PIN, s), x, y) {
        app.rules_pin = !app.rules_pin;
        invalidate(app);
        return;
    }
    if contains(rect_px(CHK_ENABLED, s), x, y) {
        app.rules_enabled = !app.rules_enabled;
        invalidate(app);
        return;
    }
    if contains(rect_px(BTN_NEW, s), x, y) {
        new_form(app);
        return;
    }
    if contains(rect_px(BTN_DEL, s), x, y) {
        delete_rule(app);
        return;
    }
    if contains(rect_px(BTN_SAVE, s), x, y) {
        save_rule(app);
        return;
    }
}

/// 按钮绘制：role 0 主操作 / 1 危险 / 2 次要；补齐 hover / pressed / focus 态。
unsafe fn draw_btn(
    hdc: HDC,
    r: RECT,
    text: &str,
    role: u8,
    hover: bool,
    pressed: bool,
    focus: bool,
    app: &App,
) {
    let pal = Palette::of(app.theme.dark);
    let g = Gfx::new(hdc);
    let rad = ui::px(10.0, app.scale) as f32;
    let (fill, fg, border) = match role {
        0 => {
            let fill = if pressed {
                mix(pal.primary, rgb(0, 0, 0), 0.14)
            } else if hover {
                mix(pal.primary, rgb(255, 255, 255), 0.06)
            } else {
                pal.primary
            };
            (fill, pal.primary_text, None)
        }
        1 => {
            let fill = if pressed {
                mix(pal.danger_fill, rgb(0, 0, 0), 0.14)
            } else if hover {
                mix(pal.danger_fill, rgb(255, 255, 255), 0.06)
            } else {
                pal.danger_fill
            };
            (fill, pal.primary_text, None)
        }
        _ => {
            let base = pal.keycap_bg;
            let fill = if pressed {
                over(base, pal.selected_soft)
            } else if hover {
                over(base, pal.hover)
            } else {
                base
            };
            (fill, pal.text, Some(pal.keycap_border))
        }
    };
    if let Some(g) = &g {
        g.fill_round(
            r.left as f32, r.top as f32,
            (r.right - r.left) as f32, (r.bottom - r.top) as f32,
            rad, fill,
        );
        if let Some(b) = border {
            g.stroke_round(
                r.left as f32, r.top as f32,
                (r.right - r.left) as f32, (r.bottom - r.top) as f32,
                rad, 1.0, b,
            );
        }
        if focus {
            g.stroke_round(
                r.left as f32 - 1.5, r.top as f32 - 1.5,
                (r.right - r.left) as f32 + 3.0, (r.bottom - r.top) as f32 + 3.0,
                rad, 2.0, pal.focus_ring,
            );
        }
    }
    ui::draw_text(hdc, text, r, &app.fonts.badge, colorref(fg), DT_CENTER | DT_VCENTER);
}

/// iOS 开关：轨道圆角全圆，白色圆形滑块带轻阴影；标签在开关左侧。
unsafe fn draw_switch(app: &App, g: &Option<Gfx>, hdc: HDC, r: RECT, label: &str, on: bool) {
    let pal = Palette::of(app.theme.dark);
    let s = app.scale;
    let Some(g) = g else { return };
    let tw = ui::px(SW_W, s) as f32;
    let th = ui::px(SW_H, s) as f32;
    let tx = r.right as f32 - tw;
    let ty = r.top as f32 + ((r.bottom - r.top) as f32 - th) / 2.0;
    let track = if on { pal.track_on } else { pal.track };
    g.fill_round(tx, ty, tw, th, th / 2.0, track);
    let kr = ui::px(SW_KNOB, s) as f32 / 2.0;
    let kx = if on { tx + tw - kr - ui::px(2.0, s) as f32 } else { tx + ui::px(2.0, s) as f32 + kr };
    let ky = ty + th / 2.0;
    g.shadow_round(kx - kr, ky - kr, kr * 2.0, kr * 2.0, kr, 2.0, pal.thumb_shadow, 0.5);
    g.fill_circle(kx, ky, kr, pal.switch_knob);

    let lr = RECT {
        left: r.left,
        top: r.top,
        right: (tx - ui::px(10.0, s) as f32).max(r.left as f32) as i32,
        bottom: r.bottom,
    };
    ui::draw_text(hdc, label, lr, &app.fonts.body, colorref(pal.text), DT_LEFT | DT_VCENTER);
}

unsafe fn paint(app: &App, hdc: HDC) {
    let pal = Palette::of(app.theme.dark);
    let s = app.scale;
    let (w, h) = (ui::px(WIN_W, s), ui::px(WIN_H, s));
    let full = RECT { left: 0, top: 0, right: w, bottom: h };
    let g = Gfx::new(hdc);

    // 外壳：真毛玻璃铺底；无缓存时退回不透明窗口底。
    let glass_ok = glass::paint_full(app.rules_hwnd, hdc, w, h);
    if !glass_ok {
        if let Some(g) = &g {
            g.fill_rect(0.0, 0.0, w as f32, h as f32, pal.window_bg);
        } else {
            ui::fill_rect(hdc, full, colorref(pal.window_bg));
        }
    }

    let title_r = rect_px((24.0, 14.0, WIN_W - 70.0, 44.0), s);
    ui::draw_text(hdc, "自定义自动规则", title_r, &app.fonts.heading, colorref(pal.text), DT_LEFT | DT_VCENTER);
    let desc_r = rect_px((24.0, 44.0, WIN_W - 24.0, 68.0), s);
    ui::draw_text(
        hdc,
        "文本包含关键词即追加标签，可选自动置顶；多条命中全部生效。需开启「自动规则」。",
        desc_r,
        &app.fonts.small,
        colorref(pal.text_secondary),
        DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS,
    );
    let close_x = rect_px(BTN_CLOSE_X, s);
    let hover = HOVER.with(|c| *c.borrow());
    let pressed = PRESSED.with(|c| *c.borrow());
    let focus = FOCUS.with(|c| c.get());
    draw_btn(
        hdc, close_x, "×", 2,
        hover == Some(0), pressed == Some(0), focus == 0, app,
    );

    // 规则列表卡片（内阴影 + 顶部亮边 + 极淡描边，保持高不透明）
    let list_card = rect_px((24.0, LIST_TOP, WIN_W - 24.0, LIST_TOP + LIST_H), s);
    if let Some(g) = &g {
        g.shadow_round(
            list_card.left as f32, list_card.top as f32,
            (list_card.right - list_card.left) as f32, (list_card.bottom - list_card.top) as f32,
            14.0, 6.0, pal.card_shadow, 0.35,
        );
        g.fill_round(
            list_card.left as f32, list_card.top as f32,
            (list_card.right - list_card.left) as f32, (list_card.bottom - list_card.top) as f32,
            14.0, pal.content_bg,
        );
        g.stroke_round(
            list_card.left as f32, list_card.top as f32,
            (list_card.right - list_card.left) as f32, (list_card.bottom - list_card.top) as f32,
            14.0, 1.0, pal.content_border,
        );
        g.line(
            list_card.left as f32 + 10.0, list_card.top as f32 + 1.0,
            list_card.right as f32 - 10.0, list_card.top as f32 + 1.0,
            1.0, pal.shell_highlight,
        );
    }
    let n = app.config.custom_rules.len();
    if n == 0 {
        ui::draw_text(
            hdc,
            "还没有自定义规则，在下方填写关键词和标签后点「新增」。",
            list_card,
            &app.fonts.meta,
            colorref(pal.text_secondary),
            DT_CENTER | DT_VCENTER,
        );
    } else {
        let end = (app.rules_scroll + LIST_ROWS).min(n);
        for vis in 0..(end - app.rules_scroll) {
            let idx = app.rules_scroll + vis;
            let rule = &app.config.custom_rules[idx];
            let row = row_rect(vis, s);
            let selected = app.rules_sel == Some(idx);
            let row_hover = ROW_HOVER.with(|c| *c.borrow()) == Some(vis);
            let rr = RECT {
                left: row.left + ui::px(4.0, s),
                top: row.top + ui::px(2.0, s),
                right: row.right - ui::px(4.0, s),
                bottom: row.bottom - ui::px(2.0, s),
            };
            if selected {
                if let Some(g) = &g {
                    g.fill_round(
                        rr.left as f32, rr.top as f32,
                        (rr.right - rr.left) as f32, (rr.bottom - rr.top) as f32,
                        8.0, pal.selected_soft,
                    );
                }
            } else if row_hover {
                if let Some(g) = &g {
                    g.fill_round(
                        rr.left as f32, rr.top as f32,
                        (rr.right - rr.left) as f32, (rr.bottom - rr.top) as f32,
                        8.0, over(pal.content_bg, pal.hover),
                    );
                }
            }
            let tag = rule.tag.trim();
            let tw = ui::text_width(hdc, tag, &app.fonts.badge) + ui::px(16.0, s);
            let tag_r = RECT {
                left: rr.left + ui::px(8.0, s),
                top: rr.top + ui::px(6.0, s),
                right: rr.left + ui::px(8.0, s) + tw.min(ui::px(120.0, s)),
                bottom: rr.bottom - ui::px(6.0, s),
            };
            if let Some(g) = &g {
                g.fill_round(tag_r.left as f32, tag_r.top as f32, (tag_r.right - tag_r.left) as f32, (tag_r.bottom - tag_r.top) as f32, 6.0, pal.keycap_bg);
            }
            ui::draw_text(hdc, tag, tag_r, &app.fonts.badge, colorref(pal.text_secondary), DT_CENTER | DT_VCENTER);

            // 右侧状态徽标（启用/停用 + 置顶）
            let mut right = rr.right - ui::px(8.0, s);
            let badge_h = ui::px(22.0, s);
            let badge_top = rr.top + ((rr.bottom - rr.top) - badge_h) / 2;
            if !rule.enabled {
                let bw = ui::px(44.0, s);
                let br = RECT { left: right - bw, top: badge_top, right, bottom: badge_top + badge_h };
                if let Some(g) = &g {
                    g.fill_round(br.left as f32, br.top as f32, (br.right - br.left) as f32, (br.bottom - br.top) as f32, 6.0, pal.keycap_bg);
                }
                ui::draw_text(hdc, "停用", br, &app.fonts.badge, colorref(pal.text_secondary), DT_CENTER | DT_VCENTER);
                right -= bw + ui::px(6.0, s);
            }
            if rule.auto_pin {
                let bw = ui::px(44.0, s);
                let br = RECT { left: right - bw, top: badge_top, right, bottom: badge_top + badge_h };
                if let Some(g) = &g {
                    g.fill_round(br.left as f32, br.top as f32, (br.right - br.left) as f32, (br.bottom - br.top) as f32, 6.0, pal.selected_soft);
                }
                ui::draw_text(hdc, "置顶", br, &app.fonts.badge, colorref(pal.accent), DT_CENTER | DT_VCENTER);
                right -= bw + ui::px(6.0, s);
            }
            let kw_r = RECT {
                left: tag_r.right + ui::px(10.0, s),
                top: rr.top,
                right: (right - ui::px(6.0, s)).max(tag_r.right + ui::px(12.0, s)),
                bottom: rr.bottom,
            };
            let kw_color = if rule.enabled { pal.text } else { pal.text_secondary };
            ui::draw_text(hdc, &rule.keyword, kw_r, &app.fonts.body, colorref(kw_color), DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
        }
    }
    let cap = if n > LIST_ROWS {
        format!("共 {n} 条 · 滚轮翻页（第 {}-{} 条）", app.rules_scroll + 1, (app.rules_scroll + LIST_ROWS).min(n))
    } else {
        format!("共 {n} 条自定义规则（上限 {MAX_CUSTOM_RULES} 条）")
    };
    let cap_r = rect_px((24.0, LIST_TOP + LIST_H + 2.0, WIN_W - 24.0, LIST_TOP + LIST_H + 20.0), s);
    ui::draw_text(hdc, &cap, cap_r, &app.fonts.small, colorref(pal.text_secondary), DT_LEFT | DT_VCENTER);

    // 表单卡片（内阴影 + 顶部亮边）
    let form_card = rect_px((24.0, FORM_TOP, WIN_W - 24.0, FORM_BOTTOM), s);
    if let Some(g) = &g {
        g.shadow_round(
            form_card.left as f32, form_card.top as f32,
            (form_card.right - form_card.left) as f32, (form_card.bottom - form_card.top) as f32,
            14.0, 6.0, pal.card_shadow, 0.35,
        );
        g.fill_round(
            form_card.left as f32, form_card.top as f32,
            (form_card.right - form_card.left) as f32, (form_card.bottom - form_card.top) as f32,
            14.0, pal.content_bg,
        );
        g.stroke_round(
            form_card.left as f32, form_card.top as f32,
            (form_card.right - form_card.left) as f32, (form_card.bottom - form_card.top) as f32,
            14.0, 1.0, pal.content_border,
        );
        g.line(
            form_card.left as f32 + 10.0, form_card.top as f32 + 1.0,
            form_card.right as f32 - 10.0, form_card.top as f32 + 1.0,
            1.0, pal.shell_highlight,
        );
    }
    let label_l = rect_px((40.0, KEY_EDIT.1, 112.0, KEY_EDIT.3), s);
    ui::draw_text(hdc, "关键词", label_l, &app.fonts.body, colorref(pal.text), DT_LEFT | DT_VCENTER);
    let label_t = rect_px((40.0, TAG_EDIT.1, 112.0, TAG_EDIT.3), s);
    ui::draw_text(hdc, "标签", label_t, &app.fonts.body, colorref(pal.text), DT_LEFT | DT_VCENTER);
    // 输入框描边（原生 EDIT 子控件居中覆盖在框内，底与卡片 field 底区分）
    for kind in [0u8, 1u8] {
        let r = edit_rect(kind, s);
        if let Some(g) = &g {
            g.fill_round(r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32, 10.0, pal.field_bg);
            g.stroke_round(r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32, 10.0, 1.0, pal.field_border);
        }
    }
    draw_switch(app, &g, hdc, rect_px(CHK_PIN, s), "自动置顶", app.rules_pin);
    draw_switch(app, &g, hdc, rect_px(CHK_ENABLED, s), "启用", app.rules_enabled);
    let hint_r = rect_px((316.0, CHK_PIN.1, WIN_W - 40.0, CHK_PIN.3), s);
    ui::draw_text(hdc, "回车保存 · Esc 关闭", hint_r, &app.fonts.small, colorref(pal.text_secondary), DT_RIGHT | DT_VCENTER);

    // 底部按钮
    let save_label = if app.rules_sel.is_some() { "保存修改" } else { "新增规则" };
    draw_btn(hdc, rect_px(BTN_NEW, s), "新建", 2, hover == Some(1), pressed == Some(1), focus == 1, app);
    draw_btn(hdc, rect_px(BTN_DEL, s), "删除", 1, hover == Some(2), pressed == Some(2), focus == 2, app);
    draw_btn(hdc, rect_px(BTN_SAVE, s), save_label, 0, hover == Some(3), pressed == Some(3), focus == 3, app);
    draw_btn(hdc, rect_px(BTN_CLOSE, s), "关闭", 2, hover == Some(4), pressed == Some(4), focus == 4, app);

    if let Some((msg, err)) = &app.rules_msg {
        let msg_r = rect_px((170.0, 462.0, 330.0, 494.0), s);
        let mc = if *err { pal.danger_text } else { pal.green };
        ui::draw_text(
            hdc,
            msg,
            msg_r,
            &app.fonts.small,
            colorref(mc),
            DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS,
        );
    }
}

unsafe extern "system" fn rule_edit_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut App;
    if !ptr.is_null() {
        let app = &mut *ptr;
        if msg == WM_KEYDOWN {
            let vk = wparam.0 as u16;
            if vk == 0x1B {
                close(app);
                return LRESULT(0);
            }
            if vk == 0x0D {
                save_rule(app);
                return LRESULT(0);
            }
        }
        let old_raw = if hwnd == app.rules_key_edit {
            app.rules_key_old
        } else {
            app.rules_tag_old
        };
        let old: WNDPROC = std::mem::transmute::<isize, WNDPROC>(old_raw);
        return CallWindowProcW(old, hwnd, msg, wparam, lparam);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn rules_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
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
            paint(app, hdc);
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            if let Some(id) = control_hit(app, x, y) {
                PRESSED.with(|c| *c.borrow_mut() = Some(id));
                FOCUS.with(|c| c.set(id));
            } else {
                let n = app.config.custom_rules.len();
                for vis in 0..LIST_ROWS.min(n.saturating_sub(app.rules_scroll)) {
                    if contains(row_rect(vis, app.scale), x, y) {
                        ROW_HOVER.with(|c| *c.borrow_mut() = Some(vis));
                        break;
                    }
                }
            }
            handle_click(app, x, y);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            PRESSED.with(|c| *c.borrow_mut() = None);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let id = control_hit(app, x, y);
            let id_changed = id != HOVER.with(|c| *c.borrow());
            HOVER.with(|c| *c.borrow_mut() = id);
            let mut row_h: Option<usize> = None;
            if id.is_none() {
                let n = app.config.custom_rules.len();
                for vis in 0..LIST_ROWS.min(n.saturating_sub(app.rules_scroll)) {
                    if contains(row_rect(vis, app.scale), x, y) {
                        row_h = Some(vis);
                        break;
                    }
                }
            }
            let row_changed = row_h != ROW_HOVER.with(|c| *c.borrow());
            ROW_HOVER.with(|c| *c.borrow_mut() = row_h);
            if id_changed || row_changed {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            let mut tme = windows::Win32::UI::Input::KeyboardAndMouse::TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<windows::Win32::UI::Input::KeyboardAndMouse::TRACKMOUSEEVENT>()
                    as u32,
                dwFlags: windows::Win32::UI::Input::KeyboardAndMouse::TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            let _ = windows::Win32::UI::Input::KeyboardAndMouse::TrackMouseEvent(&mut tme);
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            HOVER.with(|c| *c.borrow_mut() = None);
            PRESSED.with(|c| *c.borrow_mut() = None);
            ROW_HOVER.with(|c| *c.borrow_mut() = None);
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xFFFF) as i16 as i32;
            if delta > 0 {
                app.rules_scroll = app.rules_scroll.saturating_sub(1);
            } else if delta < 0 {
                let max = list_scroll_max(app);
                app.rules_scroll = (app.rules_scroll + 1).min(max);
            }
            invalidate(app);
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            match vk {
                0x1B => {
                    close(app);
                    return LRESULT(0);
                }
                0x09 => {
                    // Tab：在 新建 / 删除 / 保存 / 关闭 间循环切换焦点
                    let order = [1u8, 2, 3, 4];
                    let cur = FOCUS.with(|c| c.get());
                    let pos = order.iter().position(|&v| v == cur).unwrap_or(2);
                    let next = order[(pos + 1) % order.len()];
                    FOCUS.with(|c| c.set(next));
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                0x0D | 0x20 => {
                    match FOCUS.with(|c| c.get()) {
                        1 => new_form(app),
                        2 => delete_rule(app),
                        3 => save_rule(app),
                        _ => close(app),
                    }
                    return LRESULT(0);
                }
                _ => return DefWindowProcW(hwnd, msg, wparam, lparam),
            }
            LRESULT(0)
        }
        WM_MOVE => {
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
        WM_EXITSIZEMOVE => {
            refresh_surface(app, hwnd);
            LRESULT(0)
        }
        WM_DPICHANGED => {
            refresh_surface(app, hwnd);
            LRESULT(0)
        }
        WM_CTLCOLOREDIT => {
            let hdc = HDC(wparam.0 as *mut core::ffi::c_void);
            SetTextColor(hdc, colorref(Palette::of(app.theme.dark).text));
            // 与全局 bg_brush（theme.bg）同色，保证深/浅色底与画刷一致，不再出现深色白底
            SetBkColor(hdc, app.theme.bg);
            LRESULT(app.bg_brush.0 as isize)
        }
        WM_NCHITTEST => {
            let mut pt = POINT {
                x: (lparam.0 & 0xFFFF) as i16 as i32,
                y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
            };
            let _ = ScreenToClient(hwnd, &mut pt);
            // 顶部空白标题区域可拖动（避开右上角关闭按钮）
            let s = app.scale;
            let close_r = rect_px(BTN_CLOSE_X, s);
            if pt.y < ui::px(66.0, s) && !contains(close_r, pt.x, pt.y) {
                return LRESULT(2); // HTCAPTION
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_CLOSE => {
            close(app);
            LRESULT(0)
        }
        WM_DESTROY => {
            shadow::remove(hwnd);
            glass::invalidate(hwnd);
            app.rules_hwnd = HWND(ptr::null_mut());
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn create_edit(app: &mut App, parent: HWND, hinstance: HINSTANCE, cue: &str) -> HWND {
    let ed = match CreateWindowExW(
        WINDOW_EX_STYLE(0),
        w!("EDIT"),
        w!(""),
        WINDOW_STYLE(0x4000_0000 | 0x1000_0000 | 0x0000_0080), // WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL
        0,
        0,
        100,
        24,
        Some(parent),
        None,
        Some(hinstance),
        None,
    ) {
        Ok(h) => h,
        Err(_) => return HWND(ptr::null_mut()),
    };
    SetWindowLongPtrW(ed, GWLP_USERDATA, app as *mut App as isize);
    SendMessageW(
        ed,
        WM_SETFONT,
        Some(WPARAM(app.fonts.body.0 as usize)),
        Some(LPARAM(1)),
    );
    let cue_w: Vec<u16> = cue.encode_utf16().chain(std::iter::once(0)).collect();
    SendMessageW(
        ed,
        EM_SETCUEBANNER,
        Some(WPARAM(1)),
        Some(LPARAM(cue_w.as_ptr() as isize)),
    );
    ed
}

unsafe fn create_window(app_ptr: *mut App) -> HWND {
    let app = &mut *app_ptr;
    let hmodule = windows::Win32::System::LibraryLoader::GetModuleHandleW(None).unwrap_or_default();
    let hinstance = HINSTANCE(hmodule.0);
    let class_name = w!("QingTieRules");
    let wc = WNDCLASSW {
        style: CS_DROPSHADOW,
        lpfnWndProc: Some(rules_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinstance,
        hIcon: windows::Win32::UI::WindowsAndMessaging::HICON(ptr::null_mut()),
        hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
        hbrBackground: HBRUSH(ptr::null_mut()),
        lpszMenuName: PCWSTR::null(),
        lpszClassName: class_name,
    };
    let _ = RegisterClassW(&wc);
    let owner = if !app.settings_hwnd.0.is_null() {
        app.settings_hwnd
    } else {
        app.hwnd
    };
    let hwnd = match CreateWindowExW(
        WINDOW_EX_STYLE(0x0000_0080), // WS_EX_TOOLWINDOW
        class_name,
        w!("轻贴 - 自定义自动规则"),
        WINDOW_STYLE(0x8000_0000), // WS_POPUP
        0,
        0,
        ui::px(WIN_W, app.scale),
        ui::px(WIN_H, app.scale),
        Some(owner),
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
        std::mem::size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
    );

    let key = create_edit(app, hwnd, hinstance, "例如：发票、合同、报销（不区分大小写）"
    );
    app.rules_key_edit = key;
    let tag = create_edit(app, hwnd, hinstance, "例如：财务、合同");
    app.rules_tag_edit = tag;
    if !key.0.is_null() {
        SendMessageW(
            key,
            EM_SETLIMITTEXT,
            Some(WPARAM(MAX_RULE_KEYWORD_CHARS)),
            Some(LPARAM(0)),
        );
        app.rules_key_old = SetWindowLongPtrW(
            key,
            GWLP_WNDPROC,
            rule_edit_proc as *const () as usize as isize,
        );
    }
    if !tag.0.is_null() {
        SendMessageW(
            tag,
            EM_SETLIMITTEXT,
            Some(WPARAM(MAX_RULE_TAG_CHARS)),
            Some(LPARAM(0)),
        );
        app.rules_tag_old = SetWindowLongPtrW(
            tag,
            GWLP_WNDPROC,
            rule_edit_proc as *const () as usize as isize,
        );
    }
    sync_edit_positions(app);
    hwnd
}
