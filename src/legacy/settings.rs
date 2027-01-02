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
    DT_RIGHT, DT_VCENTER,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN,
    VK_CONTROL, VK_MENU, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetClientRect, GetWindowLongPtrW, LoadCursorW, RegisterClassW,
    PostMessageW, SetCursor, SetWindowLongPtrW, SetWindowPos, CS_DROPSHADOW, GWLP_USERDATA, HICON, IDC_ARROW,
    IDC_SIZENESW, IDC_SIZENS, IDC_SIZENWSE, IDC_SIZEWE, MINMAXINFO, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOZORDER, WINDOW_EX_STYLE, WINDOW_STYLE, WM_ACTIVATE, WM_CAPTURECHANGED, WM_CLOSE,
    WM_ERASEBKGND, WM_EXITSIZEMOVE, WM_GETMINMAXINFO, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCHITTEST, WM_PAINT, WM_SETCURSOR, WM_SIZE, WM_SYSCHAR,
    WM_SYSKEYDOWN, WNDCLASSW,
};

use crate::model::{BURN_OPTIONS, HISTORY_LIMITS, MAX_MB_OPTIONS, RETENTION_DAYS};
use crate::legacy::ui::{self, Scrollbar, Theme};
use crate::App;

pub const WIN_W: f32 = 660.0;
pub const WIN_H: f32 = 540.0;
pub const MIN_W: f32 = 420.0;
pub const MIN_H: f32 = 360.0;

/// 左侧分组栏宽度；窗口逻辑宽低于断点时改用顶部标签导航，避免挤压内容区
const SIDEBAR_W: f32 = 168.0;
const SIDEBAR_BREAKPOINT: f32 = 600.0;
/// 宽模式内容区标题高度（内容视口从 78 开始）
const HEADER_WIDE_H: f32 = 78.0;
/// 窄模式：标题 + 顶部标签 + 分组标题/说明，内容视口从 144 开始
const HEADER_NARROW_H: f32 = 144.0;
/// 固定底部操作条高度
const FOOTER_H: f32 = 62.0;
/// 滚轮一格滚动的距离
const WHEEL_STEP: f32 = 56.0;
/// 边缘可拖拽缩放的宽度
const RESIZE_BORDER: f32 = 6.0;
const WM_MOUSELEAVE: u32 = 0x02A3;

const ROW_H: f32 = 44.0;
const ROW_H2: f32 = 52.0;
const GAP: f32 = 10.0;

pub const GROUP_COUNT: usize = 5;
pub const GROUP_NAMES: [&str; GROUP_COUNT] = ["通用", "内容处理", "隐私", "存储与清理", "关于"];
pub const GROUP_DESCS: [&str; GROUP_COUNT] = [
    "呼出方式、快捷键预设、窗口形态、自动更新与分栏",
    "复制内容时自动做的整理与标记",
    "敏感信息在面板里的显示与留存",
    "历史保留多久、占用多少空间",
    "版本、数据存储与开源许可",
];
const GROUP_1_FOOTNOTE: &str = "内置规则始终生效；自定义规则按关键词追加标签或自动置顶。";
const GROUP_2_FOOTNOTE: &str = "遮罩只影响面板显示，history.json 已用 Windows 当前用户加密存储。";

const WHITE: COLORREF = COLORREF(0x00FF_FFFF);

pub struct Layout {
    pub wide: bool,
    pub sidebar: RECT,
    pub nav: [RECT; GROUP_COUNT],
    pub close: RECT,
    pub footer: RECT,
    pub viewport: RECT,
    pub title: RECT,
    pub desc: RECT,
    pub cards: [RECT; 3],
    pub card_count: usize,
    /// 危险操作分区标题（仅「存储与清理」组可见）
    pub danger_caption: RECT,
    pub footnote: RECT,
    // 通用
    pub row_hotkey: RECT,
    pub hotkey: RECT,
    pub row_auto: RECT,
    pub toggle_auto: RECT,
    pub row_pause: RECT,
    pub toggle_pause: RECT,
    /// 自动更新开关（config.auto_update）
    pub row_update_auto: RECT,
    pub toggle_update_auto: RECT,
    /// 检查更新按钮行与右侧按钮
    pub row_update_check: RECT,
    pub btn_update_check: RECT,
    /// 快捷键方案三预设：Alt+V / Alt+Q / Win+V
    pub row_preset: RECT,
    pub seg_preset: [RECT; 3],
    /// 窗口形态：标准浮窗 / 左侧边栏 / 右侧边栏
    pub row_mode: RECT,
    pub seg_mode: [RECT; 3],
    /// 浮窗位置：居中 / 鼠标（仅浮窗形态生效）
    pub row_pos: RECT,
    pub seg_pos: [RECT; 2],
    /// 列表分栏：单栏 / 双栏
    pub row_cols: RECT,
    pub seg_cols: [RECT; 3],
    /// 界面风格：0.12 苹果风 / 0.11 Rust 极简
    pub row_style: RECT,
    pub seg_style: [RECT; 2],
    // 内容处理
    pub row_rules: RECT,
    pub toggle_rules: RECT,
    pub row_clean: RECT,
    pub toggle_clean: RECT,
    /// 自定义自动规则管理入口（Issue #16）
    pub row_custom: RECT,
    pub btn_custom: RECT,
    // 隐私
    pub row_mask: RECT,
    pub toggle_mask: RECT,
    pub row_burn: RECT,
    pub seg_burn: [RECT; 4],
    // 存储与清理
    pub row_limit: RECT,
    pub seg_limit: [RECT; 4],
    pub row_retention: RECT,
    pub seg_retention: [RECT; 4],
    pub row_maxmb: RECT,
    pub seg_maxmb: [RECT; 4],
    pub row_clear: RECT,
    pub clear: RECT,
    pub row_reset: RECT,
    pub reset: RECT,
    pub row_dir: RECT,
    pub open_dir: RECT,
    // 关于
    pub row_ver: RECT,
    pub ver_value: RECT,
    pub row_offline: RECT,
    pub row_license: RECT,
    // 底部
    pub done: RECT,
    pub status: RECT,
}

fn contains(r: RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

/// 未激活分组的控件矩形是空矩形，不能落进 contains（默认 RECT 的 0..12 角落会误命中）
fn hits(r: RECT, x: i32, y: i32) -> bool {
    r.right > r.left && r.bottom > r.top && contains(r, x, y)
}

fn inflate(r: RECT, d: i32) -> RECT {
    RECT {
        left: r.left - d,
        top: r.top - d,
        right: r.right + d,
        bottom: r.bottom + d,
    }
}

fn wide_mode(w: i32, s: f32) -> bool {
    w as f32 / s >= SIDEBAR_BREAKPOINT
}

fn header_bottom(w: i32, s: f32) -> i32 {
    if wide_mode(w, s) {
        ui::px(HEADER_WIDE_H, s)
    } else {
        ui::px(HEADER_NARROW_H, s)
    }
}

/// 分组内容总高（逻辑像素，含底部留白与脚注），超出视口时滚动
pub fn group_content_h(group: usize) -> f32 {
    match group {
        0 => 10.0 * ROW_H + 16.0,
        1 => 3.0 * ROW_H + 12.0 + 20.0 + 16.0,
        2 => 2.0 * ROW_H + 12.0 + 20.0 + 16.0,
        3 => 3.0 * ROW_H + GAP + ROW_H2 + 16.0 + 18.0 + 4.0 + 2.0 * ROW_H2 + 16.0,
        4 => 3.0 * ROW_H + 16.0,
        _ => 0.0,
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

/// 当前窗口尺寸与分组下可滚动的最大偏移（物理像素），0 表示无需滚动
pub fn max_scroll(w: i32, h: i32, s: f32, group: usize) -> i32 {
    let view_h = h - ui::px(FOOTER_H, s) - header_bottom(w, s);
    (ui::px(group_content_h(group), s) - view_h).max(0)
}

/// 滚动条几何；内容不超出视口时返回 None
pub fn scrollbar(app: &App, w: i32, h: i32) -> Option<Scrollbar> {
    let s = app.scale;
    let group = app.settings_group.min(GROUP_COUNT - 1);
    let view_h = h - ui::px(FOOTER_H, s) - header_bottom(w, s);
    let content_h = ui::px(group_content_h(group), s);
    if content_h <= view_h {
        return None;
    }
    let track = RECT {
        left: w - ui::px(18.0, s),
        top: header_bottom(w, s) + ui::px(4.0, s),
        right: w - ui::px(4.0, s),
        bottom: h - ui::px(FOOTER_H, s) - ui::px(4.0, s),
    };
    ui::scrollbar_geom(track, content_h, view_h, app.settings_scroll, s)
}

/// 把滚动偏移限制在当前尺寸与分组允许的范围内
fn clamp_scroll(app: &mut App, w: i32, h: i32) -> i32 {
    let group = app.settings_group.min(GROUP_COUNT - 1);
    let max = max_scroll(w, h, app.scale, group);
    if app.settings_scroll > max {
        app.settings_scroll = max;
    }
    if app.settings_scroll < 0 {
        app.settings_scroll = 0;
    }
    app.settings_scroll
}

fn scroll_to(app: &mut App, target: i32, w: i32, h: i32) {
    let group = app.settings_group.min(GROUP_COUNT - 1);
    let max = max_scroll(w, h, app.scale, group);
    let target = target.clamp(0, max);
    if target != app.settings_scroll {
        app.settings_scroll = target;
        invalidate(app);
    }
}

fn scroll_by(app: &mut App, delta: i32, w: i32, h: i32) {
    let cur = app.settings_scroll;
    scroll_to(app, cur + delta, w, h);
}

fn switch_group(app: &mut App, target: usize) {
    let target = target % GROUP_COUNT;
    if app.settings_recording {
        app.settings_recording = false;
        app.resume_hotkey();
    }
    if app.settings_group != target {
        app.settings_group = target;
        app.settings_scroll = 0;
        app.settings_note = None;
        invalidate(app);
    }
}

pub fn layout(w: i32, h: i32, s: f32, scroll: i32, group: usize) -> Layout {
    let group = group.min(GROUP_COUNT - 1);
    let wide = wide_mode(w, s);
    let side_w = if wide { ui::px(SIDEBAR_W, s) } else { 0 };
    let card_l = side_w + ui::px(24.0, s);
    let card_r = w - ui::px(24.0, s);
    let label_left = card_l + ui::px(16.0, s);
    let row_h = ui::px(ROW_H, s);
    let rh52 = ui::px(ROW_H2, s);
    let gap = ui::px(GAP, s);

    let footer_top = h - ui::px(FOOTER_H, s);
    let footer = RECT {
        left: side_w,
        top: footer_top,
        right: w,
        bottom: h,
    };
    let viewport = RECT {
        left: side_w,
        top: header_bottom(w, s),
        right: w,
        bottom: footer_top,
    };

    let sidebar;
    let mut nav = [RECT::default(); GROUP_COUNT];
    let title;
    let desc;
    let close;
    if wide {
        sidebar = RECT {
            left: 0,
            top: 0,
            right: side_w,
            bottom: h,
        };
        let nl = ui::px(12.0, s);
        let nr = side_w - ui::px(12.0, s);
        let nh = ui::px(32.0, s);
        let n0 = ui::px(72.0, s);
        let ngap = ui::px(4.0, s);
        for (i, item) in nav.iter_mut().enumerate() {
            let top = n0 + i as i32 * (nh + ngap);
            *item = RECT {
                left: nl,
                top,
                right: nr,
                bottom: top + nh,
            };
        }
        let cd = ui::px(28.0, s);
        close = RECT {
            left: w - ui::px(24.0, s) - cd,
            top: ui::px(16.0, s),
            right: w - ui::px(24.0, s),
            bottom: ui::px(16.0, s) + cd,
        };
        title = RECT {
            left: card_l,
            top: ui::px(18.0, s),
            right: card_r - ui::px(40.0, s),
            bottom: ui::px(44.0, s),
        };
        desc = RECT {
            left: card_l,
            top: ui::px(42.0, s),
            right: card_r,
            bottom: ui::px(64.0, s),
        };
    } else {
        sidebar = RECT::default();
        let tabs_l = ui::px(24.0, s);
        let tabs_r = w - ui::px(24.0, s);
        let tabs_top = ui::px(48.0, s);
        let tabs_h = ui::px(32.0, s);
        let tgap = ui::px(2.0, s);
        let tab_w = (tabs_r - tabs_l - tgap * (GROUP_COUNT as i32 - 1)) / GROUP_COUNT as i32;
        for (i, item) in nav.iter_mut().enumerate() {
            let left = tabs_l + i as i32 * (tab_w + tgap);
            let right = if i + 1 == GROUP_COUNT {
                tabs_r
            } else {
                left + tab_w
            };
            *item = RECT {
                left,
                top: tabs_top,
                right,
                bottom: tabs_top + tabs_h,
            };
        }
        let cd = ui::px(28.0, s);
        close = RECT {
            left: w - ui::px(24.0, s) - cd,
            top: ui::px(10.0, s),
            right: w - ui::px(24.0, s),
            bottom: ui::px(10.0, s) + cd,
        };
        title = RECT {
            left: tabs_l,
            top: ui::px(88.0, s),
            right: tabs_r - ui::px(120.0, s),
            bottom: ui::px(113.0, s),
        };
        desc = RECT {
            left: tabs_l,
            top: ui::px(111.0, s),
            right: tabs_r,
            bottom: ui::px(131.0, s),
        };
    }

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
    let status = RECT {
        left: card_l,
        top: footer_top,
        right: done.left - ui::px(12.0, s),
        bottom: h,
    };

    // 控件 helper：内容区按滚动偏移整体上移，绘制时裁剪到 viewport
    let dy = -scroll;
    let ct = viewport.top + dy;
    let row = |top: i32, i: i32| -> RECT {
        RECT {
            left: card_l,
            top: top + i * row_h,
            right: card_r,
            bottom: top + (i + 1) * row_h,
        }
    };
    let card_top = RECT {
        left: card_l,
        top: ct,
        right: card_r,
        bottom: ct,
    };
    let hotkey_for = |row: RECT| -> RECT {
        let hk_w = ui::px(140.0, s);
        let hk_h = ui::px(28.0, s);
        let top = row.top + (row_h - hk_h) / 2;
        RECT {
            left: card_r - ui::px(14.0, s) - hk_w,
            top,
            right: card_r - ui::px(14.0, s),
            bottom: top + hk_h,
        }
    };
    let segs_n = |row: RECT, n: usize, seg_w: f32| -> Vec<RECT> {
        let w_ = ui::px(seg_w, s);
        let seg_h = ui::px(26.0, s);
        let seg_right = card_r - ui::px(14.0, s);
        let seg_top = row.top + (row_h - seg_h) / 2;
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            let right = seg_right - (n as i32 - 1 - i as i32) * w_;
            out.push(RECT {
                left: right - w_,
                top: seg_top,
                right,
                bottom: seg_top + seg_h,
            });
        }
        out
    };
    let segs = |row: RECT| -> [RECT; 4] {
        let v = segs_n(row, 4, 56.0);
        [v[0], v[1], v[2], v[3]]
    };
    let toggle_for = |row: RECT| -> RECT {
        let tw = ui::px(44.0, s);
        let th = ui::px(24.0, s);
        let top = row.top + (row_h - th) / 2;
        RECT {
            left: card_r - ui::px(14.0, s) - tw,
            top,
            right: card_r - ui::px(14.0, s),
            bottom: top + th,
        }
    };
    let btn_for = |row: RECT, row_h_total: i32, bw: f32, bh: f32| -> RECT {
        let w_ = ui::px(bw, s);
        let h_ = ui::px(bh, s);
        let top = row.top + (row_h_total - h_) / 2;
        RECT {
            left: card_r - ui::px(14.0, s) - w_,
            top,
            right: card_r - ui::px(14.0, s),
            bottom: top + h_,
        }
    };

    let mut cards = [RECT::default(); 3];
    let mut card_count = 0usize;
    let mut danger_caption = RECT::default();
    let mut footnote = RECT::default();
    let mut row_hotkey = RECT::default();
    let mut hotkey = RECT::default();
    let mut row_auto = RECT::default();
    let mut toggle_auto = RECT::default();
    let mut row_pause = RECT::default();
    let mut toggle_pause = RECT::default();
    let mut row_update_auto = RECT::default();
    let mut toggle_update_auto = RECT::default();
    let mut row_update_check = RECT::default();
    let mut btn_update_check = RECT::default();
    let mut row_preset = RECT::default();
    let mut seg_preset = [RECT::default(); 3];
    let mut row_mode = RECT::default();
    let mut seg_mode = [RECT::default(); 3];
    let mut row_pos = RECT::default();
    let mut seg_pos = [RECT::default(); 2];
    let mut row_cols = RECT::default();
    let mut seg_cols = [RECT::default(); 3];
    let mut row_style = RECT::default();
    let mut seg_style = [RECT::default(); 2];
    let mut row_rules = RECT::default();
    let mut toggle_rules = RECT::default();
    let mut row_clean = RECT::default();
    let mut toggle_clean = RECT::default();
    let mut row_custom = RECT::default();
    let mut btn_custom = RECT::default();
    let mut row_mask = RECT::default();
    let mut toggle_mask = RECT::default();
    let mut row_burn = RECT::default();
    let mut seg_burn = [RECT::default(); 4];
    let mut row_limit = RECT::default();
    let mut seg_limit = [RECT::default(); 4];
    let mut row_retention = RECT::default();
    let mut seg_retention = [RECT::default(); 4];
    let mut row_maxmb = RECT::default();
    let mut seg_maxmb = [RECT::default(); 4];
    let mut row_clear = RECT::default();
    let mut clear = RECT::default();
    let mut row_reset = RECT::default();
    let mut reset = RECT::default();
    let mut row_dir = RECT::default();
    let mut open_dir = RECT::default();
    let mut row_ver = RECT::default();
    let mut ver_value = RECT::default();
    let mut row_offline = RECT::default();
    let mut row_license = RECT::default();

    let note_rect = |card: RECT| -> RECT {
        RECT {
            left: label_left,
            top: card.bottom + ui::px(12.0, s),
            right: card_r,
            bottom: card.bottom + ui::px(32.0, s),
        }
    };

    match group {
        0 => {
            let c1 = RECT { bottom: ct + 10 * row_h, ..card_top };
            cards[0] = c1;
            card_count = 1;
            row_hotkey = row(ct, 0);
            row_auto = row(ct, 1);
            row_pause = row(ct, 2);
            row_update_auto = row(ct, 3);
            row_update_check = row(ct, 4);
            row_preset = row(ct, 5);
            row_mode = row(ct, 6);
            row_pos = row(ct, 7);
            row_cols = row(ct, 8);
            row_style = row(ct, 9);
            hotkey = hotkey_for(row_hotkey);
            toggle_auto = toggle_for(row_auto);
            toggle_pause = toggle_for(row_pause);
            toggle_update_auto = toggle_for(row_update_auto);
            btn_update_check = btn_for(row_update_check, row_h, 88.0, 28.0);
            let pv = segs_n(row_preset, 3, 60.0);
            for (i, r) in seg_preset.iter_mut().enumerate() {
                *r = pv[i];
            }
            let pv = segs_n(row_mode, 3, 72.0);
            for (i, r) in seg_mode.iter_mut().enumerate() {
                *r = pv[i];
            }
            let pv = segs_n(row_pos, 2, 64.0);
            for (i, r) in seg_pos.iter_mut().enumerate() {
                *r = pv[i];
            }
            let pv = segs_n(row_cols, 3, 64.0);
            for (i, r) in seg_cols.iter_mut().enumerate() {
                *r = pv[i];
            }
            let pv = segs_n(row_style, 2, 64.0);
            for (i, r) in seg_style.iter_mut().enumerate() {
                *r = pv[i];
            }
        }
        1 => {
            let c1 = RECT { bottom: ct + 3 * row_h, ..card_top };
            cards[0] = c1;
            card_count = 1;
            row_rules = row(ct, 0);
            row_clean = row(ct, 1);
            row_custom = row(ct, 2);
            toggle_rules = toggle_for(row_rules);
            toggle_clean = toggle_for(row_clean);
            btn_custom = btn_for(row_custom, row_h, 88.0, 28.0);
            footnote = note_rect(c1);
        }
        2 => {
            let c1 = RECT { bottom: ct + 2 * row_h, ..card_top };
            cards[0] = c1;
            card_count = 1;
            row_mask = row(ct, 0);
            row_burn = row(ct, 1);
            toggle_mask = toggle_for(row_mask);
            seg_burn = segs(row_burn);
            footnote = note_rect(c1);
        }
        3 => {
            // 卡片 1：历史上限 / 历史保留 / 容量上限
            let c1 = RECT { bottom: ct + 3 * row_h, ..card_top };
            // 卡片 2：存储位置（常规操作）
            let c2t = ct + 3 * row_h + gap;
            let c2 = RECT {
                left: card_l,
                top: c2t,
                right: card_r,
                bottom: c2t + rh52,
            };
            // 危险操作分区：与常规卡片拉开间距 + 独立标题 + 红底卡片，收纳清空全部历史与恢复默认设置
            let cap_t = c2t + rh52 + ui::px(16.0, s);
            let cap_b = cap_t + ui::px(18.0, s);
            let c3t = cap_b + ui::px(4.0, s);
            let c3 = RECT {
                left: card_l,
                top: c3t,
                right: card_r,
                bottom: c3t + 2 * rh52,
            };
            cards[0] = c1;
            cards[1] = c2;
            cards[2] = c3;
            card_count = 3;
            danger_caption = RECT {
                left: label_left,
                top: cap_t,
                right: card_r,
                bottom: cap_b,
            };
            row_limit = row(ct, 0);
            row_retention = row(ct, 1);
            row_maxmb = row(ct, 2);
            seg_limit = segs(row_limit);
            seg_retention = segs(row_retention);
            seg_maxmb = segs(row_maxmb);
            row_dir = c2;
            open_dir = btn_for(row_dir, rh52, 96.0, 30.0);
            row_clear = RECT {
                left: card_l,
                top: c3t,
                right: card_r,
                bottom: c3t + rh52,
            };
            row_reset = RECT {
                left: card_l,
                top: c3t + rh52,
                right: card_r,
                bottom: c3t + 2 * rh52,
            };
            clear = btn_for(row_clear, rh52, 68.0, 28.0);
            reset = btn_for(row_reset, rh52, 76.0, 28.0);
        }
        4 => {
            let c1 = RECT { bottom: ct + 3 * row_h, ..card_top };
            cards[0] = c1;
            card_count = 1;
            row_ver = row(ct, 0);
            row_offline = row(ct, 1);
            row_license = row(ct, 2);
            ver_value = RECT {
                left: card_r - ui::px(160.0, s),
                top: row_ver.top,
                right: card_r - ui::px(14.0, s),
                bottom: row_ver.bottom,
            };
        }
        _ => {}
    }

    Layout {
        wide,
        sidebar,
        nav,
        close,
        footer,
        viewport,
        title,
        desc,
        cards,
        card_count,
        danger_caption,
        footnote,
        row_hotkey,
        hotkey,
        row_auto,
        toggle_auto,
        row_pause,
        toggle_pause,
        row_update_auto,
        toggle_update_auto,
        row_update_check,
        btn_update_check,
        row_preset,
        seg_preset,
        row_mode,
        seg_mode,
        row_pos,
        seg_pos,
        row_cols,
        seg_cols,
        row_style,
        seg_style,
        row_rules,
        toggle_rules,
        row_clean,
        toggle_clean,
        row_custom,
        btn_custom,
        row_mask,
        toggle_mask,
        row_burn,
        seg_burn,
        row_limit,
        seg_limit,
        row_retention,
        seg_retention,
        row_maxmb,
        seg_maxmb,
        row_clear,
        clear,
        row_reset,
        reset,
        row_dir,
        open_dir,
        row_ver,
        ver_value,
        row_offline,
        row_license,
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
    segs: &[RECT],
    labels: &[&str],
    selected: usize,
    s: f32,
) {
    if segs.is_empty() {
        return;
    }
    let th = &app.legacy_theme;
    let track = RECT {
        left: segs[0].left,
        top: segs[0].top,
        right: segs[segs.len() - 1].right,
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
        if let Some(label) = labels.get(i) {
            let color = if i == selected { th.selected_text } else { th.text };
            ui::draw_text(hdc, label, *seg, &app.fonts.badge, color, DT_CENTER | DT_VCENTER);
        }
    }
}

fn two_line(row: RECT, s: f32) -> (RECT, RECT) {
    let left = row.left + ui::px(16.0, s);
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

/// 卡片区与当前分组的全部设置行；外层已按 viewport 裁剪
unsafe fn paint_body(app: &App, hdc: HDC, l: &Layout, s: f32, group: usize) {
    let th = &app.legacy_theme;
    let label_left = l.cards[0].left + ui::px(16.0, s);
    let sep_h = ui::px(1.0, s).max(1);

    for (ci, c) in l.cards.iter().take(l.card_count).enumerate() {
        // 第 3 张卡片（仅存储与清理组）是危险操作区，用低饱和红底与常规卡片区分
        let bg = if group == 3 && ci == 2 { th.danger_bg } else { th.field };
        ui::fill_round(hdc, *c, ui::px(12.0, s), bg);
    }
    // 行分隔线画在每一行底边内侧
    let sep_at = |y: i32, card: RECT| {
        ui::fill_rect(
            hdc,
            RECT {
                left: card.left + ui::px(16.0, s),
                top: y - sep_h,
                right: card.right - ui::px(16.0, s),
                bottom: y,
            },
            th.separator,
        );
    };

    let draw_label = |text: &str, row: RECT, right: i32, font: &windows::Win32::Graphics::Gdi::HFONT| {
        ui::draw_text(
            hdc,
            text,
            RECT {
                left: row.left + ui::px(16.0, s),
                top: row.top,
                right,
                bottom: row.bottom,
            },
            font,
            th.text,
            DT_LEFT | DT_VCENTER,
        );
    };

    match group {
        0 => {
            sep_at(l.row_auto.top, l.cards[0]);
            sep_at(l.row_pause.top, l.cards[0]);
            sep_at(l.row_update_auto.top, l.cards[0]);
            sep_at(l.row_update_check.top, l.cards[0]);
            sep_at(l.row_preset.top, l.cards[0]);
            sep_at(l.row_mode.top, l.cards[0]);
            sep_at(l.row_pos.top, l.cards[0]);
            sep_at(l.row_cols.top, l.cards[0]);
            sep_at(l.row_style.top, l.cards[0]);
            draw_label("呼出快捷键", l.row_hotkey, l.hotkey.left - ui::px(12.0, s), &app.fonts.body);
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
            let (t, d) = two_line(l.row_auto, s);
            ui::draw_text(hdc, "开机自启动", t, &app.fonts.body, th.text, DT_LEFT | DT_VCENTER);
            ui::draw_text(hdc, "登录 Windows 后自动运行", d, &app.fonts.small, th.secondary, DT_LEFT | DT_VCENTER);
            draw_toggle(hdc, l.toggle_auto, app.autostart_enabled(), th, s);
            let (t, d) = two_line(l.row_pause, s);
            ui::draw_text(hdc, "暂停监听", t, &app.fonts.body, th.text, DT_LEFT | DT_VCENTER);
            ui::draw_text(hdc, "开启后不再记录新的复制内容", d, &app.fonts.small, th.secondary, DT_LEFT | DT_VCENTER);
            draw_toggle(hdc, l.toggle_pause, app.paused, th, s);
            let (t, d) = two_line(l.row_update_auto, s);
            ui::draw_text(hdc, "自动更新", t, &app.fonts.body, th.text, DT_LEFT | DT_VCENTER);
            ui::draw_text(hdc, "后台自动检查 GitHub 新版本并更新重启", d, &app.fonts.small, th.secondary, DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
            draw_toggle(hdc, l.toggle_update_auto, app.config.auto_update, th, s);
            let ut = RECT {
                left: label_left,
                top: l.row_update_check.top + ui::px(4.0, s),
                right: l.btn_update_check.left - ui::px(10.0, s),
                bottom: l.row_update_check.top + ui::px(24.0, s),
            };
            let ud = RECT {
                left: label_left,
                top: l.row_update_check.top + ui::px(23.0, s),
                right: l.btn_update_check.left - ui::px(10.0, s),
                bottom: l.row_update_check.bottom - ui::px(4.0, s),
            };
            ui::draw_text(hdc, "检查更新", ut, &app.fonts.body, th.text, DT_LEFT | DT_VCENTER);
            ui::draw_text(hdc, &app.update_status, ud, &app.fonts.small, th.secondary, DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
            draw_button(
                hdc,
                l.btn_update_check,
                if app.update_busy { "检查中…" } else { "检查更新" },
                th.bg,
                th.text,
                Some(th.separator),
                app,
            );
            // 快捷键方案：三个预设（当前为自定义时均不选中）
            draw_label("快捷键方案", l.row_preset, l.seg_preset[0].left - ui::px(10.0, s), &app.fonts.body);
            let preset_sel = if app.settings_recording {
                999
            } else {
                app.hotkey_preset_index().unwrap_or(999)
            };
            draw_segment(app, hdc, &l.seg_preset, &["Alt+V", "Alt+Q", "Win+V"], preset_sel, s);
            // 窗口形态：浮窗 / 左侧边栏 / 右侧边栏
            draw_label("窗口形态", l.row_mode, l.seg_mode[0].left - ui::px(10.0, s), &app.fonts.body);
            draw_segment(
                app,
                hdc,
                &l.seg_mode,
                &["浮窗", "左侧边栏", "右侧边栏"],
                app.config.window_mode as usize,
                s,
            );
            // 浮窗位置（仅浮窗形态生效）
            draw_label("浮窗位置", l.row_pos, l.seg_pos[0].left - ui::px(10.0, s), &app.fonts.body);
            draw_segment(
                app,
                hdc,
                &l.seg_pos,
                &["居中", "鼠标"],
                app.config.panel_pos as usize,
                s,
            );
            // 列表分栏
            draw_label("列表分栏", l.row_cols, l.seg_cols[0].left - ui::px(10.0, s), &app.fonts.body);
            draw_segment(
                app,
                hdc,
                &l.seg_cols,
                &["单栏", "双栏", "自动"],
                match ui::cols_mode(app.config.panel_cols) {
                    2 => 1,
                    0 => 2,
                    _ => 0,
                },
                s,
            );
            // 界面风格：苹果风（0.12 默认）/ 极简
            draw_label("界面风格", l.row_style, l.seg_style[0].left - ui::px(10.0, s), &app.fonts.body);
            draw_segment(
                app,
                hdc,
                &l.seg_style,
                &["苹果风", "极简"],
                app.config.ui_style as usize,
                s,
            );
        }
        1 => {
            sep_at(l.row_clean.top, l.cards[0]);
            sep_at(l.row_custom.top, l.cards[0]);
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
            let (t, d) = two_line(l.row_custom, s);
            ui::draw_text(hdc, "自定义规则", t, &app.fonts.body, th.text, DT_LEFT | DT_VCENTER);
            ui::draw_text(
                hdc,
                &format!(
                    "按关键词追加标签或自动置顶（已保存 {} 条）",
                    app.config.custom_rules.len()
                ),
                d,
                &app.fonts.small,
                th.secondary,
                DT_LEFT | DT_VCENTER,
            );
            draw_button(hdc, l.btn_custom, "管理…", th.bg, th.text, Some(th.separator), app);
            ui::draw_text(
                hdc,
                GROUP_1_FOOTNOTE,
                l.footnote,
                &app.fonts.small,
                th.secondary,
                DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS,
            );
        }
        2 => {
            sep_at(l.row_burn.top, l.cards[0]);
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
            draw_label("敏感自动清除", l.row_burn, l.seg_burn[0].left - ui::px(10.0, s), &app.fonts.body);
            let burn_selected = BURN_OPTIONS
                .iter()
                .position(|&n| n == app.config.burn_secs)
                .unwrap_or(0);
            draw_segment(app, hdc, &l.seg_burn, &["关闭", "30秒", "1分", "5分"], burn_selected, s);
            ui::draw_text(
                hdc,
                GROUP_2_FOOTNOTE,
                l.footnote,
                &app.fonts.small,
                th.secondary,
                DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS,
            );
        }
        3 => {
            sep_at(l.row_retention.top, l.cards[0]);
            sep_at(l.row_maxmb.top, l.cards[0]);
            sep_at(l.row_reset.top, l.cards[2]);
            // 危险操作分区标题
            ui::draw_text(
                hdc,
                "危险操作",
                l.danger_caption,
                &app.fonts.badge,
                th.danger_text,
                DT_LEFT | DT_VCENTER,
            );
            draw_label("历史上限", l.row_limit, l.seg_limit[0].left - ui::px(10.0, s), &app.fonts.body);
            let limit_selected = HISTORY_LIMITS
                .iter()
                .position(|&n| n == app.config.history_limit)
                .unwrap_or(1);
            draw_segment(
                app,
                hdc,
                &l.seg_limit,
                &[
                    &HISTORY_LIMITS[0].to_string(),
                    &HISTORY_LIMITS[1].to_string(),
                    &HISTORY_LIMITS[2].to_string(),
                    &HISTORY_LIMITS[3].to_string(),
                ],
                limit_selected,
                s,
            );
            draw_label("历史保留", l.row_retention, l.seg_retention[0].left - ui::px(10.0, s), &app.fonts.body);
            let ret_selected = RETENTION_DAYS
                .iter()
                .position(|&n| n == app.config.retention_days)
                .unwrap_or(3);
            draw_segment(app, hdc, &l.seg_retention, &["7天", "30天", "90天", "永久"], ret_selected, s);
            draw_label("容量上限", l.row_maxmb, l.seg_maxmb[0].left - ui::px(10.0, s), &app.fonts.body);
            let mb_selected = MAX_MB_OPTIONS
                .iter()
                .position(|&n| n == app.config.max_mb)
                .unwrap_or(3);
            draw_segment(app, hdc, &l.seg_maxmb, &["50M", "100M", "200M", "不限"], mb_selected, s);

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

            let (t, d) = two_line(l.row_reset, s);
            ui::draw_text(hdc, "恢复默认设置", t, &app.fonts.body, th.text, DT_LEFT | DT_VCENTER);
            ui::draw_text(
                hdc,
                "重置全部设置项并立即生效，不删除历史",
                d,
                &app.fonts.small,
                th.secondary,
                DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS,
            );
            draw_button(hdc, l.reset, "恢复默认", th.danger_fill, WHITE, None, app);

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
        4 => {
            sep_at(l.row_offline.top, l.cards[0]);
            sep_at(l.row_license.top, l.cards[0]);
            draw_label("版本", l.row_ver, l.ver_value.left - ui::px(10.0, s), &app.fonts.body);
            let ver = format!("轻贴 v{}", env!("CARGO_PKG_VERSION"));
            ui::draw_text(hdc, &ver, l.ver_value, &app.fonts.meta, th.secondary, DT_RIGHT | DT_VCENTER);
            let (t, d) = two_line(l.row_offline, s);
            ui::draw_text(hdc, "数据本地化", t, &app.fonts.body, th.text, DT_LEFT | DT_VCENTER);
            ui::draw_text(
                hdc,
                "剪贴板只存本机不上云；仅更新检查/下载访问 GitHub",
                d,
                &app.fonts.small,
                th.secondary,
                DT_LEFT | DT_VCENTER,
            );
            let (t, d) = two_line(l.row_license, s);
            ui::draw_text(hdc, "开源许可", t, &app.fonts.body, th.text, DT_LEFT | DT_VCENTER);
            ui::draw_text(
                hdc,
                "MIT License · 源码与问题反馈见 GitHub 仓库",
                d,
                &app.fonts.small,
                th.secondary,
                DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS,
            );
        }
        _ => {}
    }
}

unsafe fn paint_content(app: &App, hdc: HDC, w: i32, h: i32) {
    let th = &app.legacy_theme;
    let s = app.scale;
    let group = app.settings_group.min(GROUP_COUNT - 1);
    let scroll = app.settings_scroll.clamp(0, max_scroll(w, h, s, group));
    let l = layout(w, h, s, scroll, group);

    let bg = RECT {
        left: 0,
        top: 0,
        right: w,
        bottom: h,
    };
    ui::fill_rect(hdc, bg, th.bg);

    // 导航：宽模式左侧分组栏，窄模式顶部标签
    if l.wide {
        ui::fill_rect(hdc, l.sidebar, th.field);
        let sep_w = ui::px(1.0, s).max(1);
        ui::fill_rect(
            hdc,
            RECT {
                left: l.sidebar.right,
                top: 0,
                right: l.sidebar.right + sep_w,
                bottom: h,
            },
            th.separator,
        );
        ui::draw_text(
            hdc,
            "设置",
            RECT {
                left: ui::px(22.0, s),
                top: ui::px(22.0, s),
                right: l.sidebar.right - ui::px(12.0, s),
                bottom: ui::px(48.0, s),
            },
            &app.fonts.heading,
            th.text,
            DT_LEFT | DT_VCENTER,
        );
        for (i, item) in l.nav.iter().enumerate() {
            let selected = i == group;
            if selected {
                ui::fill_round(hdc, *item, ui::px(8.0, s), th.selected);
            }
            let text_rect = RECT {
                left: item.left + ui::px(12.0, s),
                top: item.top,
                right: item.right - ui::px(8.0, s),
                bottom: item.bottom,
            };
            ui::draw_text(
                hdc,
                GROUP_NAMES[i],
                text_rect,
                if selected { &app.fonts.semibold } else { &app.fonts.body },
                if selected { th.selected_text } else { th.text },
                DT_LEFT | DT_VCENTER,
            );
        }
    } else {
        // 标题「设置」
        ui::draw_text(
            hdc,
            "设置",
            RECT {
                left: ui::px(24.0, s),
                top: ui::px(8.0, s),
                right: l.close.left - ui::px(12.0, s),
                bottom: ui::px(38.0, s),
            },
            &app.fonts.heading,
            th.text,
            DT_LEFT | DT_VCENTER,
        );
        // 顶部标签条：整条轨道 + 选中胶囊
        let track = RECT {
            left: l.nav[0].left,
            top: l.nav[0].top,
            right: l.nav[GROUP_COUNT - 1].right,
            bottom: l.nav[0].bottom,
        };
        ui::fill_round(hdc, track, ui::px(10.0, s), th.field);
        for (i, item) in l.nav.iter().enumerate() {
            let selected = i == group;
            if selected {
                let inner = RECT {
                    left: item.left + ui::px(2.0, s),
                    top: item.top + ui::px(2.0, s),
                    right: item.right - ui::px(2.0, s),
                    bottom: item.bottom - ui::px(2.0, s),
                };
                ui::fill_round(hdc, inner, ui::px(8.0, s), th.selected);
            }
            ui::draw_text(
                hdc,
                GROUP_NAMES[i],
                *item,
                &app.fonts.badge,
                if selected { th.selected_text } else { th.text },
                DT_CENTER | DT_VCENTER,
            );
        }
    }

    // 当前分组标题与说明
    ui::draw_text(hdc, GROUP_NAMES[group], l.title, &app.fonts.heading, th.text, DT_LEFT | DT_VCENTER);
    ui::draw_text(
        hdc,
        GROUP_DESCS[group],
        l.desc,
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
    paint_body(app, hdc, &l, s, group);
    let _ = RestoreDC(hdc, saved);

    // 底部操作条（固定）
    let sep_h = ui::px(1.0, s).max(1);
    ui::fill_rect(
        hdc,
        RECT {
            left: l.footer.left + ui::px(24.0, s),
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
        // 语义统一（Issue #5）：全部设置即时生效并落盘，「关闭」只是收起窗口
        let hint = format!("更改即时生效并保存在本机 · v{}", env!("CARGO_PKG_VERSION"));
        ui::draw_text(
            hdc,
            &hint,
            l.status,
            &app.fonts.small,
            th.secondary,
            DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS,
        );
    }
    draw_button(hdc, l.done, "关闭", th.selected, th.selected_text, None, app);

    // 自绘滚动条：仅在内容超出视口时出现
    if let Some(sb) = scrollbar(app, w, h) {
        ui::draw_scrollbar(
            hdc,
            &sb,
            s,
            th.scroll_bar,
            app.settings_drag.is_some() || app.settings_scroll_hover,
        );
    }

    // 外框描边最后画，避免被侧栏底色盖住
    ui::stroke_round(hdc, bg, ui::px(14.0, s), th.separator, 1);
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
    clamp_scroll(app, w, h);
    let group = app.settings_group.min(GROUP_COUNT - 1);
    let l = layout(w, h, s, app.settings_scroll, group);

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
                scroll_by(app, -page, w, h);
            } else if y >= sb.thumb.bottom {
                scroll_by(app, page, w, h);
            }
            return;
        }
    }

    // 分组导航（侧栏项或顶部标签）
    for (i, item) in l.nav.iter().enumerate() {
        if contains(*item, x, y) {
            switch_group(app, i);
            return;
        }
    }

    if contains(l.close, x, y) || contains(l.done, x, y) {
        app.close_settings();
        return;
    }
    if y >= l.footer.top || y < l.viewport.top || x < l.viewport.left {
        return;
    }

    // 通用
    if hits(l.row_hotkey, x, y) || hits(l.hotkey, x, y) {
        if !app.settings_recording {
            app.suspend_hotkey();
            app.settings_recording = true;
            app.settings_note = Some((
                "请按下 Alt / Ctrl / Shift / Win 组合键，按 Esc 取消".into(),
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
    // 快捷键方案三预设
    for (i, seg) in l.seg_preset.iter().enumerate() {
        if hits(*seg, x, y) {
            let (m, v, label) = crate::HOTKEY_PRESETS[i];
            match app.apply_hotkey(m, v) {
                Ok(()) => {
                    let msg = if crate::is_win_v_preset(m, v) {
                        "呼出快捷键已切换为 Win+V（轻贴运行期间接管系统剪贴板历史）".into()
                    } else {
                        format!("呼出快捷键已切换为 {label}")
                    };
                    app.settings_note = Some((msg, false));
                }
                Err(e) => app.settings_note = Some((e, true)),
            }
            invalidate(app);
            return;
        }
    }
    // 窗口形态：浮窗 / 左侧边栏 / 右侧边栏
    for (i, seg) in l.seg_mode.iter().enumerate() {
        if hits(*seg, x, y) {
            app.set_window_mode(i as u32);
            let msg = match i {
                1 => "窗口形态已改为左侧边栏：贴左全高，鼠标贴近左边缘可悬停唤出，移开自动收起"
                    .into(),
                2 => "窗口形态已改为右侧边栏：贴右全高，鼠标贴近右边缘可悬停唤出，移开自动收起"
                    .into(),
                _ => "窗口形态已切回标准浮窗".into(),
            };
            app.settings_note = Some((msg, false));
            invalidate(app);
            return;
        }
    }
    // 浮窗位置（仅浮窗形态生效）
    for (i, seg) in l.seg_pos.iter().enumerate() {
        if hits(*seg, x, y) {
            app.set_panel_pos(i as u32);
            let label = ["屏幕居中", "鼠标指针位置"][i];
            app.settings_note = Some((format!("浮窗位置已改为{label}"), false));
            invalidate(app);
            return;
        }
    }
    // 列表分栏
    for (i, seg) in l.seg_cols.iter().enumerate() {
        if hits(*seg, x, y) {
            let cols = [1u32, 2, 0][i.min(2)];
            app.set_panel_cols(cols);
            app.settings_note = Some((
                match cols {
                    2 => "列表已切换为双栏显示".into(),
                    0 => "列表已切换为自动分栏（按宽度 1/2/3 列）".into(),
                    _ => "列表已切换为单栏显示".into(),
                },
                false,
            ));
            invalidate(app);
            return;
        }
    }
    // 界面风格：苹果风 / 极简（仅切换外观，功能与数据共用 0.12 后端）
    for (i, seg) in l.seg_style.iter().enumerate() {
        if hits(*seg, x, y) {
            app.config.ui_style = i as u32;
            app.config.save(&app.store.data_dir);
            let _ = PostMessageW(
                Some(app.hwnd),
                crate::WM_APPLY_UI_STYLE,
                WPARAM(i),
                LPARAM(0),
            );
            return;
        }
    }
    if hits(l.row_update_auto, x, y) || hits(inflate(l.toggle_update_auto, ui::px(6.0, s)), x, y) {
        let on = !app.config.auto_update;
        app.set_auto_update_enabled(on);
        app.settings_note = Some((
            if on {
                "已开启自动更新".into()
            } else {
                "已关闭自动更新".into()
            },
            false,
        ));
        invalidate(app);
        return;
    }
    if hits(inflate(l.btn_update_check, ui::px(4.0, s)), x, y) {
        app.manual_check_update();
        app.settings_note = None;
        invalidate(app);
        return;
    }
    if hits(l.row_auto, x, y) || hits(inflate(l.toggle_auto, ui::px(6.0, s)), x, y) {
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
    if hits(l.row_pause, x, y) || hits(inflate(l.toggle_pause, ui::px(6.0, s)), x, y) {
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

    // 内容处理
    if hits(l.row_rules, x, y) || hits(inflate(l.toggle_rules, ui::px(6.0, s)), x, y) {
        let on = !app.config.auto_rules;
        app.set_auto_rules(on);
        app.settings_note = Some((
            if on { "已开启自动规则".into() } else { "已关闭自动规则".into() },
            false,
        ));
        invalidate(app);
        return;
    }
    if hits(l.row_clean, x, y) || hits(inflate(l.toggle_clean, ui::px(6.0, s)), x, y) {
        let on = !app.config.clean_links;
        app.set_clean_links(on);
        app.settings_note = Some((
            if on { "已开启链接净化".into() } else { "已关闭链接净化".into() },
            false,
        ));
        invalidate(app);
        return;
    }
    if hits(l.row_custom, x, y) || hits(inflate(l.btn_custom, ui::px(4.0, s)), x, y) {
        crate::legacy::rulesdlg::open(app);
        return;
    }

    // 隐私
    if hits(l.row_mask, x, y) || hits(inflate(l.toggle_mask, ui::px(6.0, s)), x, y) {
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
        if hits(*seg, x, y) {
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

    // 存储与清理
    for (i, seg) in l.seg_limit.iter().enumerate() {
        if hits(*seg, x, y) {
            let n = HISTORY_LIMITS[i];
            app.set_history_limit(n);
            app.settings_note = Some((format!("历史上限已改为 {n} 条"), false));
            invalidate(app);
            return;
        }
    }
    for (i, seg) in l.seg_retention.iter().enumerate() {
        if hits(*seg, x, y) {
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
        if hits(*seg, x, y) {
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
    if hits(inflate(l.clear, ui::px(4.0, s)), x, y) {
        let cleared = app.clear_all_with_confirm(app.settings_hwnd);
        if cleared {
            app.settings_note = Some(("已清空全部历史".into(), false));
        }
        invalidate(app);
        return;
    }
    if hits(inflate(l.reset, ui::px(4.0, s)), x, y) {
        let reset = app.restore_defaults_with_confirm(app.settings_hwnd);
        if reset {
            app.settings_note = Some(("已恢复默认设置，全部改动即时生效".into(), false));
        }
        invalidate(app);
        return;
    }
    if hits(inflate(l.open_dir, ui::px(4.0, s)), x, y) {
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
    let (w, h) = client_size(app.settings_hwnd);
    let group = app.settings_group.min(GROUP_COUNT - 1);
    // Tab / Shift+Tab、← / → 切换分组；设置即时生效，切换只重绘
    match vk {
        0x09 => {
            let shift = (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
            let next = if shift {
                (group + GROUP_COUNT - 1) % GROUP_COUNT
            } else {
                (group + 1) % GROUP_COUNT
            };
            switch_group(app, next);
            return true;
        }
        0x25 => {
            switch_group(app, (group + GROUP_COUNT - 1) % GROUP_COUNT);
            return true;
        }
        0x27 => {
            switch_group(app, (group + 1) % GROUP_COUNT);
            return true;
        }
        _ => {}
    }
    if max_scroll(w, h, s, group) == 0 {
        return false;
    }
    let view_h = h - ui::px(FOOTER_H, s) - header_bottom(w, s);
    let page = (view_h - ui::px(40.0, s)).max(ui::px(44.0, s));
    match vk {
        0x21 => scroll_by(app, -page, w, h),             // PageUp
        0x22 => scroll_by(app, page, w, h),              // PageDown
        0x24 => scroll_to(app, 0, w, h),                 // Home
        0x23 => scroll_to(app, max_scroll(w, h, s, group), w, h), // End
        0x26 => scroll_by(app, -ui::px(44.0, s), w, h),  // Up
        0x28 => scroll_by(app, ui::px(44.0, s), w, h),   // Down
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
            crate::dlog(app, &format!("settings click x={x} y={y} group={} scroll={}", app.settings_group, app.settings_scroll));
            handle_click(app, x, y);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            if let Some(grab) = app.settings_drag {
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let s = app.scale;
                let (w, h) = client_size(hwnd);
                let group = app.settings_group.min(GROUP_COUNT - 1);
                if let Some(sb) = scrollbar(app, w, h) {
                    let thumb_top = y - grab;
                    app.settings_scroll = ui::scroll_from_thumb_top(sb.track, sb.content_h, sb.view_h, thumb_top, s)
                        .clamp(0, max_scroll(w, h, s, group));
                    invalidate(app);
                }
                return LRESULT(0);
            }
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let (w, h) = client_size(hwnd);
            let hover = scrollbar(app, w, h)
                .map(|sb| ui::scrollbar_hit(&sb, x, y))
                .unwrap_or(false);
            if hover != app.settings_scroll_hover {
                app.settings_scroll_hover = hover;
                invalidate(app);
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
            if app.settings_scroll_hover {
                app.settings_scroll_hover = false;
                invalidate(app);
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
            let (w, h) = client_size(hwnd);
            let step = ui::px(WHEEL_STEP, app.scale);
            scroll_by(app, -(delta / 120) * step, w, h);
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
            clamp_scroll(app, w, h);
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
            let l = layout(w, h, s, 0, app.settings_group.min(GROUP_COUNT - 1));
            // 仅标题条可拖动窗口：宽模式为内容区顶部的分组标题带，窄模式为「设置」标题行；
            // 分组导航与内容区保持 HTCLIENT，否则控件收不到点击
            let drag_band = if l.wide {
                y < l.viewport.top && x >= l.sidebar.right && !contains(l.close, x, y)
            } else {
                !contains(l.close, x, y) && y < l.nav[0].top && y >= ui::px(6.0, s)
            };
            if drag_band {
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
    let class_name = w!("QingTieSettingsV11");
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
#[cfg(test)]
mod legacy_update_layout_tests {
    use super::*;

    #[test]
    fn general_group_new_update_rows_fit_card_and_scroll_height() {
        for &s in &[1.0f32, 1.25, 1.5, 2.0] {
            for (sw, sh) in [(WIN_W, WIN_H), (500.0, 480.0)] {
                let w = ui::px(sw, s);
                let h = ui::px(sh, s);
                let l = layout(w, h, s, 0, 0);
                assert_eq!(l.card_count, 1);
                for r in [
                    l.row_hotkey,
                    l.row_auto,
                    l.row_pause,
                    l.row_update_auto,
                    l.row_update_check,
                    l.row_preset,
                    l.row_mode,
                    l.row_pos,
                    l.row_cols,
                    l.row_style,
                ] {
                    assert!(r.top >= l.cards[0].top && r.bottom <= l.cards[0].bottom);
                }
                assert!(l.row_pause.bottom <= l.row_update_auto.top);
                assert!(l.row_update_auto.bottom <= l.row_update_check.top);
                assert!(l.row_update_check.bottom <= l.row_preset.top);
                assert!(l.toggle_update_auto.right <= l.row_update_auto.right);
                assert!(l.btn_update_check.right <= l.row_update_check.right);
                assert!(l.btn_update_check.left > l.row_update_check.left + ui::px(160.0, s));
                assert!(l.btn_update_check.top >= l.row_update_check.top);
                assert!(l.btn_update_check.bottom <= l.row_update_check.bottom);
                // 声明的内容总高足以容纳整张卡底部，超出视口部分由 max_scroll / 滚动条承接
                let used = (l.cards[0].bottom - l.viewport.top) as f32 / s;
                assert!(used <= group_content_h(0));
                let max_s = max_scroll(w, h, s, 0);
                assert!(max_s >= 0);
                // 滚到底部后最后一行完全进入视口，不破版
                let l_bottom = layout(w, h, s, max_s, 0);
                assert!(l_bottom.row_style.bottom <= l_bottom.viewport.bottom + ui::px(20.0, s));
            }
        }
    }
}
