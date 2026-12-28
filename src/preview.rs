//! 预览 / 编辑窗口：大图查看，长文本与文件列表可编辑后复制或贴回原窗口
//!
//! 材质与主面板 / 设置窗同一套 Apple 令牌：`window_bg` 窗口底、圆角 14 内容卡片 +
//! 极淡描边与轻阴影、圆角 10 输入/图片区、主操作蓝底白字圆角按钮、次要中性胶囊按钮。

use std::fs;
use std::mem::size_of;
use std::ptr;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWM_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateRoundRectRgn, DeleteObject,
    EndPaint, GetMonitorInfoW, InvalidateRect, MonitorFromPoint, MonitorFromWindow, SelectClipRgn,
    SelectObject, SetBkColor, SetTextColor, StretchDIBits, BITMAPINFO, DIB_RGB_COLORS, DT_CENTER,
    DT_END_ELLIPSIS, DT_LEFT, DT_VCENTER, HDC, HGDIOBJ, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    PAINTSTRUCT, SRCCOPY,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, SetFocus, TrackMouseEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect,
    GetForegroundWindow, GetWindowLongPtrW, IsWindow, LoadCursorW, PostMessageW, RegisterClassW,
    SendMessageW, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow,
    CS_DROPSHADOW, GWLP_USERDATA, GWLP_WNDPROC, HICON, HWND_TOPMOST, IDC_ARROW, SWP_NOACTIVATE,
    SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, SW_SHOW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_CHAR,
    WM_CLOSE, WM_CTLCOLOREDIT, WM_DESTROY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_NCHITTEST, WM_PAINT, WM_SETFONT, WNDCLASSW, WNDPROC,
};
use windows::Win32::Foundation::POINT;

use crate::model::Entry;
use crate::ui;
use crate::visual::{colorref, Argb, Gfx, Palette};
use crate::App;

pub const WIN_W: f32 = 740.0;
/// 最大高度（长文本/大图时沿用原默认高度）
pub const WIN_H: f32 = 560.0;
/// 最小高度（短文本/小图不再撑满出大片空白编辑区）
pub const MIN_H: f32 = 240.0;
/// 标题/副标题占 56，底部操作条占 62
const CHROME_H: f32 = 118.0;
const MIN_CONTENT_H: f32 = 96.0;
const MAX_CONTENT_H: f32 = WIN_H - CHROME_H;
const LINE_H: f32 = 22.0;
const TEXT_PAD_H: f32 = 16.0;
/// 740 宽下编辑区一行约可容纳的单位数（半角=1、全角/中文=2，半角字符按 7.5px 估算）
const UNITS_PER_LINE: f32 = 92.0;
pub const BTN_W_PASTE: f32 = 96.0;
pub const BTN_W_COPY: f32 = 66.0;
pub const BTN_W_CLOSE: f32 = 66.0;
const PREVIEW_CLOSE: u32 = WM_APP + 11;

const EM_SETLIMITTEXT: u32 = 0x00C5;
const WM_GETTEXTLENGTH: u32 = 0x000E;
const WM_GETTEXT: u32 = 0x000D;
const EM_GETLINECOUNT: u32 = 0x00BA;
const EM_LINESCROLL: u32 = 0x00B6;
const EM_GETFIRSTVISIBLELINE: u32 = 0x00CE;
const EM_GETRECT: u32 = 0x00B2;
const EM_LINEINDEX: u32 = 0x00BB;
const EM_POSFROMCHAR: u32 = 0x00D6;
const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_CAPTURECHANGED: u32 = 0x0215;
/// 编辑区右侧留给自绘滚动条的宽度（逻辑像素）
pub const SCROLL_GUTTER: f32 = 14.0;
/// 滚轮一格滚动的行数
const WHEEL_LINES: i32 = 3;

#[derive(Clone)]
pub struct Frame {
    pub w: i32,
    pub h: i32,
    pub bgra: Vec<u8>,
}

#[derive(Clone, Copy)]
pub struct Layout {
    pub content: RECT,
    pub close: RECT,
    pub copy: RECT,
    pub paste: RECT,
    pub title: RECT,
    pub sub: RECT,
    pub hint: RECT,
    /// 自绘滚动条轨道（位于编辑区右侧留白内）
    pub scroll_track: RECT,
}

pub fn layout(w: i32, h: i32, s: f32) -> Layout {
    let pad = ui::px(18.0, s);
    let content = RECT {
        left: pad,
        top: ui::px(56.0, s),
        right: w - pad,
        bottom: h - ui::px(62.0, s),
    };
    let bh = ui::px(32.0, s);
    let bottom = h - ui::px(14.0, s);
    let gap = ui::px(10.0, s);
    let bw_close = ui::px(BTN_W_CLOSE, s);
    let bw_copy = ui::px(BTN_W_COPY, s);
    let bw_paste = ui::px(BTN_W_PASTE, s);
    let right = w - pad;
    let close = RECT {
        left: right - bw_close,
        top: bottom - bh,
        right,
        bottom,
    };
    let copy = RECT {
        left: close.left - gap - bw_copy,
        top: bottom - bh,
        right: close.left - gap,
        bottom,
    };
    let paste = RECT {
        left: copy.left - gap - bw_paste,
        top: bottom - bh,
        right: copy.left - gap,
        bottom,
    };
    Layout {
        content,
        close,
        copy,
        paste,
        title: RECT {
            left: pad,
            top: ui::px(10.0, s),
            right: w - pad,
            bottom: ui::px(34.0, s),
        },
        sub: RECT {
            left: pad,
            top: ui::px(32.0, s),
            right: w - pad,
            bottom: ui::px(52.0, s),
        },
        hint: RECT {
            left: pad,
            top: bottom - bh,
            right: paste.left - gap,
            bottom,
        },
        scroll_track: RECT {
            left: content.right - ui::px(SCROLL_GUTTER, s),
            top: content.top + ui::px(4.0, s),
            right: content.right - ui::px(2.0, s),
            bottom: content.bottom - ui::px(4.0, s),
        },
    }
}

/// 编辑控件实际矩形：右侧让出自绘滚动条留白
fn edit_rect(l: &Layout, s: f32) -> RECT {
    RECT {
        left: l.content.left + ui::px(2.0, s),
        top: l.content.top + ui::px(2.0, s),
        right: l.content.right - ui::px(SCROLL_GUTTER, s) - ui::px(2.0, s),
        bottom: l.content.bottom - ui::px(2.0, s),
    }
}

fn char_units(c: char) -> usize {
    match c {
        '\t' => 4,
        c if (c as u32) < 0x2E80 => 1,
        _ => 2,
    }
}

/// 按编辑区宽度粗估折行后的行数（半角 1、全角 2，空行也算一行）
pub fn estimate_lines(text: &str, units_per_line: f32) -> usize {
    let mut lines = 0usize;
    for para in text.split('\n') {
        let units: usize = para.chars().map(char_units).sum();
        let n = ((units as f32 / units_per_line.max(1.0)).ceil() as usize).max(1);
        lines = lines.saturating_add(n);
        if lines > 400 {
            return 400;
        }
    }
    lines.max(1)
}

/// 按内容长度 / 图片原始像素尺寸收敛后的预览窗口逻辑高度（限制在 [MIN_H, WIN_H]）
pub fn desired_height(kind: &str, entry: &Entry, scale: f32) -> f32 {
    let content_h = if kind == "image" {
        // 图片按原始像素 1:1 显示（不放大）；除以 DPI 缩放得到逻辑高度
        let ih = if entry.height > 0 { entry.height as f32 } else { 200.0 };
        ih / scale.max(0.5)
    } else if kind == "file" {
        let joined = entry.paths.join("\n");
        estimate_lines(&joined, UNITS_PER_LINE) as f32 * LINE_H + TEXT_PAD_H
    } else {
        estimate_lines(&entry.text, UNITS_PER_LINE) as f32 * LINE_H + TEXT_PAD_H
    };
    let content_h = content_h.clamp(MIN_CONTENT_H, MAX_CONTENT_H);
    (CHROME_H + content_h).clamp(MIN_H, WIN_H)
}

fn contains(r: RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

fn rgb_parts(c: Argb) -> (u8, u8, u8) {
    (((c >> 16) & 0xFF) as u8, ((c >> 8) & 0xFF) as u8, (c & 0xFF) as u8)
}

fn build_frame(app: &App, entry: &Entry, bw: i32, bh: i32) -> Option<Frame> {
    if bw <= 0 || bh <= 0 || entry.image.is_empty() {
        return None;
    }
    let bytes = fs::read(app.store.image_path(entry)).ok()?;
    let lower = entry.image.to_ascii_lowercase();
    let (rgba, w, h) = if lower.ends_with(".png") {
        crate::img::decode_to_rgba(&bytes)?
    } else {
        crate::img::dib_to_rgba(&bytes)?
    };
    // 小于内容区时按原始像素显示，不放大，避免发糊与锯齿
    let (tr, tw, th) = if w as i32 <= bw && h as i32 <= bh {
        (rgba, w, h)
    } else {
        crate::img::thumbnail_rgba(&rgba, w, h, bw as u32, bh as u32)?
    };
    let pal = Palette::of(app.theme.dark);
    let (br, bg, bb) = rgb_parts(pal.field_bg);
    let mut buf = vec![0u8; (bw * bh * 4) as usize];
    for px in buf.chunks_exact_mut(4) {
        px[0] = bb;
        px[1] = bg;
        px[2] = br;
        px[3] = 255;
    }
    let ox = (bw - tw as i32) / 2;
    let oy = (bh - th as i32) / 2;
    for y in 0..th as i32 {
        for x in 0..tw as i32 {
            let si = ((y * tw as i32 + x) * 4) as usize;
            let a = tr[si + 3] as u32;
            if a == 0 {
                continue;
            }
            let inv = 255 - a;
            let r = ((tr[si] as u32 * a + br as u32 * inv + 127) / 255) as u8;
            let g = ((tr[si + 1] as u32 * a + bg as u32 * inv + 127) / 255) as u8;
            let b = ((tr[si + 2] as u32 * a + bb as u32 * inv + 127) / 255) as u8;
            let dx = ox + x;
            let dy = oy + y;
            if dx < 0 || dy < 0 || dx >= bw || dy >= bh {
                continue;
            }
            let di = ((dy * bw + dx) * 4) as usize;
            buf[di] = b;
            buf[di + 1] = g;
            buf[di + 2] = r;
            buf[di + 3] = 255;
        }
    }
    Some(Frame {
        w: bw,
        h: bh,
        bgra: buf,
    })
}

unsafe fn draw_button(
    hdc: HDC,
    r: RECT,
    text: &str,
    fill: Argb,
    fg: Argb,
    border: Option<Argb>,
    app: &App,
) {
    let g = Gfx::new(hdc);
    let rad = ui::px(10.0, app.scale) as f32;
    if let Some(g) = &g {
        g.fill_round(r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32, rad, fill);
        if let Some(b) = border {
            g.stroke_round(r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32, rad, 1.0, b);
        }
    }
    ui::draw_text(hdc, text, r, &app.fonts.badge, colorref(fg), DT_CENTER | DT_VCENTER);
}

unsafe fn preview_size(app: &App) -> (i32, i32) {
    let mut rc = RECT::default();
    let _ = GetClientRect(app.preview_hwnd, &mut rc);
    ((rc.right - rc.left).max(1), (rc.bottom - rc.top).max(1))
}

/// 编辑区滚动度量：滚动条几何 + 当前首行、总行数、一屏行数；内容不足一屏或非文本/文件时返回 None
unsafe fn edit_scrollbar(
    app: &App,
    w: i32,
    h: i32,
) -> Option<(ui::Scrollbar, usize, usize, usize)> {
    if app.preview_kind == "image" || app.preview_edit.0.is_null() {
        return None;
    }
    let s = app.scale;
    let l = layout(w, h, s);
    let total = SendMessageW(app.preview_edit, EM_GETLINECOUNT, None, None)
        .0
        .max(0) as usize;
    let first = SendMessageW(app.preview_edit, EM_GETFIRSTVISIBLELINE, None, None)
        .0
        .max(0) as usize;
    let mut er = RECT::default();
    let _ = SendMessageW(
        app.preview_edit,
        EM_GETRECT,
        Some(WPARAM(0)),
        Some(LPARAM(&mut er as *mut RECT as isize)),
    );
    // 用编辑框自己的排版行高（EM_POSFROMCHAR 第 0 行与第 1 行 y 差）计算一屏行数。
    // 固定 LINE_H 只是估算，会和 EDIT 实际行距偏差 2–3 行，导致滑块拖到底仍差几行。
    let mut line_h = ui::px(LINE_H, s).max(1);
    let li1 = SendMessageW(app.preview_edit, EM_LINEINDEX, Some(WPARAM(1)), None).0;
    if li1 > 0 {
        let p0 = SendMessageW(app.preview_edit, EM_POSFROMCHAR, Some(WPARAM(0)), None).0;
        let p1 = SendMessageW(app.preview_edit, EM_POSFROMCHAR, Some(WPARAM(li1 as usize)), None).0;
        let y0 = ((p0 >> 16) & 0xFFFF) as i32;
        let y1 = ((p1 >> 16) & 0xFFFF) as i32;
        if y1 > y0 {
            line_h = y1 - y0;
        }
    }
    let page = (((er.bottom - er.top).max(1) / line_h.max(1)).max(1)) as usize;
    let sb = ui::scrollbar_geom(l.scroll_track, total as i32, page as i32, first as i32, s)?;
    Some((sb, first, total, page))
}

/// 将编辑区首行滚动到绝对目标行；返回是否发生滚动
unsafe fn scroll_edit_to(app: &App, target: i32) -> bool {
    if app.preview_edit.0.is_null() {
        return false;
    }
    let (w, h) = preview_size(app);
    if let Some((_, first, total, page)) = edit_scrollbar(app, w, h) {
        let max_first = total.saturating_sub(page) as i32;
        let target = target.clamp(0, max_first.max(0));
        let delta = target - first as i32;
        if delta != 0 {
            let _ = SendMessageW(
                app.preview_edit,
                EM_LINESCROLL,
                Some(WPARAM(0)),
                Some(LPARAM(delta as isize)),
            );
            let _ = InvalidateRect(Some(app.preview_hwnd), None, false);
            return true;
        }
    }
    false
}

unsafe fn scroll_edit_by(app: &App, delta_lines: i32) -> bool {
    if app.preview_edit.0.is_null() {
        return false;
    }
    let (w, h) = preview_size(app);
    if let Some((_, first, _, _)) = edit_scrollbar(app, w, h) {
        return scroll_edit_to(app, first as i32 + delta_lines);
    }
    false
}

unsafe fn paint_content(app: &App, hdc: HDC, w: i32, h: i32) {
    let pal = Palette::of(app.theme.dark);
    let s = app.scale;
    let l = layout(w, h, s);
    let g = Gfx::new(hdc);

    // 窗口底
    if let Some(g) = &g {
        g.fill_rect(0.0, 0.0, w as f32, h as f32, pal.window_bg);
    } else {
        ui::fill_rect(hdc, RECT { left: 0, top: 0, right: w, bottom: h }, colorref(pal.window_bg));
    }

    let title = match app.preview_kind.as_str() {
        "text" => "文本预览 / 编辑",
        "file" => "文件列表",
        "image" => "图片预览",
        _ => "预览",
    };
    ui::draw_text(
        hdc,
        title,
        l.title,
        &app.fonts.heading,
        colorref(pal.text),
        DT_LEFT | DT_VCENTER,
    );
    ui::draw_text(
        hdc,
        &app.preview_sub,
        l.sub,
        &app.fonts.meta,
        colorref(pal.text_secondary),
        DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS,
    );

    // 内容卡片（圆角 14 + 轻阴影 + 极淡描边）
    let card = l.content;
    if let Some(g) = &g {
        g.shadow_round(
            card.left as f32, card.top as f32,
            (card.right - card.left) as f32, (card.bottom - card.top) as f32,
            14.0, 6.0, pal.card_shadow, 0.35,
        );
        g.fill_round(
            card.left as f32, card.top as f32,
            (card.right - card.left) as f32, (card.bottom - card.top) as f32,
            14.0, pal.content_bg,
        );
        g.stroke_round(
            card.left as f32, card.top as f32,
            (card.right - card.left) as f32, (card.bottom - card.top) as f32,
            14.0, 1.0, pal.hairline,
        );
    }

    // 图片内容
    if app.preview_kind == "image" {
        let cr = l.content;
        if let Some(f) = &app.preview_frame {
            let rad = ui::px(10.0, s);
            let rgn = CreateRoundRectRgn(cr.left, cr.top, cr.right + 1, cr.bottom + 1, rad * 2, rad * 2);
            let _ = SelectClipRgn(hdc, Some(rgn));
            let x = cr.left + ((cr.right - cr.left) - f.w) / 2;
            let y = cr.top + ((cr.bottom - cr.top) - f.h) / 2;
            let mut hdr = Vec::with_capacity(40);
            hdr.extend(40u32.to_le_bytes());
            hdr.extend(f.w.to_le_bytes());
            hdr.extend((-f.h).to_le_bytes());
            hdr.extend(1u16.to_le_bytes());
            hdr.extend(32u16.to_le_bytes());
            hdr.extend(0u32.to_le_bytes());
            hdr.extend(((f.w * f.h * 4) as u32).to_le_bytes());
            hdr.extend([0u8; 16]);
            let _ = StretchDIBits(
                hdc,
                x,
                y,
                f.w,
                f.h,
                0,
                0,
                f.w,
                f.h,
                Some(f.bgra.as_ptr() as *const core::ffi::c_void),
                hdr.as_ptr() as *const BITMAPINFO,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
            let _ = SelectClipRgn(hdc, None);
            let _ = DeleteObject(HGDIOBJ(rgn.0));
        } else {
            if let Some(g) = &g {
                g.fill_round(
                    cr.left as f32, cr.top as f32,
                    (cr.right - cr.left) as f32, (cr.bottom - cr.top) as f32,
                    10.0, pal.field_bg,
                );
            }
            ui::draw_text(
                hdc,
                "无法显示该图片（旧格式或文件损坏）",
                cr,
                &app.fonts.meta,
                colorref(pal.text_secondary),
                DT_CENTER | DT_VCENTER,
            );
        }
    }

    if app.preview_kind != "image" {
        // 编辑区底（圆角 10 + 字段描边），右侧滚动条留白与 EDIT 控件同色
        if let Some(g) = &g {
            g.fill_round(
                l.content.left as f32, l.content.top as f32,
                (l.content.right - l.content.left) as f32, (l.content.bottom - l.content.top) as f32,
                10.0, pal.field_bg,
            );
            g.stroke_round(
                l.content.left as f32, l.content.top as f32,
                (l.content.right - l.content.left) as f32, (l.content.bottom - l.content.top) as f32,
                10.0, 1.0, pal.field_border,
            );
        }
        // 自绘滚动条：内容不足一屏不显示；悬停/拖动时加宽
        if let Some((sb, _, _, _)) = edit_scrollbar(app, w, h) {
            ui::draw_scrollbar(
                hdc,
                &sb,
                s,
                colorref(pal.scroll),
                app.preview_drag.is_some() || app.preview_scroll_hover,
            );
        }
    }

    // 底部提示（按钮名与提示文案逐字一致：「仅复制」「复制并粘贴」）
    let hint = match app.preview_kind.as_str() {
        "text" => "可直接修改文字，点「仅复制」或「复制并粘贴」后生效 · Esc 关闭",
        "file" => "文件列表仅浏览，点「仅复制」或「复制并粘贴」使用原条目 · Esc 关闭",
        _ => "点「复制并粘贴」立即贴回原窗口 · Esc 关闭",
    };
    ui::draw_text(
        hdc,
        hint,
        l.hint,
        &app.fonts.small,
        colorref(pal.text_secondary),
        DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS,
    );

    draw_button(hdc, l.paste, "复制并粘贴", pal.primary, pal.primary_text, None, app);
    draw_button(
        hdc,
        l.copy,
        "仅复制",
        pal.keycap_bg,
        pal.text,
        Some(pal.keycap_border),
        app,
    );
    draw_button(
        hdc,
        l.close,
        "关闭",
        pal.keycap_bg,
        pal.text,
        Some(pal.keycap_border),
        app,
    );
}

unsafe fn paint_window(app: &App, target: HDC) {
    let mut client = RECT::default();
    let _ = GetClientRect(app.preview_hwnd, &mut client);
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

unsafe fn read_edit_text(hwnd: HWND) -> String {
    let len = SendMessageW(hwnd, WM_GETTEXTLENGTH, None, None).0;
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; len as usize + 2];
    let n = SendMessageW(
        hwnd,
        WM_GETTEXT,
        Some(WPARAM(len as usize + 1)),
        Some(LPARAM(buf.as_mut_ptr() as isize)),
    )
    .0;
    let n = n.max(0) as usize;
    String::from_utf16_lossy(&buf[..n.min(buf.len())]).replace("\r\n", "\n")
}

pub unsafe fn open(app: &mut App, entry: &Entry) {
    if app.preview_hwnd.0.is_null() {
        app.preview_hwnd = create_window(app as *mut App);
        if app.preview_hwnd.0.is_null() {
            return;
        }
    }
    // 清掉上一次的子编辑框
    if !app.preview_edit.0.is_null() {
        let _ = DestroyWindow(app.preview_edit);
        app.preview_edit = HWND(ptr::null_mut());
        app.preview_edit_old_proc = 0;
    }
    app.preview_entry_id = entry.id;
    app.preview_kind = entry.kind.clone();
    app.preview_frame = None;
    app.preview_drag = None;
    app.preview_scroll_hover = false;

    let base_w = ui::px(WIN_W, app.scale);
    let monitor = if !app.target_hwnd.0.is_null() && IsWindow(Some(app.target_hwnd)).as_bool() {
        MonitorFromWindow(app.target_hwnd, MONITOR_DEFAULTTONEAREST)
    } else {
        let mut pt = POINT::default();
        let _ = windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut pt);
        MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST)
    };
    let mut mi = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let (mut ml, mut mt, mut mr, mut mb) = (0, 0, 1920, 1080);
    if GetMonitorInfoW(monitor, &mut mi).as_bool() {
        ml = mi.rcWork.left;
        mt = mi.rcWork.top;
        mr = mi.rcWork.right;
        mb = mi.rcWork.bottom;
    }
    // 高度按内容收敛（短文本/小图不再占满 560 高），并受工作区与 MIN_H 约束
    let max_h = ((mb - mt) - 40).max(ui::px(MIN_H, app.scale));
    let base_h = ui::px(desired_height(&entry.kind, entry, app.scale), app.scale).min(max_h);
    let w = base_w.min((mr - ml) - 40).max(320);
    let h = base_h.min((mb - mt) - 40).max(ui::px(MIN_H, app.scale).min((mb - mt) - 40));
    let x = ml + ((mr - ml) - w) / 2;
    let y = mt + ((mb - mt) - h) / 2;

    let l = layout(w, h, app.scale);

    // 副标题信息
    let sub = if entry.is_image() {
        format!(
            "{} · {} × {} · {}",
            if entry.app.is_empty() { "未知来源" } else { &entry.app },
            entry.width,
            entry.height,
            ui::format_size(entry.bytes)
        )
    } else if entry.is_file() {
        format!(
            "{} · {} 项",
            if entry.app.is_empty() { "未知来源" } else { &entry.app },
            entry.paths.len()
        )
    } else {
        format!(
            "{} · {} 字{}",
            if entry.app.is_empty() { "未知来源" } else { &entry.app },
            entry.text.chars().count(),
            if entry.truncated { " · 已截断" } else { "" }
        )
    };
    app.preview_sub = sub;

    let _ = SetWindowPos(
        app.preview_hwnd,
        Some(HWND_TOPMOST),
        x,
        y,
        w,
        h,
        SWP_NOACTIVATE | SWP_SHOWWINDOW,
    );
    let _ = ShowWindow(app.preview_hwnd, SW_SHOW);
    let _ = SetForegroundWindow(app.preview_hwnd);

    if entry.is_text() || entry.is_file() {
        let style = 0x4000_0000u32
            | 0x1000_0000
            | 0x0004
            | 0x0040
            | 0x1000
            | 0x0100
            | if entry.is_file() { 0x0800 } else { 0x0000 };
        let er = edit_rect(&l, app.scale);
        let edit = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("EDIT"),
            w!(""),
            WINDOW_STYLE(style),
            er.left,
            er.top,
            er.right - er.left,
            er.bottom - er.top,
            Some(app.preview_hwnd),
            None,
            Some(HINSTANCE(GetModuleHandleW(None).unwrap_or_default().0)),
            None,
        );
        if let Ok(edit) = edit {
            app.preview_edit = edit;
            let _ = SendMessageW(
                edit,
                WM_SETFONT,
                Some(WPARAM(app.fonts.body.0 as usize)),
                Some(LPARAM(1)),
            );
            let _ = SendMessageW(edit, EM_SETLIMITTEXT, Some(WPARAM(2_000_000)), None);
            let content = if entry.is_file() {
                entry.paths.join("\r\n")
            } else {
                entry.text.clone()
            };
            let wide: Vec<u16> = content.encode_utf16().chain(std::iter::once(0)).collect();
            let _ = SetWindowTextW(edit, PCWSTR(wide.as_ptr()));
            SetWindowLongPtrW(edit, GWLP_USERDATA, app as *mut App as isize);
            let old = SetWindowLongPtrW(
                edit,
                GWLP_WNDPROC,
                preview_edit_proc as *const () as usize as isize,
            );
            app.preview_edit_old_proc = old;
            let _ = SetFocus(Some(edit));
        }
    } else {
        app.preview_frame = build_frame(
            app,
            entry,
            (l.content.right - l.content.left).max(1),
            (l.content.bottom - l.content.top).max(1),
        );
        let _ = SetFocus(Some(app.preview_hwnd));
    }
    if !app.preview_edit.0.is_null() {
        let er = edit_rect(&l, app.scale);
        let _ = SetWindowPos(
            app.preview_edit,
            None,
            er.left,
            er.top,
            (er.right - er.left).max(1),
            (er.bottom - er.top).max(1),
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
    let _ = InvalidateRect(Some(app.preview_hwnd), None, false);
}

/// action: 0 关闭, 1 仅复制, 2 粘贴回原窗口
pub unsafe fn close(app: &mut App, action: u8) {
    let id = app.preview_entry_id;
    let kind = app.preview_kind.clone();
    let mut chosen = app.store.entries.iter().find(|e| e.id == id).cloned();
    if kind == "text" && !app.preview_edit.0.is_null() {
        let new_text = read_edit_text(app.preview_edit);
        if let Some(orig) = &chosen {
            if new_text != orig.text && action != 0 {
                if let Some(updated) = app.store.update_text(id, &new_text, &app.config) {
                    app.masks.borrow_mut().remove(&id);
                    app.thumbs.borrow_mut().remove(&id);
                    app.refresh_list();
                    chosen = Some(updated);
                }
            }
        }
    }
    if !app.preview_edit.0.is_null() {
        let _ = DestroyWindow(app.preview_edit);
        app.preview_edit = HWND(ptr::null_mut());
        app.preview_edit_old_proc = 0;
    }
    let _ = ShowWindow(app.preview_hwnd, SW_HIDE);
    app.preview_entry_id = 0;
    app.preview_kind.clear();
    app.preview_frame = None;
    app.preview_sub.clear();
    app.preview_drag = None;
    app.preview_scroll_hover = false;
    let _ = ReleaseCapture();

    let target = app.target_hwnd;
    let focus = app.target_focus;
    if action == 1 || action == 2 {
        if let Some(entry) = chosen {
            let ok = app.clipboard_put(&entry, false);
            if ok {
                app.restore_target(target, focus, action == 2);
                return;
            }
        }
    }
    app.restore_target(target, focus, false);
    let _ = GetForegroundWindow();
}

unsafe extern "system" fn preview_edit_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut App;
    if !ptr.is_null() {
        let app = &mut *ptr;
        if msg == WM_KEYDOWN && wparam.0 as u16 == 0x1B {
            let _ = PostMessageW(Some(app.preview_hwnd), PREVIEW_CLOSE, WPARAM(0), LPARAM(0));
            return LRESULT(0);
        }
        if msg == WM_CHAR && wparam.0 == 0x1B {
            return LRESULT(0);
        }
        if msg == WM_MOUSEWHEEL {
            let delta = ((wparam.0 >> 16) & 0xFFFF) as i16 as i32;
            if delta != 0 {
                let lines = if delta > 0 { -WHEEL_LINES } else { WHEEL_LINES };
                scroll_edit_by(app, lines);
            }
            return LRESULT(0);
        }
        let old: WNDPROC = std::mem::transmute::<isize, WNDPROC>(app.preview_edit_old_proc);
        let res = CallWindowProcW(old, hwnd, msg, wparam, lparam);
        // 键入/点击/方向键可能改变首行，重绘自绘滚动条
        if matches!(msg, WM_KEYDOWN | WM_CHAR | WM_LBUTTONDOWN | WM_LBUTTONUP) {
            let _ = InvalidateRect(Some(app.preview_hwnd), None, false);
        }
        return res;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

pub unsafe extern "system" fn preview_proc(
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
            let (w, h) = preview_size(app);
            // 自绘滚动条：滑块拖拽 / 点击轨道翻页，优先于按钮命中
            if let Some((sb, _, _, page)) = edit_scrollbar(app, w, h) {
                if ui::scrollbar_hit(&sb, x, y) {
                    if y >= sb.thumb.top && y < sb.thumb.bottom {
                        app.preview_drag = Some(y - sb.thumb.top);
                        SetCapture(hwnd);
                    } else if y < sb.thumb.top {
                        scroll_edit_by(app, -(page as i32));
                    } else {
                        scroll_edit_by(app, page as i32);
                    }
                    let _ = InvalidateRect(Some(hwnd), None, false);
                    return LRESULT(0);
                }
            }
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let l = layout(rc.right - rc.left, rc.bottom - rc.top, app.scale);
            if contains(l.close, x, y) {
                close(app, 0);
            } else if contains(l.copy, x, y) {
                close(app, 1);
            } else if contains(l.paste, x, y) {
                close(app, 2);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if app.preview_drag.take().is_some() {
                let _ = ReleaseCapture();
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            app.preview_drag = None;
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let (w, h) = preview_size(app);
            if let Some(grab) = app.preview_drag {
                if let Some((sb, _, total, page)) = edit_scrollbar(app, w, h) {
                    let target = ui::scroll_from_thumb_top(
                        sb.track,
                        total as i32,
                        page as i32,
                        y - grab,
                        app.scale,
                    );
                    scroll_edit_to(app, target);
                }
                return LRESULT(0);
            }
            let hover = edit_scrollbar(app, w, h)
                .map(|(sb, _, _, _)| ui::scrollbar_hit(&sb, x, y))
                .unwrap_or(false);
            if hover != app.preview_scroll_hover {
                app.preview_scroll_hover = hover;
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            let mut tme = windows::Win32::UI::Input::KeyboardAndMouse::TRACKMOUSEEVENT {
                cbSize: size_of::<windows::Win32::UI::Input::KeyboardAndMouse::TRACKMOUSEEVENT>()
                    as u32,
                dwFlags: windows::Win32::UI::Input::KeyboardAndMouse::TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            let _ = TrackMouseEvent(&mut tme);
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            if app.preview_scroll_hover {
                app.preview_scroll_hover = false;
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if wparam.0 as u16 == 0x1B {
                close(app, 0);
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_NCHITTEST => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            if y < ui::px(52.0, app.scale) && x >= 0 && x < rc.right {
                return LRESULT(2); // HTCAPTION
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_CTLCOLOREDIT => {
            let hdc = HDC(lparam.0 as *mut core::ffi::c_void);
            let pal = Palette::of(app.theme.dark);
            SetTextColor(hdc, colorref(pal.text));
            SetBkColor(hdc, colorref(crate::visual::over(pal.window_bg, pal.field_bg)));
            LRESULT(app.edit_brush.0 as isize)
        }
        WM_CLOSE | PREVIEW_CLOSE => {
            close(app, 0);
            LRESULT(0)
        }
        WM_DESTROY => {
            app.preview_hwnd = HWND(ptr::null_mut());
            app.preview_edit = HWND(ptr::null_mut());
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn create_window(app_ptr: *mut App) -> HWND {
    let app = &mut *app_ptr;
    let hmodule = GetModuleHandleW(None).unwrap_or_default();
    let hinstance = HINSTANCE(hmodule.0);
    let class_name = w!("QingTiePreview");
    let wc = WNDCLASSW {
        style: CS_DROPSHADOW,
        lpfnWndProc: Some(preview_proc),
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
    let w = ui::px(WIN_W, app.scale);
    let h = ui::px(MIN_H, app.scale);
    let hwnd = match CreateWindowExW(
        WINDOW_EX_STYLE(0x0000_0080),
        class_name,
        w!("轻贴预览"),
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
