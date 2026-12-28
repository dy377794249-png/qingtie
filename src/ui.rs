use std::borrow::Cow;
use std::fs;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, RECT};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreatePen, CreateRoundRectRgn,
    CreateSolidBrush, DeleteObject, DrawTextW, FillRect, GetStockObject, GetTextExtentPoint32W,
    HGDIOBJ, RoundRect, SelectClipRgn, SelectObject, SetBkMode, SetBrushOrgEx, SetStretchBltMode,
    SetTextColor, StretchDIBits, BITMAPINFO, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, DEFAULT_CHARSET,
    DIB_RGB_COLORS, DRAW_TEXT_FORMAT, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX,
    DT_RIGHT, DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK, FF_DONTCARE, HALFTONE, NULL_BRUSH, NULL_PEN, OUT_DEFAULT_PRECIS,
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
    /// 列表选中卡片（v0.11 #32）：浅底 + 左侧指示条，避免实心主色压平内容层次
    pub card_selected_bg: COLORREF,
    pub card_selected_text: COLORREF,
    pub card_selected_bar: COLORREF,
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
    /// 危险操作分区底色（浅红/深红低饱和底，与常规卡片 th.field 区分）
    pub danger_bg: COLORREF,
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
            selected: rgb(0, 104, 216),
            selected_text: rgb(255, 255, 255),
            card_selected_bg: rgb(234, 243, 255),
            card_selected_text: rgb(0, 0, 0),
            card_selected_bar: rgb(0, 104, 216),
            text: rgb(0, 0, 0),
            secondary: rgb(99, 99, 104),
            separator: rgb(209, 209, 214),
            accent: rgb(0, 122, 255),
            pill_bg: rgb(224, 238, 252),
            pill_text: rgb(0, 98, 206),
            badge_bg: rgb(236, 236, 240),
            badge_text: rgb(95, 95, 100),
            thumb_bg: rgb(242, 242, 247),
            // v0.7.0 #11：滚动条与 bg(255)/field(239) 对比度均 ≥ 3:1（WCAG 1.4.11）
            scroll_bar: rgb(130, 130, 134),
            danger_fill: rgb(222, 51, 42),
            danger_text: rgb(193, 38, 30),
            danger_bg: rgb(254, 242, 241),
            switch_off: rgb(233, 233, 235),
            switch_border: rgb(120, 120, 126),
            // v0.7.0 #11：未选中标签 secondary(106) 在轨道上 ≥ 4.5:1
            segment_track: rgb(236, 236, 238),
            // 选中段使用主色填充 + selected_text 白字，选中态与轨道 ≥ 3:1；v0.11 #32 提高白字对比度
            segment_selected: rgb(0, 104, 216),
        }
    }

    pub fn dark() -> Self {
        Theme {
            dark: true,
            bg: rgb(28, 28, 30),
            field: rgb(44, 44, 46),
            hover: rgb(44, 44, 46),
            // 深色主色保留 0974DF：白字 4.59:1 与轨道 3.04:1 同时达标（再调深会跌破 3:1）
            selected: rgb(9, 116, 223),
            selected_text: rgb(255, 255, 255),
            card_selected_bg: rgb(16, 42, 67),
            card_selected_text: rgb(255, 255, 255),
            card_selected_bar: rgb(10, 132, 255),
            text: rgb(255, 255, 255),
            secondary: rgb(152, 152, 157),
            separator: rgb(58, 58, 60),
            accent: rgb(10, 132, 255),
            pill_bg: rgb(24, 51, 80),
            pill_text: rgb(63, 158, 255),
            badge_bg: rgb(58, 58, 60),
            badge_text: rgb(199, 199, 204),
            thumb_bg: rgb(44, 44, 46),
            // v0.7.0 #11：滚动条与 bg(28)/field(44) 对比度均 ≥ 3:1
            scroll_bar: rgb(135, 135, 140),
            danger_fill: rgb(216, 59, 49),
            danger_text: rgb(255, 105, 97),
            danger_bg: rgb(58, 32, 31),
            switch_off: rgb(58, 58, 60),
            switch_border: rgb(142, 142, 147),
            // v0.7.0 #11：未选中标签 secondary(152) 在轨道上 ≥ 4.5:1；选中段主色填充对轨道 ≥ 3:1
            segment_track: rgb(44, 44, 46),
            segment_selected: rgb(9, 116, 223),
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
/// 面板可拖拽缩放的约束（逻辑像素）
pub const PANEL_MIN_W: f32 = 460.0;
/// 双栏视图的最小宽度（逻辑像素）
pub const PANEL_MIN_W_COL2: f32 = 760.0;
/// 自动分栏升到 3 列的最小宽度（逻辑像素）；此时单列卡片约 336，接近双栏最小宽度下的卡片宽度
pub const AUTO_COL3_MIN_W: f32 = 1040.0;
pub const PANEL_MAX_W: f32 = 1100.0;
pub const PANEL_MIN_H: f32 = 220.0;
/// 侧边栏窗口形态：默认宽 360、可拖到 300–560 逻辑像素，贴边全高
pub const SIDEBAR_W: f32 = 360.0;
pub const SIDEBAR_MIN_W: f32 = 300.0;
pub const SIDEBAR_MAX_W: f32 = 560.0;
/// 双栏卡片之间的水平间距（逻辑像素）
const COL_GAP: f32 = 8.0;
/// 卡片与下一行之间的纵向间距（逻辑像素）；上下各留一半
pub const CARD_GAP_Y: f32 = 4.0;
const PAD: f32 = 12.0;
const SEARCH_TOP: f32 = 12.0;
const SEARCH_H: f32 = 40.0;
const FILTER_TOP: f32 = 60.0;
const FILTER_H: f32 = 28.0;
pub const LIST_TOP: f32 = 96.0;
/// 舒适档单行文本的基准行距 / 卡片高（保留旧布局常量，便于外部脚本对照）
pub const ROW_H: f32 = 60.0;
const CARD_H: f32 = 56.0;
pub const FOOTER_H: f32 = 40.0;
const EMPTY_H: f32 = 126.0;
/// 未记忆高度时的默认可见行数（自动高度最多显示这么多行）
pub const DEFAULT_ROWS: usize = 7;
/// 由高度推导可见行数时的上限
pub const MAX_ROWS: usize = 30;
/// 扩展视图的目标可见行数（再按工作区高度收敛）
pub const EXT_W: f32 = 920.0;
/// 扩展视图的目标可见行数（再按工作区高度收敛）
pub const EXT_ROWS: usize = 20;

/// 行右端操作区宽度（4 个 28px 按钮 + 3 个 4px 间距），常驻预留以保证布局稳定
const ACTION_AREA_W: f32 = 124.0;
const ACTION_BTN: f32 = 28.0;
const ACTION_GAP: f32 = 4.0;
pub const ACTION_COUNT: usize = 4;

pub const FILTERS: [&str; 6] = ["全部", "文本", "图片", "文件", "置顶", "队列"];

// ---------- 卡片密度（v0.11.0） ----------

/// 卡片密度三档：0 舒适 / 1 紧凑 / 2 单行清单（非法值归舒适）
pub fn density_tier(d: u32) -> u32 {
    d.min(2)
}

pub fn density_label(d: u32) -> &'static str {
    match density_tier(d) {
        1 => "紧凑",
        2 => "单行",
        _ => "舒适",
    }
}

pub fn density_next(d: u32) -> u32 {
    (density_tier(d) + 1) % 3
}

/// 底栏/行内按钮的工具提示：统一包含「当前状态 + 点击后去向 + 快捷键」（v0.11 #33）
pub fn density_tip(d: u32) -> String {
    let cur = density_label(d);
    let next = density_label(density_next(d));
    format!("卡片密度：当前「{cur}」· 点击切到「{next}」· Ctrl+Shift+D")
}

pub fn cols_tip(mode: u32, current_cols: usize) -> String {
    let mode = cols_mode(mode);
    let cur = if mode == 0 {
        format!("自动 · {} 列", current_cols.max(1))
    } else {
        cols_mode_label(mode).to_string()
    };
    let next = cols_mode_label(cols_mode_next(mode));
    format!("列表分栏：当前「{cur}」· 点击切到「{next}」· Ctrl+Shift+L")
}

pub fn ext_tip(ext: bool) -> String {
    let (cur, next) = if ext { ("扩展", "标准") } else { ("标准", "扩展") };
    format!("扩展视图：当前「{cur}」· 点击切到「{next}」· Ctrl+Shift+E")
}

pub fn pin_tip(pinned: bool) -> String {
    if pinned {
        "侧边栏固定：当前「已固定」· 点击取消固定".to_string()
    } else {
        // 控制在 300 逻辑像素宽侧边栏内可完整显示（含当前状态 + 点击后去向）
        "侧边栏固定：当前「未固定」· 点击固定".to_string()
    }
}

pub fn row_action_tip(a: usize, pinned: bool) -> String {
    match a {
        0 => if pinned {
            "已置顶 · 点击取消置顶 · Ctrl+P".to_string()
        } else {
            "置顶 · 点击置顶该条 · Ctrl+P".to_string()
        },
        1 => "预览 / 编辑 · 点击打开 · Ctrl+E".to_string(),
        2 => "仅复制 · 点击复制，不粘贴".to_string(),
        3 => "删除 · 点击删除该条 · Delete".to_string(),
        _ => String::new(),
    }
}

pub fn hover_tooltip(app: &App) -> Option<String> {
    let (row, a) = app.hover_action?;
    if row == usize::MAX {
        return match a {
            0 => Some("设置 · 打开设置窗口".to_string()),
            1 => Some(ext_tip(app.config.panel_ext)),
            2 => Some(cols_tip(app.config.panel_cols, grid_cols(app))),
            3 => Some(pin_tip(app.sidebar_pinned)),
            4 => Some(density_tip(app.config.panel_density)),
            _ => None,
        };
    }
    let idx = *app.filtered.get(row)?;
    let pinned = app.store.entries.get(idx)?.pinned;
    let s = row_action_tip(a, pinned);
    if s.is_empty() { None } else { Some(s) }
}

pub fn density_next_label(d: u32) -> &'static str {
    density_label(density_next(d))
}

/// 舒适档单行文本的行高（无内容宽度上下文时用于扩展视图等估算）
pub fn base_row_h(density: u32) -> f32 {
    match density_tier(density) {
        1 => 48.0,
        2 => 36.0,
        _ => ROW_H,
    }
}

/// 文本按可用宽度估算显示行数：CJK/全角按 2 单位、ASCII 按 1 单位，8 逻辑像素一单位
pub fn estimate_text_lines(text: &str, content_w_logical: f32) -> usize {
    let units_per_line = ((content_w_logical.max(80.0) / 8.0).floor() as usize).max(8);
    let mut lines = 0usize;
    for raw in text.split('\n') {
        let raw = raw.trim_end_matches('\r');
        let mut used = 0usize;
        let mut any = false;
        for ch in raw.chars() {
            let u = if ch.is_ascii() { 1 } else { 2 };
            if used > 0 && used + u > units_per_line {
                lines += 1;
                if lines >= 4 {
                    return lines;
                }
                used = 0;
            }
            used += u;
            any = true;
        }
        if any || raw.is_empty() {
            lines += 1;
        }
    }
    lines.max(1)
}

/// 某列内可放正文的宽度（逻辑像素）：列宽 - 类型图标列 - 右端操作区
pub fn content_width_logical(client_w_logical: f32, cols: usize) -> f32 {
    let cols = cols.max(1) as f32;
    let inner = (client_w_logical - 16.0 - COL_GAP * (cols - 1.0)).max(1.0);
    let col_w = inner / cols;
    (col_w - 58.0 - 12.0 - ACTION_AREA_W).max(80.0)
}

/// 单张卡片在指定密度下的高度（逻辑像素）；高度只由内容类型、文本行数和密度决定
pub fn card_height_for_entry(entry: &Entry, density: u32, content_w_logical: f32) -> f32 {
    let d = density_tier(density);
    if d == 2 {
        return 32.0;
    }
    let is_image = entry.is_image();
    let is_file = entry.is_file();
    let lines = if is_image || is_file {
        1
    } else {
        let cap = if d == 1 { 2 } else { 3 };
        estimate_text_lines(&entry.text, content_w_logical).min(cap)
    };
    match d {
        1 => {
            if is_image {
                72.0
            } else if is_file {
                52.0
            } else {
                match lines {
                    1 => 44.0,
                    _ => 64.0,
                }
            }
        }
        _ => {
            if is_image {
                88.0
            } else if is_file {
                68.0
            } else {
                match lines {
                    1 => 56.0,
                    2 => 74.0,
                    _ => 92.0,
                }
            }
        }
    }
}

/// 一行中最高卡片的高度（逻辑像素）
pub fn row_card_height_for(
    entries: &[Entry],
    filtered: &[usize],
    start: usize,
    cols: usize,
    content_w_logical: f32,
    density: u32,
) -> f32 {
    let mut h: f32 = 0.0;
    for c in 0..cols.max(1) {
        if let Some(&idx) = filtered.get(start + c) {
            if let Some(entry) = entries.get(idx) {
                h = h.max(card_height_for_entry(entry, density, content_w_logical));
            }
        }
    }
    if h <= 0.0 {
        match density_tier(density) {
            1 => 44.0,
            2 => 32.0,
            _ => CARD_H,
        }
    } else {
        h
    }
}

/// 自动高度（未记忆 panel_h 时）：空状态固定高，否则按实际卡片高度累加，最多 DEFAULT_ROWS 行
pub fn panel_height_for(
    entries: &[Entry],
    filtered: &[usize],
    cols: usize,
    density: u32,
    client_w_logical: f32,
    scale: f32,
) -> i32 {
    if filtered.is_empty() {
        return px(LIST_TOP + EMPTY_H + FOOTER_H, scale);
    }
    let cols = cols.max(1);
    let cw = content_width_logical(client_w_logical, cols);
    let max_rows = ((filtered.len() + cols - 1) / cols).min(DEFAULT_ROWS);
    let mut top = LIST_TOP;
    for r in 0..max_rows {
        let start = r * cols;
        let ch = row_card_height_for(entries, filtered, start, cols, cw, density);
        top += ch + CARD_GAP_Y;
    }
    px(top + FOOTER_H, scale)
}

fn card_height_at(app: &App, fi: usize, cols: usize, client_w: i32) -> f32 {
    let cw = content_width_logical(client_w as f32 / app.scale, cols);
    app.filtered
        .get(fi)
        .and_then(|idx| app.store.entries.get(*idx))
        .map(|e| card_height_for_entry(e, app.config.panel_density, cw))
        .unwrap_or(ROW_H - CARD_GAP_Y)
}

fn row_card_height_at(app: &App, start: usize, cols: usize, client_w: i32) -> f32 {
    let mut h: f32 = 0.0;
    for c in 0..cols.max(1) {
        if start + c < app.filtered.len() {
            h = h.max(card_height_at(app, start + c, cols, client_w));
        }
    }
    if h <= 0.0 {
        match density_tier(app.config.panel_density) {
            1 => 44.0,
            2 => 32.0,
            _ => CARD_H,
        }
    } else {
        h
    }
}

/// 第 j 视觉行卡片顶部的物理 y 与卡片高度（同一行所有卡片等高）
fn row_geom_at(app: &App, j: usize, cols: usize, client_w: i32) -> (i32, i32) {
    let sc = app.scale;
    let cols = cols.max(1);
    let mut top_logical = LIST_TOP;
    for r in 0..j {
        let start = app.scroll + r * cols;
        if start >= app.filtered.len() {
            break;
        }
        top_logical += row_card_height_at(app, start, cols, client_w) + CARD_GAP_Y;
    }
    let card_h = row_card_height_at(app, app.scroll + j * cols, cols, client_w);
    let top = px(top_logical + CARD_GAP_Y / 2.0, sc);
    (top, px(card_h, sc))
}

/// 由列表区实际行高推导当前滚动位置可容纳的视觉行数（至少 1 行、至多 MAX_ROWS 行）
pub fn rows_for_view(app: &App, client_w: i32, client_h: i32) -> usize {
    if app.filtered.is_empty() {
        return 0;
    }
    let sc = app.scale;
    let cols = grid_cols(app).max(1);
    let avail_bottom = client_h - px(FOOTER_H, sc);
    let mut top = px(LIST_TOP, sc);
    let mut rows = 0usize;
    for j in 0..MAX_ROWS {
        let start = app.scroll + j * cols;
        if start >= app.filtered.len() {
            break;
        }
        let row_h_logical = row_card_height_at(app, start, cols, client_w) + CARD_GAP_Y;
        let row_h_px = px(row_h_logical, sc).max(1);
        // +2px 容差抵消高 DPI 下 px() 四舍五入带来的 1px 误差
        if top + row_h_px > avail_bottom + 2 {
            break;
        }
        top += row_h_px;
        rows += 1;
    }
    rows.max(1)
}

/// 列表可见区域底边（物理像素）：最后一行行距底边
pub fn visible_list_bottom(app: &App, client_w: i32) -> i32 {
    let sc = app.scale;
    let cols = grid_cols(app).max(1);
    let mut top = px(LIST_TOP, sc);
    for j in 0..app.rows_visible {
        let start = app.scroll + j * cols;
        if start >= app.filtered.len() {
            break;
        }
        top += px(row_card_height_at(app, start, cols, client_w) + CARD_GAP_Y, sc).max(1);
    }
    top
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

/// 列表分栏模式归一化：0 = 自动（按宽度 1/2/3 列），1 = 单栏，2 = 双栏（非法值归单栏）
pub fn cols_mode(mode: u32) -> u32 {
    if mode <= 2 { mode } else { 1 }
}

pub fn cols_mode_label(mode: u32) -> &'static str {
    match cols_mode(mode) {
        0 => "自动",
        2 => "双栏",
        _ => "单栏",
    }
}

/// 分栏按钮点击循环：单栏 → 双栏 → 自动 → 单栏（保留原有单栏/双栏的单击顺序）
pub fn cols_mode_next(mode: u32) -> u32 {
    match cols_mode(mode) {
        1 => 2,
        2 => 0,
        _ => 1,
    }
}

/// 各分栏模式下面板允许拖拽的最小宽度；只有手动双栏需要 760，自动与单栏可从 460 起
pub fn panel_min_width(window_mode: u32, mode: u32) -> f32 {
    if window_mode == 0 && cols_mode(mode) == 2 {
        PANEL_MIN_W_COL2
    } else {
        PANEL_MIN_W
    }
}

/// 按窗口形态、分栏模式与实际宽度（逻辑像素）解析当前列数（v0.11 #35）：
/// - 侧边栏固定单栏；
/// - 手动单栏恒为 1；手动双栏在宽度不足 760 的小屏兜底退回 1 列；
/// - 自动：≥1040 三列，≥760 两列，更窄一列，拖动窗口时实时重算。
pub fn resolve_cols(window_mode: u32, mode: u32, width_logical: f32) -> usize {
    if window_mode != 0 {
        return 1;
    }
    let w = width_logical.max(0.0) + 0.05;
    match cols_mode(mode) {
        2 => if w >= PANEL_MIN_W_COL2 { 2 } else { 1 },
        0 => {
            if w >= AUTO_COL3_MIN_W {
                3
            } else if w >= PANEL_MIN_W_COL2 {
                2
            } else {
                1
            }
        }
        _ => 1,
    }
}

/// 当前列表实际列数（1 / 2 / 3）；宽度来自面板当前客户区
pub fn grid_cols(app: &App) -> usize {
    let w_logical = app.panel_w() as f32 / app.scale.max(0.1);
    resolve_cols(app.config.window_mode, app.config.panel_cols, w_logical)
}

/// 网格内单个卡片的矩形：第 j 视觉行、第 col 列（行优先，左列序号小）
pub fn cell_rect(app: &App, j: usize, col: usize, cols: usize, client_w: i32) -> RECT {
    let sc = app.scale;
    let cols = cols.max(1);
    let inner_l = px(8.0, sc);
    let inner_r = client_w - px(8.0, sc);
    let gap = px(COL_GAP, sc);
    let col_w = ((inner_r - inner_l - gap * (cols as i32 - 1)) / cols as i32).max(1);
    let left = inner_l + col as i32 * (col_w + gap);
    let (top, card_h) = row_geom_at(app, j, cols, client_w);
    RECT {
        left,
        top,
        right: left + col_w,
        bottom: top + card_h,
    }
}

/// 命中列表中的格子，返回 (过滤后下标, 视觉行, 列)
fn cell_at(app: &App, x: i32, y: i32) -> Option<(usize, usize, usize)> {
    let top = px(LIST_TOP, app.scale);
    if y < top {
        return None;
    }
    let cols = grid_cols(app);
    let w = app.panel_w();
    for j in 0..app.rows_visible {
        let r0 = cell_rect(app, j, 0, cols, w);
        if y >= r0.top && y < r0.bottom {
            let mut col_found = None;
            for c in 0..cols {
                let r = cell_rect(app, j, c, cols, w);
                if x >= r.left && x < r.right {
                    col_found = Some(c);
                    break;
                }
            }
            let col = col_found?;
            let fi = app.scroll + j * cols + col;
            if fi < app.filtered.len() {
                return Some((fi, j, col));
            }
            return None;
        }
    }
    None
}

pub fn row_index_at(app: &App, x: i32, y: i32) -> Option<usize> {
    cell_at(app, x, y).map(|(fi, _, _)| fi)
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

/// 过滤分段条整体区域
pub fn filter_rect(client_w: i32, scale: f32) -> RECT {
    RECT {
        left: px(PAD, scale),
        top: px(FILTER_TOP, scale),
        right: client_w - px(PAD, scale),
        bottom: px(FILTER_TOP + FILTER_H, scale),
    }
}

/// 第 i 个过滤段的区域
pub fn filter_seg_rect(client_w: i32, scale: f32, i: usize) -> RECT {
    let fr = filter_rect(client_w, scale);
    let total = fr.right - fr.left;
    let n = FILTERS.len();
    let seg_w = total / n as i32;
    let left = fr.left + i as i32 * seg_w;
    let right = if i + 1 == n { fr.right } else { left + seg_w };
    RECT {
        left: left + px(2.0, scale),
        top: fr.top + px(2.0, scale),
        right: right - px(2.0, scale),
        bottom: fr.bottom - px(2.0, scale),
    }
}

pub fn hit_filter(app: &App, x: i32, y: i32) -> Option<usize> {
    let fr = filter_rect(app.panel_w(), app.scale);
    if y < fr.top || y >= fr.bottom || x < fr.left || x >= fr.right {
        return None;
    }
    let n = FILTERS.len();
    let seg_w = (fr.right - fr.left) / n as i32;
    let i = ((x - fr.left) / seg_w.max(1)) as usize;
    Some(i.min(n - 1))
}

/// 第 j 视觉行、第 col 列卡片右端第 a 个操作按钮的区域
pub fn action_rect_cell(app: &App, j: usize, col: usize, cols: usize, client_w: i32, a: usize) -> RECT {
    let rr = cell_rect(app, j, col, cols, client_w);
    let scale = app.scale;
    let d = px(ACTION_BTN, scale);
    let gap = px(ACTION_GAP, scale);
    let area_right = rr.right - px(12.0, scale);
    let right = area_right - (ACTION_COUNT - 1 - a) as i32 * (d + gap);
    let top = rr.top + ((rr.bottom - rr.top) - d) / 2;
    RECT {
        left: right - d,
        top,
        right,
        bottom: top + d,
    }
}


/// 命中行内操作按钮，返回 (过滤后位置, 按钮序号)
pub fn row_action_at(app: &App, x: i32, y: i32) -> Option<(usize, usize)> {
    let (fi, j, col) = cell_at(app, x, y)?;
    let cols = grid_cols(app);
    let w = app.panel_w();
    for a in 0..ACTION_COUNT {
        let r = action_rect_cell(app, j, col, cols, w, a);
        if x >= r.left && x < r.right && y >= r.top && y < r.bottom {
            return Some((fi, a));
        }
    }
    None
}

/// 命中卡片上的“原格式/纯文本”胶囊，返回过滤后下标
pub fn hit_rich_pill(app: &App, x: i32, y: i32) -> Option<usize> {
    app.rich_pill_rects
        .borrow()
        .iter()
        .find(|(_, r)| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
        .map(|(fi, _)| *fi)
}

/// 内容区右边界（预留操作区）
pub fn content_right(app: &App, j: usize, col: usize, cols: usize, client_w: i32) -> i32 {
    let rr = cell_rect(app, j, col, cols, client_w);
    rr.right - px(12.0 + ACTION_AREA_W, app.scale)
}

/// footer 设置按钮（右侧边栏贴近屏幕右下角，可能被输入法浮条遮挡，改放到左下角）
pub fn settings_btn_rect(client_w: i32, client_h: i32, scale: f32, right_sidebar: bool) -> RECT {
    let w = px(52.0, scale);
    let h = px(28.0, scale);
    let fr = footer_rect(client_h, scale);
    let top = fr.top + ((fr.bottom - fr.top) - h) / 2;
    let left = if right_sidebar {
        px(PAD, scale)
    } else {
        client_w - px(PAD, scale) - w
    };
    RECT {
        left,
        top,
        right: left + w,
        bottom: top + h,
    }
}

pub fn hit_settings(app: &App, x: i32, y: i32, client_h: i32) -> bool {
    let r = settings_btn_rect(app.panel_w(), client_h, app.scale, app.config.window_mode == 2);
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

/// footer 扩展视图切换按钮（位于设置按钮左侧，间隔 4；v0.11 #33 底栏减负：按钮收窄为 52，给提示留出空间）
pub fn ext_btn_rect(client_w: i32, client_h: i32, scale: f32) -> RECT {
    let sb = settings_btn_rect(client_w, client_h, scale, false);
    let w = px(52.0, scale);
    let gap = px(4.0, scale);
    RECT {
        left: sb.left - gap - w,
        top: sb.top,
        right: sb.left - gap,
        bottom: sb.bottom,
    }
}

pub fn hit_ext(app: &App, x: i32, y: i32, client_h: i32) -> bool {
    if app.config.window_mode != 0 {
        return false;
    }
    let r = ext_btn_rect(app.panel_w(), client_h, app.scale);
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

/// footer 分栏切换按钮（位于扩展按钮左侧，间隔 4）
pub fn cols_btn_rect(client_w: i32, client_h: i32, scale: f32) -> RECT {
    let eb = ext_btn_rect(client_w, client_h, scale);
    let w = px(52.0, scale);
    let gap = px(4.0, scale);
    RECT {
        left: eb.left - gap - w,
        top: eb.top,
        right: eb.left - gap,
        bottom: eb.bottom,
    }
}

pub fn hit_cols(app: &App, x: i32, y: i32, client_h: i32) -> bool {
    if app.config.window_mode != 0 {
        return false;
    }
    let r = cols_btn_rect(app.panel_w(), client_h, app.scale);
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

/// footer 卡片密度按钮（浮窗形态：位于分栏按钮左侧，间隔 4）
pub fn density_btn_rect(client_w: i32, client_h: i32, scale: f32) -> RECT {
    let cb = cols_btn_rect(client_w, client_h, scale);
    let w = px(52.0, scale);
    let gap = px(4.0, scale);
    RECT {
        left: cb.left - gap - w,
        top: cb.top,
        right: cb.left - gap,
        bottom: cb.bottom,
    }
}

/// 侧边栏底部卡片密度按钮：左侧边栏在固定按钮左侧；右侧边栏在固定按钮右侧
pub fn sidebar_density_btn_rect(
    client_w: i32,
    client_h: i32,
    scale: f32,
    right_sidebar: bool,
) -> RECT {
    let pb = pin_btn_rect(client_w, client_h, scale, right_sidebar);
    let w = px(48.0, scale);
    let gap = px(4.0, scale);
    let left = if right_sidebar {
        pb.right + gap
    } else {
        pb.left - gap - w
    };
    RECT {
        left,
        top: pb.top,
        right: left + w,
        bottom: pb.bottom,
    }
}

pub fn hit_density(app: &App, x: i32, y: i32, client_h: i32) -> bool {
    let r = if app.config.window_mode == 0 {
        density_btn_rect(app.panel_w(), client_h, app.scale)
    } else {
        sidebar_density_btn_rect(
            app.panel_w(),
            client_h,
            app.scale,
            app.config.window_mode == 2,
        )
    };
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

/// 绘制底部卡片密度按钮（浮窗与侧边栏共用；显示当前档位，点击循环切换）
pub unsafe fn draw_density_button(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    app: &App,
    r: RECT,
    sc: f32,
) {
    let theme = &app.theme;
    let hot = app.hover_action == Some((usize::MAX, 4));
    let (bg, fg, border) = if hot {
        (theme.badge_bg, theme.text, None)
    } else {
        (theme.bg, theme.secondary, Some(theme.separator))
    };
    fill_round(hdc, r, px(7.0, sc), bg);
    if let Some(b) = border {
        stroke_round(hdc, r, px(7.0, sc), b, 1);
    }
    draw_text(
        hdc,
        density_label(app.config.panel_density),
        r,
        &app.fonts.badge,
        fg,
        DT_CENTER | DT_VCENTER,
    );
}

/// 侧边栏形态底部“固定/已固定”按钮：左侧边栏在设置按钮左侧，右侧边栏随设置按钮移到左下角后改到其右侧
pub fn pin_btn_rect(client_w: i32, client_h: i32, scale: f32, right_sidebar: bool) -> RECT {
    let sb = settings_btn_rect(client_w, client_h, scale, right_sidebar);
    let w = px(64.0, scale);
    let gap = px(4.0, scale);
    if right_sidebar {
        RECT {
            left: sb.right + gap,
            top: sb.top,
            right: sb.right + gap + w,
            bottom: sb.bottom,
        }
    } else {
        RECT {
            left: sb.left - gap - w,
            top: sb.top,
            right: sb.left - gap,
            bottom: sb.bottom,
        }
    }
}

pub fn hit_pin(app: &App, x: i32, y: i32, client_h: i32) -> bool {
    if app.config.window_mode == 0 {
        return false;
    }
    let r = pin_btn_rect(app.panel_w(), client_h, app.scale, app.config.window_mode == 2);
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

// ---------- 滚动条（设置 / 面板 / 预览共用，v0.7.0 统一自绘） ----------

#[derive(Clone, Copy)]
pub struct Scrollbar {
    pub track: RECT,
    pub thumb: RECT,
    pub content_h: i32,
    pub view_h: i32,
}

/// 计算滑块几何；内容不超出视口或轨道无效时返回 None
pub fn scrollbar_geom(track: RECT, content_h: i32, view_h: i32, scroll: i32, scale: f32) -> Option<Scrollbar> {
    let track_h = track.bottom - track.top;
    if content_h <= view_h || track_h <= 0 || view_h <= 0 {
        return None;
    }
    let min_thumb = px(24.0, scale).min(track_h);
    let thumb_h = (((view_h as f32 / content_h as f32) * track_h as f32).round() as i32)
        .clamp(min_thumb.max(1), track_h);
    let max_scroll = (content_h - view_h).max(1);
    let max_top = (track_h - thumb_h).max(0);
    let top = track.top
        + ((scroll.clamp(0, max_scroll) as f32 / max_scroll as f32) * max_top as f32).round() as i32;
    Some(Scrollbar {
        track,
        thumb: RECT {
            left: track.left,
            top,
            right: track.right,
            bottom: top + thumb_h,
        },
        content_h,
        view_h,
    })
}

/// 由滑块顶部位置反推滚动偏移（拖拽滑块用），结果未钳制，由调用方按 max_scroll 收敛
pub fn scroll_from_thumb_top(
    track: RECT,
    content_h: i32,
    view_h: i32,
    thumb_top: i32,
    scale: f32,
) -> i32 {
    let track_h = (track.bottom - track.top).max(1);
    let min_thumb = px(24.0, scale).min(track_h);
    let thumb_h = (((view_h.max(1) as f32 / content_h.max(1) as f32) * track_h as f32).round() as i32)
        .clamp(min_thumb.max(1), track_h);
    let max_top = (track_h - thumb_h).max(1);
    let max_scroll = (content_h - view_h).max(1);
    let rel = (thumb_top - track.top).clamp(0, max_top) as f32 / max_top as f32;
    (rel * max_scroll as f32).round() as i32
}

/// 滚动条右侧热区宽度（逻辑像素），视觉滑块居中于其中；与卡片右边距 8 对齐，避免压住卡片
pub const SCROLLBAR_RAIL_W: f32 = 8.0;

/// 面板列表滚动条几何：以条目数为内容单位，视口为当前一屏容量；内容不足一屏返回 None
pub fn panel_scrollbar(app: &App, w: i32) -> Option<Scrollbar> {
    let s = app.scale;
    let total = app.filtered.len();
    let cap = app.rows_visible * app.grid_cols();
    if total <= cap || cap == 0 {
        return None;
    }
    let bottom = visible_list_bottom(app, w) - px(4.0, s);
    let track = RECT {
        left: w - px(SCROLLBAR_RAIL_W, s),
        top: px(LIST_TOP + 4.0, s),
        right: w,
        bottom: bottom.max(px(LIST_TOP + 4.0, s)),
    };
    scrollbar_geom(track, total as i32, cap as i32, app.scroll as i32, s)
}

/// 判断点是否落在滚动条右侧热区内（含轨道与滑块）
pub fn scrollbar_hit(sb: &Scrollbar, x: i32, y: i32) -> bool {
    x >= sb.track.left && x < sb.track.right && y >= sb.track.top && y < sb.track.bottom
}

/// 自绘细滑块：常态 6px，悬停或拖动时加宽到 8px
pub unsafe fn draw_scrollbar(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    sb: &Scrollbar,
    scale: f32,
    color: COLORREF,
    active: bool,
) {
    let w = px(if active { 8.0 } else { 6.0 }, scale).max(2);
    let cx = (sb.track.left + sb.track.right) / 2;
    let left = cx - w / 2;
    let r = RECT {
        left,
        top: sb.thumb.top,
        right: left + w,
        bottom: sb.thumb.bottom,
    };
    fill_round(hdc, r, w / 2, color);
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

/// 在候选提示里选第一条能完整放下的；都放不下时用最短的一条（仍由 DrawText 省略号收尾）
pub unsafe fn fit_hint<'a>(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    font: &windows::Win32::Graphics::Gdi::HFONT,
    max_w: i32,
    candidates: &[&'a str],
) -> &'a str {
    for c in candidates {
        if text_width(hdc, c, font) <= max_w {
            return c;
        }
    }
    *candidates.last().unwrap_or(&"")
}

/// 多行正文：按矩形宽度折行，超出高度自然裁切
pub unsafe fn draw_text_wrap(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    s: &str,
    mut r: RECT,
    font: &windows::Win32::Graphics::Gdi::HFONT,
    color: COLORREF,
    flags: DRAW_TEXT_FORMAT,
) {
    if s.is_empty() || r.right <= r.left || r.bottom <= r.top {
        return;
    }
    let mut w: Vec<u16> = s.encode_utf16().collect();
    let old = SelectObject(hdc, HGDIOBJ(font.0));
    SetTextColor(hdc, color);
    SetBkMode(hdc, TRANSPARENT);
    let _ = DrawTextW(hdc, &mut w, &mut r, flags | DT_NOPREFIX | DT_WORDBREAK);
    SelectObject(hdc, old);
}

/// 单行文本像素宽度（用于胶囊自适应）
pub unsafe fn text_width(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    s: &str,
    font: &windows::Win32::Graphics::Gdi::HFONT,
) -> i32 {
    if s.is_empty() {
        return 0;
    }
    let w: Vec<u16> = s.encode_utf16().collect();
    let old = SelectObject(hdc, HGDIOBJ(font.0));
    let mut sz = windows::Win32::Foundation::SIZE::default();
    let _ = GetTextExtentPoint32W(hdc, &w, &mut sz);
    SelectObject(hdc, old);
    sz.cx
}

/// 状态胶囊：圆角底 + 居中文字，宽度由调用方按 text_width 计算
pub unsafe fn draw_pill(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    r: RECT,
    text: &str,
    bg: COLORREF,
    fg: COLORREF,
    font: &windows::Win32::Graphics::Gdi::HFONT,
    _scale: f32,
) {
    let rad = (r.bottom - r.top) / 2;
    fill_round(hdc, r, rad, bg);
    draw_text(hdc, text, r, font, fg, DT_CENTER | DT_VCENTER);
}

fn line(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    x1: i32,
    y1: i32,
    x2: i32,
    y2: i32,
) {
    unsafe {
        let _ = windows::Win32::Graphics::Gdi::MoveToEx(hdc, x1, y1, None);
        let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, x2, y2);
    }
}

/// 文本类条目的类型图标：文档 / 链接 / 代码 / 验证码
pub unsafe fn draw_kind_glyph(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    r: RECT,
    app: &App,
    entry: &Entry,
) {
    let th = &app.theme;
    let s = app.scale;
    fill_round(hdc, r, px(8.0, s), th.thumb_bg);
    let cx = (r.left + r.right) / 2;
    let cy = (r.top + r.bottom) / 2;
    let pen = CreatePen(PS_SOLID, px(1.6, s).max(1), th.secondary);
    let old_p = SelectObject(hdc, HGDIOBJ(pen.0));
    let old_b = SelectObject(hdc, GetStockObject(NULL_BRUSH));

    let tags: Vec<&str> = entry.tags.iter().map(|t| t.as_str()).collect();
    let has = |t: &str| tags.iter().any(|x| *x == t);

    if has("验证码") {
        // 盾牌 + 勾
        let w = px(13.0, s);
        let h = px(15.0, s);
        let l = cx - w / 2;
        let t = cy - h / 2;
        let _ = windows::Win32::Graphics::Gdi::MoveToEx(hdc, cx, t, None);
        let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, l + w, t + px(3.0, s));
        let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, l + w, cy + px(2.0, s));
        let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, cx, t + h);
        let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, l, cy + px(2.0, s));
        let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, l, t + px(3.0, s));
        let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, cx, t);
        line(hdc, cx - px(3.0, s), cy, cx - px(1.0, s), cy + px(3.0, s));
        line(hdc, cx - px(1.0, s), cy + px(3.0, s), cx + px(4.0, s), cy - px(3.0, s));
    } else if has("链接") || has("已净化") {
        // 链条：两段斜环
        let d = px(5.0, s);
        let _ = windows::Win32::Graphics::Gdi::Ellipse(hdc, cx - d - px(3.0, s), cy - d, cx - px(3.0, s) + d / 2, cy + d);
        let _ = windows::Win32::Graphics::Gdi::Ellipse(hdc, cx + px(3.0, s) - d / 2, cy - d, cx + d + px(3.0, s), cy + d);
        line(hdc, cx - px(4.0, s), cy, cx + px(4.0, s), cy);
    } else if has("代码") {
        // < / >
        let a = px(5.0, s);
        let b = px(6.0, s);
        line(hdc, cx - px(2.0, s), cy - a, cx - px(2.0, s) - b, cy);
        line(hdc, cx - px(2.0, s) - b, cy, cx - px(2.0, s), cy + a);
        line(hdc, cx + px(2.0, s), cy - a, cx + px(2.0, s) + b, cy);
        line(hdc, cx + px(2.0, s) + b, cy, cx + px(2.0, s), cy + a);
        line(hdc, cx + px(1.0, s), cy - a, cx - px(1.0, s), cy + a);
    } else {
        // 文档：圆角页 + 三行
        let w = px(15.0, s);
        let h = px(18.0, s);
        let page = RECT {
            left: cx - w / 2,
            top: cy - h / 2,
            right: cx + w / 2,
            bottom: cy + h / 2,
        };
        stroke_round(hdc, page, px(2.0, s), th.secondary, px(1.4, s).max(1));
        let lx1 = page.left + px(3.0, s);
        let lx2 = page.right - px(3.0, s);
        for i in 0..3 {
            let y = page.top + px(5.0 + i as f32 * 4.0, s);
            let right = if i == 2 { lx2 - px(4.0, s) } else { lx2 };
            line(hdc, lx1, y, right, y);
        }
    }

    SelectObject(hdc, old_p);
    SelectObject(hdc, old_b);
    let _ = DeleteObject(HGDIOBJ(pen.0));
}

/// 行内操作按钮图标：0 置顶 / 1 预览 / 2 仅复制 / 3 删除
pub unsafe fn draw_action_icon(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    r: RECT,
    a: usize,
    color: COLORREF,
    scale: f32,
) {
    let cx = (r.left + r.right) / 2;
    let cy = (r.top + r.bottom) / 2;
    let s = scale;
    let pen = CreatePen(PS_SOLID, px(1.5, s).max(1), color);
    let old_p = SelectObject(hdc, HGDIOBJ(pen.0));
    let old_b = SelectObject(hdc, GetStockObject(NULL_BRUSH));
    match a {
        0 => {
            // 图钉：宽圆帽 + 细颈 + 宽底座 + 底部针尖（常规置顶符号）
            let head = RECT {
                left: cx - px(3.6, s),
                top: cy - px(7.2, s),
                right: cx + px(3.6, s),
                bottom: cy - px(4.9, s),
            };
            stroke_round(hdc, head, px(1.0, s), color, px(1.5, s).max(1));
            let _ = windows::Win32::Graphics::Gdi::MoveToEx(
                hdc,
                cx - px(2.4, s),
                cy - px(4.9, s),
                None,
            );
            let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, cx - px(2.4, s), cy - px(0.4, s));
            let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, cx - px(4.6, s), cy + px(1.7, s));
            let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, cx - px(4.6, s), cy + px(3.4, s));
            let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, cx + px(4.6, s), cy + px(3.4, s));
            let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, cx + px(4.6, s), cy + px(1.7, s));
            let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, cx + px(2.4, s), cy - px(0.4, s));
            let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, cx + px(2.4, s), cy - px(4.9, s));
            line(hdc, cx, cy + px(3.4, s), cx, cy + px(7.3, s));
        }
        1 => {
            // 眼睛
            let w = px(7.0, s);
            let h = px(4.0, s);
            let _ = windows::Win32::Graphics::Gdi::Ellipse(hdc, cx - w, cy - h, cx + w, cy + h);
            let pr = px(2.0, s);
            let _ = windows::Win32::Graphics::Gdi::Ellipse(hdc, cx - pr, cy - pr, cx + pr, cy + pr);
        }
        2 => {
            // 两个重叠矩形
            let d = px(5.0, s);
            let back = RECT { left: cx - d - px(2.0, s), top: cy - d - px(2.0, s), right: cx + d - px(2.0, s), bottom: cy + d - px(2.0, s) };
            let front = RECT { left: cx - d + px(2.0, s), top: cy - d + px(2.0, s), right: cx + d + px(2.0, s), bottom: cy + d + px(2.0, s) };
            stroke_round(hdc, back, px(2.0, s), color, px(1.4, s).max(1));
            stroke_round(hdc, front, px(2.0, s), color, px(1.4, s).max(1));
        }
        _ => {
            // 垃圾桶
            let w = px(5.0, s);
            let top = cy - px(4.0, s);
            let bot = cy + px(6.0, s);
            line(hdc, cx - w - px(1.0, s), top, cx + w + px(1.0, s), top);
            line(hdc, cx - px(2.0, s), top - px(2.0, s), cx + px(2.0, s), top - px(2.0, s));
            line(hdc, cx - w, top, cx - w + px(1.0, s), bot);
            line(hdc, cx + w, top, cx + w - px(1.0, s), bot);
            line(hdc, cx - w + px(1.0, s), bot, cx + w - px(1.0, s), bot);
            line(hdc, cx, top + px(2.0, s), cx, bot - px(1.0, s));
        }
    }
    SelectObject(hdc, old_p);
    SelectObject(hdc, old_b);
    let _ = DeleteObject(HGDIOBJ(pen.0));
}

/// 每类卡片左侧预览的布局（逻辑像素）：返回 (左侧起点, 预览边长, 正文起点)。
/// 图片按密度使用大缩略图，文件使用类型块，文本保持 36×36 内容图标；单行档统一 22×22。
pub fn entry_media_layout(entry: &Entry, density: u32) -> (f32, f32, f32) {
    let d = density_tier(density);
    if d == 2 {
        return (8.0, 22.0, 38.0);
    }
    if entry.is_image() {
        if d == 1 {
            (12.0, 48.0, 70.0)
        } else {
            (12.0, 68.0, 90.0)
        }
    } else if entry.is_file() {
        if d == 1 {
            (12.0, 36.0, 58.0)
        } else {
            (12.0, 48.0, 70.0)
        }
    } else {
        (12.0, 36.0, 58.0)
    }
}

fn path_ext_raw(p: &str) -> String {
    std::path::Path::new(p)
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.trim().trim_start_matches('.').to_uppercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_default()
}

fn file_ext_raw(entry: &Entry) -> String {
    entry
        .paths
        .first()
        .map(|p| path_ext_raw(p))
        .unwrap_or_default()
}

/// 文件类型块里的短标签：扩展名最多 4 个字符，无扩展名回退为「文件」。
pub fn file_ext_label(entry: &Entry) -> String {
    let ext = file_ext_raw(entry);
    if ext.is_empty() {
        "文件".into()
    } else {
        ext.chars().take(4).collect()
    }
}

fn file_kind_name(entry: &Entry) -> String {
    let mut exts: Vec<String> = Vec::new();
    for p in &entry.paths {
        let ext = path_ext_raw(p);
        if !ext.is_empty() && !exts.contains(&ext) {
            exts.push(ext.chars().take(4).collect());
        }
        if exts.len() >= 3 {
            break;
        }
    }
    if exts.is_empty() {
        "文件".into()
    } else {
        format!("{} 文件", exts.join(" / "))
    }
}

/// 只保留末两级目录，避免很长的路径挤掉文件名以外的有效信息。
fn short_parent_path(path: &str) -> String {
    let parent = std::path::Path::new(path)
        .parent()
        .and_then(|p| p.to_str())
        .unwrap_or("");
    if parent.is_empty() {
        return String::new();
    }
    let comps: Vec<String> = std::path::Path::new(parent)
        .components()
        .filter_map(|c| match c {
            std::path::Component::Normal(s) => Some(s.to_string_lossy().to_string()),
            _ => None,
        })
        .collect();
    if comps.len() <= 2 {
        parent.to_string()
    } else {
        format!("…\\{}", comps[comps.len() - 2..].join("\\"))
    }
}

/// 文件卡片副行摘要：类型 + 所在目录（多选时提示文件数）。
pub fn file_summary(entry: &Entry) -> String {
    let parent = entry
        .paths
        .first()
        .map(|p| short_parent_path(p))
        .unwrap_or_default();
    let kind = file_kind_name(entry);
    if parent.is_empty() {
        kind
    } else {
        format!("{} · {}", kind, parent)
    }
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

/// 多行预览：保留换行，压缩行内连续空白，限制 200 字
fn preview_block(text: &str) -> String {
    let mut out = String::new();
    let mut pending_space = false;
    let mut count = 0usize;
    for ch in text.chars() {
        if count >= 200 {
            break;
        }
        if ch == '\r' {
            continue;
        }
        if ch == '\n' {
            if out.ends_with(' ') {
                out.pop();
            }
            out.push('\n');
            pending_space = false;
            count += 1;
        } else if ch.is_whitespace() {
            pending_space = !out.is_empty() && !out.ends_with('\n');
        } else {
            if pending_space {
                out.push(' ');
                count += 1;
                pending_space = false;
            }
            out.push(ch);
            count += 1;
        }
    }
    out.trim().to_string()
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
    let mut w: Vec<u16> = "搜索内容 · 拼音首字母 · @来源 · #标签".encode_utf16().collect();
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
    app.rich_pill_rects.borrow_mut().clear();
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

    // 过滤分段条
    {
        let fr = filter_rect(w, sc);
        fill_round(hdc, fr, px(8.0, sc), theme.segment_track);
        for (i, label) in FILTERS.iter().enumerate() {
            let seg = filter_seg_rect(w, sc, i);
            let active = app.filter == i;
            if active {
                fill_round(hdc, seg, px(6.0, sc), theme.segment_selected);
            }
            let color = if active { theme.selected_text } else { theme.secondary };
            draw_text(
                hdc,
                label,
                seg,
                &app.fonts.badge,
                color,
                DT_CENTER | DT_VCENTER,
            );
        }
    }

    // 列表 / 空状态
    let now = now_ms();
    if app.filtered.is_empty() {
        let area_top = px(LIST_TOP, sc);
        let area_bottom = h - px(FOOTER_H, sc);
        let block_h = px(50.0, sc);
        let block_top = area_top + ((area_bottom - area_top - block_h) / 2).max(px(8.0, sc));
        let (title, sub) = if !app.query.trim().is_empty() {
            (
                "没有找到相关内容",
                "试试 @微信、type:image、#标签、/正则/，或按 Esc 清空",
            )
        } else if app.filter != 0 {
            (
                "该分类下暂无内容",
                "点「全部」返回，或复制新内容后自动归入对应分类",
            )
        } else {
            (
                "还没有剪贴板记录",
                "复制一段文字、图片或文件，它会自动出现在这里",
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
        let cols = grid_cols(app);
        let density = density_tier(app.config.panel_density);
        let single = density == 2;
        let compact = density == 1;
        for j in 0..rows {
            for col in 0..cols {
            let fi = app.scroll + j * cols + col;
            if fi >= app.filtered.len() {
                continue;
            }
            let entry_idx = app.filtered[fi];
            let entry = &app.store.entries[entry_idx];
            let rect = cell_rect(app, j, col, cols, w);
            let selected = fi == app.selected;
            let hovered = app.hover == Some(fi);
            if selected {
                fill_round(hdc, rect, px(10.0, sc), theme.card_selected_bg);
                // 左侧 2px 指示条（高 DPI 至少 2px），作为选中态的非颜色层次线索
                let bar_w = px(2.0, sc).max(2);
                let bar_left = rect.left + px(3.0, sc);
                let bar = RECT {
                    left: bar_left,
                    top: rect.top + px(8.0, sc),
                    right: bar_left + bar_w,
                    bottom: rect.bottom - px(8.0, sc),
                };
                if bar.bottom > bar.top {
                    fill_round(hdc, bar, bar_w / 2, theme.card_selected_bar);
                }
            } else if hovered {
                fill_round(hdc, rect, px(10.0, sc), theme.hover);
            }
            let text_primary = if selected {
                theme.card_selected_text
            } else {
                theme.text
            };
            let text_secondary = theme.secondary;

            let sensitive_active = !entry.sensitive.is_empty()
                && app.config.mask_sensitive
                && !app.revealed.contains(&entry.id);
            let shown: Cow<str> = if sensitive_active {
                Cow::Owned(cached_mask(app, entry))
            } else {
                Cow::Borrowed(entry.text.as_str())
            };

            // 左侧预览列按内容类型区分：图片大缩略图、文件类型块、文本 36×36 内容图标
            let (icon_left, icon_box, content_left) =
                entry_media_layout(entry, app.config.panel_density);
            let icon_top = if single {
                (((rect.bottom - rect.top) as f32 / sc) - icon_box) / 2.0
            } else if entry.is_image() || entry.is_file() {
                ((((rect.bottom - rect.top) as f32 / sc) - icon_box) / 2.0).max(0.0)
            } else if compact {
                8.0
            } else {
                10.0
            };
            let icon = RECT {
                left: rect.left + px(icon_left, sc),
                top: rect.top + px(icon_top, sc),
                right: rect.left + px(icon_left + icon_box, sc),
                bottom: rect.top + px(icon_top + icon_box, sc),
            };
            if entry.is_image() {
                draw_thumbnail(hdc, app, entry, icon);
                stroke_round(hdc, icon, px(6.0, sc), theme.separator, 1);
            } else if entry.is_file() {
                if single {
                    draw_file_glyph(hdc, icon, app);
                } else {
                    draw_file_type_block(hdc, icon, app, entry);
                }
            } else {
                draw_kind_glyph(hdc, icon, app, entry);
            }

            let content_x = rect.left + px(content_left, sc);
            let content_r = content_right(app, j, col, cols, w);

            let title = if entry.is_image() {
                if single {
                    format!("图片 {} × {}", entry.width, entry.height)
                } else {
                    "图片".into()
                }
            } else if entry.is_file() {
                file_title(entry)
            } else if single {
                preview_line(&shown)
            } else {
                preview_block(&shown)
            };

            // meta：图片优先分辨率与体积，其余为来源 · 时间 · 字数/文件数
            let mut meta_parts: Vec<String> = Vec::new();
            if entry.is_image() {
                // 图片优先展示分辨率与体积，窄侧边栏下也不会被来源/时间挤掉
                meta_parts.push(format!("{} × {}", entry.width, entry.height));
                meta_parts.push(format_size(entry.bytes));
            }
            if !entry.app.is_empty() {
                meta_parts.push(entry.app.clone());
            }
            meta_parts.push(format_time(entry.created_at, now));
            if entry.is_file() {
                meta_parts.push(if entry.paths.len() > 1 {
                    format!("{} 个文件", entry.paths.len())
                } else {
                    "1 个文件".to_string()
                });
            } else if !entry.is_image() {
                let mut s = format!("{} 字", entry.text.chars().count());
                if entry.truncated {
                    s.push_str(" · 已截断");
                }
                meta_parts.push(s);
            }
            let meta = meta_parts.join(" · ");

            // 状态一律用胶囊，排在标题行右端
            let mut pills: Vec<(String, COLORREF, COLORREF)> = Vec::new();
            // 选中行保留胶囊原色，避免被选中底色吞掉信息层次
            let (pb, pt) = (theme.pill_bg, theme.pill_text);
            let (nb, nt) = (theme.badge_bg, theme.badge_text);
            if entry.pinned {
                pills.push(("置顶".into(), pb, pt));
            }
            if !entry.sensitive.is_empty() {
                pills.push((
                    if sensitive_active { "已遮罩" } else { "敏感" }.into(),
                    nb,
                    nt,
                ));
            }
            if let Some(qpos) = app.queue.iter().position(|q| q.id == entry.id) {
                pills.push((format!("队列{}", qpos + 1), pb, pt));
            }
            // 富文本卡片：胶囊显示当前默认粘贴格式，点击可切换（见 hit_rich_pill）
            let rich_pill_idx = if entry.has_rich() {
                pills.push((
                    if entry.rich_plain { "纯文本" } else { "原格式" }.into(),
                    pb,
                    pt,
                ));
                Some(pills.len() - 1)
            } else {
                None
            };

            let pill_h = px(18.0, sc);
            let pill_pad = px(7.0, sc);
            let pill_gap = px(4.0, sc);
            let mut pills_w = 0i32;
            for (text, _, _) in &pills {
                pills_w += text_width(hdc, text, &app.fonts.small) + pill_pad * 2 + pill_gap;
            }
            let title_right = (content_r - pills_w).max(content_x + px(40.0, sc));

            let card_h_px = rect.bottom - rect.top;
            let file_comfort = entry.is_file() && !compact && !single;
            let (title_top_pad, meta_h, meta_bottom_pad) = if compact {
                (5.0, 16.0, 4.0)
            } else {
                (8.0, 20.0, 6.0)
            };
            let meta_bottom = rect.bottom - px(meta_bottom_pad, sc);
            let meta_top = meta_bottom - px(meta_h, sc);
            let title_rect = if single {
                RECT {
                    left: content_x,
                    top: rect.top + px(2.0, sc),
                    right: title_right,
                    bottom: rect.bottom - px(2.0, sc),
                }
            } else if entry.is_image() {
                RECT {
                    left: content_x,
                    top: rect.top + px(10.0, sc),
                    right: title_right,
                    bottom: rect.top + px(30.0, sc),
                }
            } else if file_comfort {
                RECT {
                    left: content_x,
                    top: rect.top + px(6.0, sc),
                    right: title_right,
                    bottom: rect.top + px(26.0, sc),
                }
            } else {
                RECT {
                    left: content_x,
                    top: rect.top + px(title_top_pad, sc),
                    right: title_right,
                    bottom: meta_top - px(2.0, sc),
                }
            };
            if single || entry.is_image() || entry.is_file() {
                draw_text(
                    hdc,
                    &title,
                    title_rect,
                    &app.fonts.body,
                    text_primary,
                    DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS,
                );
            } else {
                draw_text_wrap(
                    hdc,
                    &title,
                    title_rect,
                    &app.fonts.body,
                    text_primary,
                    DT_LEFT,
                );
            }
            if file_comfort {
                let summary = file_summary(entry);
                let summary_rect = RECT {
                    left: content_x,
                    top: rect.top + px(26.0, sc),
                    right: content_r,
                    bottom: meta_top,
                };
                draw_text(
                    hdc,
                    &summary,
                    summary_rect,
                    &app.fonts.small,
                    text_secondary,
                    DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS,
                );
            }
            if !single && card_h_px >= px(44.0, sc) {
                let meta_rect = RECT {
                    left: content_x,
                    top: meta_top,
                    right: content_r,
                    bottom: meta_bottom,
                };
                draw_text(
                    hdc,
                    &meta,
                    meta_rect,
                    if compact { &app.fonts.small } else { &app.fonts.meta },
                    text_secondary,
                    DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS,
                );
            }

            let mut px_right = content_r;
            for (idx, (text, bg, fg)) in pills.iter().enumerate().rev() {
                let tw = text_width(hdc, text, &app.fonts.small) + pill_pad * 2;
                let pill_top = if single {
                    rect.top + (card_h_px - pill_h) / 2
                } else if compact {
                    rect.top + px(6.0, sc)
                } else {
                    rect.top + px(9.0, sc)
                };
                let pr = RECT {
                    left: px_right - tw,
                    top: pill_top,
                    right: px_right,
                    bottom: pill_top + pill_h,
                };
                if rich_pill_idx == Some(idx) {
                    app.rich_pill_rects.borrow_mut().push((fi, pr));
                }
                draw_pill(hdc, pr, text, *bg, *fg, &app.fonts.small, sc);
                px_right = pr.left - pill_gap;
            }

            // 行右端：悬停显示操作按钮，否则显示序号键帽
            if hovered {
                for a in 0..ACTION_COUNT {
                    let ar = action_rect_cell(app, j, col, cols, w, a);
                    let hot = app.hover_action == Some((fi, a));
                    let (bg, fg) = if a == 3 && hot {
                        (theme.danger_fill, rgb(255, 255, 255))
                    } else if hot {
                        (theme.badge_bg, theme.text)
                    } else if selected {
                        (theme.hover, theme.secondary)
                    } else {
                        (theme.bg, theme.secondary)
                    };
                    fill_round(hdc, ar, px(7.0, sc), bg);
                    if !hot {
                        stroke_round(hdc, ar, px(7.0, sc), theme.separator, 1);
                    }
                    draw_action_icon(hdc, ar, a, fg, sc);
                }
            } else if fi < 9 {
                let d = px(20.0, sc);
                let br = RECT {
                    left: rect.right - px(12.0, sc) - d,
                    top: rect.top + (rect.bottom - rect.top - d) / 2,
                    right: rect.right - px(12.0, sc),
                    bottom: rect.top + (rect.bottom - rect.top - d) / 2 + d,
                };
                let (bb, bt) = (theme.badge_bg, theme.badge_text);
                fill_round(hdc, br, px(6.0, sc), bb);
                draw_text(
                    hdc,
                    &(fi + 1).to_string(),
                    br,
                    &app.fonts.badge,
                    bt,
                    DT_CENTER | DT_VCENTER,
                );
            }
            }
        }

        // 滚动条：与设置 / 预览共用同一套自绘组件，内容不足一屏不显示
        if let Some(sb) = panel_scrollbar(app, w) {
            draw_scrollbar(
                hdc,
                &sb,
                sc,
                theme.scroll_bar,
                app.panel_scroll_drag.is_some() || app.panel_scroll_hover,
            );
        }
    }

    // 底部：状态提示 + 设置入口 + Esc
    if h >= px(FOOTER_H + 24.0, sc) {
        let fr = footer_rect(h, sc);
        let now = now_ms();
        let status = app
            .status
            .as_ref()
            .filter(|(_, until)| *until > now)
            .map(|(s, _)| s.as_str());
        let status_active = status.is_some();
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
                    "队列 {} 条 · Ctrl+Alt+V 贴下一条",
                    app.queue.len()
                ),
                theme.text,
            )
        } else if app.config.window_mode != 0 {
            (String::new(), theme.secondary)
        } else {
            (String::new(), theme.secondary)
        };
        // 仅空闲态使用可自适应长度的操作提示；状态提示/暂停/队列消息保持原样（超长时省略号）
        let adaptive = !status_active && !app.paused && app.queue.is_empty();

        let right_sidebar = app.config.window_mode == 2;
        let sb = settings_btn_rect(w, h, sc, right_sidebar);
        let pb = pin_btn_rect(w, h, sc, right_sidebar);
        let sidebar = app.config.window_mode != 0;
        if sidebar {
            let sdb = sidebar_density_btn_rect(w, h, sc, right_sidebar);
            let (hint_l, hint_r, hint_fmt) = if right_sidebar {
                (sdb.right + px(8.0, sc), fr.right, DT_RIGHT | DT_VCENTER | DT_END_ELLIPSIS)
            } else {
                (fr.left, sdb.left - px(8.0, sc), DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS)
            };
            let hint_text = if adaptive {
                if app.sidebar_pinned {
                    fit_hint(hdc, &app.fonts.small, (hint_r - hint_l).max(0), &["已固定 · 再点取消"])
                } else {
                    fit_hint(
                        hdc,
                        &app.fonts.small,
                        (hint_r - hint_l).max(0),
                        &["Esc 关闭 · 移开自动收起", "Esc 关闭 · 移开收起", "移开自动收起"],
                    )
                }
            } else {
                &hint
            };
            draw_text(
                hdc,
                hint_text,
                RECT {
                    left: hint_l,
                    top: fr.top,
                    right: hint_r,
                    bottom: fr.bottom - px(2.0, sc),
                },
                &app.fonts.small,
                hint_color,
                hint_fmt,
            );
            // 固定按钮：显示当前状态（未固定 / 已固定），固定后鼠标移开不自动收起
            let pin_hot = app.hover_action == Some((usize::MAX, 3));
            let (pbg, pfg, pborder) = if app.sidebar_pinned {
                (theme.selected, theme.selected_text, None)
            } else if pin_hot {
                (theme.badge_bg, theme.text, None)
            } else {
                (theme.bg, theme.secondary, Some(theme.separator))
            };
            fill_round(hdc, pb, px(7.0, sc), pbg);
            if let Some(b) = pborder {
                stroke_round(hdc, pb, px(7.0, sc), b, 1);
            }
            draw_text(
                hdc,
                if app.sidebar_pinned { "已固定" } else { "未固定" },
                pb,
                &app.fonts.badge,
                pfg,
                DT_CENTER | DT_VCENTER,
            );
            draw_density_button(hdc, app, sdb, sc);
        } else {
            let eb = ext_btn_rect(w, h, sc);
            let cb = cols_btn_rect(w, h, sc);
            let db = density_btn_rect(w, h, sc);
            let hint_r = db.left - px(8.0, sc);
            let hint_text = if adaptive {
                fit_hint(
                    hdc,
                    &app.fonts.small,
                    (hint_r - fr.left).max(0),
                    &[
                        "↑↓ 选择 · Enter 粘贴 · Ctrl+E 预览 · F1 语法",
                        "↑↓ 选择 · Enter 粘贴 · F1 语法",
                        "↑↓ 选择 · Enter 粘贴",
                    ],
                )
            } else {
                &hint
            };
            draw_text(
                hdc,
                hint_text,
                RECT {
                    left: fr.left,
                    top: fr.top,
                    right: hint_r,
                    bottom: fr.bottom - px(2.0, sc),
                },
                &app.fonts.small,
                hint_color,
                DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS,
            );

            // 卡片密度切换按钮（显示当前密度，点击循环切换）
            draw_density_button(hdc, app, db, sc);

            // 分栏切换按钮（显示当前档位，不再显示点击后的去向）
            let cols_hot = app.hover_action == Some((usize::MAX, 2));
            let (cbg, cfg, cborder) = if cols_hot {
                (theme.badge_bg, theme.text, None)
            } else {
                (theme.bg, theme.secondary, Some(theme.separator))
            };
            fill_round(hdc, cb, px(7.0, sc), cbg);
            if let Some(b) = cborder {
                stroke_round(hdc, cb, px(7.0, sc), b, 1);
            }
            draw_text(
                hdc,
                cols_mode_label(app.config.panel_cols),
                cb,
                &app.fonts.badge,
                cfg,
                DT_CENTER | DT_VCENTER,
            );

            // 扩展视图切换按钮（显示当前档位：标准 / 扩展）
            let ext_hot = app.hover_action == Some((usize::MAX, 1));
            let (ebg, efg, eborder) = if ext_hot {
                (theme.badge_bg, theme.text, None)
            } else {
                (theme.bg, theme.secondary, Some(theme.separator))
            };
            fill_round(hdc, eb, px(7.0, sc), ebg);
            if let Some(b) = eborder {
                stroke_round(hdc, eb, px(7.0, sc), b, 1);
            }
            draw_text(
                hdc,
                if app.config.panel_ext { "扩展" } else { "标准" },
                eb,
                &app.fonts.badge,
                efg,
                DT_CENTER | DT_VCENTER,
            );
        }

        // 设置按钮
        let hot = app.hover_action == Some((usize::MAX, 0));
        let (bg, fg, border) = if hot {
            (theme.badge_bg, theme.text, None)
        } else {
            (theme.bg, theme.secondary, Some(theme.separator))
        };
        fill_round(hdc, sb, px(7.0, sc), bg);
        if let Some(b) = border {
            stroke_round(hdc, sb, px(7.0, sc), b, 1);
        }
        // 齿轮：圆 + 四向齿
        let gcx = sb.left + px(14.0, sc);
        let gcy = (sb.top + sb.bottom) / 2;
        let gr = px(4.0, sc);
        stroke_circle(hdc, gcx, gcy, gr, fg, px(1.4, sc).max(1));
        let pen = CreatePen(PS_SOLID, px(1.4, sc).max(1), fg);
        let old_p = SelectObject(hdc, HGDIOBJ(pen.0));
        let t = px(2.0, sc);
        line(hdc, gcx, gcy - gr - t, gcx, gcy - gr);
        line(hdc, gcx, gcy + gr, gcx, gcy + gr + t);
        line(hdc, gcx - gr - t, gcy, gcx - gr, gcy);
        line(hdc, gcx + gr, gcy, gcx + gr + t, gcy);
        SelectObject(hdc, old_p);
        let _ = DeleteObject(HGDIOBJ(pen.0));
        draw_text(
            hdc,
            "设置",
            RECT {
                left: gcx + px(8.0, sc),
                top: sb.top,
                right: sb.right - px(4.0, sc),
                bottom: sb.bottom,
            },
            &app.fonts.badge,
            fg,
            DT_LEFT | DT_VCENTER,
        );
    }

    // 悬停工具提示最后绘制，覆盖在内容之上；仅当指针在同一控件停留满延迟后显示
    draw_hover_tooltip(hdc, app, w, h);
}

fn hover_anchor(app: &App, w: i32, h: i32) -> Option<(RECT, bool)> {
    let (row, a) = app.hover_action?;
    let sc = app.scale;
    if row == usize::MAX {
        let rect = match a {
            0 => settings_btn_rect(w, h, sc, app.config.window_mode == 2),
            1 => ext_btn_rect(w, h, sc),
            2 => cols_btn_rect(w, h, sc),
            3 => pin_btn_rect(w, h, sc, app.config.window_mode == 2),
            4 => {
                if app.config.window_mode == 0 {
                    density_btn_rect(w, h, sc)
                } else {
                    sidebar_density_btn_rect(w, h, sc, app.config.window_mode == 2)
                }
            }
            _ => return None,
        };
        return Some((rect, true));
    }
    let cols = grid_cols(app);
    let rel = row.checked_sub(app.scroll)?;
    let j = rel / cols;
    let col = rel % cols;
    if j >= app.rows_visible {
        return None;
    }
    Some((action_rect_cell(app, j, col, cols, w, a), false))
}

unsafe fn draw_hover_tooltip(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    app: &App,
    w: i32,
    h: i32,
) {
    if !app.tip_ready {
        return;
    }
    let Some(text) = hover_tooltip(app) else {
        return;
    };
    let Some((anchor, above)) = hover_anchor(app, w, h) else {
        return;
    };
    let theme = &app.theme;
    let sc = app.scale;
    let pad_x = px(10.0, sc);
    let max_w = (w - px(16.0, sc)).max(px(40.0, sc));
    let text_w = text_width(hdc, &text, &app.fonts.small);
    let box_w = (text_w + pad_x * 2).min(max_w).max(px(32.0, sc));
    let box_h = px(26.0, sc);
    let mut left = anchor.left + (anchor.right - anchor.left) / 2 - box_w / 2;
    let min_left = px(8.0, sc);
    let max_left = (w - px(8.0, sc) - box_w).max(min_left);
    left = left.clamp(min_left, max_left);
    let top = if above {
        anchor.top - px(6.0, sc) - box_h
    } else if anchor.bottom + px(6.0, sc) + box_h <= h - px(4.0, sc) {
        anchor.bottom + px(6.0, sc)
    } else {
        anchor.top - px(6.0, sc) - box_h
    };
    let top = top.clamp(px(4.0, sc), (h - px(4.0, sc) - box_h).max(px(4.0, sc)));
    let tr = RECT {
        left,
        top,
        right: left + box_w,
        bottom: top + box_h,
    };
    fill_round(hdc, tr, px(6.0, sc), theme.badge_bg);
    stroke_round(hdc, tr, px(6.0, sc), theme.separator, 1);
    draw_text(
        hdc,
        &text,
        RECT {
            left: tr.left + pad_x,
            top: tr.top,
            right: tr.right - pad_x,
            bottom: tr.bottom,
        },
        &app.fonts.small,
        theme.text,
        DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS,
    );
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

/// 文件类型块（舒适 48×48 / 紧凑 36×36）：浅底 + 细描边 + 扩展名，选中与悬停时仍清晰可辨。
unsafe fn draw_file_type_block(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    r: RECT,
    app: &App,
    entry: &Entry,
) {
    let th = &app.theme;
    let s = app.scale;
    let box_h = (r.bottom - r.top) as f32 / s;
    fill_round(hdc, r, px(7.0, s), th.bg);
    stroke_round(hdc, r, px(7.0, s), th.separator, 1);
    let label = file_ext_label(entry);
    let font = if box_h >= 44.0 {
        &app.fonts.badge
    } else {
        &app.fonts.small
    };
    let mut inner = r;
    if box_h >= 44.0 {
        inner.left += px(2.0, s);
        inner.right -= px(2.0, s);
    }
    draw_text(
        hdc,
        &label,
        inner,
        font,
        th.secondary,
        DT_CENTER | DT_VCENTER | DT_END_ELLIPSIS,
    );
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

#[cfg(test)]
mod tests {
    use super::*;

    fn text_entry(text: &str) -> Entry {
        serde_json::from_str(&format!(
            r#"{{"id":1,"kind":"text","text":"{}","created_at":0}}"#,
            text.replace('"', "\\\"")
        ))
        .unwrap()
    }

    #[test]
    fn density_cycles_three_tiers() {
        assert_eq!(density_label(0), "舒适");
        assert_eq!(density_next(0), 1);
        assert_eq!(density_label(1), "紧凑");
        assert_eq!(density_next(1), 2);
        assert_eq!(density_label(2), "单行");
        assert_eq!(density_next(2), 0);
        assert_eq!(density_tier(99), 2);
        assert_eq!(base_row_h(0), 60.0);
        assert_eq!(base_row_h(1), 48.0);
        assert_eq!(base_row_h(2), 36.0);
    }

    #[test]
    fn estimate_lines_stops_early_and_wraps() {
        assert_eq!(estimate_text_lines("短文本", 300.0), 1);
        let long = "汉".repeat(80);
        assert_eq!(estimate_text_lines(&long, 200.0), 4);
        assert_eq!(estimate_text_lines("a\nb", 300.0), 2);
    }

    #[test]
    fn card_heights_follow_density_and_type() {
        let short = text_entry("短文本");
        let long = text_entry(&"汉".repeat(120));
        let cw = 372.0;
        assert_eq!(card_height_for_entry(&short, 0, cw), 56.0);
        assert_eq!(card_height_for_entry(&long, 0, cw), 92.0);
        assert_eq!(card_height_for_entry(&short, 1, cw), 44.0);
        assert_eq!(card_height_for_entry(&long, 1, cw), 64.0);
        assert_eq!(card_height_for_entry(&long, 2, cw), 32.0);
    }

    fn image_entry() -> Entry {
        serde_json::from_str(
            r#"{"id":2,"kind":"image","width":1920,"height":1080,"bytes":204800,"created_at":0}"#,
        )
        .unwrap()
    }

    fn file_entry() -> Entry {
        serde_json::from_str(
            r#"{"id":3,"kind":"file","paths":["C:\\Users\\MechRevo\\Desktop\\季度报告.docx"],"created_at":0}"#,
        )
        .unwrap()
    }

    #[test]
    fn media_layout_follows_type_and_density() {
        let text = text_entry("短文本");
        let image = image_entry();
        let file = file_entry();
        assert_eq!(entry_media_layout(&text, 0), (12.0, 36.0, 58.0));
        assert_eq!(entry_media_layout(&text, 1), (12.0, 36.0, 58.0));
        assert_eq!(entry_media_layout(&text, 2), (8.0, 22.0, 38.0));
        assert_eq!(entry_media_layout(&image, 0), (12.0, 68.0, 90.0));
        assert_eq!(entry_media_layout(&image, 1), (12.0, 48.0, 70.0));
        assert_eq!(entry_media_layout(&image, 2), (8.0, 22.0, 38.0));
        assert_eq!(entry_media_layout(&file, 0), (12.0, 48.0, 70.0));
        assert_eq!(entry_media_layout(&file, 1), (12.0, 36.0, 58.0));
        assert_eq!(entry_media_layout(&file, 2), (8.0, 22.0, 38.0));
        for density in 0..=2 {
            for (name, entry) in [("text", &text), ("image", &image), ("file", &file)] {
                let (left, box_size, content_x) = entry_media_layout(entry, density);
                let h = card_height_for_entry(entry, density, 372.0);
                let gap = if density == 2 { 8.0 } else { 10.0 };
                assert!(box_size <= h, "{name} density={density}: box {box_size} > card {h}");
                assert_eq!(content_x, left + box_size + gap);
            }
        }
    }

    #[test]
    fn file_type_block_and_summary_describe_content() {
        let file = file_entry();
        assert_eq!(file_ext_label(&file), "DOCX");
        assert_eq!(file_summary(&file), "DOCX 文件 · …\\MechRevo\\Desktop");
        let mut multi = file.clone();
        multi.paths.push(r"D:\归档\预算.xlsx".into());
        assert_eq!(file_summary(&multi), "DOCX / XLSX 文件 · …\\MechRevo\\Desktop");
        let mut no_ext = file.clone();
        no_ext.paths = vec![r"C:\Temp\readme".into()];
        assert_eq!(file_ext_label(&no_ext), "文件");
        assert_eq!(file_summary(&no_ext), "文件 · C:\\Temp");
        let mut four = file.clone();
        four.paths = vec![r"C:\Temp\report.pages".into()];
        assert_eq!(file_ext_label(&four), "PAGE");
    }

    #[test]
    fn sidebar_density_button_fits_at_min_width_without_overlap() {
        for w in [300.0f32, 360.0, 560.0] {
            for right in [false, true] {
                let w_px = px(w, 1.0);
                let sb = settings_btn_rect(w_px, 900, 1.0, right);
                let pb = pin_btn_rect(w_px, 900, 1.0, right);
                let db = sidebar_density_btn_rect(w_px, 900, 1.0, right);
                assert!(db.right <= sb.left || db.left >= sb.right, "density overlaps settings: {:?} {:?}", db, sb);
                assert!(db.right <= pb.left || db.left >= pb.right, "density overlaps pin: {:?} {:?}", db, pb);
                assert!(db.left >= 12 && db.right <= w_px - 12, "density outside padding: {:?} w={}", db, w_px);
                assert_eq!(db.top, pb.top);
                assert_eq!(db.bottom, pb.bottom);
                assert_eq!(db.bottom - db.top, 28);
            }
        }
    }

    #[test]
    fn action_buttons_and_footer_follow_v11_sizes() {
        assert_eq!((ACTION_BTN, ACTION_GAP, ACTION_AREA_W), (28.0, 4.0, 124.0));
        let total = ACTION_BTN * ACTION_COUNT as f32
            + ACTION_GAP * (ACTION_COUNT as f32 - 1.0);
        assert_eq!(total, ACTION_AREA_W);
        let sb = settings_btn_rect(560, 470, 1.0, false);
        let eb = ext_btn_rect(560, 470, 1.0);
        let cb = cols_btn_rect(560, 470, 1.0);
        let db = density_btn_rect(560, 470, 1.0);
        assert_eq!(sb.bottom - sb.top, 28);
        assert_eq!(eb.bottom - eb.top, 28);
        assert_eq!(sb.right - sb.left, 52);
        assert_eq!(eb.right - eb.left, 52);
        assert_eq!(cb.right - cb.left, 52);
        assert_eq!(db.right - db.left, 52);
        assert_eq!(sb.left - eb.right, 4);
        assert_eq!(eb.left - cb.right, 4);
        assert_eq!(cb.left - db.right, 4);
        // 底栏减负：默认 560 宽下，提示区至少 300 逻辑像素；最小 460 宽下至少 200
        let avail560 = db.left - px(8.0, 1.0) - footer_rect(470, 1.0).left;
        let avail460 = density_btn_rect(460, 470, 1.0).left - px(8.0, 1.0) - footer_rect(470, 1.0).left;
        assert!(avail560 >= 300, "560 hint area {avail560}");
        assert!(avail460 >= 200, "460 hint area {avail460}");
    }

    #[test]
    fn tooltips_state_destination_and_shortcut() {
        assert_eq!(density_tip(0), "卡片密度：当前「舒适」· 点击切到「紧凑」· Ctrl+Shift+D");
        assert_eq!(density_tip(1), "卡片密度：当前「紧凑」· 点击切到「单行」· Ctrl+Shift+D");
        assert_eq!(density_tip(2), "卡片密度：当前「单行」· 点击切到「舒适」· Ctrl+Shift+D");
        assert_eq!(cols_tip(1, 1), "列表分栏：当前「单栏」· 点击切到「双栏」· Ctrl+Shift+L");
        assert_eq!(cols_tip(2, 2), "列表分栏：当前「双栏」· 点击切到「自动」· Ctrl+Shift+L");
        assert_eq!(cols_tip(0, 3), "列表分栏：当前「自动 · 3 列」· 点击切到「单栏」· Ctrl+Shift+L");
        assert_eq!(ext_tip(false), "扩展视图：当前「标准」· 点击切到「扩展」· Ctrl+Shift+E");
        assert_eq!(ext_tip(true), "扩展视图：当前「扩展」· 点击切到「标准」· Ctrl+Shift+E");
        assert!(pin_tip(false).contains("当前「未固定」") && pin_tip(false).contains("点击固定"));
        assert!(pin_tip(true).contains("当前「已固定」") && pin_tip(true).contains("点击取消固定"));
        assert!(row_action_tip(0, false).contains("置顶该条") && row_action_tip(0, false).contains("Ctrl+P"));
        assert!(row_action_tip(0, true).contains("取消置顶") && row_action_tip(0, true).contains("Ctrl+P"));
        assert!(row_action_tip(1, false).contains("Ctrl+E"));
        assert!(row_action_tip(2, false).contains("仅复制"));
        assert!(row_action_tip(3, false).contains("Delete"));
    }

    #[test]
    fn adaptive_columns_follow_width_thresholds() {
        // 自动：窄/标准宽 1 列，760 起 2 列，1040 起 3 列，拖动跨阈值即时切换
        assert_eq!(resolve_cols(0, 0, 460.0), 1);
        assert_eq!(resolve_cols(0, 0, 759.9), 1);
        assert_eq!(resolve_cols(0, 0, 760.0), 2);
        assert_eq!(resolve_cols(0, 0, 1039.9), 2);
        assert_eq!(resolve_cols(0, 0, 1040.0), 3);
        assert_eq!(resolve_cols(0, 0, 1100.0), 3);
        // 手动单栏/双栏保留：单栏不变；双栏仅在小屏宽度不足 760 时兜底回 1 列
        assert_eq!(resolve_cols(0, 1, 1100.0), 1);
        assert_eq!(resolve_cols(0, 2, 920.0), 2);
        assert_eq!(resolve_cols(0, 2, 760.0), 2);
        assert_eq!(resolve_cols(0, 2, 600.0), 1);
        // 侧边栏形态恒为 1 列
        assert_eq!(resolve_cols(1, 0, 1100.0), 1);
        assert_eq!(resolve_cols(2, 2, 1100.0), 1);
        // 模式循环与最小宽度
        assert_eq!(cols_mode_next(1), 2);
        assert_eq!(cols_mode_next(2), 0);
        assert_eq!(cols_mode_next(0), 1);
        assert_eq!(cols_mode_label(0), "自动");
        assert_eq!(panel_min_width(0, 0), 460.0);
        assert_eq!(panel_min_width(0, 1), 460.0);
        assert_eq!(panel_min_width(0, 2), 760.0);
        // 列宽随实际列数均分：3 列时每列比 2 列窄且三列总宽回到内容区
        assert!((content_width_logical(1100.0, 3) - 162.0).abs() < 0.01);
        assert!((content_width_logical(920.0, 2) - 254.0).abs() < 0.01);
    }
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
