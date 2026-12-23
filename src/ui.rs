use std::borrow::Cow;
use std::fs;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, RECT};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreatePen, CreateRoundRectRgn,
    CreateSolidBrush, DeleteObject, DrawTextW, FillRect, GetStockObject, HGDIOBJ, RoundRect,
    SelectClipRgn, SelectObject, SetBkMode, SetBrushOrgEx, SetStretchBltMode, SetTextColor,
    StretchDIBits, BITMAPINFO, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, DEFAULT_CHARSET,
    DIB_RGB_COLORS, DRAW_TEXT_FORMAT, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX,
    DT_SINGLELINE, DT_VCENTER, FF_DONTCARE, HALFTONE, NULL_BRUSH, NULL_PEN, OUT_DEFAULT_PRECIS,
    PS_SOLID, SRCCOPY, TRANSPARENT,
};
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;

use crate::model::{format_time, now_ms, Entry};
use crate::App;

#[derive(Clone)]
pub struct Thumb {
    pub w: i32,
    pub h: i32,
    pub rgba: Vec<u8>,
    pub box_w: i32,
    pub box_h: i32,
}

#[derive(Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    pub bg: COLORREF,
    pub field: COLORREF,
    pub hover: COLORREF,
    pub selected: COLORREF,
    pub selected_text: COLORREF,
    pub text: COLORREF,
    pub secondary: COLORREF,
    pub separator: COLORREF,
    pub accent: COLORREF,
    pub pill_bg: COLORREF,
    pub pill_text: COLORREF,
    pub badge_bg: COLORREF,
    pub badge_text: COLORREF,
    pub thumb_bg: COLORREF,
    pub scroll_bar: COLORREF,
    pub danger_fill: COLORREF,
    pub danger_text: COLORREF,
    pub switch_off: COLORREF,
    pub switch_border: COLORREF,
    pub segment_track: COLORREF,
    pub segment_selected: COLORREF,
}

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF(r as u32 | ((g as u32) << 8) | ((b as u32) << 16))
}

impl Theme {
    pub fn light() -> Self {
        Theme {
            dark: false,
            bg: rgb(255, 255, 255),
            field: rgb(239, 239, 240),
            hover: rgb(242, 242, 247),
            selected: rgb(0, 113, 236),
            selected_text: rgb(255, 255, 255),
            text: rgb(0, 0, 0),
            secondary: rgb(106, 106, 111),
            separator: rgb(209, 209, 214),
            accent: rgb(0, 122, 255),
            pill_bg: rgb(224, 238, 252),
            pill_text: rgb(0, 98, 206),
            badge_bg: rgb(236, 236, 240),
            badge_text: rgb(95, 95, 100),
            thumb_bg: rgb(242, 242, 247),
            scroll_bar: rgb(198, 198, 203),
            danger_fill: rgb(222, 51, 42),
            danger_text: rgb(193, 38, 30),
            switch_off: rgb(233, 233, 235),
            switch_border: rgb(120, 120, 126),
            segment_track: rgb(224, 224, 226),
            segment_selected: rgb(255, 255, 255),
        }
    }

    pub fn dark() -> Self {
        Theme {
            dark: true,
            bg: rgb(28, 28, 30),
            field: rgb(44, 44, 46),
            hover: rgb(44, 44, 46),
            selected: rgb(9, 116, 223),
            selected_text: rgb(255, 255, 255),
            text: rgb(255, 255, 255),
            secondary: rgb(152, 152, 157),
            separator: rgb(58, 58, 60),
            accent: rgb(10, 132, 255),
            pill_bg: rgb(24, 51, 80),
            pill_text: rgb(63, 158, 255),
            badge_bg: rgb(58, 58, 60),
            badge_text: rgb(199, 199, 204),
            thumb_bg: rgb(44, 44, 46),
            scroll_bar: rgb(72, 72, 74),
            danger_fill: rgb(216, 59, 49),
            danger_text: rgb(255, 105, 97),
            switch_off: rgb(58, 58, 60),
            switch_border: rgb(142, 142, 147),
            segment_track: rgb(58, 58, 60),
            segment_selected: rgb(99, 99, 102),
        }
    }
}

pub fn system_uses_dark() -> bool {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    let hk = RegKey::predef(HKEY_CURRENT_USER);
    hk.open_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize")
        .and_then(|k| k.get_value::<u32, _>("AppsUseLightTheme"))
        .map(|v| v == 0)
        .unwrap_or(false)
}

pub struct Fonts {
    pub body: windows::Win32::Graphics::Gdi::HFONT,
    pub meta: windows::Win32::Graphics::Gdi::HFONT,
    pub semibold: windows::Win32::Graphics::Gdi::HFONT,
    pub badge: windows::Win32::Graphics::Gdi::HFONT,
    pub small: windows::Win32::Graphics::Gdi::HFONT,
    pub heading: windows::Win32::Graphics::Gdi::HFONT,
}

impl Fonts {
    pub unsafe fn new(scale: f32) -> Self {
        Fonts {
            body: make_font(px(15.0, scale), 400),
            meta: make_font(px(13.0, scale), 400),
            semibold: make_font(px(15.0, scale), 600),
            badge: make_font(px(12.0, scale), 600),
            small: make_font(px(12.0, scale), 400),
            heading: make_font(px(17.0, scale), 600),
        }
    }

    pub unsafe fn destroy(&self) {
        for f in [
            self.body,
            self.meta,
            self.semibold,
            self.badge,
            self.small,
            self.heading,
        ] {
            let _ = DeleteObject(HGDIOBJ(f.0));
        }
    }
}

unsafe fn make_font(height: i32, weight: i32) -> windows::Win32::Graphics::Gdi::HFONT {
    let face: Vec<u16> = "Microsoft YaHei UI\0".encode_utf16().collect();
    CreateFontW(
        -height.max(1),
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        DEFAULT_CHARSET,
        OUT_DEFAULT_PRECIS,
        CLIP_DEFAULT_PRECIS,
        CLEARTYPE_QUALITY,
        FF_DONTCARE.0 as u32,
        PCWSTR(face.as_ptr()),
    )
}

pub fn px(v: f32, scale: f32) -> i32 {
    (v * scale).round() as i32
}

// ---------- 布局 ----------

pub const PANEL_W: f32 = 560.0;
const PAD: f32 = 12.0;
const SEARCH_TOP: f32 = 12.0;
const SEARCH_H: f32 = 40.0;
const LIST_TOP: f32 = 60.0;
const ROW_H: f32 = 60.0;
const CARD_H: f32 = 56.0;
const FOOTER_H: f32 = 34.0;
const EMPTY_H: f32 = 126.0;
pub const MAX_ROWS: usize = 7;

pub fn panel_height(count: usize, scale: f32) -> i32 {
    if count == 0 {
        px(LIST_TOP + EMPTY_H + FOOTER_H, scale)
    } else {
        let rows = count.min(MAX_ROWS) as f32;
        px(LIST_TOP + rows * ROW_H + FOOTER_H, scale)
    }
}

pub fn edit_rect(client_w: i32, scale: f32) -> RECT {
    RECT {
        left: px(PAD + 38.0, scale),
        top: px(SEARCH_TOP + 7.0, scale),
        right: client_w - px(PAD + 30.0, scale),
        bottom: px(SEARCH_TOP + SEARCH_H - 7.0, scale),
    }
}

pub fn search_rect(client_w: i32, scale: f32) -> RECT {
    RECT {
        left: px(PAD, scale),
        top: px(SEARCH_TOP, scale),
        right: client_w - px(PAD, scale),
        bottom: px(SEARCH_TOP + SEARCH_H, scale),
    }
}

pub fn clear_center(client_w: i32, scale: f32) -> (i32, i32) {
    (
        client_w - px(PAD + 20.0, scale),
        px(SEARCH_TOP + SEARCH_H / 2.0, scale),
    )
}

pub fn row_rect(row: usize, client_w: i32, scale: f32) -> RECT {
    let top = px(LIST_TOP + row as f32 * ROW_H + (ROW_H - CARD_H) / 2.0, scale);
    RECT {
        left: px(8.0, scale),
        top,
        right: client_w - px(8.0, scale),
        bottom: top + px(CARD_H, scale),
    }
}

pub fn row_index_at(app: &App, x: i32, y: i32) -> Option<usize> {
    let sc = app.scale;
    let top = px(LIST_TOP, sc);
    let bottom = top + app.rows_visible as i32 * px(ROW_H, sc);
    if y < top || y >= bottom || x < px(8.0, sc) || x > app.panel_w() - px(8.0, sc) {
        return None;
    }
    let row = ((y - top) as f32 / (ROW_H * sc)) as usize;
    let idx = app.scroll + row;
    if idx < app.filtered.len() {
        Some(idx)
    } else {
        None
    }
}

pub fn hit_clear(app: &App, x: i32, y: i32) -> bool {
    if app.query.is_empty() {
        return false;
    }
    let (cx, cy) = clear_center(app.panel_w(), app.scale);
    let r = px(14.0, app.scale);
    (x - cx).pow(2) + (y - cy).pow(2) <= r * r
}

pub fn footer_rect(client_h: i32, scale: f32) -> RECT {
    RECT {
        left: px(PAD + 2.0, scale),
        top: client_h - px(FOOTER_H, scale),
        right: 0,
        bottom: client_h,
    }
}

// ---------- 绘图工具 ----------

pub unsafe fn fill_round(hdc: windows::Win32::Graphics::Gdi::HDC, r: RECT, radius: i32, color: COLORREF) {
    let brush = CreateSolidBrush(color);
    let old_b = SelectObject(hdc, HGDIOBJ(brush.0));
    let old_p = SelectObject(hdc, GetStockObject(NULL_PEN));
    let _ = RoundRect(hdc, r.left, r.top, r.right, r.bottom, radius * 2, radius * 2);
    SelectObject(hdc, old_b);
    SelectObject(hdc, old_p);
    let _ = DeleteObject(HGDIOBJ(brush.0));
}

pub unsafe fn stroke_round(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    r: RECT,
    radius: i32,
    color: COLORREF,
    width: i32,
) {
    let pen = CreatePen(PS_SOLID, width.max(1), color);
    let old_p = SelectObject(hdc, HGDIOBJ(pen.0));
    let old_b = SelectObject(hdc, GetStockObject(NULL_BRUSH));
    let _ = RoundRect(hdc, r.left, r.top, r.right, r.bottom, radius * 2, radius * 2);
    SelectObject(hdc, old_p);
    SelectObject(hdc, old_b);
    let _ = DeleteObject(HGDIOBJ(pen.0));
}

pub unsafe fn fill_rect(hdc: windows::Win32::Graphics::Gdi::HDC, r: RECT, color: COLORREF) {
    let brush = CreateSolidBrush(color);
    FillRect(hdc, &r, brush);
    let _ = DeleteObject(HGDIOBJ(brush.0));
}

pub unsafe fn stroke_circle(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    cx: i32,
    cy: i32,
    r: i32,
    color: COLORREF,
    width: i32,
) {
    let pen = CreatePen(PS_SOLID, width.max(1), color);
    let old_p = SelectObject(hdc, HGDIOBJ(pen.0));
    let old_b = SelectObject(hdc, GetStockObject(NULL_BRUSH));
    let _ = windows::Win32::Graphics::Gdi::Ellipse(hdc, cx - r, cy - r, cx + r, cy + r);
    SelectObject(hdc, old_p);
    SelectObject(hdc, old_b);
    let _ = DeleteObject(HGDIOBJ(pen.0));
}

pub unsafe fn fill_circle(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    cx: i32,
    cy: i32,
    r: i32,
    color: COLORREF,
) {
    let brush = CreateSolidBrush(color);
    let old_b = SelectObject(hdc, HGDIOBJ(brush.0));
    let old_p = SelectObject(hdc, GetStockObject(NULL_PEN));
    let _ = windows::Win32::Graphics::Gdi::Ellipse(hdc, cx - r, cy - r, cx + r, cy + r);
    SelectObject(hdc, old_b);
    SelectObject(hdc, old_p);
    let _ = DeleteObject(HGDIOBJ(brush.0));
}

pub unsafe fn draw_text(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    s: &str,
    mut r: RECT,
    font: &windows::Win32::Graphics::Gdi::HFONT,
    color: COLORREF,
    flags: DRAW_TEXT_FORMAT,
) {
    if s.is_empty() || r.right <= r.left {
        return;
    }
    let mut w: Vec<u16> = s.encode_utf16().collect();
    let old = SelectObject(hdc, HGDIOBJ(font.0));
    SetTextColor(hdc, color);
    SetBkMode(hdc, TRANSPARENT);
    let _ = DrawTextW(hdc, &mut w, &mut r, flags | DT_NOPREFIX | DT_SINGLELINE);
    SelectObject(hdc, old);
}

fn file_title(entry: &Entry) -> String {
    fn leaf(p: &str) -> String {
        std::path::Path::new(p)
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(p)
            .to_string()
    }
    match entry.paths.len() {
        0 => "文件".into(),
        1 => leaf(&entry.paths[0]),
        n => format!("{} 等 {} 项", leaf(&entry.paths[0]), n),
    }
}

unsafe fn preview_line(text: &str) -> String {
    let joined: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    joined.chars().take(160).collect()
}

pub fn format_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / 1048576.0)
    } else {
        format!("{} KB", (bytes / 1024).max(1))
    }
}

pub unsafe fn paint_edit_placeholder(
    app: &App,
    hdc: windows::Win32::Graphics::Gdi::HDC,
    mut r: RECT,
) {
    let brush = CreateSolidBrush(app.theme.field);
    FillRect(hdc, &r, brush);
    let _ = DeleteObject(HGDIOBJ(brush.0));
    let mut w: Vec<u16> = "搜索内容：@来源  type:image  /正则/  #标签".encode_utf16().collect();
    let old = SelectObject(hdc, HGDIOBJ(app.fonts.body.0));
    SetTextColor(hdc, app.theme.secondary);
    SetBkMode(hdc, TRANSPARENT);
    r.left += px(2.0, app.scale);
    let _ = DrawTextW(
        hdc,
        &mut w,
        &mut r,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );
    SelectObject(hdc, old);
}

/// 敏感条目的遮罩文本（按条目缓存，避免每次重绘重复扫描长文本）
pub fn cached_mask(app: &App, entry: &Entry) -> String {
    {
        if let Some(m) = app.masks.borrow().get(&entry.id) {
            return m.clone();
        }
    }
    let m = crate::sensitive::mask_text(&entry.text);
    app.masks.borrow_mut().insert(entry.id, m.clone());
    m
}

// ---------- 主绘制 ----------

pub unsafe fn paint(app: &App, hdc: windows::Win32::Graphics::Gdi::HDC, w: i32, h: i32) {
    let theme = &app.theme;
    let sc = app.scale;
    let bg = RECT {
        left: 0,
        top: 0,
        right: w,
        bottom: h,
    };
    fill_rect(hdc, bg, theme.bg);

    // 细描边：让浅色桌面上也能看清面板边界
    stroke_round(hdc, bg, px(14.0, sc), theme.separator, 1);

    // 搜索框
    let sr = search_rect(w, sc);
    let sr_in = RECT {
        left: sr.left,
        top: sr.top,
        right: sr.right,
        bottom: sr.bottom,
    };
    fill_round(hdc, sr_in, px(10.0, sc), theme.field);
    stroke_round(hdc, sr_in, px(10.0, sc), theme.accent, px(2.0, sc).max(1));

    // 放大镜
    let cx = px(PAD + 21.0, sc);
    let cy = px(SEARCH_TOP + SEARCH_H / 2.0, sc);
    let r_circle = px(5.5, sc);
    let pen = CreatePen(PS_SOLID, px(1.6, sc).max(1), theme.secondary);
    let old_p = SelectObject(hdc, HGDIOBJ(pen.0));
    let old_b = SelectObject(hdc, GetStockObject(NULL_BRUSH));
    let _ = windows::Win32::Graphics::Gdi::Ellipse(
        hdc,
        cx - r_circle,
        cy - r_circle,
        cx + r_circle,
        cy + r_circle,
    );
    let _ = windows::Win32::Graphics::Gdi::MoveToEx(hdc, cx + px(4.0, sc), cy + px(4.0, sc), None);
    let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, cx + px(8.0, sc), cy + px(8.0, sc));
    SelectObject(hdc, old_p);
    SelectObject(hdc, old_b);
    let _ = DeleteObject(HGDIOBJ(pen.0));

    // 清除按钮
    if !app.query.is_empty() {
        let (ccx, ccy) = clear_center(w, sc);
        let arm = px(4.0, sc);
        let pen = CreatePen(PS_SOLID, px(1.6, sc).max(1), theme.secondary);
        let old_p = SelectObject(hdc, HGDIOBJ(pen.0));
        let _ = windows::Win32::Graphics::Gdi::MoveToEx(hdc, ccx - arm, ccy - arm, None);
        let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, ccx + arm, ccy + arm);
        let _ = windows::Win32::Graphics::Gdi::MoveToEx(hdc, ccx + arm, ccy - arm, None);
        let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, ccx - arm, ccy + arm);
        SelectObject(hdc, old_p);
        let _ = DeleteObject(HGDIOBJ(pen.0));
    }

    // 列表 / 空状态
    let now = now_ms();
    if app.filtered.is_empty() {
        let area_top = px(LIST_TOP, sc);
        let area_bottom = h - px(FOOTER_H, sc);
        let block_h = px(50.0, sc);
        let block_top = area_top + ((area_bottom - area_top - block_h) / 2).max(px(8.0, sc));
        let (title, sub) = if app.query.trim().is_empty() {
            (
                "还没有剪贴板记录",
                "复制一段文字、图片或文件，它会自动出现在这里",
            )
        } else {
            (
                "没有找到相关内容",
                "试试 @微信、type:image、#标签、/正则/，或按 Esc 清空",
            )
        };
        let title_rect = RECT {
            left: px(PAD, sc),
            right: w - px(PAD, sc),
            top: block_top,
            bottom: block_top + px(24.0, sc),
        };
        draw_text(
            hdc,
            title,
            title_rect,
            &app.fonts.semibold,
            theme.text,
            DT_CENTER | DT_VCENTER,
        );
        let sub_rect = RECT {
            left: px(PAD, sc),
            right: w - px(PAD, sc),
            top: block_top + px(26.0, sc),
            bottom: block_top + px(48.0, sc),
        };
        draw_text(
            hdc,
            sub,
            sub_rect,
            &app.fonts.meta,
            theme.secondary,
            DT_CENTER | DT_VCENTER,
        );
    } else {
        let rows = app.rows_visible;
        for j in 0..rows {
            let fi = app.scroll + j;
            if fi >= app.filtered.len() {
                break;
            }
            let entry_idx = app.filtered[fi];
            let entry = &app.store.entries[entry_idx];
            let rect = row_rect(j, w, sc);
            let selected = fi == app.selected;
            let hovered = app.hover == Some(fi);
            if selected {
                fill_round(hdc, rect, px(10.0, sc), theme.selected);
            } else if hovered {
                fill_round(hdc, rect, px(10.0, sc), theme.hover);
            }
            let text_primary = if selected {
                theme.selected_text
            } else {
                theme.text
            };
            let text_secondary = if selected {
                theme.selected_text
            } else {
                theme.secondary
            };

            // 序号键帽 1-9
            let badge_x = rect.left + px(12.0, sc);
            let badge_y = rect.top + px((CARD_H - 20.0) / 2.0, sc);
            let badge = RECT {
                left: badge_x,
                top: badge_y,
                right: badge_x + px(20.0, sc),
                bottom: badge_y + px(20.0, sc),
            };
            if fi < 9 {
                let (bb, bt) = if selected {
                    (rgb(255, 255, 255), rgb(0, 98, 206))
                } else {
                    (theme.badge_bg, theme.badge_text)
                };
                fill_round(hdc, badge, px(6.0, sc), bb);
                let mut br = badge;
                br.left += px(1.0, sc);
                draw_text(
                    hdc,
                    &(fi + 1).to_string(),
                    br,
                    &app.fonts.badge,
                    bt,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                );
            }

            let sensitive_active = !entry.sensitive.is_empty()
                && app.config.mask_sensitive
                && !app.revealed.contains(&entry.id);
            let shown: Cow<str> = if sensitive_active {
                Cow::Owned(cached_mask(app, entry))
            } else {
                Cow::Borrowed(entry.text.as_str())
            };
            let mut content_x = rect.left + px(42.0, sc);
            let title = if entry.is_image() {
                format!("图片  {} × {}", entry.width, entry.height)
            } else if entry.is_file() {
                file_title(entry)
            } else {
                preview_line(&shown)
            };
            let mut meta_parts: Vec<String> = Vec::new();
            if !entry.app.is_empty() {
                meta_parts.push(entry.app.clone());
            }
            meta_parts.push(format_time(entry.created_at, now));
            if entry.is_image() {
                meta_parts.push(format_size(entry.bytes));
            } else if entry.is_file() {
                meta_parts.push(if entry.paths.len() > 1 {
                    format!("{} 个文件", entry.paths.len())
                } else {
                    "文件".to_string()
                });
            } else {
                let mut s = format!("{} 字", entry.text.chars().count());
                if entry.truncated {
                    s.push_str(" · 已截断");
                }
                meta_parts.push(s);
            }
            if !entry.tags.is_empty() {
                let tags: Vec<String> = entry.tags.iter().map(|t| format!("#{t}")).collect();
                meta_parts.push(tags.join(" "));
            }
            if !entry.sensitive.is_empty() {
                if sensitive_active {
                    meta_parts.push(format!("已遮罩({})", entry.sensitive.join("/")));
                } else {
                    meta_parts.push(format!("敏感({})", entry.sensitive.join("/")));
                }
            }
            if let Some(qpos) = app.queue.iter().position(|q| q.id == entry.id) {
                meta_parts.push(format!("队列#{}", qpos + 1));
            }
            let meta = meta_parts.join(" · ");

            let pill_w = px(40.0, sc);
            let pill_h = px(20.0, sc);
            let pill_rect = RECT {
                left: rect.right - px(12.0, sc) - pill_w,
                top: rect.top + (rect.bottom - rect.top - pill_h) / 2,
                right: rect.right - px(12.0, sc),
                bottom: rect.top + (rect.bottom - rect.top - pill_h) / 2 + pill_h,
            };
            let content_right_pad = if entry.pinned {
                px(12.0 + 40.0 + 10.0, sc)
            } else {
                px(12.0, sc)
            };

            if entry.is_image() {
                let thumb = RECT {
                    left: content_x,
                    top: rect.top + px(10.0, sc),
                    right: content_x + px(56.0, sc),
                    bottom: rect.top + px(46.0, sc),
                };
                draw_thumbnail(hdc, app, entry, thumb);
                content_x = thumb.right + px(10.0, sc);
            } else if entry.is_file() {
                let icon = RECT {
                    left: content_x,
                    top: rect.top + px(10.0, sc),
                    right: content_x + px(56.0, sc),
                    bottom: rect.top + px(46.0, sc),
                };
                draw_file_glyph(hdc, icon, app);
                content_x = icon.right + px(10.0, sc);
            }

            let title_rect = RECT {
                left: content_x,
                top: rect.top + px(8.0, sc),
                right: rect.right - content_right_pad,
                bottom: rect.top + px(30.0, sc),
            };
            draw_text(
                hdc,
                &title,
                title_rect,
                &app.fonts.body,
                text_primary,
                DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS,
            );
            let meta_rect = RECT {
                left: content_x,
                top: rect.top + px(30.0, sc),
                right: rect.right - content_right_pad,
                bottom: rect.top + px(50.0, sc),
            };
            draw_text(
                hdc,
                &meta,
                meta_rect,
                &app.fonts.meta,
                text_secondary,
                DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS,
            );

            if entry.pinned {
                let (pb, pt) = if selected {
                    (rgb(255, 255, 255), rgb(0, 98, 206))
                } else {
                    (theme.pill_bg, theme.pill_text)
                };
                fill_round(hdc, pill_rect, px(10.0, sc), pb);
                draw_text(
                    hdc,
                    "置顶",
                    pill_rect,
                    &app.fonts.small,
                    pt,
                    DT_LEFT | DT_VCENTER | DT_CENTER,
                );
            }
        }

        // 滚动条
        let total = app.filtered.len();
        if total > app.rows_visible {
            let track = RECT {
                left: w - px(5.0, sc),
                top: px(LIST_TOP + 4.0, sc),
                right: w - px(3.0, sc),
                bottom: px(LIST_TOP, sc) + app.rows_visible as i32 * px(ROW_H, sc) - px(4.0, sc),
            };
            let track_h = (track.bottom - track.top).max(1);
            let thumb_h = (track_h as f32 * app.rows_visible as f32 / total as f32).max(px(20.0, sc) as f32) as i32;
            let max_scroll = total.saturating_sub(app.rows_visible) as f32;
            let progress = if max_scroll > 0.0 {
                app.scroll as f32 / max_scroll
            } else {
                0.0
            };
            let thumb_top = track.top + ((track_h - thumb_h) as f32 * progress) as i32;
            let thumb = RECT {
                left: track.left,
                top: thumb_top,
                right: track.right,
                bottom: thumb_top + thumb_h,
            };
            fill_round(hdc, thumb, px(1.0, sc).max(1), theme.scroll_bar);
        }
    }

    // 底部提示：临时状态 > 暂停提示 > 快捷键
    if h >= px(FOOTER_H + 24.0, sc) {
        let fr = footer_rect(h, sc);
        let now = now_ms();
        let status = app
            .status
            .as_ref()
            .filter(|(_, until)| *until > now)
            .map(|(s, _)| s.as_str());
        let (hint, hint_color): (String, COLORREF) = if let Some(s) = status {
            (s.to_string(), theme.text)
        } else if app.paused {
            (
                "剪贴板监听已暂停 · 托盘右键恢复".to_string(),
                theme.danger_text,
            )
        } else if !app.queue.is_empty() {
            (
                format!(
                    "粘贴队列 {} 条 · Ctrl+Alt+V 贴下一条",
                    app.queue.len()
                ),
                theme.text,
            )
        } else {
            (
                "↑↓ 选择  Enter 粘贴  Ctrl+E 预览  Ctrl+R 遮罩  Ctrl+Q 队列".to_string(),
                theme.secondary,
            )
        };
        draw_text(
            hdc,
            &hint,
            RECT {
                left: fr.left,
                top: fr.top,
                right: w - px(62.0, sc),
                bottom: fr.bottom - px(2.0, sc),
            },
            &app.fonts.small,
            hint_color,
            DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS,
        );
        draw_text(
            hdc,
            "Esc 关闭",
            RECT {
                left: w - px(72.0, sc),
                top: fr.top,
                right: w - px(PAD, sc),
                bottom: fr.bottom - px(2.0, sc),
            },
            &app.fonts.small,
            theme.secondary,
            DT_LEFT | DT_VCENTER,
        );
    }
}

fn colorref_rgb(c: COLORREF) -> (u8, u8, u8) {
    (
        (c.0 & 0xFF) as u8,
        ((c.0 >> 8) & 0xFF) as u8,
        ((c.0 >> 16) & 0xFF) as u8,
    )
}

fn get_thumb(app: &App, entry: &Entry, bw: i32, bh: i32) -> Option<Thumb> {
    if let Some(t) = app.thumbs.borrow().get(&entry.id) {
        if t.box_w == bw && t.box_h == bh {
            return Some(t.clone());
        }
    }
    let bytes = fs::read(app.store.image_path(entry)).ok()?;
    let lower = entry.image.to_ascii_lowercase();
    let (rgba, w, h) = if lower.ends_with(".png") {
        crate::img::decode_to_rgba(&bytes)?
    } else {
        crate::img::dib_to_rgba(&bytes)?
    };
    let (tr, tw, th) = crate::img::thumbnail_rgba(&rgba, w, h, bw.max(1) as u32, bh.max(1) as u32)?;
    let t = Thumb {
        w: tw as i32,
        h: th as i32,
        rgba: tr,
        box_w: bw,
        box_h: bh,
    };
    app.thumbs.borrow_mut().insert(entry.id, t.clone());
    Some(t)
}

unsafe fn draw_file_glyph(hdc: windows::Win32::Graphics::Gdi::HDC, r: RECT, app: &App) {
    let th = &app.theme;
    let s = app.scale;
    fill_round(hdc, r, px(6.0, s), th.thumb_bg);
    let sw = px(18.0, s);
    let sh = px(22.0, s);
    let sheet = RECT {
        left: r.left + ((r.right - r.left) - sw) / 2,
        top: r.top + ((r.bottom - r.top) - sh) / 2,
        right: r.left + ((r.right - r.left) - sw) / 2 + sw,
        bottom: r.top + ((r.bottom - r.top) - sh) / 2 + sh,
    };
    fill_round(hdc, sheet, px(2.0, s), th.bg);
    stroke_round(hdc, sheet, px(2.0, s), th.secondary, 1);
    let lx1 = sheet.left + px(4.0, s);
    let lx2 = sheet.right - px(4.0, s);
    let lh = px(1.5, s).max(1);
    for i in 0..3 {
        let y = sheet.top + px(6.0 + i as f32 * 5.0, s);
        let right = if i == 2 { lx2 - px(4.0, s) } else { lx2 };
        fill_rect(
            hdc,
            RECT {
                left: lx1,
                top: y,
                right,
                bottom: y + lh,
            },
            th.secondary,
        );
    }
}

unsafe fn draw_legacy_dib(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    app: &App,
    entry: &Entry,
    thumb: RECT,
) {
    let bytes = match fs::read(app.store.image_path(entry)) {
        Ok(b) => b,
        Err(_) => return,
    };
    if bytes.len() < 40 || entry.width == 0 || entry.height == 0 {
        return;
    }
    let box_w = thumb.right - thumb.left;
    let box_h = thumb.bottom - thumb.top;
    let scale = (box_w as f32 / entry.width as f32).min(box_h as f32 / entry.height as f32);
    let dw = ((entry.width as f32 * scale).round() as i32).max(1);
    let dh = ((entry.height as f32 * scale).round() as i32).max(1);
    let x = thumb.left + (box_w - dw) / 2;
    let y = thumb.top + (box_h - dh) / 2;
    SetStretchBltMode(hdc, HALFTONE);
    let _ = SetBrushOrgEx(hdc, 0, 0, None);
    let _ = StretchDIBits(
        hdc,
        x,
        y,
        dw,
        dh,
        0,
        0,
        entry.width as i32,
        entry.height as i32,
        Some(bytes.as_ptr() as *const core::ffi::c_void),
        bytes.as_ptr() as *const BITMAPINFO,
        DIB_RGB_COLORS,
        SRCCOPY,
    );
}

unsafe fn draw_thumbnail(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    app: &App,
    entry: &Entry,
    thumb: RECT,
) {
    let theme = &app.theme;
    let s = app.scale;
    let bw = thumb.right - thumb.left;
    let bh = thumb.bottom - thumb.top;
    if bw <= 0 || bh <= 0 {
        return;
    }
    let (br, bg, bb) = colorref_rgb(theme.thumb_bg);
    let cached = get_thumb(app, entry, bw, bh);
    let mut buf = vec![0u8; (bw * bh * 4) as usize];
    for px in buf.chunks_exact_mut(4) {
        px[0] = bb;
        px[1] = bg;
        px[2] = br;
        px[3] = 255;
    }
    if let Some(t) = &cached {
        let ox = (bw - t.w) / 2;
        let oy = (bh - t.h) / 2;
        for y in 0..t.h {
            for x in 0..t.w {
                let si = ((y * t.w + x) * 4) as usize;
                let a = t.rgba[si + 3] as u32;
                if a == 0 {
                    continue;
                }
                let inv = 255 - a;
                let r = ((t.rgba[si] as u32 * a + br as u32 * inv + 127) / 255) as u8;
                let g = ((t.rgba[si + 1] as u32 * a + bg as u32 * inv + 127) / 255) as u8;
                let b = ((t.rgba[si + 2] as u32 * a + bb as u32 * inv + 127) / 255) as u8;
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
    }
    let rad = px(6.0, s);
    let rgn = CreateRoundRectRgn(
        thumb.left,
        thumb.top,
        thumb.right + 1,
        thumb.bottom + 1,
        rad * 2,
        rad * 2,
    );
    let _ = SelectClipRgn(hdc, Some(rgn));
    let mut hdr = Vec::with_capacity(40);
    hdr.extend(40u32.to_le_bytes());
    hdr.extend(bw.to_le_bytes());
    hdr.extend((-bh).to_le_bytes());
    hdr.extend(1u16.to_le_bytes());
    hdr.extend(32u16.to_le_bytes());
    hdr.extend(0u32.to_le_bytes());
    hdr.extend(((bw * bh * 4) as u32).to_le_bytes());
    hdr.extend([0u8; 16]);
    let _ = StretchDIBits(
        hdc,
        thumb.left,
        thumb.top,
        bw,
        bh,
        0,
        0,
        bw,
        bh,
        Some(buf.as_ptr() as *const core::ffi::c_void),
        hdr.as_ptr() as *const BITMAPINFO,
        DIB_RGB_COLORS,
        SRCCOPY,
    );
    if cached.is_none() && entry.image.to_ascii_lowercase().ends_with(".dib") {
        draw_legacy_dib(hdc, app, entry, thumb);
    }
    let _ = SelectClipRgn(hdc, None);
    let _ = DeleteObject(HGDIOBJ(rgn.0));
}

pub unsafe fn paint_window(app: &App, target: windows::Win32::Graphics::Gdi::HDC) {
    let mut client = RECT::default();
    let _ = GetClientRect(app.hwnd, &mut client);
    let w = client.right - client.left;
    let h = client.bottom - client.top;
    let mem = CreateCompatibleDC(Some(target));
    let bmp = CreateCompatibleBitmap(target, w.max(1), h.max(1));
    let old = SelectObject(mem, HGDIOBJ(bmp.0));
    paint(app, mem, w, h);
    let _ = BitBlt(target, 0, 0, w, h, Some(mem), 0, 0, SRCCOPY);
    SelectObject(mem, old);
    let _ = DeleteObject(HGDIOBJ(bmp.0));
    let _ = DeleteObject(HGDIOBJ(mem.0));
}
