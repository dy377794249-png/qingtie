use std::mem::size_of;
use std::ptr;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWM_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreatePen, DeleteObject,
    EndPaint, HBRUSH, HDC, HGDIOBJ, IntersectClipRect, InvalidateRect, PAINTSTRUCT, PS_SOLID,
    RestoreDC, SRCCOPY, SaveDC, ScreenToClient, SelectObject, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT,
    DT_VCENTER,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN, VK_CONTROL,
    VK_MENU, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetClientRect, GetWindowLongPtrW, LoadCursorW, RegisterClassW,
    SetCursor, SetWindowLongPtrW, SetWindowPos, CS_DROPSHADOW,
    GWLP_USERDATA, HICON, IDC_ARROW, IDC_SIZENESW, IDC_SIZENS, IDC_SIZENWSE, IDC_SIZEWE,
    MINMAXINFO, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, WINDOW_EX_STYLE, WINDOW_STYLE,
    WM_ACTIVATE, WM_CAPTURECHANGED, WM_CLOSE, WM_ERASEBKGND, WM_EXITSIZEMOVE, WM_GETMINMAXINFO,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCHITTEST,
    WM_PAINT,
    WM_SETCURSOR, WM_SIZE, WM_SYSCHAR, WM_SYSKEYDOWN, WNDCLASSW,
};

use crate::model::{
    BURN_OPTIONS, HISTORY_LIMITS, MAX_MB_OPTIONS, RETENTION_DAYS,
};
use crate::ui::{self, Scrollbar, Theme};
use crate::App;

pub const WIN_W: f32 = 500.0;
pub const WIN_H: f32 = 720.0;
pub const MIN_W: f32 = 420.0;
pub const MIN_H: f32 = 360.0;

/// 标题区高度，滚动内容从这里开始
const CONTENT_TOP: f32 = 74.0;
/// 内容总高（卡片区 + 底部留白），超出视口时滚动
const CONTENT_H: f32 = 580.0;
/// 固定底部操作条高度
const FOOTER_H: f32 = 62.0;
/// 滚轮一格滚动的距离
const WHEEL_STEP: f32 = 56.0;
/// 边缘可拖拽缩放的宽度
const RESIZE_BORDER: f32 = 6.0;

const WHITE: COLORREF = COLORREF(0x00FF_FFFF);

pub struct Layout {
    pub close: RECT,
    pub footer: RECT,
    pub viewport: RECT,
    pub cards: [RECT; 3],
    pub row_hotkey: RECT,
    pub row_limit: RECT,
    pub row_auto: RECT,
    pub row_rules: RECT,
    pub row_pause: RECT,
    pub row_clean: RECT,
    pub row_mask: RECT,
    pub row_burn: RECT,
    pub row_retention: RECT,
    pub row_maxmb: RECT,
    pub row_clear: RECT,
    pub row_dir: RECT,
    pub hotkey: RECT,
    pub seg_limit: [RECT; 4],
    pub seg_burn: [RECT; 4],
    pub seg_retention: [RECT; 4],
    pub seg_maxmb: [RECT; 4],
    pub toggle_auto: RECT,
    pub toggle_rules: RECT,
    pub toggle_pause: RECT,
    pub toggle_clean: RECT,
    pub toggle_mask: RECT,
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

/// 窗口初始尺寸（逻辑像素）：记忆尺寸与工作区可用高度取小，保证小屏也能完整落在屏幕内
pub fn initial_size(work_w: f32, work_h: f32, saved_w: u32, saved_h: u32) -> (f32, f32) {
    let max_w = (work_w - 16.0).max(200.0);
    let max_h = (work_h - 16.0).max(200.0);
    let req_w = if saved_w >= MIN_W as u32 { saved_w as f32 } else { WIN_W };
    let req_h = if saved_h >= MIN_H as u32 { saved_h as f32 } else { WIN_H };
    let lo_w = MIN_W.min(max_w);
    let lo_h = MIN_H.min(max_h);
    (req_w.clamp(lo_w, max_w.max(lo_w)), req_h.clamp(lo_h, max_h.max(lo_h)))
}

/// 当前窗口高度下可滚动的最大偏移（物理像素），0 表示无需滚动
pub fn max_scroll(h: i32, s: f32) -> i32 {
    let view_h = h - ui::px(FOOTER_H, s) - ui::px(CONTENT_TOP, s);
    (ui::px(CONTENT_H, s) - view_h).max(0)
}

/// 滚动条几何；内容不超出视口时返回 None
pub fn scrollbar(app: &App, w: i32, h: i32) -> Option<Scrollbar> {
    let s = app.scale;
    let view_h = h - ui::px(FOOTER_H, s) - ui::px(CONTENT_TOP, s);
    let content_h = ui::px(CONTENT_H, s);
    if content_h <= view_h {
        return None;
    }
    let track = RECT {
        left: w - ui::px(18.0, s),
        top: ui::px(CONTENT_TOP + 4.0, s),
        right: w - ui::px(4.0, s),
        bottom: h - ui::px(FOOTER_H + 4.0, s),
    };
    ui::scrollbar_geom(track, content_h, view_h, app.settings_scroll, s)
}

/// 把滚动偏移限制在当前尺寸允许的范围内
fn clamp_scroll(app: &mut App, h: i32) -> i32 {
    let max = max_scroll(h, app.scale);
    if app.settings_scroll > max {
        app.settings_scroll = max;
    }
    if app.settings_scroll < 0 {
        app.settings_scroll = 0;
    }
    app.settings_scroll
}

fn scroll_to(app: &mut App, target: i32, h: i32) {
    let max = max_scroll(h, app.scale);
    let target = target.clamp(0, max);
    if target != app.settings_scroll {
        app.settings_scroll = target;
        invalidate(app);
    }
}

fn scroll_by(app: &mut App, delta: i32, h: i32) {
    let cur = app.settings_scroll;
    scroll_to(app, cur + delta, h);
}

pub fn layout(w: i32, h: i32, s: f32, scroll: i32) -> Layout {
    let card_l = ui::px(24.0, s);
    let card_r = w - ui::px(24.0, s);
    let row_h = ui::px(44.0, s);
    let rh52 = ui::px(52.0, s);
    let gap = ui::px(10.0, s);

    let footer_top = h - ui::px(FOOTER_H, s);
    let footer = RECT {
        left: 0,
        top: footer_top,
        right: w,
        bottom: h,
    };
    let viewport = RECT {
        left: 0,
        top: ui::px(CONTENT_TOP, s),
        right: w,
        bottom: footer_top,
    };

    // 内容区按滚动偏移整体上移，绘制时裁剪到 viewport
    let dy = -scroll;
    let c1t = ui::px(CONTENT_TOP, s) + dy;
    let c1b = c1t + 4 * row_h;
    let c2t = c1b + gap;
    let c2b = c2t + 4 * row_h;
    let c3t = c2b + gap;
    let c3b = c3t + 2 * row_h + 2 * rh52;

    let row = |top: i32, i: i32| -> RECT {
        RECT {
            left: card_l,
            top: top + i * row_h,
            right: card_r,
            bottom: top + (i + 1) * row_h,
        }
    };

    let row_hotkey = row(c1t, 0);
    let row_limit = row(c1t, 1);
    let row_auto = row(c1t, 2);
    let row_rules = row(c1t, 3);
    let row_pause = row(c2t, 0);
    let row_clean = row(c2t, 1);
    let row_mask = row(c2t, 2);
    let row_burn = row(c2t, 3);
    let row_retention = row(c3t, 0);
    let row_maxmb = row(c3t, 1);
    let row_clear = RECT {
        left: card_l,
        top: c3t + 2 * row_h,
        right: card_r,
        bottom: c3t + 2 * row_h + rh52,
    };
    let row_dir = RECT {
        left: card_l,
        top: row_clear.bottom,
        right: card_r,
        bottom: c3b,
    };

    let hotkey_w = ui::px(140.0, s);
    let hotkey_h = ui::px(28.0, s);
    let hotkey = RECT {
        left: card_r - ui::px(14.0, s) - hotkey_w,
        top: row_hotkey.top + (row_h - hotkey_h) / 2,
        right: card_r - ui::px(14.0, s),
        bottom: row_hotkey.top + (row_h - hotkey_h) / 2 + hotkey_h,
    };

    let seg_w = ui::px(56.0, s);
    let seg_h = ui::px(26.0, s);
    let seg_right = card_r - ui::px(14.0, s);
    let segs = |row: RECT| -> [RECT; 4] {
        let seg_top = row.top + (row_h - seg_h) / 2;
        let mut out = [RECT::default(); 4];
        for (i, r) in out.iter_mut().enumerate() {
            let right = seg_right - (3 - i as i32) * seg_w;
            *r = RECT {
                left: right - seg_w,
                top: seg_top,
                right,
                bottom: seg_top + seg_h,
            };
        }
        out
    };
    let seg_limit = segs(row_limit);
    let seg_burn = segs(row_burn);
    let seg_retention = segs(row_retention);
    let seg_maxmb = segs(row_maxmb);

    let tw = ui::px(44.0, s);
    let th = ui::px(24.0, s);
    let toggle_for = |row: RECT| -> RECT {
        RECT {
            left: card_r - ui::px(14.0, s) - tw,
            top: row.top + (row_h - th) / 2,
            right: card_r - ui::px(14.0, s),
            bottom: row.top + (row_h - th) / 2 + th,
        }
    };
    let toggle_auto = toggle_for(row_auto);
    let toggle_rules = toggle_for(row_rules);
    let toggle_pause = toggle_for(row_pause);
    let toggle_clean = toggle_for(row_clean);
    let toggle_mask = toggle_for(row_mask);

    let clear_w = ui::px(68.0, s);
    let clear_h = ui::px(28.0, s);
    let clear = RECT {
        left: card_r - ui::px(14.0, s) - clear_w,
        top: row_clear.top + (rh52 - clear_h) / 2,
        right: card_r - ui::px(14.0, s),
        bottom: row_clear.top + (rh52 - clear_h) / 2 + clear_h,
    };

    let od_w = ui::px(96.0, s);
    let od_h = ui::px(30.0, s);
    let open_dir = RECT {
        left: card_r - ui::px(14.0, s) - od_w,
        top: row_dir.top + (rh52 - od_h) / 2,
        right: card_r - ui::px(14.0, s),
        bottom: row_dir.top + (rh52 - od_h) / 2 + od_h,
    };

    // 底部操作条固定在窗口底边，不随内容滚动
    let done_w = ui::px(72.0, s);
    let done_h = ui::px(30.0, s);
    let done_top = footer_top + ((h - footer_top) - done_h) / 2;
    let done = RECT {
        left: card_r - done_w,
        top: done_top,
        right: card_r,
        bottom: done_top + done_h,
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
        top: footer_top,
        right: done.left - ui::px(12.0, s),
        bottom: h,
    };

    Layout {
        close,
        footer,
        viewport,
        cards: [
            RECT { left: card_l, top: c1t, right: card_r, bottom: c1b },
            RECT { left: card_l, top: c2t, right: card_r, bottom: c2b },
            RECT { left: card_l, top: c3t, right: card_r, bottom: c3b },
        ],
        row_hotkey,
        row_limit,
        row_auto,
        row_rules,
        row_pause,
        row_clean,
        row_mask,
        row_burn,
        row_retention,
        row_maxmb,
        row_clear,
        row_dir,
        hotkey,
        seg_limit,
        seg_burn,
        seg_retention,
        seg_maxmb,
        toggle_auto,
        toggle_rules,
        toggle_pause,
        toggle_clean,
        toggle_mask,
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
    ui::draw_text(hdc, text, r, &app.fonts.badge, fg, DT_CENTER | DT_VCENTER);
}

unsafe fn draw_toggle(hdc: HDC, r: RECT, on: bool, theme: &Theme, s: f32) {
    let rad = ((r.bottom - r.top) / 2).max(1);
    ui::fill_round(hdc, r, rad, if on { theme.accent } else { theme.switch_off });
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

unsafe fn draw_segment(
    app: &App,
    hdc: HDC,
    segs: &[RECT; 4],
    labels: [&str; 4],
    selected: usize,
    s: f32,
) {
    let th = &app.theme;
    let track = RECT {
        left: segs[0].left,
        top: segs[0].top,
        right: segs[3].right,
        bottom: segs[0].bottom,
    };
    ui::fill_round(hdc, track, ui::px(8.0, s), th.segment_track);
    for (i, seg) in segs.iter().enumerate() {
        if i == selected {
            let inner = RECT {
                left: seg.left + ui::px(2.0, s),
                top: seg.top + ui::px(2.0, s),
                right: seg.right - ui::px(2.0, s),
                bottom: seg.bottom - ui::px(2.0, s),
            };
            ui::fill_round(hdc, inner, ui::px(6.0, s), th.segment_selected);
        }
        ui::draw_text(hdc, labels[i], *seg, &app.fonts.badge, th.text, DT_CENTER | DT_VCENTER);
    }
}

fn two_line(row: RECT, s: f32) -> (RECT, RECT) {
    let left = ui::px(40.0, s);
    (
        RECT {
            left,
            top: row.top + ui::px(4.0, s),
            right: row.right - ui::px(70.0, s),
            bottom: row.top + ui::px(23.0, s),
        },
        RECT {
            left,
            top: row.top + ui::px(21.0, s),
            right: row.right - ui::px(70.0, s),
            bottom: row.top + ui::px(40.0, s),
        },
    )
}

/// 卡片区与全部设置行；外层已按 viewport 裁剪
unsafe fn paint_body(app: &App, hdc: HDC, l: &Layout, s: f32) {
    let th = &app.theme;
    let label_left = ui::px(40.0, s);

    for c in l.cards {
        ui::fill_round(hdc, c, ui::px(12.0, s), th.field);
    }

    // 行分隔线
    let sep_h = ui::px(1.0, s).max(1);
    let sep = |top: i32| RECT {
        left: l.cards[0].left + ui::px(16.0, s),
        top,
        right: l.cards[0].right - ui::px(16.0, s),
        bottom: top + sep_h,
    };
    let row_h = ui::px(44.0, s);
    let rh52 = ui::px(52.0, s);
    for i in 1..4 {
        ui::fill_rect(hdc, sep(l.cards[0].top + i * row_h), th.separator);
        ui::fill_rect(hdc, sep(l.cards[1].top + i * row_h), th.separator);
    }
    ui::fill_rect(hdc, sep(l.cards[2].top + row_h), th.separator);
    ui::fill_rect(hdc, sep(l.cards[2].top + 2 * row_h), th.separator);
    ui::fill_rect(hdc, sep(l.cards[2].top + 2 * row_h + rh52), th.separator);

    // 行 1：呼出快捷键
    ui::draw_text(
        hdc,
        "呼出快捷键",
        RECT {
            left: label_left,
            top: l.row_hotkey.top,
            right: l.hotkey.left - ui::px(12.0, s),
            bottom: l.row_hotkey.bottom,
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
        ui::draw_text(hdc, &hk, l.hotkey, &app.fonts.body, th.text, DT_CENTER | DT_VCENTER);
    }

    // 行 2：历史上限
    ui::draw_text(
        hdc,
        "历史上限",
        RECT {
            left: label_left,
            top: l.row_limit.top,
            right: l.seg_limit[0].left - ui::px(10.0, s),
            bottom: l.row_limit.bottom,
        },
        &app.fonts.body,
        th.text,
        DT_LEFT | DT_VCENTER,
    );
    let limit_selected = HISTORY_LIMITS
        .iter()
        .position(|&n| n == app.config.history_limit)
        .unwrap_or(1);
    draw_segment(
        app,
        hdc,
        &l.seg_limit,
        [
            &HISTORY_LIMITS[0].to_string(),
            &HISTORY_LIMITS[1].to_string(),
            &HISTORY_LIMITS[2].to_string(),
            &HISTORY_LIMITS[3].to_string(),
        ],
        limit_selected,
        s,
    );

    // 行 3：开机自启动
    let (t, d) = two_line(l.row_auto, s);
    ui::draw_text(hdc, "开机自启动", t, &app.fonts.body, th.text, DT_LEFT | DT_VCENTER);
    ui::draw_text(hdc, "登录 Windows 后自动运行", d, &app.fonts.small, th.secondary, DT_LEFT | DT_VCENTER);
    draw_toggle(hdc, l.toggle_auto, app.autostart_enabled(), th, s);

    // 行 4：自动规则
    let (t, d) = two_line(l.row_rules, s);
    ui::draw_text(hdc, "自动规则", t, &app.fonts.body, th.text, DT_LEFT | DT_VCENTER);
    ui::draw_text(
        hdc,
        "按来源打标签，验证码自动置顶",
        d,
        &app.fonts.small,
        th.secondary,
        DT_LEFT | DT_VCENTER,
    );
    draw_toggle(hdc, l.toggle_rules, app.config.auto_rules, th, s);

    // 卡片 2 行 1：暂停监听
    let (t, d) = two_line(l.row_pause, s);
    ui::draw_text(hdc, "暂停监听", t, &app.fonts.body, th.text, DT_LEFT | DT_VCENTER);
    ui::draw_text(hdc, "开启后不再记录新的复制内容", d, &app.fonts.small, th.secondary, DT_LEFT | DT_VCENTER);
    draw_toggle(hdc, l.toggle_pause, app.paused, th, s);

    // 卡片 2 行 2：链接净化
    let (t, d) = two_line(l.row_clean, s);
    ui::draw_text(hdc, "链接净化", t, &app.fonts.body, th.text, DT_LEFT | DT_VCENTER);
    ui::draw_text(
        hdc,
        "自动去掉 utm_*、spm 等追踪参数",
        d,
        &app.fonts.small,
        th.secondary,
        DT_LEFT | DT_VCENTER,
    );
    draw_toggle(hdc, l.toggle_clean, app.config.clean_links, th, s);

    // 卡片 2 行 3：敏感信息遮罩
    let (t, d) = two_line(l.row_mask, s);
    ui::draw_text(hdc, "敏感信息遮罩", t, &app.fonts.body, th.text, DT_LEFT | DT_VCENTER);
    ui::draw_text(
        hdc,
        "手机号、证件、银行卡、密钥等打码",
        d,
        &app.fonts.small,
        th.secondary,
        DT_LEFT | DT_VCENTER,
    );
    draw_toggle(hdc, l.toggle_mask, app.config.mask_sensitive, th, s);

    // 卡片 2 行 4：敏感自动清除
    ui::draw_text(
        hdc,
        "敏感自动清除",
        RECT {
            left: label_left,
            top: l.row_burn.top,
            right: l.seg_burn[0].left - ui::px(10.0, s),
            bottom: l.row_burn.bottom,
        },
        &app.fonts.body,
        th.text,
        DT_LEFT | DT_VCENTER,
    );
    let burn_selected = BURN_OPTIONS
        .iter()
        .position(|&n| n == app.config.burn_secs)
        .unwrap_or(0);
    draw_segment(
        app,
        hdc,
        &l.seg_burn,
        ["关闭", "30秒", "1分", "5分"],
        burn_selected,
        s,
    );

    // 卡片 3 行 1：历史保留
    ui::draw_text(
        hdc,
        "历史保留",
        RECT {
            left: label_left,
            top: l.row_retention.top,
            right: l.seg_retention[0].left - ui::px(10.0, s),
            bottom: l.row_retention.bottom,
        },
        &app.fonts.body,
        th.text,
        DT_LEFT | DT_VCENTER,
    );
    let ret_selected = RETENTION_DAYS
        .iter()
        .position(|&n| n == app.config.retention_days)
        .unwrap_or(3);
    draw_segment(
        app,
        hdc,
        &l.seg_retention,
        ["7天", "30天", "90天", "永久"],
        ret_selected,
        s,
    );

    // 卡片 3 行 2：容量上限
    ui::draw_text(
        hdc,
        "容量上限",
        RECT {
            left: label_left,
            top: l.row_maxmb.top,
            right: l.seg_maxmb[0].left - ui::px(10.0, s),
            bottom: l.row_maxmb.bottom,
        },
        &app.fonts.body,
        th.text,
        DT_LEFT | DT_VCENTER,
    );
    let mb_selected = MAX_MB_OPTIONS
        .iter()
        .position(|&n| n == app.config.max_mb)
        .unwrap_or(3);
    draw_segment(
        app,
        hdc,
        &l.seg_maxmb,
        ["50M", "100M", "200M", "不限"],
        mb_selected,
        s,
    );

    // 卡片 3 行 3：清空全部历史
    let (t, d) = two_line(l.row_clear, s);
    ui::draw_text(hdc, "清空全部历史", t, &app.fonts.body, th.text, DT_LEFT | DT_VCENTER);
    ui::draw_text(
        hdc,
        "删除所有文字与图片记录，不可恢复",
        d,
        &app.fonts.small,
        th.secondary,
        DT_LEFT | DT_VCENTER,
    );
    draw_button(hdc, l.clear, "清空…", th.danger_fill, WHITE, None, app);

    // 卡片 3 行 4：存储位置
    ui::draw_text(
        hdc,
        "存储位置",
        RECT {
            left: label_left,
            top: l.row_dir.top + ui::px(4.0, s),
            right: l.open_dir.left - ui::px(10.0, s),
            bottom: l.row_dir.top + ui::px(24.0, s),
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
            top: l.row_dir.top + ui::px(23.0, s),
            right: l.open_dir.left - ui::px(10.0, s),
            bottom: l.row_dir.bottom - ui::px(4.0, s),
        },
        &app.fonts.small,
        th.secondary,
        DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS,
    );
    draw_button(hdc, l.open_dir, "打开文件夹", th.bg, th.text, Some(th.separator), app);
}

unsafe fn paint_content(app: &App, hdc: HDC, w: i32, h: i32) {
    let th = &app.theme;
    let s = app.scale;
    let scroll = app.settings_scroll.clamp(0, max_scroll(h, s));
    let l = layout(w, h, s, scroll);

    let bg = RECT {
        left: 0,
        top: 0,
        right: w,
        bottom: h,
    };
    ui::fill_rect(hdc, bg, th.bg);
    ui::stroke_round(hdc, bg, ui::px(14.0, s), th.separator, 1);

    // 标题区（固定）
    ui::draw_text(
        hdc,
        "设置",
        RECT {
            left: ui::px(24.0, s),
            top: ui::px(12.0, s),
            right: ui::px(300.0, s),
            bottom: ui::px(40.0, s),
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
            top: ui::px(38.0, s),
            right: l.close.left - ui::px(12.0, s),
            bottom: ui::px(58.0, s),
        },
        &app.fonts.meta,
        th.secondary,
        DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS,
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

    // 内容区：裁剪到 viewport，滚出部分不绘制
    let saved = SaveDC(hdc);
    let _ = IntersectClipRect(
        hdc,
        l.viewport.left,
        l.viewport.top,
        l.viewport.right,
        l.viewport.bottom,
    );
    paint_body(app, hdc, &l, s);
    let _ = RestoreDC(hdc, saved);

    // 底部操作条（固定）
    let sep_h = ui::px(1.0, s).max(1);
    ui::fill_rect(
        hdc,
        RECT {
            left: ui::px(24.0, s),
            top: l.footer.top,
            right: w - ui::px(24.0, s),
            bottom: l.footer.top + sep_h,
        },
        th.separator,
    );
    if let Some((note, is_err)) = &app.settings_note {
        ui::draw_text(
            hdc,
            note,
            l.status,
            &app.fonts.small,
            if *is_err { th.danger_text } else { th.secondary },
            DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS,
        );
    } else {
        let ver = format!("轻贴 v{} · 本地离线，不联网", env!("CARGO_PKG_VERSION"));
        ui::draw_text(
            hdc,
            &ver,
            l.status,
            &app.fonts.small,
            th.secondary,
            DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS,
        );
    }
    draw_button(hdc, l.done, "完成", th.selected, th.selected_text, None, app);

    // 自绘滚动条：仅在内容超出视口时出现
    if let Some(sb) = scrollbar(app, w, h) {
        ui::draw_scrollbar(hdc, &sb, s, th.scroll_bar, app.settings_drag.is_some());
    }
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

/// 把当前窗口尺寸（逻辑像素）记入 config.json，供下次打开恢复
pub fn save_size(app: &mut App) {
    if app.settings_hwnd.0.is_null() {
        return;
    }
    let mut cr = RECT::default();
    if unsafe { GetClientRect(app.settings_hwnd, &mut cr) }.is_err() {
        return;
    }
    let w = ((cr.right - cr.left) as f32 / app.scale).round() as u32;
    let h = ((cr.bottom - cr.top) as f32 / app.scale).round() as u32;
    if w == 0 || h == 0 {
        return;
    }
    let w = w.max(MIN_W as u32);
    let h = h.max(MIN_H as u32);
    if app.config.settings_w != w || app.config.settings_h != h {
        app.config.settings_w = w;
        app.config.settings_h = h;
        app.config.save(&app.store.data_dir);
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

fn client_size(hwnd: HWND) -> (i32, i32) {
    let mut cr = RECT::default();
    let _ = unsafe { GetClientRect(hwnd, &mut cr) };
    ((cr.right - cr.left).max(1), (cr.bottom - cr.top).max(1))
}

unsafe fn handle_click(app: &mut App, x: i32, y: i32) {
    let s = app.scale;
    let (w, h) = client_size(app.settings_hwnd);
    clamp_scroll(app, h);
    let l = layout(w, h, s, app.settings_scroll);

    // 滚动条：滑块拖拽 / 点击轨道翻页
    if let Some(sb) = scrollbar(app, w, h) {
        if contains(sb.thumb, x, y) {
            app.settings_drag = Some(y - sb.thumb.top);
            SetCapture(app.settings_hwnd);
            return;
        }
        if contains(sb.track, x, y) {
            let page = ((l.viewport.bottom - l.viewport.top) - ui::px(40.0, s)).max(ui::px(44.0, s));
            if y < sb.thumb.top {
                scroll_by(app, -page, h);
            } else if y >= sb.thumb.bottom {
                scroll_by(app, page, h);
            }
            return;
        }
    }

    if contains(l.close, x, y) || contains(l.done, x, y) {
        app.close_settings();
        return;
    }
    if y >= l.footer.top {
        return;
    }
    if y < l.viewport.top {
        return;
    }
    if contains(l.row_hotkey, x, y) || contains(l.hotkey, x, y) {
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
    for (i, seg) in l.seg_limit.iter().enumerate() {
        if contains(*seg, x, y) {
            let n = HISTORY_LIMITS[i];
            app.set_history_limit(n);
            app.settings_note = Some((format!("历史上限已改为 {n} 条"), false));
            invalidate(app);
            return;
        }
    }
    if contains(l.row_auto, x, y) || contains(inflate(l.toggle_auto, ui::px(6.0, s)), x, y) {
        let on = !app.autostart_enabled();
        app.settings_note = Some(match app.set_autostart(on) {
            Ok(()) => (
                if on { "已开启开机自启动".into() } else { "已关闭开机自启动".into() },
                false,
            ),
            Err(e) => (e, true),
        });
        invalidate(app);
        return;
    }
    if contains(l.row_rules, x, y) || contains(inflate(l.toggle_rules, ui::px(6.0, s)), x, y) {
        let on = !app.config.auto_rules;
        app.set_auto_rules(on);
        app.settings_note = Some((
            if on { "已开启自动规则".into() } else { "已关闭自动规则".into() },
            false,
        ));
        invalidate(app);
        return;
    }
    if contains(l.row_pause, x, y) || contains(inflate(l.toggle_pause, ui::px(6.0, s)), x, y) {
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
    if contains(l.row_clean, x, y) || contains(inflate(l.toggle_clean, ui::px(6.0, s)), x, y) {
        let on = !app.config.clean_links;
        app.set_clean_links(on);
        app.settings_note = Some((
            if on { "已开启链接净化".into() } else { "已关闭链接净化".into() },
            false,
        ));
        invalidate(app);
        return;
    }
    if contains(l.row_mask, x, y) || contains(inflate(l.toggle_mask, ui::px(6.0, s)), x, y) {
        let on = !app.config.mask_sensitive;
        app.set_mask_sensitive(on);
        app.settings_note = Some((
            if on { "已开启敏感信息遮罩".into() } else { "已关闭敏感信息遮罩".into() },
            false,
        ));
        invalidate(app);
        return;
    }
    for (i, seg) in l.seg_burn.iter().enumerate() {
        if contains(*seg, x, y) {
            let v = BURN_OPTIONS[i];
            app.set_burn_secs(v);
            app.settings_note = Some((
                if v == 0 {
                    "敏感内容不再自动清除".into()
                } else {
                    format!("敏感内容 {v} 秒后自动清除")
                },
                false,
            ));
            invalidate(app);
            return;
        }
    }
    for (i, seg) in l.seg_retention.iter().enumerate() {
        if contains(*seg, x, y) {
            let v = RETENTION_DAYS[i];
            app.set_retention_days(v);
            app.settings_note = Some((
                if v == 0 {
                    "历史记录不再按天清理".into()
                } else {
                    format!("历史记录保留 {v} 天，超期条目已清理")
                },
                false,
            ));
            invalidate(app);
            return;
        }
    }
    for (i, seg) in l.seg_maxmb.iter().enumerate() {
        if contains(*seg, x, y) {
            let v = MAX_MB_OPTIONS[i];
            app.set_max_mb(v);
            app.settings_note = Some((
                if v == 0 {
                    "已取消容量上限".into()
                } else {
                    format!("容量上限 {v} MB，超出部分已按最旧优先清理")
                },
                false,
            ));
            invalidate(app);
            return;
        }
    }
    if contains(inflate(l.clear, ui::px(4.0, s)), x, y) {
        let cleared = app.clear_all_with_confirm(app.settings_hwnd);
        if cleared {
            app.settings_note = Some(("已清空全部历史".into(), false));
        }
        invalidate(app);
        return;
    }
    if contains(inflate(l.open_dir, ui::px(4.0, s)), x, y) {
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
    let s = app.scale;
    let (_, h) = client_size(app.settings_hwnd);
    if max_scroll(h, s) == 0 {
        return false;
    }
    let view_h = h - ui::px(FOOTER_H, s) - ui::px(CONTENT_TOP, s);
    let page = (view_h - ui::px(40.0, s)).max(ui::px(44.0, s));
    match vk {
        0x21 => scroll_by(app, -page, h),             // PageUp
        0x22 => scroll_by(app, page, h),              // PageDown
        0x24 => scroll_to(app, 0, h),                 // Home
        0x23 => scroll_to(app, max_scroll(h, s), h),  // End
        0x26 => scroll_by(app, -ui::px(44.0, s), h),  // Up
        0x28 => scroll_by(app, ui::px(44.0, s), h),   // Down
        _ => return false,
    }
    true
}

/// 命中窗口边缘时返回对应的 HT* 码（用于拖拽缩放）
fn resize_hit(x: i32, y: i32, w: i32, h: i32, s: f32) -> Option<i32> {
    let b = ui::px(RESIZE_BORDER, s);
    let left = x < b;
    let right = x >= w - b;
    let top = y < b;
    let bottom = y >= h - b;
    if top && left {
        Some(13) // HTTOPLEFT
    } else if top && right {
        Some(14) // HTTOPRIGHT
    } else if bottom && left {
        Some(16) // HTBOTTOMLEFT
    } else if bottom && right {
        Some(17) // HTBOTTOMRIGHT
    } else if left {
        Some(10) // HTLEFT
    } else if right {
        Some(11) // HTRIGHT
    } else if top {
        Some(12) // HTTOP
    } else if bottom {
        Some(15) // HTBOTTOM
    } else {
        None
    }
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
            crate::dlog(app, &format!("settings click x={x} y={y} scroll={}", app.settings_scroll));
            handle_click(app, x, y);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            if let Some(grab) = app.settings_drag {
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let s = app.scale;
                let (w, h) = client_size(hwnd);
                if let Some(sb) = scrollbar(app, w, h) {
                    let thumb_top = y - grab;
                    app.settings_scroll =
                        ui::scroll_from_thumb_top(sb.track, sb.content_h, sb.view_h, thumb_top, s)
                            .clamp(0, max_scroll(h, s));
                    invalidate(app);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if app.settings_drag.take().is_some() {
                let _ = ReleaseCapture();
                invalidate(app);
            }
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            app.settings_drag = None;
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let (_, h) = client_size(hwnd);
            let step = ui::px(WHEEL_STEP, app.scale);
            scroll_by(app, -(delta / 120) * step, h);
            LRESULT(0)
        }
        WM_SIZE => {
            let (w, h) = client_size(hwnd);
            let s = app.scale;
            let min_w = ui::px(MIN_W, s);
            let min_h = ui::px(MIN_H, s);
            if w < min_w || h < min_h {
                // 系统拖拽本应被 WM_GETMINMAXINFO 拦住，这里兜底程序化 SetWindowPos
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    0,
                    0,
                    w.max(min_w),
                    h.max(min_h),
                    SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            clamp_scroll(app, h);
            invalidate(app);
            LRESULT(0)
        }
        WM_GETMINMAXINFO => {
            let mmi = &mut *(lparam.0 as *mut MINMAXINFO);
            mmi.ptMinTrackSize.x = ui::px(MIN_W, app.scale);
            mmi.ptMinTrackSize.y = ui::px(MIN_H, app.scale);
            LRESULT(0)
        }
        WM_EXITSIZEMOVE => {
            save_size(app);
            invalidate(app);
            LRESULT(0)
        }
        WM_SETCURSOR => {
            let hit = (lparam.0 & 0xFFFF) as i32;
            let cur = match hit {
                10 | 11 => Some(IDC_SIZEWE),
                12 | 15 => Some(IDC_SIZENS),
                13 | 17 => Some(IDC_SIZENWSE),
                14 | 16 => Some(IDC_SIZENESW),
                _ => None,
            };
            if let Some(c) = cur {
                if let Ok(hc) = LoadCursorW(None, c) {
                    SetCursor(Some(hc));
                    return LRESULT(1);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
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
            // WM_NCHITTEST 的 lparam 是屏幕坐标，先转成客户区坐标再判边缘/标题区
            let mut pt = windows::Win32::Foundation::POINT {
                x: (lparam.0 & 0xFFFF) as i16 as i32,
                y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
            };
            let _ = ScreenToClient(hwnd, &mut pt);
            let (x, y) = (pt.x, pt.y);
            let s = app.scale;
            let (w, h) = client_size(hwnd);
            if let Some(ht) = resize_hit(x, y, w, h, s) {
                return LRESULT(ht as isize);
            }
            let l = layout(w, h, s, 0);
            if y < ui::px(60.0, s) && !contains(l.close, x, y) {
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
        WINDOW_EX_STYLE(0x0000_0080),
        class_name,
        w!("轻贴设置"),
        WINDOW_STYLE(0x8000_0000),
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