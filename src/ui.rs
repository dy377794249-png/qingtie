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
use windows::Win32::UI::Input::KeyboardAndMouse::GetFocus;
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
    /// 列表选中卡片：浅蓝底（v0.12 不再绘制左侧指示条）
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
    /// 三级文字（v0.12 新增）：序号、页脚提示
    pub tertiary: COLORREF,
    /// 搜索框描边（v0.12 新增）
    pub field_border: COLORREF,
}

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF(r as u32 | ((g as u32) << 8) | ((b as u32) << 16))
}

impl Theme {
    pub fn light() -> Self {
        Theme {
            dark: false,
            bg: rgb(245, 245, 247),
            field: rgb(250, 250, 252),
            hover: rgb(232, 232, 237),
            selected: rgb(0, 113, 227),
            selected_text: rgb(255, 255, 255),
            card_selected_bg: rgb(224, 238, 255),
            card_selected_text: rgb(29, 29, 31),
            card_selected_bar: rgb(0, 102, 204),
            text: rgb(29, 29, 31),
            secondary: rgb(110, 110, 115),
            separator: rgb(214, 214, 219),
            accent: rgb(0, 102, 204),
            pill_bg: rgb(224, 238, 255),
            pill_text: rgb(0, 102, 204),
            badge_bg: rgb(242, 242, 247),
            badge_text: rgb(95, 95, 100),
            thumb_bg: rgb(232, 232, 236),
            scroll_bar: rgb(130, 130, 134),
            danger_fill: rgb(255, 59, 48),
            danger_text: rgb(215, 0, 21),
            danger_bg: rgb(254, 242, 241),
            switch_off: rgb(233, 233, 235),
            switch_border: rgb(120, 120, 126),
            segment_track: rgb(236, 236, 238),
            segment_selected: rgb(0, 113, 227),
            tertiary: rgb(142, 142, 147),
            field_border: rgb(214, 214, 219),
        }
    }

    pub fn dark() -> Self {
        Theme {
            dark: true,
            bg: rgb(28, 28, 30),
            field: rgb(44, 44, 46),
            hover: rgb(44, 44, 46),
            selected: rgb(10, 132, 255),
            selected_text: rgb(255, 255, 255),
            card_selected_bg: rgb(34, 52, 74),
            card_selected_text: rgb(245, 245, 247),
            card_selected_bar: rgb(10, 132, 255),
            text: rgb(245, 245, 247),
            secondary: rgb(161, 161, 166),
            separator: rgb(58, 58, 60),
            accent: rgb(10, 132, 255),
            pill_bg: rgb(24, 51, 80),
            pill_text: rgb(77, 163, 255),
            badge_bg: rgb(58, 58, 60),
            badge_text: rgb(199, 199, 204),
            thumb_bg: rgb(44, 44, 46),
            scroll_bar: rgb(135, 135, 140),
            danger_fill: rgb(216, 59, 49),
            danger_text: rgb(255, 105, 97),
            danger_bg: rgb(58, 32, 31),
            switch_off: rgb(58, 58, 60),
            switch_border: rgb(142, 142, 147),
            segment_track: rgb(44, 44, 46),
            segment_selected: rgb(10, 132, 255),
            tertiary: rgb(142, 142, 147),
            field_border: rgb(74, 74, 80),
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

/// 外壳 1px 描边的内缩量（逻辑像素？不——物理像素）：描边中心线距离窗口边缘 0.75px，
/// 线宽 1px 时占据 [0.25, 1.25]，整条线（含抗锯齿边）都落在窗口 HRGN 内，不会被硬裁剪掉一半。
pub(crate) const SHELL_STROKE_INSET: f32 = 0.75;

fn off1(s: f32) -> f32 {
    px(1.0, s) as f32
}

// ---------- 布局 ----------

pub const PANEL_W: f32 = 600.0;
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
const SEARCH_H: f32 = 42.0;
/// 顶部工具栏图标按钮（34×34 逻辑像素，间隔 4，与搜索框同排、贴右对齐；v0.12）
pub const TOOLBAR_BTN: f32 = 34.0;
pub const TOOLBAR_GAP: f32 = 4.0;
const SEARCH_TOOLBAR_GAP: f32 = 8.0;
const FILTER_TOP: f32 = 58.0;
const FILTER_H: f32 = 34.0;
pub const LIST_TOP: f32 = 98.0;
/// 舒适档单行文本的基准行距 / 卡片高（保留旧布局常量，便于外部脚本对照）
pub const ROW_H: f32 = 60.0;
const CARD_H: f32 = 56.0;
pub const FOOTER_H: f32 = 38.0;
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

/// 窄版式判定：侧边栏（window_mode != 0）或浮窗逻辑列宽 ≤ 380 逻辑像素。
/// 窄版式下标题最多折两行、状态胶囊独占一行，行高随内容自适应。
pub fn is_narrow_panel(app: &App) -> bool {
    app.config.window_mode != 0 || (app.panel_w() as f32 / app.scale.max(0.1)) <= 380.0
}

/// 窄版式自适应行高（逻辑像素）：单行标题按密度档位 32 / 44 / 56，双行 64 / 76；
/// 存在状态胶囊（置顶 / 敏感 / 队列 / 富文本）时胶囊独占一行，再加对应高度。
fn narrow_row_height(app: &App, entry: &Entry, content_w_logical: f32) -> f32 {
    let tier = density_tier(app.config.panel_density);
    if tier == 2 {
        return 32.0;
    }
    if entry.is_image() {
        return if tier == 1 { 64.0 } else { 64.0 };
    }
    if entry.is_file() {
        return if tier == 1 { 44.0 } else { 56.0 };
    }
    let lines = estimate_text_lines(&entry.text, content_w_logical).min(2);
    let has_pill = entry.pinned
        || !entry.sensitive.is_empty()
        || app.queue.iter().any(|q| q.id == entry.id)
        || entry.has_rich();
    let base = if tier == 1 {
        if lines == 1 { 44.0 } else { 64.0 }
    } else {
        if lines == 1 { 56.0 } else { 76.0 }
    };
    let pill_extra = if tier == 1 { 14.0 } else { 16.0 };
    if has_pill { base + pill_extra } else { base }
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
        .map(|e| {
            if is_narrow_panel(app) {
                narrow_row_height(app, e, cw)
            } else {
                card_height_for_entry(e, app.config.panel_density, cw)
            }
        })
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

/// 顶部工具栏按钮数：浮窗 4 个（密度 / 分栏 / 扩展 / 设置），侧边栏 3 个（密度 / 固定 / 设置）
pub fn toolbar_button_count(window_mode: u32) -> usize {
    if window_mode == 0 { 4 } else { 3 }
}

/// 顶部工具栏第 idx 个按钮（从右往左数：0 = 最右侧的设置）
pub fn toolbar_btn_rect(client_w: i32, scale: f32, idx_from_right: usize) -> RECT {
    let w = px(TOOLBAR_BTN, scale);
    let gap = px(TOOLBAR_GAP, scale);
    let right = client_w - px(PAD, scale) - idx_from_right as i32 * (w + gap);
    let top = px(SEARCH_TOP + (SEARCH_H - TOOLBAR_BTN) / 2.0, scale);
    RECT {
        left: right - w,
        top,
        right,
        bottom: top + w,
    }
}

/// 顶部工具栏按钮组左边界
pub fn toolbar_block_left(client_w: i32, window_mode: u32, scale: f32) -> i32 {
    toolbar_btn_rect(client_w, scale, toolbar_button_count(window_mode) - 1).left
}

/// 搜索输入框（原生 EDIT）区域：与顶部工具栏同排并给按钮留出空间
pub fn edit_rect(client_w: i32, window_mode: u32, scale: f32) -> RECT {
    let sr = search_rect(client_w, window_mode, scale);
    RECT {
        left: px(PAD + 38.0, scale),
        top: px(SEARCH_TOP + 7.0, scale),
        right: sr.right - px(30.0, scale),
        bottom: px(SEARCH_TOP + SEARCH_H - 7.0, scale),
    }
}

pub fn search_rect(client_w: i32, window_mode: u32, scale: f32) -> RECT {
    RECT {
        left: px(PAD, scale),
        top: px(SEARCH_TOP, scale),
        right: toolbar_block_left(client_w, window_mode, scale) - px(SEARCH_TOOLBAR_GAP, scale),
        bottom: px(SEARCH_TOP + SEARCH_H, scale),
    }
}

pub fn clear_center(client_w: i32, window_mode: u32, scale: f32) -> (i32, i32) {
    let sr = search_rect(client_w, window_mode, scale);
    (
        sr.right - px(20.0, scale),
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
    let (cx, cy) = clear_center(app.panel_w(), app.config.window_mode, app.scale);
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

/// 空态「清除筛选」胶囊按钮几何：水平居中，位于空态标题/副文案下方、页脚上方。
pub fn empty_clear_rect(client_w: i32, client_h: i32, scale: f32) -> RECT {
    let bw = px(120.0, scale);
    let bh = px(32.0, scale);
    let cx = client_w / 2;
    let top = client_h - px(FOOTER_H + 96.0, scale);
    RECT {
        left: cx - bw / 2,
        top,
        right: cx + bw / 2,
        bottom: top + bh,
    }
}

/// 空态「清除筛选」命中检测。按钮仅在搜索词非空或筛选非「全部」(filter != 0) 时可见；
/// 几何规则见 [`empty_clear_rect`]。
pub fn hit_empty_clear(app: &App, x: i32, y: i32) -> bool {
    if !app.query.trim().is_empty() || app.filter != 0 {
        let (cw, ch) = app.panel_dimensions(app.filtered.len());
        let r = empty_clear_rect(cw, ch, app.scale);
        x >= r.left && x < r.right && y >= r.top && y < r.bottom
    } else {
        false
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

/// 顶部工具栏设置按钮（最右侧，v0.11.1 从底栏移到搜索框右侧）
pub fn settings_btn_rect(client_w: i32, _client_h: i32, scale: f32, _right_sidebar: bool) -> RECT {
    toolbar_btn_rect(client_w, scale, 0)
}

pub fn hit_settings(app: &App, x: i32, y: i32, _client_h: i32) -> bool {
    let r = settings_btn_rect(app.panel_w(), 0, app.scale, app.config.window_mode == 2);
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

/// 顶部工具栏扩展视图按钮（设置左侧第二个）
pub fn ext_btn_rect(client_w: i32, _client_h: i32, scale: f32) -> RECT {
    toolbar_btn_rect(client_w, scale, 1)
}

pub fn hit_ext(app: &App, x: i32, y: i32, _client_h: i32) -> bool {
    if app.config.window_mode != 0 {
        return false;
    }
    let r = ext_btn_rect(app.panel_w(), 0, app.scale);
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

/// 顶部工具栏分栏按钮（浮窗：设置左侧第三个）
pub fn cols_btn_rect(client_w: i32, _client_h: i32, scale: f32) -> RECT {
    toolbar_btn_rect(client_w, scale, 2)
}

pub fn hit_cols(app: &App, x: i32, y: i32, _client_h: i32) -> bool {
    if app.config.window_mode != 0 {
        return false;
    }
    let r = cols_btn_rect(app.panel_w(), 0, app.scale);
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

/// 顶部工具栏卡片密度按钮（浮窗：最左侧，距右缘第 4 个）
pub fn density_btn_rect(client_w: i32, _client_h: i32, scale: f32) -> RECT {
    toolbar_btn_rect(client_w, scale, 3)
}

/// 侧边栏顶部工具栏密度按钮（设置、固定左侧）
pub fn sidebar_density_btn_rect(
    client_w: i32,
    _client_h: i32,
    scale: f32,
    _right_sidebar: bool,
) -> RECT {
    toolbar_btn_rect(client_w, scale, 2)
}

pub fn hit_density(app: &App, x: i32, y: i32, _client_h: i32) -> bool {
    let r = if app.config.window_mode == 0 {
        density_btn_rect(app.panel_w(), 0, app.scale)
    } else {
        sidebar_density_btn_rect(
            app.panel_w(),
            0,
            app.scale,
            app.config.window_mode == 2,
        )
    };
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

/// 侧边栏顶部工具栏“固定/已固定”按钮（设置左侧第二个；左右侧边栏位置一致）
pub fn pin_btn_rect(client_w: i32, _client_h: i32, scale: f32, _right_sidebar: bool) -> RECT {
    toolbar_btn_rect(client_w, scale, 1)
}

pub fn hit_pin(app: &App, x: i32, y: i32, _client_h: i32) -> bool {
    if app.config.window_mode == 0 {
        return false;
    }
    let r = pin_btn_rect(app.panel_w(), 0, app.scale, app.config.window_mode == 2);
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

/// 以 `(cx, cy)` 为中心、旋转 `angle`（弧度）绘制一枚闭合描边椭圆（链环等）。
unsafe fn stroke_ellipse_rot(
    g: &crate::visual::Gfx,
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    angle: f32,
    width: f32,
    color: crate::visual::Argb,
) {
    const N: usize = 24;
    let ca = angle.cos();
    let sa = angle.sin();
    let mut pts: Vec<(f32, f32)> = Vec::with_capacity(N);
    for k in 0..N {
        let t = 2.0 * std::f32::consts::PI * k as f32 / N as f32;
        let ex = t.cos() * rx;
        let ey = t.sin() * ry;
        pts.push((cx + ex * ca - ey * sa, cy + ex * sa + ey * ca));
    }
    g.polyline(&pts, width, color, true);
}

/// 斜 45° 经典图钉：钉头圆盘 + 钉帽钉身 + 钉尖，整体沿 -45° 对角线倾斜。
unsafe fn draw_pin_glyph(
    g: &crate::visual::Gfx,
    cx: f32,
    cy: f32,
    s: f32,
    stroke: f32,
    color: crate::visual::Argb,
) {
    let angle = -std::f32::consts::FRAC_PI_4;
    let ca = angle.cos();
    let sa = angle.sin();
    let rot = |x: f32, y: f32| (cx + x * ca - y * sa, cy + x * sa + y * ca);
    // 钉头圆盘
    let (hx, hy) = rot(0.0, -px(3.4, s) as f32);
    g.stroke_circle(hx, hy, px(2.5, s) as f32, stroke, color);
    // 钉帽 + 钉身（梯形）
    let body = [
        (-2.1, -1.4),
        (2.1, -1.4),
        (1.4, 1.6),
        (-1.4, 1.6),
    ];
    let body: Vec<(f32, f32)> = body.iter().map(|(x, y)| rot(*x, *y)).collect();
    g.polyline(&body, stroke, color, true);
    // 钉尖
    let (tx, ty) = rot(0.0, 1.6);
    let (bx, by) = rot(0.0, px(4.6, s) as f32);
    g.line(tx, ty, bx, by, stroke, color);
}

/// 顶部工具栏图标按钮（v0.12）：kind 沿用 hover_action 编号
/// 0 设置 / 1 扩展 / 2 分栏 / 3 固定 / 4 密度；默认无底色，悬停中性灰圆底，
/// 激活态（固定 / 非默认分栏密度）用淡蓝圆底 + 强调蓝图标。
pub unsafe fn draw_toolbar_button(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    app: &App,
    r: RECT,
    kind: usize,
    hot: bool,
    active: bool,
) {
    let pal = crate::visual::Palette::of(app.theme.dark);
    let sc = app.scale;
    let g = crate::visual::Gfx::new(hdc);
    let g = g.as_ref();

    let pressed = app.press_ui.map_or(false, |(k, _)| k == 2);
    let press = app.anim.get(crate::anim::K_PRESS);
    let mut bg = if active {
        Some(pal.selected_soft)
    } else if hot {
        Some(pal.hover)
    } else {
        None
    };
    if pressed {
        bg = Some(crate::visual::mix(bg.unwrap_or(pal.hover), pal.row_pressed, press));
    }
    if let Some(b) = bg {
        if let Some(g) = g {
            let cx = (r.left + r.right) as f32 / 2.0;
            let cy = (r.top + r.bottom) as f32 / 2.0;
            let d = (r.right - r.left) as f32;
            let shrink = 1.0 - 0.06 * press;
            let rd = d / 2.0 * shrink;
            g.fill_circle(cx, cy, rd, b);
        }
    }

    let fg = if active {
        pal.accent
    } else if hot {
        pal.text
    } else {
        pal.text_secondary
    };
    let stroke = px(1.8, sc).max(1) as f32;

    let cx = (r.left + r.right) as f32 / 2.0;
    let cy = (r.top + r.bottom) as f32 / 2.0;

    match kind {
        0 => {
            // 标准封闭 8 齿齿轮：齿顶 / 齿根交替半径的圆角轮廓 + 中心圆孔
            let r_out = px(7.5, sc) as f32;
            let r_root = px(5.2, sc) as f32;
            let r_hole = px(2.6, sc) as f32;
            let half = std::f32::consts::FRAC_PI_8;
            let mut pts: Vec<(f32, f32)> = Vec::with_capacity(24);
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::FRAC_PI_4;
                let a_l = a - half;
                let a_r = a + half;
                pts.push((cx + a_l.cos() * r_root, cy + a_l.sin() * r_root));
                pts.push((cx + a.cos() * r_out, cy + a.sin() * r_out));
                pts.push((cx + a_r.cos() * r_root, cy + a_r.sin() * r_root));
            }
            if let Some(g) = g {
                g.polyline(&pts, stroke, fg, true);
                g.stroke_circle(cx, cy, r_hole, stroke, fg);
            }
        }
        1 => {
            // 扩展：对角双向展开箭头（↙ ↗），翼长 ≥ 4.5 逻辑像素
            let d = px(7.0, sc) as f32;
            let a = px(4.5, sc) as f32;
            if let Some(g) = g {
                g.line(cx - d, cy + d, cx + d, cy - d, stroke, fg);
                g.line(cx + d, cy - d, cx + d - a, cy - d, stroke, fg);
                g.line(cx + d, cy - d, cx + d, cy - d + a, stroke, fg);
                g.line(cx - d, cy + d, cx - d + a, cy + d, stroke, fg);
                g.line(cx - d, cy + d, cx - d, cy + d - a, stroke, fg);
            }
        }
        2 => {
            // 分栏：圆角外框 + 中间一条竖线（左右双栏），不随当前列数变化
            let w = px(14.0, sc) as f32;
            let h = px(12.0, sc) as f32;
            let rad = px(2.5, sc) as f32;
            let l = cx - w / 2.0;
            let t = cy - h / 2.0;
            if let Some(g) = g {
                g.stroke_round(l, t, w, h, rad, stroke, fg);
                g.line(cx, t, cx, t + h, stroke, fg);
            }
        }
        3 => {
            // 固定：斜 45° 经典图钉
            if let Some(g) = g {
                draw_pin_glyph(g, cx, cy, sc, stroke, fg);
            }
        }
        _ => {
            // 密度：顶层菱形 + 下面两层错位叠卡（折线层叠）
            let w = px(13.0, sc) as f32;
            let half_w = w / 2.0;
            if let Some(g) = g {
                g.polyline(
                    &[
                        (cx, cy - px(4.2, sc) as f32),
                        (cx + half_w, cy - px(1.6, sc) as f32),
                        (cx, cy + px(1.0, sc) as f32),
                        (cx - half_w, cy - px(1.6, sc) as f32),
                    ],
                    stroke,
                    fg,
                    true,
                );
                g.polyline(
                    &[
                        (cx - half_w, cy + px(2.6, sc) as f32),
                        (cx, cy + px(5.2, sc) as f32),
                        (cx + half_w, cy + px(2.6, sc) as f32),
                    ],
                    stroke,
                    fg,
                    false,
                );
                g.polyline(
                    &[
                        (cx - half_w, cy + px(5.4, sc) as f32),
                        (cx, cy + px(8.0, sc) as f32),
                        (cx + half_w, cy + px(5.4, sc) as f32),
                    ],
                    stroke,
                    fg,
                    false,
                );
            }
        }
    }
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

/// 自绘细滑块：常态 6px，悬停或拖动时加宽到 8px（GDI+ 抗锯齿圆角）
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
    let g = crate::visual::Gfx::new(hdc);
    let cr = color.0;
    let ar = 0xFF00_0000
        | (((cr & 0xFF) << 16) as u32)
        | (((cr >> 8) & 0xFF) << 8)
        | ((cr >> 16) & 0xFF);
    // 未悬停/未拖动时更淡一档，悬停或拖动时恢复实心
    let ar = if active { ar } else { crate::visual::fade(ar, 0.55) };
    if let Some(g) = g.as_ref() {
        g.fill_round(
            r.left as f32,
            r.top as f32,
            (r.right - r.left) as f32,
            (r.bottom - r.top) as f32,
            w as f32 / 2.0,
            ar,
        );
    } else {
        fill_round(hdc, r, w / 2, color);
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

#[allow(dead_code)]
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

#[allow(dead_code)]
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

/// 状态胶囊：圆角底（GDI+ 半透明）+ 居中文字，宽度由调用方按 text_width 计算。
/// v0.12：bg / fg 改为 Argb，保留浅色底的透明度（不再经 COLORREF 丢失 alpha）。
pub unsafe fn draw_pill(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    r: RECT,
    text: &str,
    bg: crate::visual::Argb,
    fg: crate::visual::Argb,
    font: &windows::Win32::Graphics::Gdi::HFONT,
    _scale: f32,
) {
    let rad = ((r.bottom - r.top) as f32) / 2.0;
    if let Some(g) = crate::visual::Gfx::new(hdc) {
        g.fill_round(
            r.left as f32,
            r.top as f32,
            (r.right - r.left) as f32,
            (r.bottom - r.top) as f32,
            rad,
            bg,
        );
    } else {
        let op = crate::visual::over(crate::visual::rgb(245, 245, 247), bg);
        fill_round(hdc, r, (r.bottom - r.top) / 2, crate::visual::colorref(op));
    }
    draw_text(
        hdc,
        text,
        r,
        font,
        crate::visual::colorref(fg),
        DT_CENTER | DT_VCENTER,
    );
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

/// 列表行内容图标的分类（优先级见 [`glyph_kind_for_entry`]）。
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum GlyphKind {
    Doc,
    Files,
    Code,
    Shield,
    Chat,
    Link,
    Memo,
    Image,
}

/// 判断一段文本是否像代码 / 命令行（命令前缀、尖括号标签、JSON 花括号等）。
fn code_like(text: &str) -> bool {
    let t = text.trim();
    if t.chars().count() < 4 {
        return false;
    }
    let lower = t.to_ascii_lowercase();
    const SIGS: &[&str] = &[
        "select ", "insert into", "update ", "delete from", "create table", "drop table",
        "function ", "def ", "class ", "import ", "#include", "public static",
        "console.log", "printf(", "println!", "git commit", "npm install",
        "sudo ", "curl ", "grep ", "awk ", "sed ", "irm ", "<div",
    ];
    if SIGS.iter().any(|s| lower.contains(*s)) {
        return true;
    }
    if t.starts_with('<') && t.ends_with('>') {
        return true;
    }
    t.contains('{') && t.contains('}')
}

/// 按条目内容分类图标，优先级从上到下（与定稿 7 行一一对应）：
/// 1. 图片 → `Image`；2. 敏感 / 已遮罩 → `Shield`；3. 验证码 / 短信 → `Chat`；
/// 4. 链接 → `Link`；5. 代码 / 命令 → `Code`；6. 备忘录 / 便签 / 待办 → `Memo`；
/// 7. 文件 / 多文件 → `Files`；其余普通文本 → `Doc`。
pub(crate) fn glyph_kind_for_entry(entry: &Entry) -> GlyphKind {
    if entry.is_image() {
        return GlyphKind::Image;
    }
    let tags: Vec<&str> = entry.tags.iter().map(|t| t.as_str()).collect();
    let has = |t: &str| tags.iter().any(|x| *x == t);
    let app_lower = entry.app.to_ascii_lowercase();
    let in_app = |k: &str| app_lower.contains(&k.to_ascii_lowercase());
    let text = entry.text.trim();

    // 2. 敏感 / 已遮罩：sensitive 记录、掩码星号、或敏感标签
    if !entry.sensitive.is_empty()
        || has("敏感")
        || has("已遮罩")
        || has("遮罩")
        || text.contains('*')
    {
        return GlyphKind::Shield;
    }
    // 3. 验证码 / 短信验证
    if has("验证码") || text.contains("验证码") {
        return GlyphKind::Chat;
    }
    // 4. 链接
    if has("链接") || has("已净化") || text.starts_with("https://") || text.starts_with("http://")
    {
        return GlyphKind::Link;
    }
    // 5. 代码 / 命令
    if has("代码") || code_like(text) {
        return GlyphKind::Code;
    }
    // 6. 备忘录 / 便签 / 待办
    if in_app("备忘录")
        || in_app("便签")
        || in_app("待办")
        || in_app("notes")
        || in_app("todo")
        || has("备忘录")
        || has("便签")
        || has("待办")
    {
        return GlyphKind::Memo;
    }
    // 7. 文件 / 多文件
    if entry.is_file() || has("文件") {
        return GlyphKind::Files;
    }
    // 8. 普通文本
    GlyphKind::Doc
}

/// 文本类条目的类型图标：文档 / 链接 / 代码 / 验证码 / 消息气泡 / 备忘录
#[allow(dead_code)]
pub unsafe fn draw_kind_glyph(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    r: RECT,
    app: &App,
    entry: &Entry,
) {
    draw_kind_glyph_sel(hdc, r, app, entry, false);
}

/// 选中行版本：图标底换淡蓝、图标染强调蓝（v0.12）。
pub unsafe fn draw_kind_glyph_sel(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    r: RECT,
    app: &App,
    entry: &Entry,
    selected: bool,
) {
    let pal = crate::visual::Palette::of(app.theme.dark);
    let s = app.scale;
    let g = crate::visual::Gfx::new(hdc);
    let g = g.as_ref();

    let tile = if selected { pal.icon_tile_sel } else { pal.icon_tile };
    let fg = if selected { pal.accent } else { pal.icon_fg };
    if let Some(g) = g {
        g.fill_round(
            r.left as f32,
            r.top as f32,
            (r.right - r.left) as f32,
            (r.bottom - r.top) as f32,
            px(9.0, s) as f32,
            tile,
        );
    }

    let cx = (r.left + r.right) as f32 / 2.0;
    let cy = (r.top + r.bottom) as f32 / 2.0;
    let stroke = px(1.8, s).max(1) as f32;
    let kind = glyph_kind_for_entry(entry);

    if let Some(g) = g {
        match kind {
            GlyphKind::Shield => {
                // 圆润盾形 + 内部小勾
                let w = px(13.0, s) as f32;
                let h = px(15.0, s) as f32;
                let l = cx - w / 2.0;
                let t = cy - h / 2.0;
                g.polyline(
                    &[
                        (cx, t),
                        (l + w, t + h * 0.2),
                        (l + w, cy + 2.0),
                        (cx, t + h),
                        (l, cy + 2.0),
                        (l, t + h * 0.2),
                        (cx, t),
                    ],
                    stroke,
                    fg,
                    true,
                );
                g.line(cx - 3.0, cy + 0.5, cx - 1.0, cy + 3.0, stroke, fg);
                g.line(cx - 1.0, cy + 3.0, cx + 4.0, cy - 3.0, stroke, fg);
            }
            GlyphKind::Chat => {
                // 圆角对话气泡 + 左下小尾巴 + 内部一横
                let w = px(15.0, s) as f32;
                let h = px(12.0, s) as f32;
                let l = cx - w / 2.0;
                let t = cy - h / 2.0 - px(1.0, s) as f32;
                g.polyline(
                    &[
                        (l, t + 3.0),
                        (l, t + h - 2.0),
                        (l + 3.0, t + h - 2.0),
                        (l + 4.5, t + h + 2.0),
                        (l + 6.0, t + h - 2.0),
                        (l + w, t + h - 2.0),
                        (l + w, t + 3.0),
                        (l + w, t + 1.0),
                        (l + w - 2.0, t),
                        (l + 2.0, t),
                        (l, t + 1.0),
                        (l, t + 3.0),
                    ],
                    stroke,
                    fg,
                    false,
                );
                g.line(l + 3.5, cy - 2.0, l + w - 3.5, cy - 2.0, stroke, fg);
                g.line(l + 3.5, cy + 2.0, l + w - 6.5, cy + 2.0, stroke, fg);
            }
            GlyphKind::Link => {
                // 链条：两枚同向 45° 倾斜、沿对角线相扣的椭圆链环（不是左右张开的"蝴蝶结"）
                let rx = px(4.3, s) as f32;
                let ry = px(2.6, s) as f32;
                let d = px(2.9, s) as f32 * std::f32::consts::FRAC_1_SQRT_2;
                let ang = -std::f32::consts::FRAC_PI_4;
                stroke_ellipse_rot(g, cx - d, cy + d, rx, ry, ang, stroke, fg);
                stroke_ellipse_rot(g, cx + d, cy - d, rx, ry, ang, stroke, fg);
            }
            GlyphKind::Code => {
                // < > 尖括号：细窄圆角折线 + 中间留足 6 逻辑像素空隙（避免糊成菱形）
                let a = px(4.6, s) as f32;
                let b = px(3.2, s) as f32;
                let gx = px(3.0, s) as f32;
                g.polyline(
                    &[(cx - gx, cy - a), (cx - gx - b, cy), (cx - gx, cy + a)],
                    stroke,
                    fg,
                    false,
                );
                g.polyline(
                    &[(cx + gx, cy - a), (cx + gx + b, cy), (cx + gx, cy + a)],
                    stroke,
                    fg,
                    false,
                );
            }
            GlyphKind::Memo => {
                // 小记事本：圆角本子 + 顶部两枚装订短线 + 三行横线（比文档方正饱满）
                let w = px(12.6, s) as f32;
                let h = px(15.2, s) as f32;
                let l = cx - w / 2.0;
                let t = cy - h / 2.0 + px(0.9, s) as f32;
                g.stroke_round(l, t, w, h, px(2.4, s) as f32, stroke, fg);
                // 顶部两枚装订短线（冒出本子上沿）
                g.line(l + px(3.6, s) as f32, t - px(1.9, s) as f32, l + px(3.6, s) as f32, t + px(1.3, s) as f32, stroke, fg);
                g.line(l + w - px(3.6, s) as f32, t - px(1.9, s) as f32, l + w - px(3.6, s) as f32, t + px(1.3, s) as f32, stroke, fg);
                g.line(l + px(3.2, s) as f32, t + h * 0.47, l + w - px(3.2, s) as f32, t + h * 0.47, stroke, fg);
                g.line(l + px(3.2, s) as f32, t + h * 0.69, l + w - px(3.2, s) as f32, t + h * 0.69, stroke, fg);
                g.line(l + px(3.2, s) as f32, t + h * 0.87, l + w - px(5.8, s) as f32, t + h * 0.87, stroke, fg);
            }
            GlyphKind::Files => {
                // 前后两张错位叠放的圆角纸张：后层左上，前层右下并压住后层（用砖底色遮出干净层次）
                let w = px(12.4, s) as f32;
                let h = px(15.2, s) as f32;
                let off = px(2.0, s) as f32;
                let rad = px(2.4, s) as f32;
                let bl = cx - w / 2.0 - off + px(0.6, s) as f32;
                let bt = cy - h / 2.0 - off + px(0.6, s) as f32;
                g.stroke_round(bl, bt, w, h, rad, stroke, fg);
                let fl = cx - w / 2.0 + off - px(0.6, s) as f32;
                let ft = cy - h / 2.0 + off - px(0.6, s) as f32;
                g.fill_round(fl, ft, w, h, rad, tile);
                g.stroke_round(fl, ft, w, h, rad, stroke, fg);
                g.line(fl + px(2.8, s) as f32, ft + h * 0.40, fl + w - px(2.8, s) as f32, ft + h * 0.40, stroke, fg);
                g.line(fl + px(2.8, s) as f32, ft + h * 0.64, fl + w - px(4.8, s) as f32, ft + h * 0.64, stroke, fg);
            }
            GlyphKind::Image => {
                // 图片占位：圆角相框 + 山形
                let w = px(16.0, s) as f32;
                let h = px(12.0, s) as f32;
                let l = cx - w / 2.0;
                let t = cy - h / 2.0;
                g.polyline(
                    &[
                        (l, t),
                        (l + w, t),
                        (l + w, t + h),
                        (l, t + h),
                        (l, t),
                    ],
                    stroke,
                    fg,
                    false,
                );
                g.polyline(
                    &[
                        (l + 2.0, t + h - 2.0),
                        (l + 6.0, t + 4.0),
                        (l + 9.0, t + h - 2.0),
                    ],
                    stroke,
                    fg,
                    false,
                );
            }
            GlyphKind::Doc => {
                // 文档：右上角折角的一页（圆角外轮廓 + 折角小三角闭合）+ 两行短线
                let w = px(12.6, s) as f32;
                let h = px(15.8, s) as f32;
                let l = cx - w / 2.0;
                let t = cy - h / 2.0;
                let cut = px(4.4, s) as f32;
                let rr = px(1.8, s) as f32;
                g.polyline(
                    &[
                        (l + rr, t),
                        (l + w - cut, t),
                        (l + w, t + cut),
                        (l + w, t + h - rr),
                        (l + w - rr, t + h),
                        (l + rr, t + h),
                        (l, t + h - rr),
                        (l, t + rr),
                    ],
                    stroke,
                    fg,
                    true,
                );
                // 折角：从折点向下的竖边 + 向右的横边（闭合出小三角）
                g.polyline(
                    &[(l + w - cut, t), (l + w - cut, t + cut), (l + w, t + cut)],
                    stroke,
                    fg,
                    false,
                );
                // 两行正文短线
                g.line(l + px(2.8, s) as f32, t + h * 0.58, l + w - px(2.8, s) as f32, t + h * 0.58, stroke, fg);
                g.line(l + px(2.8, s) as f32, t + h * 0.79, l + w - px(4.6, s) as f32, t + h * 0.79, stroke, fg);
            }
        }
    }
}

/// 行内操作按钮图标：0 置顶 / 1 预览 / 2 仅复制 / 3 删除
/// 统一 1.75~1.9 逻辑像素圆头圆角线段风格（与顶部工具栏、kind 图标同一套）。
pub unsafe fn draw_action_icon(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    r: RECT,
    a: usize,
    color: COLORREF,
    scale: f32,
) {
    let cx = (r.left + r.right) as f32 / 2.0;
    let cy = (r.top + r.bottom) as f32 / 2.0;
    let s = scale;
    let ar = 0xFF00_0000
        | (((color.0 & 0xFF) << 16) as u32)
        | ((((color.0 >> 8) & 0xFF) << 8) as u32)
        | ((color.0 >> 16) & 0xFF);
    let stroke = px(1.8, s).max(1) as f32;

    let g = crate::visual::Gfx::new(hdc);
    if let Some(g) = g.as_ref() {
        match a {
            0 => {
                // 推图钉：斜 45° 经典图钉（与顶部固定按钮同款）
                draw_pin_glyph(g, cx, cy, s, stroke, ar);
            }
            1 => {
                // 眼睛：杏仁轮廓 + 瞳孔
                let w = px(6.5, s) as f32;
                let h = px(4.4, s) as f32;
                g.polyline(
                    &[
                        (cx - w, cy),
                        (cx - w * 0.5, cy - h),
                        (cx + w * 0.5, cy - h),
                        (cx + w, cy),
                        (cx + w * 0.5, cy + h),
                        (cx - w * 0.5, cy + h),
                    ],
                    stroke,
                    ar,
                    true,
                );
                g.fill_circle(cx, cy, px(1.8, s) as f32, ar);
            }
            2 => {
                // 复制：两个重叠圆角矩形
                let d = px(5.0, s) as f32;
                let off = px(2.0, s) as f32;
                g.polyline(
                    &[
                        (cx - d - off, cy - d - off),
                        (cx + d - off, cy - d - off),
                        (cx + d - off, cy + d - off),
                        (cx - d - off, cy + d - off),
                    ],
                    stroke,
                    ar,
                    true,
                );
                g.polyline(
                    &[
                        (cx - d + off, cy - d + off),
                        (cx + d + off, cy - d + off),
                        (cx + d + off, cy + d + off),
                        (cx - d + off, cy + d + off),
                    ],
                    stroke,
                    ar,
                    true,
                );
            }
            _ => {
                // 垃圾桶：盖 + 提手 + 桶身 + 竖线
                let w = px(5.0, s) as f32;
                let top = cy - px(4.0, s) as f32;
                let bot = cy + px(6.0, s) as f32;
                g.line(cx - w - off1(s), top, cx + w + off1(s), top, stroke, ar);
                g.line(cx - px(2.0, s) as f32, top - px(2.0, s) as f32, cx + px(2.0, s) as f32, top - px(2.0, s) as f32, stroke, ar);
                g.polyline(
                    &[
                        (cx - w, top),
                        (cx - w + off1(s), bot),
                        (cx + w - off1(s), bot),
                        (cx + w, top),
                    ],
                    stroke,
                    ar,
                    false,
                );
                g.line(cx, top + px(2.0, s) as f32, cx, bot - px(1.0, s) as f32, stroke, ar);
            }
        }
        return;
    }

    // GDI 兜底（GDI+ 不可用时）
    let pen = CreatePen(PS_SOLID, px(1.5, s).max(1), color);
    let old_p = SelectObject(hdc, HGDIOBJ(pen.0));
    let old_b = SelectObject(hdc, GetStockObject(NULL_BRUSH));
    match a {
        1 => {
            let w = px(7.0, s);
            let h = px(4.0, s);
            let _ = windows::Win32::Graphics::Gdi::Ellipse(hdc, cx as i32 - w, cy as i32 - h, cx as i32 + w, cy as i32 + h);
            let pr = px(2.0, s);
            let _ = windows::Win32::Graphics::Gdi::Ellipse(hdc, cx as i32 - pr, cy as i32 - pr, cx as i32 + pr, cy as i32 + pr);
        }
        _ => {
            let w = px(5.0, s);
            let top = cy as i32 - px(4.0, s);
            let bot = cy as i32 + px(6.0, s);
            line(hdc, cx as i32 - w - px(1.0, s), top, cx as i32 + w + px(1.0, s), top);
            line(hdc, cx as i32 - px(2.0, s), top - px(2.0, s), cx as i32 + px(2.0, s), top - px(2.0, s));
            line(hdc, cx as i32 - w, top, cx as i32 - w + px(1.0, s), bot);
            line(hdc, cx as i32 + w, top, cx as i32 + w - px(1.0, s), bot);
            line(hdc, cx as i32 - w + px(1.0, s), bot, cx as i32 + w - px(1.0, s), bot);
            line(hdc, cx as i32, top + px(2.0, s), cx as i32, bot - px(1.0, s));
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

#[allow(dead_code)]
fn file_ext_raw(entry: &Entry) -> String {
    entry
        .paths
        .first()
        .map(|p| path_ext_raw(p))
        .unwrap_or_default()
}

/// 文件类型块里的短标签：扩展名最多 4 个字符，无扩展名回退为「文件」。
#[allow(dead_code)]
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

/// 占位文字绘制（beta.2 起 main.rs 的 edit_proc 在原生 WM_PAINT 后自行叠绘，本函数保留为兼容工具）。
#[allow(dead_code)]
pub unsafe fn paint_edit_placeholder(
    app: &App,
    hdc: windows::Win32::Graphics::Gdi::HDC,
    mut r: RECT,
) {
    let pal = crate::visual::Palette::of(app.theme.dark);
    let brush = CreateSolidBrush(crate::visual::colorref(crate::visual::over(
        pal.window_bg,
        pal.field_bg,
    )));
    FillRect(hdc, &r, brush);
    let _ = DeleteObject(HGDIOBJ(brush.0));
    let mut w: Vec<u16> = "搜索内容、拼音首字母、来源或标签".encode_utf16().collect();
    let old = SelectObject(hdc, HGDIOBJ(app.fonts.body.0));
    SetTextColor(hdc, crate::visual::colorref(pal.text_tertiary));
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
    let pal = crate::visual::Palette::of(theme.dark);
    let sc = app.scale;
    app.rich_pill_rects.borrow_mut().clear();

    let now = now_ms();
    let panel_a = if app.anim.has(crate::anim::K_PANEL) {
        app.anim.get(crate::anim::K_PANEL)
    } else {
        1.0
    };
    let dy = app.anim.get(crate::anim::K_PANEL_DY);

    // 外壳：先打底色兜底；P0 优先用 glass 模块烘焙好的整幅真毛玻璃（按窗口外壳圆角做 GDI+ 抗锯齿裁剪），
    // 返回 false（无缓存 / 远程桌面 / 系统关闭透明 / 抓屏失败）时退回竖向渐变兜底。
    // v0.12.0-beta.4：外壳圆角半径统一用 `px(26, scale)`，与 SetWindowRgn 的 CreateRoundRectRgn 完全一致，
    // 玻璃、外壳装饰、描边全部落在同一条圆角边上，四角不再露出"方角玻璃 / 双层圆角月牙"。
    let bg = RECT {
        left: 0,
        top: 0,
        right: w,
        bottom: h,
    };
    fill_rect(hdc, bg, theme.bg);
    let shell_r = px(26.0, sc).max(1) as f32;
    // 玻璃先画（GDI+ 裁剪），再创建常驻的 Gfx，避免同一 HDC 上同时存在两个 GDI+ Graphics
    let glass_ok = unsafe { crate::glass::paint_full_round(app.hwnd, hdc, w, h, shell_r) };
    let g = crate::visual::Gfx::new(hdc);
    let g = g.as_ref();
    if let Some(g) = g {
        if !glass_ok {
            g.fill_round_grad_v(
                0.0,
                0.0,
                w as f32,
                h as f32,
                shell_r,
                pal.shell_top,
                pal.shell_bottom,
            );
        }
        // 外壳装饰（高光 / 白晕 / 折射横线 / 描边）统一裁剪在同一条圆角路径内
        g.clip_round(0.0, 0.0, w as f32, h as f32, shell_r);
        // 顶部 1px 内高光
        g.fill_rect(0.0, 0.0, w as f32, 1.0, pal.shell_highlight);
        // 顶部极淡白晕（真玻璃 0.10~0.14；深色主题玻璃更深更透，alpha 再降一档）
        let glow_a = if theme.dark { 0.10 } else { 0.13 };
        g.glow_ellipse(
            w as f32 * 0.5,
            -h as f32 * 0.1,
            w as f32 * 0.55,
            h as f32 * 0.35,
            pal.shell_highlight,
            glow_a,
        );
        // 内侧折射边：顶部亮、底部暗（极淡 hairline，增强玻璃厚度感）
        let inner = px(2.0, sc) as f32;
        let bright = crate::visual::fade(crate::visual::rgb(255, 255, 255), if theme.dark { 0.10 } else { 0.20 });
        let dark_edge = crate::visual::fade(crate::visual::rgb(0, 0, 0), if theme.dark { 0.16 } else { 0.08 });
        g.line(inner, inner, w as f32 - inner, inner, 1.0, bright);
        g.line(inner, h as f32 - inner, w as f32 - inner, h as f32 - inner, 1.0, dark_edge);
        // 1px 外壳描边：内缩 0.75px 画，整条线（含抗锯齿边）完整落在窗口区域内，不被 HRGN 切掉一半
        g.stroke_round(
            SHELL_STROKE_INSET,
            SHELL_STROKE_INSET,
            w as f32 - SHELL_STROKE_INSET * 2.0,
            h as f32 - SHELL_STROKE_INSET * 2.0,
            (shell_r - SHELL_STROKE_INSET).max(0.0),
            1.0,
            pal.shell_border,
        );
        g.reset_clip();
    }

    // 内层内容面：圆角 18，装列表（空态时同样承载）
    let content_top = (px(LIST_TOP - 2.0, sc) as f32 + dy).round() as i32;
    let content_bottom = h - px(if is_narrow_panel(app) { FOOTER_H } else { FOOTER_H - 6.0 }, sc);
    let content_rect = RECT {
        left: px(PAD, sc),
        top: content_top,
        right: w - px(PAD, sc),
        bottom: content_bottom,
    };
    if let Some(g) = g {
        // 内层内容面：圆角 18，装列表（空态时同样承载）；底色高不透明度，边框与顶部高光分层
        g.fill_round(
            content_rect.left as f32,
            content_rect.top as f32,
            (content_rect.right - content_rect.left) as f32,
            (content_rect.bottom - content_rect.top) as f32,
            px(18.0, sc) as f32,
            crate::visual::fade(pal.content_bg, panel_a),
        );
        g.stroke_round(
            content_rect.left as f32,
            content_rect.top as f32,
            (content_rect.right - content_rect.left) as f32,
            (content_rect.bottom - content_rect.top) as f32,
            px(18.0, sc) as f32,
            1.0,
            pal.content_border,
        );
        g.fill_rect(
            content_rect.left as f32 + px(2.0, sc) as f32,
            content_rect.top as f32,
            (content_rect.right - content_rect.left) as f32 - px(4.0, sc) as f32,
            1.0,
            crate::visual::fade(pal.shell_highlight, 0.5),
        );
    }

    // 顶部工具栏（v0.11.1）：与搜索框同排、贴右对齐；关键操作不再放底栏
    {
        let wm = app.config.window_mode;
        let ha = app.hover_action;
        if wm == 0 {
            let db = density_btn_rect(w, h, sc);
            let cb = cols_btn_rect(w, h, sc);
            let eb = ext_btn_rect(w, h, sc);
            let sb = settings_btn_rect(w, h, sc, false);
            draw_toolbar_button(hdc, app, db, 4, ha == Some((usize::MAX, 4)), app.config.panel_density != 0);
            draw_toolbar_button(hdc, app, cb, 2, ha == Some((usize::MAX, 2)), cols_mode(app.config.panel_cols) != 1);
            draw_toolbar_button(hdc, app, eb, 1, ha == Some((usize::MAX, 1)), app.config.panel_ext);
            draw_toolbar_button(hdc, app, sb, 0, ha == Some((usize::MAX, 0)), false);
        } else {
            let right_sidebar = wm == 2;
            let db = sidebar_density_btn_rect(w, h, sc, right_sidebar);
            let pb = pin_btn_rect(w, h, sc, right_sidebar);
            let sb = settings_btn_rect(w, h, sc, right_sidebar);
            draw_toolbar_button(hdc, app, db, 4, ha == Some((usize::MAX, 4)), app.config.panel_density != 0);
            draw_toolbar_button(hdc, app, pb, 3, ha == Some((usize::MAX, 3)), app.sidebar_pinned);
            draw_toolbar_button(hdc, app, sb, 0, ha == Some((usize::MAX, 0)), false);
        }
    }

    // 搜索胶囊：完整胶囊（圆角 = 高度/2），浅灰细描边；仅聚焦时画极淡蓝色外环
    let sr = search_rect(w, app.config.window_mode, sc);
    let sr_in = RECT {
        left: sr.left,
        top: sr.top,
        right: sr.right,
        bottom: sr.bottom,
    };
    let sr_h = (sr_in.bottom - sr_in.top) as f32;
    let sr_r = sr_h / 2.0;
    let focused = unsafe { GetFocus() } == app.edit;
    if let Some(g) = g {
        g.fill_round(
            sr_in.left as f32,
            sr_in.top as f32,
            (sr_in.right - sr_in.left) as f32,
            sr_h,
            sr_r,
            pal.field_bg,
        );
        g.stroke_round(
            sr_in.left as f32,
            sr_in.top as f32,
            (sr_in.right - sr_in.left) as f32,
            sr_h,
            sr_r,
            1.0,
            pal.field_border,
        );
        if focused {
            g.stroke_round(
                sr_in.left as f32 - 1.0,
                sr_in.top as f32 - 1.0,
                (sr_in.right - sr_in.left) as f32 + 2.0,
                sr_h + 2.0,
                sr_r + 1.0,
                px(1.25, sc) as f32,
                pal.focus_ring,
            );
        }
    } else {
        fill_round(hdc, sr_in, px(sr_r, sc), theme.field);
        stroke_round(hdc, sr_in, px(sr_r, sc), theme.field_border, 1);
    }

    // 放大镜
    let cx = px(PAD + 21.0, sc);
    let cy = px(SEARCH_TOP + SEARCH_H / 2.0, sc);
    let r_circle = px(5.5, sc) as f32;
    let mstroke = px(1.8, sc).max(1) as f32;
    if let Some(g) = g {
        g.stroke_circle(cx as f32, cy as f32, r_circle, mstroke, pal.text_secondary);
        g.line(
            cx as f32 + r_circle * 0.7,
            cy as f32 + r_circle * 0.7,
            cx as f32 + px(8.0, sc) as f32,
            cy as f32 + px(8.0, sc) as f32,
            mstroke,
            pal.text_secondary,
        );
    } else {
        let pen = CreatePen(PS_SOLID, px(1.6, sc).max(1), theme.secondary);
        let old_p = SelectObject(hdc, HGDIOBJ(pen.0));
        let old_b = SelectObject(hdc, GetStockObject(NULL_BRUSH));
        let _ = windows::Win32::Graphics::Gdi::Ellipse(
            hdc,
            cx - px(5.5, sc),
            cy - px(5.5, sc),
            cx + px(5.5, sc),
            cy + px(5.5, sc),
        );
        let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, cx + px(8.0, sc), cy + px(8.0, sc));
        SelectObject(hdc, old_p);
        SelectObject(hdc, old_b);
        let _ = DeleteObject(HGDIOBJ(pen.0));
    }

    // 清除按钮
    if !app.query.is_empty() {
        let (ccx, ccy) = clear_center(w, app.config.window_mode, sc);
        let arm = px(4.0, sc) as f32;
        if let Some(g) = g {
            g.line(ccx as f32 - arm, ccy as f32 - arm, ccx as f32 + arm, ccy as f32 + arm, mstroke, pal.text_secondary);
            g.line(ccx as f32 + arm, ccy as f32 - arm, ccx as f32 - arm, ccy as f32 + arm, mstroke, pal.text_secondary);
        } else {
            let pen = CreatePen(PS_SOLID, px(1.6, sc).max(1), theme.secondary);
            let old_p = SelectObject(hdc, HGDIOBJ(pen.0));
            let _ = windows::Win32::Graphics::Gdi::MoveToEx(hdc, ccx - px(4.0, sc), ccy - px(4.0, sc), None);
            let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, ccx + px(4.0, sc), ccy + px(4.0, sc));
            let _ = windows::Win32::Graphics::Gdi::MoveToEx(hdc, ccx + px(4.0, sc), ccy - px(4.0, sc), None);
            let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, ccx - px(4.0, sc), ccy + px(4.0, sc));
            SelectObject(hdc, old_p);
            let _ = DeleteObject(HGDIOBJ(pen.0));
        }
    }

    // 筛选分段（iOS 分段控件）：灰轨道 + 浮起白滑块，位置由 K_SLIDER 弹簧驱动
    {
        let fr = filter_rect(w, sc);
        let n = FILTERS.len();
        if let Some(g) = g {
            g.fill_round(
                fr.left as f32,
                fr.top as f32,
                (fr.right - fr.left) as f32,
                (fr.bottom - fr.top) as f32,
                px(17.0, sc) as f32,
                pal.track,
            );
        } else {
            fill_round(hdc, fr, px(17.0, sc), theme.segment_track);
        }

        let slider_idx = if app.anim.has(crate::anim::K_SLIDER) {
            app.anim.get(crate::anim::K_SLIDER)
        } else {
            app.filter as f32
        };
        let total_w = (fr.right - fr.left) as f32;
        let seg_w = total_w / n as f32;
        let inset = px(2.0, sc) as f32;
        let press = app.anim.get(crate::anim::K_PRESS);
        let seg_pressed = app.press_ui.map_or(false, |(k, idx)| k == 1 && (idx as usize) < n);
        let thumb_w = seg_w - inset * 2.0;
        let thumb_x = fr.left as f32 + inset + slider_idx * seg_w;
        let thumb_h = (fr.bottom - fr.top) as f32 - inset * 2.0;
        let thumb_y = fr.top as f32 + inset;
        let thumb_r = thumb_h / 2.0;
        if let Some(g) = g {
            let thumb_color = if seg_pressed {
                crate::visual::mix(pal.thumb, pal.hover, press)
            } else {
                pal.thumb
            };
            g.fill_round(
                thumb_x,
                thumb_y,
                thumb_w,
                thumb_h,
                thumb_r,
                thumb_color,
            );
            // 滑块浮在灰轨道上：1px 极淡 hairline 描边替代原投影，不发光
            g.stroke_round(
                thumb_x,
                thumb_y,
                thumb_w,
                thumb_h,
                thumb_r,
                1.0,
                pal.hairline,
            );
        }

        for (i, label) in FILTERS.iter().enumerate() {
            let seg = filter_seg_rect(w, sc, i);
            let active = app.filter == i;
            let color = if active {
                crate::visual::colorref(pal.text)
            } else {
                crate::visual::colorref(pal.text_secondary)
            };
            let font = if active { &app.fonts.semibold } else { &app.fonts.meta };
            draw_text(
                hdc,
                label,
                seg,
                font,
                color,
                DT_CENTER | DT_VCENTER,
            );
        }
    }

    // 列表 / 空状态
    if app.filtered.is_empty() {
        let area_top = px(LIST_TOP, sc);
        let area_bottom = h - px(FOOTER_H, sc);
        let block_h = px(50.0, sc);
        let block_top = area_top + ((area_bottom - area_top - block_h) / 2).max(px(8.0, sc));
        let (title, sub) = if !app.query.trim().is_empty() {
            (
                "没有找到内容",
                "试试调整关键词或筛选条件",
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

        // 居中细线图标：放大镜/空盒
        let icon_size = px(40.0, sc);
        let icon_cx = w / 2;
        let icon_top = block_top - px(56.0, sc);
        let icon_rect = RECT {
            left: icon_cx - icon_size / 2,
            top: icon_top,
            right: icon_cx + icon_size / 2,
            bottom: icon_top + icon_size,
        };
        if let Some(g) = g {
            g.fill_round(
                icon_rect.left as f32,
                icon_rect.top as f32,
                icon_size as f32,
                icon_size as f32,
                px(12.0, sc) as f32,
                pal.icon_tile,
            );
            let icx = icon_cx as f32;
            let icy = (icon_rect.top + icon_rect.bottom) as f32 / 2.0;
            let rr = px(8.0, sc) as f32;
            let stroke = px(1.8, sc).max(1) as f32;
            g.stroke_circle(icx, icy, rr, stroke, pal.text_secondary);
            g.line(icx + rr * 0.7, icy + rr * 0.7, icx + px(11.0, sc) as f32, icy + px(11.0, sc) as f32, stroke, pal.text_secondary);
        }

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
            crate::visual::colorref(pal.text),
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
            crate::visual::colorref(pal.text_secondary),
            DT_CENTER | DT_VCENTER,
        );

        // 「清除筛选」胶囊按钮：仅当搜索词非空或筛选非「全部」时显示
        let can_clear = !app.query.trim().is_empty() || app.filter != 0;
        if can_clear {
            let cr = empty_clear_rect(w, h, sc);
            if let Some(g) = g {
                g.fill_round(
                    cr.left as f32,
                    cr.top as f32,
                    (cr.right - cr.left) as f32,
                    (cr.bottom - cr.top) as f32,
                    px(16.0, sc) as f32,
                    pal.selected_soft,
                );
            } else {
                fill_round(hdc, cr, px(16.0, sc), theme.pill_bg);
            }
            draw_text(
                hdc,
                "清除筛选",
                cr,
                &app.fonts.small,
                crate::visual::colorref(pal.accent),
                DT_CENTER | DT_VCENTER,
            );
        }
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
            let pressed_row = app.press_ui.map_or(false, |(k, idx)| k == 0 && idx == fi as i32);

            // 窄版式：视觉矩形左右各内缩 8 逻辑像素（命中区域仍按整行 cell_rect，见 cell_at）
            let narrow = is_narrow_panel(app);
            let vis_inset = if narrow { px(8.0, sc) } else { 0 };
            let vis_rect = RECT {
                left: rect.left + vis_inset,
                top: rect.top,
                right: rect.right - vis_inset,
                bottom: rect.bottom,
            };

            // 多列 / 扩展视图：卡片自身带浅色面（圆角 14）+ 1px hairline 描边 + 顶部内亮边；单栏列表不画独立卡片盒子
            let card_surface = cols > 1 || app.config.panel_ext;
            if card_surface {
                if let Some(g) = g {
                    g.fill_round(
                        vis_rect.left as f32,
                        vis_rect.top as f32,
                        (vis_rect.right - vis_rect.left) as f32,
                        (vis_rect.bottom - vis_rect.top) as f32,
                        px(14.0, sc) as f32,
                        pal.field_bg,
                    );
                    // 白色卡片落在浅灰内容面上：1px 极淡 hairline 描边替代原投影
                    g.stroke_round(
                        vis_rect.left as f32,
                        vis_rect.top as f32,
                        (vis_rect.right - vis_rect.left) as f32,
                        (vis_rect.bottom - vis_rect.top) as f32,
                        px(14.0, sc) as f32,
                        1.0,
                        pal.hairline,
                    );
                    g.fill_rect(
                        vis_rect.left as f32 + px(2.0, sc) as f32,
                        vis_rect.top as f32,
                        (vis_rect.right - vis_rect.left) as f32 - px(4.0, sc) as f32,
                        1.0,
                        crate::visual::fade(pal.shell_highlight, 0.4),
                    );
                } else {
                    fill_round(hdc, vis_rect, px(14.0, sc), crate::visual::colorref(pal.field_bg));
                }
            }

            // 悬停：极淡中性灰圆角 12（不改变选中态）
            if hovered && !selected {
                if let Some(g) = g {
                    g.fill_round(
                        vis_rect.left as f32,
                        vis_rect.top as f32,
                        (vis_rect.right - vis_rect.left) as f32,
                        (vis_rect.bottom - vis_rect.top) as f32,
                        px(12.0, sc) as f32,
                        pal.hover,
                    );
                } else {
                    fill_round(hdc, vis_rect, px(12.0, sc), theme.hover);
                }
            }

            // 选中行：圆角 12 浅蓝底 + 顶部内亮边（无左侧竖条、无投影）；位置/高度/透明度走选中动画
            if selected {
                let sel_a = if app.anim.has(crate::anim::K_SEL_A) {
                    app.anim.get(crate::anim::K_SEL_A)
                } else {
                    1.0
                };
                let sel_rect = if app.anim.has(crate::anim::K_SEL_Y) && app.anim.has(crate::anim::K_SEL_H) {
                    let sy = app.anim.get(crate::anim::K_SEL_Y) as i32;
                    let sh = app.anim.get(crate::anim::K_SEL_H) as i32;
                    RECT {
                        left: rect.left + vis_inset,
                        top: sy,
                        right: rect.right - vis_inset,
                        bottom: sy + sh,
                    }
                } else {
                    vis_rect
                };
                if sel_a > 0.01 {
                    let base = if pressed_row {
                        let press = app.anim.get(crate::anim::K_PRESS);
                        crate::visual::mix(pal.row_selected, pal.row_pressed, press)
                    } else {
                        pal.row_selected
                    };
                    if let Some(g) = g {
                        g.fill_round(
                            sel_rect.left as f32,
                            sel_rect.top as f32,
                            (sel_rect.right - sel_rect.left) as f32,
                            (sel_rect.bottom - sel_rect.top) as f32,
                            px(12.0, sc) as f32,
                            crate::visual::fade(base, sel_a),
                        );
                        g.fill_rect(
                            sel_rect.left as f32 + px(2.0, sc) as f32,
                            sel_rect.top as f32,
                            (sel_rect.right - sel_rect.left) as f32 - px(4.0, sc) as f32,
                            1.0,
                            crate::visual::fade(pal.shell_highlight, 0.45),
                        );
                    } else {
                        fill_round(hdc, sel_rect, px(12.0, sc), theme.card_selected_bg);
                    }
                }
            } else if pressed_row {
                if let Some(g) = g {
                    let press = app.anim.get(crate::anim::K_PRESS);
                    g.fill_round(
                        vis_rect.left as f32,
                        vis_rect.top as f32,
                        (vis_rect.right - vis_rect.left) as f32,
                        (vis_rect.bottom - vis_rect.top) as f32,
                        px(12.0, sc) as f32,
                        crate::visual::mix(pal.hover, pal.row_pressed, press),
                    );
                }
            }
            let text_primary = if selected {
                crate::visual::colorref(pal.text)
            } else {
                crate::visual::colorref(pal.text)
            };
            let text_secondary = crate::visual::colorref(pal.text_secondary);

            let sensitive_active = !entry.sensitive.is_empty()
                && app.config.mask_sensitive
                && !app.revealed.contains(&entry.id);
            let shown: Cow<str> = if sensitive_active {
                Cow::Owned(cached_mask(app, entry))
            } else {
                Cow::Borrowed(entry.text.as_str())
            };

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

            // meta：图片优先分辨率与体积，其余为来源 · 时间 · 字数/文件数；
            // 窄版式优先保留「来源 · 时间」，省略字数/文件数段，避免只剩一个数字加省略号
            let mut meta_parts: Vec<String> = Vec::new();
            if entry.is_image() {
                meta_parts.push(format!("{} × {}", entry.width, entry.height));
                if !narrow {
                    meta_parts.push(format_size(entry.bytes));
                }
            }
            if !entry.app.is_empty() {
                meta_parts.push(entry.app.clone());
            }
            meta_parts.push(format_time(entry.created_at, now));
            if !narrow {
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
            }
            let meta = meta_parts.join(" · ");

            // 状态胶囊：置顶 / 敏感·已遮罩 / 队列 / 富文本格式
            let mut pills: Vec<(String, crate::visual::Argb, crate::visual::Argb)> = Vec::new();
            let blue_bg = pal.blue_soft;
            let blue_fg = pal.blue_text;
            let org_bg = pal.orange_soft;
            let org_fg = pal.orange;
            if entry.pinned {
                pills.push(("置顶".into(), blue_bg, blue_fg));
            }
            if !entry.sensitive.is_empty() {
                pills.push((
                    if sensitive_active { "已遮罩" } else { "敏感" }.into(),
                    org_bg,
                    org_fg,
                ));
            }
            if let Some(qpos) = app.queue.iter().position(|q| q.id == entry.id) {
                pills.push((format!("队列{}", qpos + 1), blue_bg, blue_fg));
            }
            let rich_pill_idx = if entry.has_rich() {
                pills.push((
                    if entry.rich_plain { "纯文本" } else { "原格式" }.into(),
                    blue_bg,
                    blue_fg,
                ));
                Some(pills.len() - 1)
            } else {
                None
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
                left: rect.left + vis_inset + px(icon_left, sc),
                top: rect.top + px(icon_top, sc),
                right: rect.left + vis_inset + px(icon_left + icon_box, sc),
                bottom: rect.top + px(icon_top + icon_box, sc),
            };
            if entry.is_image() {
                draw_thumbnail(hdc, app, entry, icon);
                stroke_round(hdc, icon, px(10.0, sc), theme.separator, 1);
            } else if entry.is_file() {
                if single {
                    draw_file_glyph(hdc, icon, app, selected);
                } else {
                    draw_file_type_block(hdc, icon, app, entry, selected);
                }
            } else {
                draw_kind_glyph_sel(hdc, icon, app, entry, selected);
            }

            // 窄版式左右内缩后的正文边界（命中区域仍按整行，见 cell_at）；右端预留操作区
            let content_x = rect.left + vis_inset + px(content_left, sc);
            let content_r = content_right(app, j, col, cols, w) - vis_inset;

            let pill_h = px(18.0, sc);
            let pill_pad = px(7.0, sc);
            let pill_gap = px(4.0, sc);
            let mut pills_w = 0i32;
            for (text, _, _) in &pills {
                pills_w += text_width(hdc, text, &app.fonts.small) + pill_pad * 2 + pill_gap;
            }
            let title_right = if narrow { content_r } else { (content_r - pills_w).max(content_x + px(40.0, sc)) };

            let card_h_px = rect.bottom - rect.top;
            let file_comfort = entry.is_file() && !compact && !single;
            let meta_bottom_pad = if narrow { 6.0 } else if compact { 4.0 } else { 6.0 };
            let meta_h = if compact { 16.0 } else { 20.0 };
            let meta_bottom = rect.bottom - px(meta_bottom_pad, sc);
            let meta_top = meta_bottom - px(meta_h, sc);
            // 窄版式：状态胶囊独占一行（标题下方 / 副行上方），不再压在标题右端
            let pills_row = narrow && !pills.is_empty() && !single && !entry.is_image();
            let title_bottom = if pills_row { meta_top - px(2.0, sc) - pill_h } else { meta_top - px(2.0, sc) };

            let title_rect = if single {
                RECT {
                    left: content_x,
                    top: rect.top + px(2.0, sc),
                    right: title_right,
                    bottom: rect.bottom - px(2.0, sc),
                }
            } else if narrow {
                RECT {
                    left: content_x,
                    top: rect.top + px(8.0, sc),
                    right: title_right,
                    bottom: title_bottom,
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
                    top: rect.top + px(if compact { 5.0 } else { 8.0 }, sc),
                    right: title_right,
                    bottom: meta_top - px(2.0, sc),
                }
            };
            // 窄版式文本条目：按实际可绘制行数决定单行垂直居中还是双行折行，避免单行标题留出大块空洞
            let narrow_text = narrow && !single && !entry.is_image() && !entry.is_file();
            let avail_w = (title_right - content_x).max(1) as f32;
            let title_w = text_width(hdc, &title, &app.fonts.body);
            let mut title_lines = estimate_text_lines(&title, avail_w / sc).min(2);
            if title_lines > 1 && title_w as f32 <= avail_w {
                title_lines = 1;
            }
            if narrow_text && title_lines == 1 {
                draw_text(
                    hdc,
                    &title,
                    title_rect,
                    &app.fonts.body,
                    text_primary,
                    DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS,
                );
            } else if narrow_text {
                // 窄版式标题：最多两行折行，超出尾部省略（DT_WORDBREAK | DT_END_ELLIPSIS），不中途硬切
                draw_text_wrap(
                    hdc,
                    &title,
                    title_rect,
                    &app.fonts.body,
                    text_primary,
                    DT_LEFT | DT_END_ELLIPSIS,
                );
            } else if single || entry.is_image() || entry.is_file() {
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
            // 窄版式文件条目只保留「标题 + 单行来源副行」，隐藏路径/摘要行，避免三行重叠
            if file_comfort && !narrow {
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

            if pills_row {
                // 窄版式：胶囊在标题下方独占一行，左对齐排布
                let pill_top = meta_top - px(2.0, sc) - pill_h;
                let mut px_left = content_x;
                for (idx, (text, bg, fg)) in pills.iter().enumerate() {
                    let tw = text_width(hdc, text, &app.fonts.small) + pill_pad * 2;
                    let pr = RECT {
                        left: px_left,
                        top: pill_top,
                        right: px_left + tw,
                        bottom: pill_top + pill_h,
                    };
                    if rich_pill_idx == Some(idx) {
                        app.rich_pill_rects.borrow_mut().push((fi, pr));
                    }
                    draw_pill(hdc, pr, text, *bg, *fg, &app.fonts.small, sc);
                    px_left = pr.right + pill_gap;
                }
            } else {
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
            }

            // 行右端：悬停显示操作按钮（中性色，删除按钮悬停变红），否则显示序号（三级小字，无圆底）
            if hovered {
                for a in 0..ACTION_COUNT {
                    let ar = action_rect_cell(app, j, col, cols, w, a);
                    let hot = app.hover_action == Some((fi, a));
                    let pressed_btn = app.press_ui.map_or(false, |(k, idx)| k == 3 && idx == a as i32);
                    let press = app.anim.get(crate::anim::K_PRESS);
                    let bg = if hot {
                        Some(pal.hover)
                    } else if pressed_btn {
                        Some(crate::visual::mix(pal.hover, pal.row_pressed, press))
                    } else {
                        None
                    };
                    // 按压态按钮整体缩小约 6%（回弹由 K_PRESS 驱动）
                    let shrink = if pressed_btn { 1.0 - 0.06 * press } else { 1.0 };
                    let ar_cx = (ar.left + ar.right) as f32 / 2.0;
                    let ar_cy = (ar.top + ar.bottom) as f32 / 2.0;
                    let aw = (ar.right - ar.left) as f32 * shrink;
                    let ah = (ar.bottom - ar.top) as f32 * shrink;
                    let ars = RECT {
                        left: (ar_cx - aw / 2.0) as i32,
                        top: (ar_cy - ah / 2.0) as i32,
                        right: (ar_cx + aw / 2.0) as i32,
                        bottom: (ar_cy + ah / 2.0) as i32,
                    };
                    if let Some(b) = bg {
                        if let Some(g2) = crate::visual::Gfx::new(hdc) {
                            g2.fill_round(
                                ars.left as f32,
                                ars.top as f32,
                                (ars.right - ars.left) as f32,
                                (ars.bottom - ars.top) as f32,
                                px(9.0, sc) as f32,
                                b,
                            );
                        } else {
                            fill_round(hdc, ars, px(9.0, sc), theme.hover);
                        }
                    }
                    let fg = if a == 3 && hot {
                        crate::visual::colorref(pal.red)
                    } else {
                        crate::visual::colorref(pal.text_secondary)
                    };
                    draw_action_icon(hdc, ars, a, fg, sc);
                }
            } else if fi < 9 {
                let d = px(20.0, sc);
                let br = RECT {
                    left: rect.right - px(12.0, sc) - d,
                    top: rect.top + (rect.bottom - rect.top - d) / 2,
                    right: rect.right - px(12.0, sc),
                    bottom: rect.top + (rect.bottom - rect.top - d) / 2 + d,
                };
                draw_text(
                    hdc,
                    &(fi + 1).to_string(),
                    br,
                    &app.fonts.badge,
                    crate::visual::colorref(pal.text_tertiary),
                    DT_CENTER | DT_VCENTER,
                );
            }

            // 行间分隔线：从图标右侧起，最后一行不画
            if j < rows - 1 {
                let ly = rect.bottom;
                if let Some(g) = g {
                    g.line(
                        content_x as f32,
                        ly as f32 - 0.5,
                        content_r as f32,
                        ly as f32 - 0.5,
                        1.0,
                        pal.separator,
                    );
                }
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

    // 底部状态栏：左侧快捷键提示 / 右侧列表计数，三级灰小字，上方一条极淡 hairline
    if h >= px(FOOTER_H + 24.0, sc) {
        let fr = footer_rect(h, sc);
        let status = app
            .status
            .as_ref()
            .filter(|(_, until)| *until > now)
            .map(|(s, _)| s.as_str());
        let _status_active = status.is_some();

        // 页脚 hairline
        if let Some(g) = g {
            g.line(
                px(PAD, sc) as f32,
                fr.top as f32 + 0.5,
                w as f32 - px(PAD, sc) as f32,
                fr.top as f32 + 0.5,
                1.0,
                pal.hairline,
            );
        }

        // 右侧只显示当前列表统计，不放任何可点击控件
        let stats = format!("共 {} 条", app.filtered.len());
        let stats_right = w - px(PAD + 2.0, sc);
        let stats_left = stats_right - text_width(hdc, &stats, &app.fonts.small);
        draw_text(
            hdc,
            &stats,
            RECT {
                left: stats_left - px(4.0, sc),
                top: fr.top,
                right: stats_right,
                bottom: fr.bottom - px(2.0, sc),
            },
            &app.fonts.small,
            crate::visual::colorref(pal.text_tertiary),
            DT_RIGHT | DT_VCENTER | DT_SINGLELINE,
        );
        let hint_r = stats_left - px(12.0, sc);
        let tertiary = crate::visual::colorref(pal.text_tertiary);
        let (hint_text, hint_color): (String, COLORREF) = if app.paused {
            (
                "剪贴板监听已暂停 · 托盘右键恢复".to_string(),
                theme.danger_text,
            )
        } else if !app.queue.is_empty() {
            (
                format!("队列 {} 条 · Ctrl+Alt+V 贴下一条", app.queue.len()),
                crate::visual::colorref(pal.text_secondary),
            )
        } else if app.config.window_mode != 0 {
            let t = if app.sidebar_pinned {
                fit_hint(
                    hdc,
                    &app.fonts.small,
                    (hint_r - fr.left).max(0),
                    &["已固定 · 点顶部取消", "已固定 · 点右上角取消"],
                )
            } else {
                fit_hint(
                    hdc,
                    &app.fonts.small,
                    (hint_r - fr.left).max(0),
                    &["Esc 关闭 · 鼠标移开自动收起", "Esc 关闭 · 移开收起", "移开自动收起"],
                )
            };
            (t.to_string(), tertiary)
        } else {
            let t = fit_hint(
                hdc,
                &app.fonts.small,
                (hint_r - fr.left).max(0),
                &[
                    "↑↓ 选择 · Enter 粘贴 · Ctrl+E 预览 · F1 语法",
                    "↑↓ 选择 · Enter 粘贴 · F1 语法",
                    "↑↓ 选择 · Enter 粘贴",
                ],
            );
            (t.to_string(), tertiary)
        };
        draw_text(
            hdc,
            hint_text.as_str(),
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

        // 状态胶囊：悬浮在页脚上方居中，alpha 走 K_STATUS（缺失按旧逻辑 1.0）
        if let Some(s) = status {
            let status_a = if app.anim.has(crate::anim::K_STATUS) {
                app.anim.get(crate::anim::K_STATUS)
            } else {
                1.0
            };
            if status_a > 0.01 {
                let tw = text_width(hdc, s, &app.fonts.meta) + px(22.0, sc) * 2;
                let ch = px(30.0, sc);
                let cx = w / 2;
                let cr = RECT {
                    left: cx - tw / 2,
                    top: fr.top - ch - px(8.0, sc),
                    right: cx + tw / 2,
                    bottom: fr.top - px(8.0, sc),
                };
                let is_err = s.contains("错误") || s.contains("失败");
                if let Some(g) = g {
                    let bg = crate::visual::fade(pal.content_bg, status_a);
                    g.fill_round(
                        cr.left as f32,
                        cr.top as f32,
                        (cr.right - cr.left) as f32,
                        ch as f32,
                        px(15.0, sc) as f32,
                        bg,
                    );
                    g.stroke_round(
                        cr.left as f32,
                        cr.top as f32,
                        (cr.right - cr.left) as f32,
                        ch as f32,
                        px(15.0, sc) as f32,
                        1.0,
                        crate::visual::fade(pal.hairline, status_a),
                    );
                    let dot = if is_err { pal.red } else { pal.green };
                    g.fill_circle(
                        cr.left as f32 + px(12.0, sc) as f32,
                        cr.top as f32 + ch as f32 / 2.0,
                        px(3.0, sc) as f32,
                        dot,
                    );
                }
                draw_text(
                    hdc,
                    s,
                    RECT {
                        left: cr.left + px(18.0, sc),
                        top: cr.top,
                        right: cr.right,
                        bottom: cr.bottom,
                    },
                    &app.fonts.meta,
                    crate::visual::colorref(crate::visual::fade(pal.text, status_a)),
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                );
            }
        }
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
        return Some((rect, false));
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
    let tip_a = if app.anim.has(crate::anim::K_TIP) {
        app.anim.get(crate::anim::K_TIP)
    } else if app.tip_ready {
        1.0
    } else {
        0.0
    };
    if tip_a <= 0.01 {
        return;
    }
    let Some(text) = hover_tooltip(app) else {
        return;
    };
    let Some((anchor, above)) = hover_anchor(app, w, h) else {
        return;
    };
    let pal = crate::visual::Palette::of(app.theme.dark);
    let sc = app.scale;
    let g = crate::visual::Gfx::new(hdc);
    let g = g.as_ref();
    let pad_x = px(10.0, sc);
    let max_w = (w - px(16.0, sc)).max(px(40.0, sc));
    let text_w = text_width(hdc, &text, &app.fonts.small);
    let box_w = (text_w + pad_x * 2).min(max_w).max(px(32.0, sc));
    let box_h = px(28.0, sc);
    let tip_rad = px(12.0, sc) as f32;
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
    if let Some(g) = g {
        g.fill_round(
            tr.left as f32,
            tr.top as f32,
            (tr.right - tr.left) as f32,
            box_h as f32,
            tip_rad,
            crate::visual::fade(pal.content_bg, tip_a),
        );
        g.stroke_round(
            tr.left as f32,
            tr.top as f32,
            (tr.right - tr.left) as f32,
            box_h as f32,
            tip_rad,
            1.0,
            crate::visual::fade(pal.hairline, tip_a),
        );
    }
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
        crate::visual::colorref(crate::visual::fade(pal.text, tip_a)),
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
/// 文件 / 多文件图标：前后两张叠放的圆角纸张（后层左上偏移露出边缘，前层两行短线）。
unsafe fn draw_files_glyph(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    r: RECT,
    app: &App,
    selected: bool,
) {
    let pal = crate::visual::Palette::of(app.theme.dark);
    let s = app.scale;
    let tile = if selected { pal.icon_tile_sel } else { pal.icon_tile };
    let fg = if selected { pal.accent } else { pal.icon_fg };
    if let Some(g) = crate::visual::Gfx::new(hdc) {
        g.fill_round(
            r.left as f32,
            r.top as f32,
            (r.right - r.left) as f32,
            (r.bottom - r.top) as f32,
            px(9.0, s) as f32,
            tile,
        );
    } else {
        fill_round(hdc, r, px(9.0, s), crate::visual::colorref(pal.field_bg));
    }
    let g = crate::visual::Gfx::new(hdc);
    if let Some(g) = g.as_ref() {
        let cx = (r.left + r.right) as f32 / 2.0;
        let cy = (r.top + r.bottom) as f32 / 2.0;
        let stroke = px(1.8, s).max(1) as f32;
        let bw = px(13.0, s) as f32;
        let bh = px(16.0, s) as f32;
        let off = px(1.6, s) as f32;
        let bl = cx - bw / 2.0 - off;
        let bt = cy - bh / 2.0 - off;
        let fl = cx - bw / 2.0 + off;
        let ft = cy - bh / 2.0 + off;
        g.polyline(
            &[(bl, bt), (bl + bw, bt), (bl + bw, bt + bh), (bl, bt + bh), (bl, bt)],
            stroke,
            fg,
            false,
        );
        g.polyline(
            &[(fl, ft), (fl + bw, ft), (fl + bw, ft + bh), (fl, ft + bh), (fl, ft)],
            stroke,
            fg,
            false,
        );
        g.line(fl + 3.0, ft + 5.0, fl + bw - 3.0, ft + 5.0, stroke, fg);
        g.line(fl + 3.0, ft + 9.0, fl + bw - 5.0, ft + 9.0, stroke, fg);
    }
}

unsafe fn draw_file_type_block(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    r: RECT,
    app: &App,
    _entry: &Entry,
    selected: bool,
) {
    draw_files_glyph(hdc, r, app, selected);
}

unsafe fn draw_file_glyph(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    r: RECT,
    app: &App,
    selected: bool,
) {
    draw_files_glyph(hdc, r, app, selected);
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
            let w_px = px(w, 1.0);
            let sb = settings_btn_rect(w_px, 900, 1.0, false);
            let pb = pin_btn_rect(w_px, 900, 1.0, false);
            let db = sidebar_density_btn_rect(w_px, 900, 1.0, false);
            // 三个按钮全部位于顶部搜索栏内，互不重叠且不遮挡搜索框
            assert!(db.right + 4 == pb.left, "density/pin gap");
            assert!(pb.right + 4 == sb.left, "pin/settings gap");
            assert!(sb.right <= w_px - 12, "settings outside right padding");
            assert_eq!(db.left, toolbar_block_left(w_px, 1, 1.0));
            assert!(db.top >= px(SEARCH_TOP, 1.0) && sb.bottom <= px(SEARCH_TOP + SEARCH_H, 1.0));
            assert_eq!(db.bottom - db.top, 34);
            let sr = search_rect(w_px, 1, 1.0);
            assert_eq!(db.left - sr.right, 8);
            assert!(sr.right - sr.left >= 140, "sidebar min search width {}", sr.right - sr.left);
            let er = edit_rect(w_px, 1, 1.0);
            assert!(er.right > er.left, "edit rect collapsed at w={w}");
        }
    }

    #[test]
    fn action_buttons_and_toolbar_follow_v111_sizes() {
        assert_eq!((ACTION_BTN, ACTION_GAP, ACTION_AREA_W), (28.0, 4.0, 124.0));
        let total = ACTION_BTN * ACTION_COUNT as f32
            + ACTION_GAP * (ACTION_COUNT as f32 - 1.0);
        assert_eq!(total, ACTION_AREA_W);
        let sb = settings_btn_rect(560, 470, 1.0, false);
        let eb = ext_btn_rect(560, 470, 1.0);
        let cb = cols_btn_rect(560, 470, 1.0);
        let db = density_btn_rect(560, 470, 1.0);
        // 顶部工具栏 4 个 34×34 图标按钮，间距 4，全部与搜索框同一行
        for r in [sb, eb, cb, db] {
            assert_eq!(r.bottom - r.top, 34);
            assert_eq!(r.right - r.left, 34);
            assert!(r.top >= px(SEARCH_TOP, 1.0) && r.bottom <= px(SEARCH_TOP + SEARCH_H, 1.0));
        }
        assert_eq!(sb.left - eb.right, 4);
        assert_eq!(eb.left - cb.right, 4);
        assert_eq!(cb.left - db.right, 4);
        let sr560 = search_rect(560, 0, 1.0);
        assert_eq!(db.left - sr560.right, 8);
        assert_eq!(sr560.right - sr560.left, 380);
        let sr460 = search_rect(460, 0, 1.0);
        assert_eq!(sr460.right - sr460.left, 280);
        // 左侧所有控件（列表、过滤条、搜索框）都在页脚之上；底栏只留给文字提示与计数
        assert!(sb.bottom < px(FILTER_TOP, 1.0));
        assert!(footer_rect(470, 1.0).top > px(LIST_TOP, 1.0));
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

    fn entry_with(kind: &str, text: &str, app: &str, tags: &[&str], sensitive: &[&str]) -> Entry {
        let tags_json = serde_json::to_string(tags).unwrap();
        let sens_json = serde_json::to_string(sensitive).unwrap();
        serde_json::from_str(&format!(
            r#"{{"id":1,"kind":"{kind}","text":"{text}","app":"{app}","tags":{tags_json},"sensitive":{sens_json},"created_at":0}}"#,
            kind = kind,
            text = text.replace('"', "\\\""),
            app = app,
            tags_json = tags_json,
            sens_json = sens_json,
        ))
        .unwrap()
    }

    #[test]
    fn glyph_classifier_matches_design_rows() {
        let doc = entry_with("text", "ORIGINAL", "终端", &[], &[]);
        assert_eq!(glyph_kind_for_entry(&doc), GlyphKind::Doc);

        let files = entry_with("file", "a.txt 等 2 项", "资源管理器", &["文件"], &[]);
        assert_eq!(glyph_kind_for_entry(&files), GlyphKind::Files);

        let code = entry_with("text", "SELECT id, name FROM orders;", "终端", &["代码"], &[]);
        assert_eq!(glyph_kind_for_entry(&code), GlyphKind::Code);

        let shield = entry_with("text", "138****8000", "终端", &[], &["手机号"]);
        assert_eq!(glyph_kind_for_entry(&shield), GlyphKind::Shield);

        let chat = entry_with("text", "验证码 483920，5 分钟内有效", "终端", &["验证码"], &[]);
        assert_eq!(glyph_kind_for_entry(&chat), GlyphKind::Chat);

        let link = entry_with("text", "https://example.com/a", "浏览器", &["链接"], &[]);
        assert_eq!(glyph_kind_for_entry(&link), GlyphKind::Link);

        let memo = entry_with("text", "明天上午十点开会改到下午两点", "备忘录", &[], &[]);
        assert_eq!(glyph_kind_for_entry(&memo), GlyphKind::Memo);

        let image = entry_with("image", "图片 1637 × 388", "", &[], &[]);
        assert_eq!(glyph_kind_for_entry(&image), GlyphKind::Image);
    }

    #[test]
    fn glyph_classifier_priority_counterexamples() {
        // 掩码手机号必须是盾牌，不是文档
        let masked = entry_with("text", "138****8000", "终端", &[], &[]);
        assert_eq!(glyph_kind_for_entry(&masked), GlyphKind::Shield);
        // 命令行（curl 开头、含空格）不是链接：归代码（未带代码标签，纯靠文本特征）
        let curl = entry_with("text", "curl -N 'https://api.tokenplus.cn/v1/responses'", "终端", &[], &[]);
        assert_eq!(glyph_kind_for_entry(&curl), GlyphKind::Code);
        // 纯 http 链接不是代码
        let url = entry_with("text", "https://example.com/a", "浏览器", &[], &[]);
        assert_eq!(glyph_kind_for_entry(&url), GlyphKind::Link);
        // 敏感标签优先于链接 / 代码
        let sensitive = entry_with("text", "https://internal.example/secret", "终端", &["敏感"], &[]);
        assert_eq!(glyph_kind_for_entry(&sensitive), GlyphKind::Shield);
        // 待办标签归备忘录
        let todo = entry_with("text", "合同扫描件需要盖公章", "微信", &["待办"], &[]);
        assert_eq!(glyph_kind_for_entry(&todo), GlyphKind::Memo);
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
