use std::mem::size_of;
use std::ptr;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWM_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreatePen, DeleteObject,
    EndPaint, HBRUSH, HDC, HGDIOBJ, InvalidateRect, PAINTSTRUCT, PS_SOLID, SRCCOPY, SelectObject,
    DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_VCENTER,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN, VK_CONTROL, VK_MENU, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetClientRect, GetWindowLongPtrW, LoadCursorW, RegisterClassW,
    SetWindowLongPtrW, CS_DROPSHADOW, GWLP_USERDATA, HICON, IDC_ARROW, WINDOW_EX_STYLE, WINDOW_STYLE,
    WM_ACTIVATE, WM_CLOSE, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_NCHITTEST, WM_PAINT,
    WM_SYSCHAR, WM_SYSKEYDOWN, WNDCLASSW,
};

use crate::model::HISTORY_LIMITS;
use crate::ui::{self, Theme};
use crate::App;

pub const WIN_W: f32 = 500.0;
pub const WIN_H: f32 = 548.0;

const WHITE: COLORREF = COLORREF(0x00FF_FFFF);

pub struct Layout {
    pub close: RECT,
    pub card1: RECT,
    pub card2: RECT,
    pub card3: RECT,
    pub row1: RECT,
    pub row2: RECT,
    pub row3: RECT,
    pub row4: RECT,
    pub row5: RECT,
    pub hotkey: RECT,
    pub seg: [RECT; 4],
    pub toggle_auto: RECT,
    pub toggle_pause: RECT,
    pub clear: RECT,
    pub open_dir: RECT,
    pub done: RECT,
    pub status: RECT,
}

fn contains(r: RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

fn inflate(r: RECT, d: i32) -> RECT {
    RECT {
        left: r.left - d,
        top: r.top - d,
        right: r.right + d,
        bottom: r.bottom + d,
    }
}

pub fn layout(s: f32) -> Layout {
    let w = ui::px(WIN_W, s);
    let h = ui::px(WIN_H, s);
    let card_l = ui::px(24.0, s);
    let card_r = w - ui::px(24.0, s);
    let row_h = ui::px(52.0, s);
    let c1t = ui::px(84.0, s);
    let c1b = c1t + 3 * row_h;
    let c2t = c1b + ui::px(14.0, s);
    let c2b = c2t + 2 * row_h;
    let c3t = c2b + ui::px(14.0, s);
    let c3b = c3t + ui::px(58.0, s);
    let row = |top: i32, i: i32| -> RECT {
        RECT {
            left: card_l,
            top: top + i * row_h,
            right: card_r,
            bottom: top + (i + 1) * row_h,
        }
    };
    let row1 = row(c1t, 0);
    let row2 = row(c1t, 1);
    let row3 = row(c1t, 2);
    let row4 = row(c2t, 0);
    let row5 = row(c2t, 1);
    let hotkey_w = ui::px(140.0, s);
    let hotkey_h = ui::px(30.0, s);
    let hotkey = RECT {
        left: card_r - ui::px(16.0, s) - hotkey_w,
        top: row1.top + (row_h - hotkey_h) / 2,
        right: card_r - ui::px(16.0, s),
        bottom: row1.top + (row_h - hotkey_h) / 2 + hotkey_h,
    };

    let seg_w = ui::px(56.0, s);
    let seg_h = ui::px(28.0, s);
    let seg_top = row2.top + (row_h - seg_h) / 2;
    let seg_right = card_r - ui::px(16.0, s);
    let mut seg = [RECT::default(); 4];
    for (i, r) in seg.iter_mut().enumerate() {
        let right = seg_right - (3 - i as i32) * seg_w;
        *r = RECT {
            left: right - seg_w,
            top: seg_top,
            right,
            bottom: seg_top + seg_h,
        };
    }

    let tw = ui::px(44.0, s);
    let th = ui::px(24.0, s);
    let toggle_auto = RECT {
        left: card_r - ui::px(16.0, s) - tw,
        top: row3.top + (row_h - th) / 2,
        right: card_r - ui::px(16.0, s),
        bottom: row3.top + (row_h - th) / 2 + th,
    };
    let toggle_pause = RECT {
        left: card_r - ui::px(16.0, s) - tw,
        top: row4.top + (row_h - th) / 2,
        right: card_r - ui::px(16.0, s),
        bottom: row4.top + (row_h - th) / 2 + th,
    };

    let clear_w = ui::px(68.0, s);
    let clear_h = ui::px(30.0, s);
    let clear = RECT {
        left: card_r - ui::px(16.0, s) - clear_w,
        top: row5.top + (row_h - clear_h) / 2,
        right: card_r - ui::px(16.0, s),
        bottom: row5.top + (row_h - clear_h) / 2 + clear_h,
    };

    let od_w = ui::px(100.0, s);
    let od_h = ui::px(30.0, s);
    let open_dir = RECT {
        left: card_r - ui::px(16.0, s) - od_w,
        top: c3t + (c3b - c3t - od_h) / 2,
        right: card_r - ui::px(16.0, s),
        bottom: c3t + (c3b - c3t - od_h) / 2 + od_h,
    };

    let done_h = ui::px(32.0, s);
    let done_b = h - ui::px(14.0, s);
    let done = RECT {
        left: card_r - ui::px(72.0, s),
        top: done_b - done_h,
        right: card_r,
        bottom: done_b,
    };

    let close_d = ui::px(28.0, s);
    let close = RECT {
        left: w - ui::px(24.0, s) - close_d,
        top: ui::px(16.0, s),
        right: w - ui::px(24.0, s),
        bottom: ui::px(16.0, s) + close_d,
    };

    let status = RECT {
        left: card_l,
        top: c3b + ui::px(8.0, s),
        right: card_r,
        bottom: h - ui::px(54.0, s),
    };

    Layout {
        close,
        card1: RECT {
            left: card_l,
            top: c1t,
            right: card_r,
            bottom: c1b,
        },
        card2: RECT {
            left: card_l,
            top: c2t,
            right: card_r,
            bottom: c2b,
        },
        card3: RECT {
            left: card_l,
            top: c3t,
            right: card_r,
            bottom: c3b,
        },
        row1,
        row2,
        row3,
        row4,
        row5,
        hotkey,
        seg,
        toggle_auto,
        toggle_pause,
        clear,
        open_dir,
        done,
        status,
    }
}

unsafe fn draw_button(
    hdc: HDC,
    r: RECT,
    text: &str,
    fill: COLORREF,
    fg: COLORREF,
    border: Option<COLORREF>,
    app: &App,
) {
    ui::fill_round(hdc, r, ui::px(8.0, app.scale), fill);
    if let Some(b) = border {
        ui::stroke_round(hdc, r, ui::px(8.0, app.scale), b, 1);
    }
    ui::draw_text(
        hdc,
        text,
        r,
        &app.fonts.badge,
        fg,
        DT_CENTER | DT_VCENTER,
    );
}

unsafe fn draw_toggle(hdc: HDC, r: RECT, on: bool, theme: &Theme, s: f32) {
    let rad = ((r.bottom - r.top) / 2).max(1);
    ui::fill_round(
        hdc,
        r,
        rad,
        if on { theme.accent } else { theme.switch_off },
    );
    if !on {
        ui::stroke_round(hdc, r, rad, theme.switch_border, 1);
    }
    let d = ui::px(20.0, s);
    let margin = ui::px(2.0, s);
    let kx = if on {
        r.right - d - margin
    } else {
        r.left + margin
    };
    let ky = r.top + ((r.bottom - r.top) - d) / 2;
    let kcx = kx + d / 2;
    let kcy = ky + d / 2;
    ui::fill_circle(hdc, kcx, kcy, d / 2, WHITE);
    if !on {
        ui::stroke_circle(hdc, kcx, kcy, d / 2, theme.switch_border, 1);
    }
}

unsafe fn paint_content(app: &App, hdc: HDC, w: i32, h: i32) {
    let th = &app.theme;
    let s = app.scale;
    let l = layout(s);

    let bg = RECT {
        left: 0,
        top: 0,
        right: w,
        bottom: h,
    };
    ui::fill_rect(hdc, bg, th.bg);
    ui::stroke_round(hdc, bg, ui::px(14.0, s), th.separator, 1);

    // 标题
    ui::draw_text(
        hdc,
        "设置",
        RECT {
            left: ui::px(24.0, s),
            top: ui::px(16.0, s),
            right: ui::px(300.0, s),
            bottom: ui::px(46.0, s),
        },
        &app.fonts.heading,
        th.text,
        DT_LEFT | DT_VCENTER,
    );
    ui::draw_text(
        hdc,
        "更改会立即生效，保存在本机",
        RECT {
            left: ui::px(24.0, s),
            top: ui::px(48.0, s),
            right: ui::px(400.0, s),
            bottom: ui::px(68.0, s),
        },
        &app.fonts.meta,
        th.secondary,
        DT_LEFT | DT_VCENTER,
    );

    // 关闭按钮 ×
    let ccx = (l.close.left + l.close.right) / 2;
    let ccy = (l.close.top + l.close.bottom) / 2;
    let arm = ui::px(4.5, s);
    let pen = CreatePen(PS_SOLID, ui::px(1.7, s).max(1), th.secondary);
    let old_p = SelectObject(hdc, HGDIOBJ(pen.0));
    let _ = windows::Win32::Graphics::Gdi::MoveToEx(hdc, ccx - arm, ccy - arm, None);
    let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, ccx + arm, ccy + arm);
    let _ = windows::Win32::Graphics::Gdi::MoveToEx(hdc, ccx + arm, ccy - arm, None);
    let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, ccx - arm, ccy + arm);
    SelectObject(hdc, old_p);
    let _ = DeleteObject(HGDIOBJ(pen.0));

    // 卡片底
    for c in [l.card1, l.card2, l.card3] {
        ui::fill_round(hdc, c, ui::px(12.0, s), th.field);
    }
    // 行分隔线
    let sep_h = ui::px(1.0, s).max(1);
    for (top, n) in [(l.card1.top, 3), (l.card2.top, 2)] {
        for i in 1..n {
            let y = top + i * ui::px(52.0, s);
            ui::fill_rect(
                hdc,
                RECT {
                    left: l.card1.left + ui::px(16.0, s),
                    top: y,
                    right: l.card1.right - ui::px(16.0, s),
                    bottom: y + sep_h,
                },
                th.separator,
            );
        }
    }

    let label_left = ui::px(40.0, s);

    // 行 1：呼出快捷键
    ui::draw_text(
        hdc,
        "呼出快捷键",
        RECT {
            left: label_left,
            top: l.row1.top,
            right: l.hotkey.left - ui::px(12.0, s),
            bottom: l.row1.bottom,
        },
        &app.fonts.body,
        th.text,
        DT_LEFT | DT_VCENTER,
    );
    ui::fill_round(hdc, l.hotkey, ui::px(8.0, s), th.bg);
    if app.settings_recording {
        ui::stroke_round(hdc, l.hotkey, ui::px(8.0, s), th.accent, ui::px(2.0, s).max(1));
        ui::draw_text(
            hdc,
            "请按下按键…",
            l.hotkey,
            &app.fonts.meta,
            th.text,
            DT_CENTER | DT_VCENTER,
        );
    } else {
        ui::stroke_round(hdc, l.hotkey, ui::px(8.0, s), th.separator, 1);
        let hk = app.hotkey_text();
        ui::draw_text(
            hdc,
            &hk,
            l.hotkey,
            &app.fonts.body,
            th.text,
            DT_CENTER | DT_VCENTER,
        );
    }

    // 行 2：历史上限
    ui::draw_text(
        hdc,
        "历史上限",
        RECT {
            left: label_left,
            top: l.row2.top,
            right: l.seg[0].left - ui::px(12.0, s),
            bottom: l.row2.bottom,
        },
        &app.fonts.body,
        th.text,
        DT_LEFT | DT_VCENTER,
    );
    let track = RECT {
        left: l.seg[0].left,
        top: l.seg[0].top,
        right: l.seg[3].right,
        bottom: l.seg[3].bottom,
    };
    ui::fill_round(hdc, track, ui::px(8.0, s), th.segment_track);
    for (i, seg) in l.seg.iter().enumerate() {
        let selected = HISTORY_LIMITS[i] == app.config.history_limit;
        if selected {
            let inner = RECT {
                left: seg.left + ui::px(2.0, s),
                top: seg.top + ui::px(2.0, s),
                right: seg.right - ui::px(2.0, s),
                bottom: seg.bottom - ui::px(2.0, s),
            };
            ui::fill_round(hdc, inner, ui::px(6.0, s), th.segment_selected);
        }
        ui::draw_text(
            hdc,
            &HISTORY_LIMITS[i].to_string(),
            *seg,
            &app.fonts.badge,
            th.text,
            DT_CENTER | DT_VCENTER,
        );
    }

    // 行 3：开机自启动
    ui::draw_text(
        hdc,
        "开机自启动",
        RECT {
            left: label_left,
            top: l.row3.top,
            right: l.toggle_auto.left - ui::px(12.0, s),
            bottom: l.row3.bottom,
        },
        &app.fonts.body,
        th.text,
        DT_LEFT | DT_VCENTER,
    );
    draw_toggle(hdc, l.toggle_auto, app.autostart_enabled(), th, s);

    // 行 4：暂停监听
    let two_line = |row_top: i32| {
        (
            RECT {
                left: label_left,
                top: row_top + ui::px(6.0, s),
                right: l.toggle_pause.left - ui::px(12.0, s),
                bottom: row_top + ui::px(28.0, s),
            },
            RECT {
                left: label_left,
                top: row_top + ui::px(27.0, s),
                right: l.toggle_pause.left - ui::px(12.0, s),
                bottom: row_top + ui::px(46.0, s),
            },
        )
    };
    let (t4, s4) = two_line(l.row4.top);
    ui::draw_text(hdc, "暂停监听", t4, &app.fonts.body, th.text, DT_LEFT | DT_VCENTER);
    ui::draw_text(
        hdc,
        "开启后不再记录新的复制内容",
        s4,
        &app.fonts.small,
        th.secondary,
        DT_LEFT | DT_VCENTER,
    );
    draw_toggle(hdc, l.toggle_pause, app.paused, th, s);

    // 行 5：清空全部历史
    let (t5, s5) = two_line(l.row5.top);
    ui::draw_text(
        hdc,
        "清空全部历史",
        t5,
        &app.fonts.body,
        th.text,
        DT_LEFT | DT_VCENTER,
    );
    ui::draw_text(
        hdc,
        "删除所有文字与图片记录，不可恢复",
        s5,
        &app.fonts.small,
        th.secondary,
        DT_LEFT | DT_VCENTER,
    );
    draw_button(hdc, l.clear, "清空…", th.danger_fill, WHITE, None, app);

    // 行 6：存储位置
    let row6_mid = l.card3.top + (l.card3.bottom - l.card3.top) / 2;
    ui::draw_text(
        hdc,
        "存储位置",
        RECT {
            left: label_left,
            top: l.card3.top + ui::px(4.0, s),
            right: l.open_dir.left - ui::px(12.0, s),
            bottom: row6_mid + ui::px(3.0, s),
        },
        &app.fonts.body,
        th.text,
        DT_LEFT | DT_VCENTER,
    );
    let path = app.store.data_dir.to_string_lossy().to_string();
    ui::draw_text(
        hdc,
        &path,
        RECT {
            left: label_left,
            top: row6_mid - ui::px(1.0, s),
            right: l.open_dir.left - ui::px(12.0, s),
            bottom: l.card3.bottom - ui::px(4.0, s),
        },
        &app.fonts.small,
        th.secondary,
        DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS,
    );
    draw_button(
        hdc,
        l.open_dir,
        "打开文件夹",
        th.bg,
        th.text,
        Some(th.separator),
        app,
    );

    // 状态/提示
    if let Some((note, is_err)) = &app.settings_note {
        ui::draw_text(
            hdc,
            note,
            l.status,
            &app.fonts.meta,
            if *is_err { th.danger_text } else { th.secondary },
            DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS,
        );
    }

    // 页脚
    let ver = format!("轻贴 v{} · 本地离线，不联网", env!("CARGO_PKG_VERSION"));
    ui::draw_text(
        hdc,
        &ver,
        RECT {
            left: ui::px(24.0, s),
            top: l.done.top,
            right: l.done.left - ui::px(12.0, s),
            bottom: l.done.bottom,
        },
        &app.fonts.small,
        th.secondary,
        DT_LEFT | DT_VCENTER,
    );
    draw_button(hdc, l.done, "完成", th.selected, th.selected_text, None, app);
}

unsafe fn paint_window(app: &App, target: HDC) {
    let mut client = RECT::default();
    let _ = GetClientRect(app.settings_hwnd, &mut client);
    let w = (client.right - client.left).max(1);
    let h = (client.bottom - client.top).max(1);
    let mem = CreateCompatibleDC(Some(target));
    let bmp = CreateCompatibleBitmap(target, w, h);
    let old = SelectObject(mem, HGDIOBJ(bmp.0));
    paint_content(app, mem, w, h);
    let _ = BitBlt(target, 0, 0, w, h, Some(mem), 0, 0, SRCCOPY);
    SelectObject(mem, old);
    let _ = DeleteObject(HGDIOBJ(bmp.0));
    let _ = DeleteObject(HGDIOBJ(mem.0));
}

pub fn invalidate(app: &App) {
    if !app.settings_hwnd.0.is_null() {
        unsafe {
            let _ = InvalidateRect(Some(app.settings_hwnd), None, false);
        }
    }
}

fn is_modifier_vk(vk: u16) -> bool {
    matches!(vk, 0x10..=0x12 | 0x5B | 0x5C | 0xA0..=0xA5)
}

fn current_mods() -> u32 {
    let down = |vk: i32| unsafe { (GetKeyState(vk) as u16 & 0x8000) != 0 };
    let mut m = 0u32;
    if down(VK_CONTROL.0 as i32) {
        m |= MOD_CONTROL.0;
    }
    if down(VK_MENU.0 as i32) {
        m |= MOD_ALT.0;
    }
    if down(VK_SHIFT.0 as i32) {
        m |= MOD_SHIFT.0;
    }
    if down(0x5B) || down(0x5C) {
        m |= MOD_WIN.0;
    }
    m
}

unsafe fn handle_click(app: &mut App, x: i32, y: i32) {
    let l = layout(app.scale);
    if contains(l.close, x, y) || contains(l.done, x, y) {
        app.close_settings();
        return;
    }
    if contains(l.row1, x, y) {
        if !app.settings_recording {
            app.suspend_hotkey();
            app.settings_recording = true;
            app.settings_note = Some((
                "请按下 Alt / Ctrl / Shift 组合键，按 Esc 取消".into(),
                false,
            ));
        }
        invalidate(app);
        return;
    }
    if app.settings_recording {
        app.settings_recording = false;
        app.resume_hotkey();
        app.settings_note = None;
    }
    for (i, seg) in l.seg.iter().enumerate() {
        if contains(*seg, x, y) {
            let n = HISTORY_LIMITS[i];
            app.set_history_limit(n);
            app.settings_note = Some((format!("历史上限已改为 {n} 条"), false));
            invalidate(app);
            return;
        }
    }
    if contains(l.row3, x, y) || contains(inflate(l.toggle_auto, ui::px(6.0, app.scale)), x, y) {
        let on = !app.autostart_enabled();
        app.settings_note = Some(match app.set_autostart(on) {
            Ok(()) => (
                if on {
                    "已开启开机自启动".into()
                } else {
                    "已关闭开机自启动".into()
                },
                false,
            ),
            Err(e) => (e, true),
        });
        invalidate(app);
        return;
    }
    if contains(l.row4, x, y) || contains(inflate(l.toggle_pause, ui::px(6.0, app.scale)), x, y) {
        app.toggle_paused();
        app.settings_note = Some((
            if app.paused {
                "已暂停监听，不再记录新的复制内容".into()
            } else {
                "已恢复监听".into()
            },
            false,
        ));
        invalidate(app);
        return;
    }
    if contains(inflate(l.clear, ui::px(4.0, app.scale)), x, y) {
        let cleared = app.clear_all_with_confirm(app.settings_hwnd);
        if cleared {
            app.settings_note = Some(("已清空全部历史".into(), false));
        }
        invalidate(app);
        return;
    }
    if contains(inflate(l.open_dir, ui::px(4.0, app.scale)), x, y) {
        app.open_data_dir();
        return;
    }
    invalidate(app);
}

unsafe fn handle_keydown(app: &mut App, vk: u16) -> bool {
    if app.settings_recording {
        if vk == 0x1B {
            app.settings_recording = false;
            app.resume_hotkey();
            app.settings_note = None;
            invalidate(app);
            return true;
        }
        if is_modifier_vk(vk) {
            return true;
        }
        let mods = current_mods();
        app.settings_recording = false;
        match app.apply_hotkey(mods, vk as u32) {
            Ok(()) => {
                let label = app.hotkey_text();
                app.settings_note = Some((format!("呼出快捷键已改为 {label}"), false));
            }
            Err(e) => {
                app.resume_hotkey();
                app.settings_note = Some((e, true));
            }
        }
        invalidate(app);
        return true;
    }
    if vk == 0x1B {
        app.close_settings();
        return true;
    }
    false
}

pub unsafe extern "system" fn settings_proc(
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
            paint_window(app, hdc);
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            handle_click(app, x, y);
            LRESULT(0)
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            if handle_keydown(app, wparam.0 as u16) {
                LRESULT(0)
            } else {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
        WM_SYSCHAR => LRESULT(0),
        WM_NCHITTEST => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let l = layout(app.scale);
            if y < ui::px(60.0, app.scale) && !contains(l.close, x, y) {
                return LRESULT(2); // HTCAPTION
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_ACTIVATE => {
            let active = (wparam.0 & 0xFFFF) as u32;
            if active == 0 && app.settings_recording {
                app.settings_recording = false;
                app.resume_hotkey();
                app.settings_note = None;
                invalidate(app);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_CLOSE => {
            app.close_settings();
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub unsafe fn create_window(app_ptr: *mut App) -> HWND {
    let app = &mut *app_ptr;
    let hmodule = GetModuleHandleW(None).unwrap_or_default();
    let hinstance = HINSTANCE(hmodule.0);
    let class_name = w!("QingTieSettings");
    let wc = WNDCLASSW {
        style: CS_DROPSHADOW,
        lpfnWndProc: Some(settings_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinstance,
        hIcon: HICON(ptr::null_mut()),
        hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
        hbrBackground: HBRUSH(ptr::null_mut()),
        lpszMenuName: PCWSTR::null(),
        lpszClassName: class_name,
    };
    let _ = RegisterClassW(&wc);
    let w = ui::px(WIN_W, app.scale);
    let h = ui::px(WIN_H, app.scale);
    let hwnd = match CreateWindowExW(
        WINDOW_EX_STYLE(0x0000_0080), // WS_EX_TOOLWINDOW
        class_name,
        w!("轻贴设置"),
        WINDOW_STYLE(0x8000_0000), // WS_POPUP
        0,
        0,
        w,
        h,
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
