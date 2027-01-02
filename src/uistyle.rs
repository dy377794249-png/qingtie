//! 两套 UI 的统一分发薄层：0.12 苹果风（默认）与 0.11 Rust 极简。
//!
//! 仅做渲染/命中几何与子窗过程的分发，不改动任何数据、存储或功能逻辑。

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::HDC;

use crate::model::Entry;
use crate::{legacy, menu, preview, rulesdlg, settings, ui, App};

/// 当前生效的 UI 几何/绘制风格（Copy，便于在 WndProc 里临时借用）
#[derive(Clone, Copy)]
pub struct Ui {
    pub legacy: bool,
}

impl Ui {
    pub fn of(app: &App) -> Self {
        Ui {
            legacy: app.legacy_ui(),
        }
    }

    pub fn panel_w(&self) -> f32 {
        if self.legacy {
            legacy::ui::PANEL_W
        } else {
            ui::PANEL_W
        }
    }
    pub fn sidebar_w(&self) -> f32 {
        if self.legacy {
            legacy::ui::SIDEBAR_W
        } else {
            ui::SIDEBAR_W
        }
    }
    pub fn sidebar_min_w(&self) -> f32 {
        if self.legacy {
            legacy::ui::SIDEBAR_MIN_W
        } else {
            ui::SIDEBAR_MIN_W
        }
    }
    pub fn sidebar_max_w(&self) -> f32 {
        if self.legacy {
            legacy::ui::SIDEBAR_MAX_W
        } else {
            ui::SIDEBAR_MAX_W
        }
    }
    pub fn panel_max_w(&self) -> f32 {
        if self.legacy {
            legacy::ui::PANEL_MAX_W
        } else {
            ui::PANEL_MAX_W
        }
    }
    pub fn panel_min_h(&self) -> f32 {
        if self.legacy {
            legacy::ui::PANEL_MIN_H
        } else {
            ui::PANEL_MIN_H
        }
    }
    /// 0.12 空态最小高；0.11 沿用普通面板最小高
    pub fn min_panel_h(&self, empty: bool) -> f32 {
        if empty && !self.legacy {
            ui::EMPTY_MIN_PANEL_H
        } else {
            self.panel_min_h()
        }
    }
    pub fn list_top(&self) -> f32 {
        if self.legacy {
            legacy::ui::LIST_TOP
        } else {
            ui::LIST_TOP
        }
    }
    pub fn footer_h(&self) -> f32 {
        if self.legacy {
            legacy::ui::FOOTER_H
        } else {
            ui::FOOTER_H
        }
    }
    pub fn ext_w(&self) -> f32 {
        if self.legacy {
            legacy::ui::EXT_W
        } else {
            ui::EXT_W
        }
    }
    pub fn ext_rows(&self) -> usize {
        if self.legacy {
            legacy::ui::EXT_ROWS
        } else {
            ui::EXT_ROWS
        }
    }

    pub fn grid_cols(&self, app: &App) -> usize {
        if self.legacy {
            legacy::ui::grid_cols(app)
        } else {
            ui::grid_cols(app)
        }
    }
    pub fn cols_mode(&self, mode: u32) -> u32 {
        if self.legacy {
            legacy::ui::cols_mode(mode)
        } else {
            ui::cols_mode(mode)
        }
    }
    pub fn cols_mode_next(&self, mode: u32) -> u32 {
        if self.legacy {
            legacy::ui::cols_mode_next(mode)
        } else {
            ui::cols_mode_next(mode)
        }
    }
    pub fn panel_min_width(&self, window_mode: u32, mode: u32) -> f32 {
        if self.legacy {
            legacy::ui::panel_min_width(window_mode, mode)
        } else {
            ui::panel_min_width(window_mode, mode)
        }
    }
    pub fn resolve_cols(&self, window_mode: u32, mode: u32, width_logical: f32) -> usize {
        if self.legacy {
            legacy::ui::resolve_cols(window_mode, mode, width_logical)
        } else {
            ui::resolve_cols(window_mode, mode, width_logical)
        }
    }
    pub fn density_tier(&self, density: u32) -> u32 {
        if self.legacy {
            legacy::ui::density_tier(density)
        } else {
            ui::density_tier(density)
        }
    }
    pub fn density_next_label(&self, density: u32) -> &'static str {
        if self.legacy {
            legacy::ui::density_next_label(density)
        } else {
            ui::density_next_label(density)
        }
    }
    pub fn density_label(&self, density: u32) -> &'static str {
        if self.legacy {
            legacy::ui::density_label(density)
        } else {
            ui::density_label(density)
        }
    }
    pub fn density_next(&self, density: u32) -> u32 {
        if self.legacy {
            legacy::ui::density_next(density)
        } else {
            ui::density_next(density)
        }
    }
    pub fn base_row_h(&self, density: u32) -> f32 {
        if self.legacy {
            legacy::ui::base_row_h(density)
        } else {
            ui::base_row_h(density)
        }
    }
    pub fn panel_height_for(
        &self,
        entries: &[Entry],
        filtered: &[usize],
        cols: usize,
        density: u32,
        client_w_logical: f32,
        scale: f32,
    ) -> i32 {
        if self.legacy {
            legacy::ui::panel_height_for(entries, filtered, cols, density, client_w_logical, scale)
        } else {
            ui::panel_height_for(entries, filtered, cols, density, client_w_logical, scale)
        }
    }
    pub fn rows_for_view(&self, app: &App, w: i32, h: i32) -> usize {
        if self.legacy {
            legacy::ui::rows_for_view(app, w, h)
        } else {
            ui::rows_for_view(app, w, h)
        }
    }
    pub fn list_viewport_rect(&self, client_w: i32, client_h: i32, scale: f32) -> RECT {
        if self.legacy {
            legacy::ui::list_viewport_rect(client_w, client_h, scale)
        } else {
            ui::list_viewport_rect(client_w, client_h, scale)
        }
    }
    pub fn edit_rect(&self, w: i32, window_mode: u32, scale: f32) -> RECT {
        if self.legacy {
            legacy::ui::edit_rect(w, window_mode, scale)
        } else {
            ui::edit_rect(w, window_mode, scale)
        }
    }
    pub fn cell_rect(&self, app: &App, j: usize, col: usize, cols: usize, w: i32) -> RECT {
        if self.legacy {
            legacy::ui::cell_rect(app, j, col, cols, w)
        } else {
            ui::cell_rect(app, j, col, cols, w)
        }
    }
    pub fn panel_scrollbar(&self, app: &App, w: i32) -> Option<ui::Scrollbar> {
        if self.legacy {
            legacy::ui::panel_scrollbar(app, w)
        } else {
            ui::panel_scrollbar(app, w)
        }
    }
    pub fn scrollbar_hit(&self, sb: &ui::Scrollbar, x: i32, y: i32) -> bool {
        if self.legacy {
            legacy::ui::scrollbar_hit(sb, x, y)
        } else {
            ui::scrollbar_hit(sb, x, y)
        }
    }
    pub fn scroll_from_thumb_top(
        &self,
        track: RECT,
        content_h: i32,
        view_h: i32,
        thumb_top: i32,
        scale: f32,
    ) -> i32 {
        if self.legacy {
            legacy::ui::scroll_from_thumb_top(track, content_h, view_h, thumb_top, scale)
        } else {
            ui::scroll_from_thumb_top(track, content_h, view_h, thumb_top, scale)
        }
    }
    pub fn row_index_at(&self, app: &App, x: i32, y: i32) -> Option<usize> {
        if self.legacy {
            legacy::ui::row_index_at(app, x, y)
        } else {
            ui::row_index_at(app, x, y)
        }
    }
    pub fn hit_clear(&self, app: &App, x: i32, y: i32) -> bool {
        if self.legacy {
            legacy::ui::hit_clear(app, x, y)
        } else {
            ui::hit_clear(app, x, y)
        }
    }
    pub fn hit_filter(&self, app: &App, x: i32, y: i32) -> Option<usize> {
        if self.legacy {
            legacy::ui::hit_filter(app, x, y)
        } else {
            ui::hit_filter(app, x, y)
        }
    }
    pub fn hit_rich_pill(&self, app: &App, x: i32, y: i32) -> Option<usize> {
        if self.legacy {
            legacy::ui::hit_rich_pill(app, x, y)
        } else {
            ui::hit_rich_pill(app, x, y)
        }
    }
    pub fn hit_settings(&self, app: &App, x: i32, y: i32, h: i32) -> bool {
        if self.legacy {
            legacy::ui::hit_settings(app, x, y, h)
        } else {
            ui::hit_settings(app, x, y, h)
        }
    }
    pub fn hit_ext(&self, app: &App, x: i32, y: i32, h: i32) -> bool {
        if self.legacy {
            legacy::ui::hit_ext(app, x, y, h)
        } else {
            ui::hit_ext(app, x, y, h)
        }
    }
    pub fn hit_cols(&self, app: &App, x: i32, y: i32, h: i32) -> bool {
        if self.legacy {
            legacy::ui::hit_cols(app, x, y, h)
        } else {
            ui::hit_cols(app, x, y, h)
        }
    }
    pub fn hit_density(&self, app: &App, x: i32, y: i32, h: i32) -> bool {
        if self.legacy {
            legacy::ui::hit_density(app, x, y, h)
        } else {
            ui::hit_density(app, x, y, h)
        }
    }
    pub fn hit_pin(&self, app: &App, x: i32, y: i32, h: i32) -> bool {
        if self.legacy {
            legacy::ui::hit_pin(app, x, y, h)
        } else {
            ui::hit_pin(app, x, y, h)
        }
    }
    pub fn row_action_at(&self, app: &App, x: i32, y: i32) -> Option<(usize, usize)> {
        if self.legacy {
            legacy::ui::row_action_at(app, x, y)
        } else {
            ui::row_action_at(app, x, y)
        }
    }
    pub unsafe fn paint_window(&self, app: &App, hdc: HDC) {
        if self.legacy {
            legacy::ui::paint_window(app, hdc)
        } else {
            ui::paint_window(app, hdc)
        }
    }
    pub unsafe fn paint_edit_placeholder(&self, app: &App, hdc: HDC, r: RECT) {
        if self.legacy {
            legacy::ui::paint_edit_placeholder(app, hdc, r)
        } else {
            ui::paint_edit_placeholder(app, hdc, r)
        }
    }
}

// --- 子窗口过程分发（设置 / 菜单 / 预览 / 规则） ---

pub fn settings_invalidate(app: &App) {
    if app.legacy_ui() {
        legacy::settings::invalidate(app)
    } else {
        settings::invalidate(app)
    }
}

pub unsafe fn settings_create_window(app: *mut App) -> HWND {
    if (*app).legacy_ui() {
        legacy::settings::create_window(app)
    } else {
        settings::create_window(app)
    }
}

pub fn settings_initial_size(legacy: bool, w: f32, h: f32, saved_w: u32, saved_h: u32) -> (f32, f32) {
    if legacy {
        legacy::settings::initial_size(w, h, saved_w, saved_h)
    } else {
        settings::initial_size(w, h, saved_w, saved_h)
    }
}

pub fn menu_open(
    app: &mut App,
    items: Vec<menu::MenuItem>,
    entry: Option<Entry>,
    x: i32,
    y: i32,
) {
    if app.legacy_ui() {
        legacy::menu::open(app, items, entry, x, y)
    } else {
        menu::open(app, items, entry, x, y)
    }
}

pub fn menu_close(app: &mut App) {
    if app.legacy_ui() {
        legacy::menu::close(app)
    } else {
        menu::close(app)
    }
}

pub unsafe fn preview_open(app: &mut App, entry: &Entry) {
    if app.legacy_ui() {
        legacy::preview::open(app, entry)
    } else {
        preview::open(app, entry)
    }
}

pub fn rulesdlg_hide(app: &mut App) {
    if app.legacy_ui() {
        legacy::rulesdlg::hide(app)
    } else {
        rulesdlg::hide(app)
    }
}
