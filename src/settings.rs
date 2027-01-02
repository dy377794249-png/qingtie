use std::mem::size_of;
use std::ptr;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW,
    DeleteObject, EndPaint, HBRUSH, HDC, HGDIOBJ, HFONT, IntersectClipRect, InvalidateRect,
    PAINTSTRUCT, RestoreDC, SRCCOPY, SaveDC, ScreenToClient, SelectObject, SetWindowOrgEx,
    CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, DEFAULT_CHARSET, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT,
    DT_RIGHT, DT_VCENTER, FF_DONTCARE, OUT_DEFAULT_PRECIS,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN,
    VK_CONTROL, VK_MENU, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetClientRect, GetWindowLongPtrW, GetWindowRect, LoadCursorW,
    PostMessageW, RegisterClassW, SetCursor, SetWindowLongPtrW, SetWindowPos, GWLP_USERDATA, HICON,
    IDC_ARROW, IDC_SIZENESW, IDC_SIZENS, IDC_SIZENWSE, IDC_SIZEWE, MINMAXINFO, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOZORDER, WINDOW_EX_STYLE, WINDOW_STYLE, WM_ACTIVATE, WM_CAPTURECHANGED,
    WM_CLOSE, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND, WM_EXITSIZEMOVE, WM_GETMINMAXINFO,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_MOVE,
    WM_NCHITTEST, WM_PAINT, WM_SETCURSOR, WM_SHOWWINDOW, WM_SIZE, WM_SYSCHAR, WM_SYSKEYDOWN,
    WNDCLASSW, WNDCLASS_STYLES,
};

use crate::anim;
use crate::glass;
use crate::model::{BURN_OPTIONS, HISTORY_LIMITS, MAX_MB_OPTIONS, RETENTION_DAYS};
use crate::ui::{self, Scrollbar};
use crate::visual::{Argb, Gfx, Palette, colorref, fade, mix, rgb};
use crate::App;

pub const WIN_W: f32 = 1100.0;
pub const WIN_H: f32 = 720.0;
pub const MIN_W: f32 = 420.0;
pub const MIN_H: f32 = 360.0;

/// 左侧分组栏宽度；窗口逻辑宽低于断点时改用顶部标签导航，避免挤压内容区
const SIDEBAR_W: f32 = 238.0;
const SIDEBAR_BREAKPOINT: f32 = 640.0;
/// 宽模式内容区标题高度（内容视口从 88 开始）
const HEADER_WIDE_H: f32 = 88.0;
/// 窄模式：标题 + 顶部标签 + 分组标题/说明，内容视口从 144 开始
const HEADER_NARROW_H: f32 = 144.0;
/// 固定底部操作条高度
const FOOTER_H: f32 = 62.0;
/// 滚轮一格滚动的距离
const WHEEL_STEP: f32 = 56.0;
/// 边缘可拖拽缩放的宽度
const RESIZE_BORDER: f32 = 6.0;
/// 设置窗外壳圆角半径（逻辑像素）——窗口区域 HRGN、玻璃圆角裁剪、外壳描边三处必须用同一个 `ui::px(SETTINGS_SHELL_R, scale)`
pub(crate) const SETTINGS_SHELL_R: f32 = 22.0;
const WM_MOUSELEAVE: u32 = 0x02A3;

const ROW_H: f32 = 55.0;
const ROW_H2: f32 = 56.0;
const GAP: f32 = 14.0;
/// 通用页两张白卡之间的纵向间距（逻辑像素）
const CARD_GAP0: f32 = 19.0;

// --- 设置控件动画 id（按控件在布局中的顺序固定，稳定可复用） ---
const TOGGLE_AUTO: u32 = 1;
const TOGGLE_PAUSE: u32 = 2;
const TOGGLE_RULES: u32 = 3;
const TOGGLE_CLEAN: u32 = 4;
const TOGGLE_MASK: u32 = 5;
const TOGGLE_UPDATE_AUTO: u32 = 6;
const SEG_PRESET: u32 = 1;
const SEG_MODE: u32 = 2;
const SEG_POS: u32 = 3;
const SEG_COLS: u32 = 4;
const SEG_BURN: u32 = 5;
const SEG_LIMIT: u32 = 6;
const SEG_RETENTION: u32 = 7;
const SEG_MAXMB: u32 = 8;
const SEG_STYLE: u32 = 9;

// --- 控件 id（hover / press 用 u8 编号；开关 10+id、分段 20+id，按钮独立编号） ---
const CTL_DONE: u8 = 1;
const CTL_CUSTOM: u8 = 2;
const CTL_OPEN_DIR: u8 = 3;
const CTL_CLEAR: u8 = 4;
const CTL_RESET: u8 = 5;
const CTL_HOTKEY: u8 = 6;
const CTL_UPDATE_CHECK: u8 = 7;
const fn ctl_toggle(id: u32) -> u8 {
    10 + id as u8
}
const fn ctl_seg(id: u32) -> u8 {
    20 + id as u8
}

// 交互态线程本地表：main.rs 未持有 settings_ui 字段，由本模块自持（窗口线程内单点使用）。
thread_local! {
    static UI: std::cell::Cell<UiState> = std::cell::Cell::new(UiState::default());
}
fn ui_state() -> UiState {
    UI.with(|c| c.get())
}
fn with_ui(f: impl FnOnce(&mut UiState)) {
    UI.with(|c| {
        let mut v = c.get();
        f(&mut v);
        c.set(v);
    });
}
// 记录最近一次已同步玻璃/阴影的主题，供 WM_PAINT 检测主题切换
thread_local! {
    static LAST_DARK: std::cell::Cell<Option<bool>> = std::cell::Cell::new(None);
}

pub const GROUP_COUNT: usize = 5;
pub const GROUP_NAMES: [&str; GROUP_COUNT] = ["通用", "内容处理", "隐私", "存储与清理", "关于"];
pub const GROUP_DESCS: [&str; GROUP_COUNT] = [
    "呼出方式、快捷键、窗口形态、自动更新与列表布局",
    "复制内容时自动做的整理与标记",
    "敏感信息在面板里的显示与留存",
    "历史保留多久、占用多少空间",
    "版本、数据存储与开源许可",
];
const GROUP_1_FOOTNOTE: &str = "内置规则始终生效；自定义规则按关键词追加标签或自动置顶。";
const GROUP_2_FOOTNOTE: &str = "遮罩只影响面板显示，history.json 已用 Windows 当前用户加密存储。";

const WHITE: Argb = rgb(255, 255, 255);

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
    /// 手动检查更新按钮行 + 右侧按钮
    pub row_update_check: RECT,
    pub btn_update_check: RECT,
    /// 快捷键方案三预设：Alt+V / Alt+Q / Win+V
    pub row_preset: RECT,
    pub seg_preset: [RECT; 3],
    /// 窗口形态：标准浮窗 / 左侧栏 / 右侧栏
    pub row_mode: RECT,
    pub seg_mode: [RECT; 3],
    /// 浮窗位置：屏幕中心 / 鼠标指针（仅浮窗形态生效）
    pub row_pos: RECT,
    pub seg_pos: [RECT; 2],
    /// 列表分栏：单栏 / 双栏 / 自动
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
        0 => 5.0 * ROW_H + CARD_GAP0 + 5.0 * ROW_H + 16.0,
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
        let cur_nav = app.anim.get_or(anim::K_SET_NAV, app.settings_group as f32);
        app.anim.set_from(anim::K_SET_NAV, cur_nav, target as f32);
        app.anim.set_from(anim::K_SET_CONTENT, 0.0, 1.0);
        app.settings_group = target;
        app.settings_scroll = 0;
        app.settings_note = None;
        invalidate(app);
    }
}

/// 开关滑块动画写入：从当前值平滑过渡到目标值
fn anim_toggle(app: &mut App, id: u32, on: bool) {
    let cur = app.anim.get_or(anim::toggle_key(id), if on { 1.0 } else { 0.0 });
    app.anim.set_from(anim::toggle_key(id), cur, if on { 1.0 } else { 0.0 });
}

/// 分段选中滑块动画写入：从当前值平滑过渡到目标选项索引
fn anim_seg(app: &mut App, id: u32, idx: usize) {
    let cur = app.anim.get_or(anim::seg_key(id), idx as f32);
    app.anim.set_from(anim::seg_key(id), cur, idx as f32);
}

// ---------------------------------------------------------------------------
// 可交互目标：鼠标点击 / 悬停 / 按压 / 键盘焦点共用同一份命中表
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Act {
    Nav(usize),
    Hotkey,
    SegPreset(usize),
    SegMode(usize),
    SegPos(usize),
    SegCols(usize),
    SegBurn(usize),
    SegLimit(usize),
    SegRetention(usize),
    SegMaxmb(usize),
    SegStyle(usize),
    ToggleAuto,
    TogglePause,
    ToggleRules,
    ToggleClean,
    ToggleMask,
    ToggleUpdateAuto,
    BtnUpdateCheck,
    BtnCustom,
    BtnOpenDir,
    BtnClear,
    BtnReset,
    BtnDone,
    Close,
}

fn ctl_id(act: Act) -> Option<u8> {
    match act {
        Act::Hotkey => Some(CTL_HOTKEY),
        Act::SegPreset(_) => Some(ctl_seg(SEG_PRESET)),
        Act::SegMode(_) => Some(ctl_seg(SEG_MODE)),
        Act::SegPos(_) => Some(ctl_seg(SEG_POS)),
        Act::SegCols(_) => Some(ctl_seg(SEG_COLS)),
        Act::SegBurn(_) => Some(ctl_seg(SEG_BURN)),
        Act::SegLimit(_) => Some(ctl_seg(SEG_LIMIT)),
        Act::SegRetention(_) => Some(ctl_seg(SEG_RETENTION)),
        Act::SegMaxmb(_) => Some(ctl_seg(SEG_MAXMB)),
        Act::SegStyle(_) => Some(ctl_seg(SEG_STYLE)),
        Act::ToggleAuto => Some(ctl_toggle(TOGGLE_AUTO)),
        Act::TogglePause => Some(ctl_toggle(TOGGLE_PAUSE)),
        Act::ToggleRules => Some(ctl_toggle(TOGGLE_RULES)),
        Act::ToggleClean => Some(ctl_toggle(TOGGLE_CLEAN)),
        Act::ToggleMask => Some(ctl_toggle(TOGGLE_MASK)),
        Act::ToggleUpdateAuto => Some(ctl_toggle(TOGGLE_UPDATE_AUTO)),
        Act::BtnUpdateCheck => Some(CTL_UPDATE_CHECK),
        Act::BtnCustom => Some(CTL_CUSTOM),
        Act::BtnOpenDir => Some(CTL_OPEN_DIR),
        Act::BtnClear => Some(CTL_CLEAR),
        Act::BtnReset => Some(CTL_RESET),
        Act::BtnDone | Act::Close => Some(CTL_DONE),
        Act::Nav(_) => None,
    }
}

/// 当前分组下全部可交互目标（导航在前，控件在后），供命中/悬停/焦点遍历
fn targets(app: &App, l: &Layout) -> Vec<(Act, RECT)> {
    targets_for(app.settings_group.min(GROUP_COUNT - 1), app.scale, l)
}

/// 纯函数版目标表：与 App 解耦，便于单测覆盖命中几何。
/// `group` 为分组下标，`s` 为 DPI 缩放，`l` 为当前布局。
fn targets_for(group: usize, s: f32, l: &Layout) -> Vec<(Act, RECT)> {
    let mut t: Vec<(Act, RECT)> = Vec::new();
    for (i, r) in l.nav.iter().enumerate() {
        t.push((Act::Nav(i), *r));
    }
    t.push((Act::Close, l.close));
    t.push((Act::BtnDone, l.done));
    let g = group.min(GROUP_COUNT - 1);
    let add = |t: &mut Vec<(Act, RECT)>, act: Act, r: RECT| {
        if r.right > r.left && r.bottom > r.top {
            t.push((act, r));
        }
    };
    match g {
        0 => {
            add(&mut t, Act::Hotkey, l.row_hotkey);
            for (i, r) in l.seg_preset.iter().enumerate() {
                t.push((Act::SegPreset(i), *r));
            }
            for (i, r) in l.seg_mode.iter().enumerate() {
                t.push((Act::SegMode(i), *r));
            }
            for (i, r) in l.seg_pos.iter().enumerate() {
                t.push((Act::SegPos(i), *r));
            }
            for (i, r) in l.seg_cols.iter().enumerate() {
                t.push((Act::SegCols(i), *r));
            }
            for (i, r) in l.seg_style.iter().enumerate() {
                t.push((Act::SegStyle(i), *r));
            }
            // 开关整行可点：行矩形覆盖标题、副标题与开关本体
            add(&mut t, Act::ToggleAuto, l.row_auto);
            add(&mut t, Act::TogglePause, l.row_pause);
            add(&mut t, Act::ToggleUpdateAuto, l.row_update_auto);
            add(&mut t, Act::BtnUpdateCheck, inflate(l.btn_update_check, ui::px(4.0, s)));
        }
        1 => {
            add(&mut t, Act::ToggleRules, l.row_rules);
            add(&mut t, Act::ToggleClean, l.row_clean);
            add(&mut t, Act::BtnCustom, inflate(l.btn_custom, ui::px(4.0, s)));
        }
        2 => {
            add(&mut t, Act::ToggleMask, l.row_mask);
            for (i, r) in l.seg_burn.iter().enumerate() {
                t.push((Act::SegBurn(i), *r));
            }
        }
        3 => {
            for (i, r) in l.seg_limit.iter().enumerate() {
                t.push((Act::SegLimit(i), *r));
            }
            for (i, r) in l.seg_retention.iter().enumerate() {
                t.push((Act::SegRetention(i), *r));
            }
            for (i, r) in l.seg_maxmb.iter().enumerate() {
                t.push((Act::SegMaxmb(i), *r));
            }
            add(&mut t, Act::BtnOpenDir, inflate(l.open_dir, ui::px(4.0, s)));
            add(&mut t, Act::BtnClear, inflate(l.clear, ui::px(4.0, s)));
            add(&mut t, Act::BtnReset, inflate(l.reset, ui::px(4.0, s)));
        }
        _ => {}
    }
    t
}

/// 控件三态：(hover, pressed, focused)
fn ctl_state(app: &App, l: &Layout, ctl: u8) -> (bool, bool, bool) {
    let st = ui_state();
    let hov = st.hover_ctl == Some(ctl);
    let prv = st.press_ctl == Some(ctl);
    let foc = if st.focus_zone == 2 {
        targets(app, l).get(st.focus_idx).and_then(|(a, _)| ctl_id(*a)) == Some(ctl)
    } else {
        false
    };
    (hov, prv, foc)
}

/// 目标命中：返回目标在 targets 表中的下标与动作
fn hit_target(app: &App, l: &Layout, x: i32, y: i32) -> Option<(usize, Act, RECT)> {
    for (i, (act, r)) in targets(app, l).iter().enumerate() {
        if hits(*r, x, y) {
            return Some((i, *act, *r));
        }
    }
    None
}

/// 执行某个交互动作（鼠标点击与键盘 Enter/Space 共用）
unsafe fn activate(app: &mut App, act: Act) {
    match act {
        Act::Nav(i) => switch_group(app, i),
        Act::Hotkey => {
            if !app.settings_recording {
                app.suspend_hotkey();
                app.settings_recording = true;
                app.settings_note = Some((
                    "请按下 Alt / Ctrl / Shift / Win 组合键，按 Esc 取消".into(),
                    false,
                ));
            }
            invalidate(app);
        }
        Act::SegPreset(i) => {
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
            anim_seg(app, SEG_PRESET, i);
            invalidate(app);
        }
        Act::SegMode(i) => {
            app.set_window_mode(i as u32);
            let msg = match i {
                1 => "窗口形态已改为左侧栏：贴左全高，鼠标贴近左边缘可悬停唤出，移开自动收起"
                    .into(),
                2 => "窗口形态已改为右侧栏：贴右全高，鼠标贴近右边缘可悬停唤出，移开自动收起"
                    .into(),
                _ => "窗口形态已切回标准浮窗".into(),
            };
            app.settings_note = Some((msg, false));
            anim_seg(app, SEG_MODE, i);
            invalidate(app);
        }
        Act::SegPos(i) => {
            app.set_panel_pos(i as u32);
            let label = ["屏幕中心", "鼠标指针"][i];
            app.settings_note = Some((format!("浮窗位置已改为{label}"), false));
            anim_seg(app, SEG_POS, i);
            invalidate(app);
        }
        Act::SegCols(i) => {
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
            anim_seg(app, SEG_COLS, i);
            invalidate(app);
        }
        Act::SegStyle(i) => {
            // 功能与数据共用 0.12 后端，仅切换外观；配置持久化后投递主窗口异步重建窗口
            app.config.ui_style = i as u32;
            app.config.save(&app.store.data_dir);
            let _ = PostMessageW(
                Some(app.hwnd),
                crate::WM_APPLY_UI_STYLE,
                WPARAM(i),
                LPARAM(0),
            );
        }
        Act::SegBurn(i) => {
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
            anim_seg(app, SEG_BURN, i);
            invalidate(app);
        }
        Act::SegLimit(i) => {
            let n = HISTORY_LIMITS[i];
            app.set_history_limit(n);
            app.settings_note = Some((format!("历史上限已改为 {n} 条"), false));
            anim_seg(app, SEG_LIMIT, i);
            invalidate(app);
        }
        Act::SegRetention(i) => {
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
            anim_seg(app, SEG_RETENTION, i);
            invalidate(app);
        }
        Act::SegMaxmb(i) => {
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
            anim_seg(app, SEG_MAXMB, i);
            invalidate(app);
        }
        Act::ToggleAuto => {
            let on = !app.autostart_enabled();
            app.settings_note = Some(match app.set_autostart(on) {
                Ok(()) => (
                    if on { "已开启开机自启动".into() } else { "已关闭开机自启动".into() },
                    false,
                ),
                Err(e) => (e, true),
            });
            anim_toggle(app, TOGGLE_AUTO, on);
            invalidate(app);
        }
        Act::ToggleUpdateAuto => {
            let on = !app.config.auto_update;
            app.set_auto_update_enabled(on);
            app.settings_note = Some((
                if on {
                    "已开启自动更新：后台自动检查 GitHub 新版本并更新重启".into()
                } else {
                    "已关闭自动更新，不再自动下载或重启".into()
                },
                false,
            ));
            anim_toggle(app, TOGGLE_UPDATE_AUTO, on);
            invalidate(app);
        }
        Act::BtnUpdateCheck => {
            app.manual_check_update();
            app.settings_note = None;
            invalidate(app);
        }
        Act::TogglePause => {
            app.toggle_paused();
            app.settings_note = Some((
                if app.paused {
                    "已暂停监听，不再记录新的复制内容".into()
                } else {
                    "已恢复监听".into()
                },
                false,
            ));
            anim_toggle(app, TOGGLE_PAUSE, app.paused);
            invalidate(app);
        }
        Act::ToggleRules => {
            let on = !app.config.auto_rules;
            app.set_auto_rules(on);
            app.settings_note = Some((
                if on { "已开启自动规则".into() } else { "已关闭自动规则".into() },
                false,
            ));
            anim_toggle(app, TOGGLE_RULES, on);
            invalidate(app);
        }
        Act::ToggleClean => {
            let on = !app.config.clean_links;
            app.set_clean_links(on);
            app.settings_note = Some((
                if on { "已开启链接净化".into() } else { "已关闭链接净化".into() },
                false,
            ));
            anim_toggle(app, TOGGLE_CLEAN, on);
            invalidate(app);
        }
        Act::ToggleMask => {
            let on = !app.config.mask_sensitive;
            app.set_mask_sensitive(on);
            app.settings_note = Some((
                if on { "已开启敏感信息遮罩".into() } else { "已关闭敏感信息遮罩".into() },
                false,
            ));
            anim_toggle(app, TOGGLE_MASK, on);
            invalidate(app);
        }
        Act::BtnCustom => {
            crate::rulesdlg::open(app);
        }
        Act::BtnOpenDir => {
            app.open_data_dir();
        }
        Act::BtnClear => {
            let cleared = app.clear_all_with_confirm(app.settings_hwnd);
            if cleared {
                app.settings_note = Some(("已清空全部历史".into(), false));
            }
            invalidate(app);
        }
        Act::BtnReset => {
            let reset = app.restore_defaults_with_confirm(app.settings_hwnd);
            if reset {
                app.settings_note = Some(("已恢复默认设置，全部改动即时生效".into(), false));
            }
            invalidate(app);
        }
        Act::BtnDone | Act::Close => {
            app.close_settings();
        }
    }
}

/// 把键盘焦点落到 targets 表中的某个下标（导航在前）
fn focus_to(targets: &[Act], idx: usize) {
    let idx = idx.min(targets.len().saturating_sub(1));
    let zone = if matches!(targets[idx], Act::Nav(_)) { 1 } else { 2 };
    with_ui(|st| {
        st.focus_zone = zone;
        st.focus_idx = idx;
    });
}

fn clear_focus() {
    with_ui(|st| {
        st.focus_zone = 0;
        st.focus_idx = 0;
    });
}

pub fn layout(w: i32, h: i32, s: f32, scroll: i32, group: usize) -> Layout {
    let group = group.min(GROUP_COUNT - 1);
    let wide = wide_mode(w, s);
    let side_w = if wide { ui::px(SIDEBAR_W, s) } else { 0 };
    let card_l = side_w + ui::px(24.0, s);
    let card_r = w - ui::px(24.0, s);
    let label_left = card_l + ui::px(18.0, s);
    let row_h = ui::px(ROW_H, s);
    let rh52 = ui::px(ROW_H2, s);
    let gap = ui::px(GAP, s);
    let gap0 = ui::px(CARD_GAP0, s);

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
        let nh = ui::px(37.0, s);
        let n0 = ui::px(80.0, s);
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
        let cd = ui::px(34.0, s);
        close = RECT {
            left: w - ui::px(24.0, s) - cd,
            top: ui::px(18.0, s),
            right: w - ui::px(24.0, s),
            bottom: ui::px(18.0, s) + cd,
        };
        title = RECT {
            left: card_l,
            top: ui::px(20.0, s),
            right: card_r - ui::px(48.0, s),
            bottom: ui::px(54.0, s),
        };
        desc = RECT {
            left: card_l,
            top: ui::px(54.0, s),
            right: card_r,
            bottom: ui::px(76.0, s),
        };
    } else {
        sidebar = RECT::default();
        let tabs_l = ui::px(24.0, s);
        let tabs_r = w - ui::px(24.0, s);
        let tabs_top = ui::px(52.0, s);
        let tabs_h = ui::px(34.0, s);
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
        let cd = ui::px(34.0, s);
        close = RECT {
            left: w - ui::px(24.0, s) - cd,
            top: ui::px(10.0, s),
            right: w - ui::px(24.0, s),
            bottom: ui::px(10.0, s) + cd,
        };
        title = RECT {
            left: tabs_l,
            top: ui::px(92.0, s),
            right: tabs_r - ui::px(120.0, s),
            bottom: ui::px(118.0, s),
        };
        desc = RECT {
            left: tabs_l,
            top: ui::px(116.0, s),
            right: tabs_r,
            bottom: ui::px(136.0, s),
        };
    }

    // 底部操作条固定在窗口底边，不随内容滚动
    let done_w = ui::px(88.0, s);
    let done_h = ui::px(33.0, s);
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
            left: card_r - ui::px(18.0, s) - hk_w,
            top,
            right: card_r - ui::px(18.0, s),
            bottom: top + hk_h,
        }
    };
    let segs_n = |row: RECT, n: usize, seg_w: f32| -> Vec<RECT> {
        let w_ = ui::px(seg_w, s);
        let seg_h = ui::px(31.0, s);
        let seg_right = card_r - ui::px(18.0, s);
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
        let v = segs_n(row, 4, 62.0);
        [v[0], v[1], v[2], v[3]]
    };
    let toggle_for = |row: RECT| -> RECT {
        let tw = ui::px(51.0, s);
        let th = ui::px(31.0, s);
        let top = row.top + (row_h - th) / 2;
        RECT {
            left: card_r - ui::px(18.0, s) - tw,
            top,
            right: card_r - ui::px(18.0, s),
            bottom: top + th,
        }
    };
    let btn_for = |row: RECT, row_h_total: i32, bw: f32, bh: f32| -> RECT {
        let w_ = ui::px(bw, s);
        let h_ = ui::px(bh, s);
        let top = row.top + (row_h_total - h_) / 2;
        RECT {
            left: card_r - ui::px(18.0, s) - w_,
            top,
            right: card_r - ui::px(18.0, s),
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
            // 通用页两张白卡：卡 1 五行（呼出快捷键 / 开机自启动 / 暂停监听 / 自动更新 / 检查更新），
            // 卡 2 五行（快捷键方案 / 窗口形态 / 浮窗位置 / 列表分栏 / 界面风格）；超出视口时沿用自绘滚动条
            let c1 = RECT { bottom: ct + 5 * row_h, ..card_top };
            let c2t = ct + 5 * row_h + gap0;
            let c2 = RECT {
                left: card_l,
                top: c2t,
                right: card_r,
                bottom: c2t + 5 * row_h,
            };
            cards[0] = c1;
            cards[1] = c2;
            card_count = 2;
            row_hotkey = row(ct, 0);
            row_auto = row(ct, 1);
            row_pause = row(ct, 2);
            row_update_auto = row(ct, 3);
            row_update_check = row(ct, 4);
            row_preset = row(c2t, 0);
            row_mode = row(c2t, 1);
            row_pos = row(c2t, 2);
            row_cols = row(c2t, 3);
            row_style = row(c2t, 4);
            hotkey = hotkey_for(row_hotkey);
            toggle_auto = toggle_for(row_auto);
            toggle_pause = toggle_for(row_pause);
            toggle_update_auto = toggle_for(row_update_auto);
            btn_update_check = btn_for(row_update_check, row_h, 96.0, 32.0);
            let pv = segs_n(row_preset, 3, 64.0);
            for (i, r) in seg_preset.iter_mut().enumerate() {
                *r = pv[i];
            }
            let pv = segs_n(row_mode, 3, 78.0);
            for (i, r) in seg_mode.iter_mut().enumerate() {
                *r = pv[i];
            }
            let pv = segs_n(row_pos, 2, 84.0);
            for (i, r) in seg_pos.iter_mut().enumerate() {
                *r = pv[i];
            }
            let pv = segs_n(row_cols, 3, 64.0);
            for (i, r) in seg_cols.iter_mut().enumerate() {
                *r = pv[i];
            }
            let pv = segs_n(row_style, 2, 84.0);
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
            btn_custom = btn_for(row_custom, row_h, 92.0, 32.0);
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
            open_dir = btn_for(row_dir, rh52, 104.0, 33.0);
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
            clear = btn_for(row_clear, rh52, 76.0, 33.0);
            reset = btn_for(row_reset, rh52, 84.0, 33.0);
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
                right: card_r - ui::px(18.0, s),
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

// ---------------------------------------------------------------------------
// 绘制辅助
// ---------------------------------------------------------------------------

enum ButtonKind {
    Primary,
    Danger,
    Secondary,
}

unsafe fn draw_button(
    g: &Option<Gfx>,
    hdc: HDC,
    r: RECT,
    text: &str,
    p: &Palette,
    kind: ButtonKind,
    font: &HFONT,
    hover: bool,
    pressed: bool,
    focused: bool,
) {
    let base = match kind {
        ButtonKind::Primary => p.primary,
        ButtonKind::Danger => p.danger_fill,
        ButtonKind::Secondary => p.keycap_bg,
    };
    let fg = match kind {
        ButtonKind::Primary => p.primary_text,
        ButtonKind::Danger => WHITE,
        ButtonKind::Secondary => p.text,
    };
    let bg = if pressed {
        mix(base, rgb(0, 0, 0), 0.12)
    } else if hover {
        match kind {
            ButtonKind::Secondary => p.hover,
            _ => mix(base, WHITE, 0.10),
        }
    } else {
        base
    };
    // 按压轻微缩小
    let inset = if pressed { 1.5 } else { 0.0 };
    let rr = RECT {
        left: r.left + inset as i32,
        top: r.top + inset as i32,
        right: r.right - inset as i32,
        bottom: r.bottom - inset as i32,
    };
    if let Some(g) = g.as_ref() {
        if focused {
            g.stroke_round(
                (r.left - 2) as f32,
                (r.top - 2) as f32,
                (r.right - r.left + 4) as f32,
                (r.bottom - r.top + 4) as f32,
                12.0,
                2.0,
                p.focus_ring,
            );
        }
        g.fill_round(
            rr.left as f32,
            rr.top as f32,
            (rr.right - rr.left) as f32,
            (rr.bottom - rr.top) as f32,
            10.0,
            bg,
        );
        if matches!(kind, ButtonKind::Secondary) {
            g.stroke_round(
                rr.left as f32,
                rr.top as f32,
                (rr.right - rr.left) as f32,
                (rr.bottom - rr.top) as f32,
                10.0,
                1.0,
                p.keycap_border,
            );
        }
    }
    ui::draw_text(hdc, text, rr, font, colorref(fg), DT_CENTER | DT_VCENTER);
}

/// iOS 开关：轨道 51×31，滑块位置由 toggle_key(id) 动画驱动
unsafe fn draw_toggle(app: &App, g: &Option<Gfx>, r: RECT, on: bool, p: &Palette, id: u32) {
    let t = app
        .anim
        .get_or(anim::toggle_key(id), if on { 1.0 } else { 0.0 })
        .clamp(0.0, 1.0);
    let track = mix(p.track, p.track_on, t);
    let x = r.left as f32;
    let y = r.top as f32;
    let w = (r.right - r.left) as f32;
    let h = (r.bottom - r.top) as f32;
    if let Some(g) = g.as_ref() {
        g.fill_round(x, y, w, h, h / 2.0, track);
    }
    let kw = h - 4.0;
    let x0 = x + 2.0;
    let x1 = x + w - 2.0 - kw;
    let kx = x0 + (x1 - x0) * t;
    let ky = y + (h - kw) / 2.0;
    if let Some(g) = g.as_ref() {
        g.fill_circle(kx + kw / 2.0, ky + kw / 2.0, kw / 2.0, p.switch_knob);
        // 无阴影：1px 极淡描边让白色滑块在轨道上保持层次
        g.stroke_circle(
            kx + kw / 2.0,
            ky + kw / 2.0,
            kw / 2.0 - 0.5,
            1.0,
            p.separator,
        );
    }
}

/// 分段控件：等宽分段，选中滑块由 seg_key(id) 动画驱动
unsafe fn draw_segment(
    app: &App,
    g: &Option<Gfx>,
    hdc: HDC,
    segs: &[RECT],
    labels: &[&str],
    selected: usize,
    p: &Palette,
    id: u32,
) {
    if segs.is_empty() {
        return;
    }
    let n = segs.len();
    let track = RECT {
        left: segs[0].left,
        top: segs[0].top,
        right: segs[n - 1].right,
        bottom: segs[0].bottom,
    };
    if let Some(g) = g.as_ref() {
        g.fill_round(
            track.left as f32,
            track.top as f32,
            (track.right - track.left) as f32,
            (track.bottom - track.top) as f32,
            10.0,
            p.track,
        );
    }
    let idx = app
        .anim
        .get_or(anim::seg_key(id), selected as f32)
        .clamp(0.0, (n - 1) as f32);
    let i0 = idx.floor() as usize;
    let i1 = (i0 + 1).min(n - 1);
    let fr = idx - i0 as f32;
    let thumb_l = segs[i0].left as f32 + (segs[i1].left as f32 - segs[i0].left as f32) * fr;
    let seg_w = (segs[0].right - segs[0].left) as f32;
    let inset = 2.0;
    let thumb = RECT {
        left: (thumb_l + inset) as i32,
        top: track.top + 2,
        right: (thumb_l + seg_w - inset) as i32,
        bottom: track.bottom - 2,
    };
    if let Some(g) = g.as_ref() {
        g.fill_round(
            thumb.left as f32,
            thumb.top as f32,
            (thumb.right - thumb.left) as f32,
            (thumb.bottom - thumb.top) as f32,
            8.0,
            p.thumb,
        );
        // 无阴影：1px 极淡描边勾勒选中滑块
        g.stroke_round(
            thumb.left as f32,
            thumb.top as f32,
            (thumb.right - thumb.left) as f32,
            (thumb.bottom - thumb.top) as f32,
            8.0,
            1.0,
            p.separator,
        );
    }
    for (i, seg) in segs.iter().enumerate() {
        let Some(label) = labels.get(i) else { break };
        let sel = i == selected;
        let color = if sel { p.text } else { p.text_secondary };
        let font = if sel { &app.fonts.semibold } else { &app.fonts.badge };
        ui::draw_text(hdc, label, *seg, font, colorref(color), DT_CENTER | DT_VCENTER);
    }
}

/// 键帽胶囊（快捷键展示）
unsafe fn draw_keycap(
    app: &App,
    g: &Option<Gfx>,
    hdc: HDC,
    r: RECT,
    text: &str,
    p: &Palette,
    recording: bool,
) {
    if let Some(g) = g.as_ref() {
        g.fill_round(
            r.left as f32,
            r.top as f32,
            (r.right - r.left) as f32,
            (r.bottom - r.top) as f32,
            8.0,
            p.keycap_bg,
        );
        if recording {
            g.stroke_round(
                r.left as f32,
                r.top as f32,
                (r.right - r.left) as f32,
                (r.bottom - r.top) as f32,
                8.0,
                2.0,
                p.accent,
            );
        } else {
            g.stroke_round(
                r.left as f32,
                r.top as f32,
                (r.right - r.left) as f32,
                (r.bottom - r.top) as f32,
                8.0,
                1.0,
                p.keycap_border,
            );
        }
    }
    ui::draw_text(hdc, text, r, &app.fonts.meta, colorref(p.text), DT_CENTER | DT_VCENTER);
}

/// 生成椭圆（或圆）上的折线点列，用于细线图标描边
/// 左侧导航图标（0 通用 / 1 内容 / 2 隐私 / 3 存储 / 4 关于）：
/// 直接渲染 settings.html 第 2–6 个内联 SVG 原稿，18×18 逻辑像素 box，sw 按原稿（齿轮 1.75，其余 1.8）。
unsafe fn draw_nav_icon(
    g: &Option<Gfx>,
    idx: usize,
    cx: f32,
    cy: f32,
    color: crate::visual::Argb,
    s: f32,
) {
    let Some(g) = g.as_ref() else { return };
    let icon = match idx {
        0 => crate::svg_icons::SvgIcon::SetGear,
        1 => crate::svg_icons::SvgIcon::SetDoc,
        2 => crate::svg_icons::SvgIcon::SetShield,
        3 => crate::svg_icons::SvgIcon::Db,
        _ => crate::svg_icons::SvgIcon::SetInfo,
    };
    crate::svg_icons::draw(g, icon, cx, cy, 18.0 * s, color);
}

/// 品牌图标：定稿 settings.html `.app-icon`（28×28、圆角 8、蓝底 #0071E3 + 17×17 内联 SVG 白色剪贴板原稿）
unsafe fn draw_brand(g: &Option<Gfx>, r: RECT, p: &Palette) {
    let Some(g) = g.as_ref() else { return };
    let x = r.left as f32;
    let y = r.top as f32;
    let w = (r.right - r.left) as f32;
    let h = (r.bottom - r.top) as f32;
    let unit = w / 28.0; // 由 28 逻辑像素方块的物理边长推得 scale（f32，不取整）
    g.fill_round(x, y, w, h, 8.0 * unit, p.primary);
    crate::svg_icons::draw(
        g,
        crate::svg_icons::SvgIcon::BrandLogo,
        x + w * 0.5,
        y + h * 0.5,
        17.0 * unit,
        WHITE,
    );
}

fn two_line(row: RECT, s: f32) -> (RECT, RECT) {
    let left = row.left + ui::px(18.0, s);
    (
        RECT {
            left,
            top: row.top + ui::px(10.0, s),
            right: row.right - ui::px(70.0, s),
            bottom: row.top + ui::px(30.0, s),
        },
        RECT {
            left,
            top: row.top + ui::px(30.0, s),
            right: row.right - ui::px(70.0, s),
            bottom: row.top + ui::px(48.0, s),
        },
    )
}

/// 卡片区与当前分组的全部设置行；外层已按 viewport 裁剪
unsafe fn paint_body(app: &App, g: &Option<Gfx>, hdc: HDC, l: &Layout, s: f32, group: usize) {
    let p = Palette::of(app.theme.dark);
    let alpha = app.anim.get_or(anim::K_SET_CONTENT, 1.0).clamp(0.0, 1.0);
    let label_left = l.cards[0].left + ui::px(18.0, s);
    let sep_h = ui::px(1.0, s).max(1);

    // 开关整行反馈：hover 浅底 / press 略深一档 / focus 画 2px 焦点环；先画底再画文字与开关
    let row_tint = |g: &Option<Gfx>, row: RECT, ctl: u8| {
        let (hov, prv, foc) = ctl_state(app, l, ctl);
        if !hov && !prv && !foc {
            return;
        }
        let inset_x = ui::px(7.0, s);
        let inset_y = ui::px(3.0, s);
        let rr = RECT {
            left: row.left + inset_x,
            top: row.top + inset_y,
            right: row.right - inset_x,
            bottom: row.bottom - inset_y,
        };
        if let Some(g) = g.as_ref() {
            let bg = if prv {
                p.row_pressed
            } else if hov {
                p.hover
            } else {
                p.selected_soft
            };
            g.fill_round(
                rr.left as f32,
                rr.top as f32,
                (rr.right - rr.left) as f32,
                (rr.bottom - rr.top) as f32,
                11.0,
                bg,
            );
            if foc {
                g.stroke_round(
                    rr.left as f32,
                    rr.top as f32,
                    (rr.right - rr.left) as f32,
                    (rr.bottom - rr.top) as f32,
                    11.0,
                    2.0,
                    p.focus_ring,
                );
            }
        }
    };

    for (ci, c) in l.cards.iter().take(l.card_count).enumerate() {
        let bg = if group == 3 && ci == 2 {
            p.danger_bg
        } else if p.dark {
            p.content_bg
        } else {
            rgb(255, 255, 255)
        };
        if let Some(g) = g.as_ref() {
            g.fill_round(
                c.left as f32,
                c.top as f32,
                (c.right - c.left) as f32,
                (c.bottom - c.top) as f32,
                14.0,
                fade(bg, alpha),
            );
            g.stroke_round(
                c.left as f32,
                c.top as f32,
                (c.right - c.left) as f32,
                (c.bottom - c.top) as f32,
                14.0,
                1.0,
                p.hairline,
            );
        }
    }
    // 行分隔线画在每一行底边内侧，从标题文字起点开始 inset
    let sep_at = |y: i32, card: RECT| {
        if let Some(g) = g.as_ref() {
            g.fill_rect(
                label_left as f32,
                (y - sep_h) as f32,
                (card.right - label_left) as f32,
                sep_h as f32,
                p.separator,
            );
        }
    };

    let draw_label = |text: &str, row: RECT, right: i32, font: &HFONT| {
        ui::draw_text(
            hdc,
            text,
            RECT {
                left: row.left + ui::px(18.0, s),
                top: row.top,
                right,
                bottom: row.bottom,
            },
            font,
            colorref(p.text),
            DT_LEFT | DT_VCENTER,
        );
    };

    match group {
        0 => {
            sep_at(l.row_auto.top, l.cards[0]);
            sep_at(l.row_pause.top, l.cards[0]);
            sep_at(l.row_update_auto.top, l.cards[0]);
            sep_at(l.row_update_check.top, l.cards[0]);
            sep_at(l.row_mode.top, l.cards[1]);
            sep_at(l.row_pos.top, l.cards[1]);
            sep_at(l.row_cols.top, l.cards[1]);
            sep_at(l.row_style.top, l.cards[1]);
            // 呼出快捷键
            let (t, d) = two_line(l.row_hotkey, s);
            ui::draw_text(hdc, "呼出快捷键", t, &app.fonts.body, colorref(p.text), DT_LEFT | DT_VCENTER);
            ui::draw_text(hdc, "按一下快速打开剪贴板", d, &app.fonts.small, colorref(p.text_secondary), DT_LEFT | DT_VCENTER);
            let hk = if app.settings_recording { "请按下按键…" } else { &app.hotkey_text() };
            draw_keycap(app, g, hdc, l.hotkey, hk, p, app.settings_recording);
            row_tint(g, l.row_auto, ctl_toggle(TOGGLE_AUTO));
            let (t, d) = two_line(l.row_auto, s);
            ui::draw_text(hdc, "开机自启动", t, &app.fonts.body, colorref(p.text), DT_LEFT | DT_VCENTER);
            ui::draw_text(hdc, "登录 Windows 后自动运行", d, &app.fonts.small, colorref(p.text_secondary), DT_LEFT | DT_VCENTER);
            draw_toggle(app, g, l.toggle_auto, app.autostart_enabled(), p, TOGGLE_AUTO);
            row_tint(g, l.row_pause, ctl_toggle(TOGGLE_PAUSE));
            let (t, d) = two_line(l.row_pause, s);
            ui::draw_text(hdc, "暂停监听", t, &app.fonts.body, colorref(p.text), DT_LEFT | DT_VCENTER);
            ui::draw_text(hdc, "暂停记录新的复制内容", d, &app.fonts.small, colorref(p.text_secondary), DT_LEFT | DT_VCENTER);
            draw_toggle(app, g, l.toggle_pause, app.paused, p, TOGGLE_PAUSE);
            row_tint(g, l.row_update_auto, ctl_toggle(TOGGLE_UPDATE_AUTO));
            let (t, d) = two_line(l.row_update_auto, s);
            ui::draw_text(hdc, "自动更新", t, &app.fonts.body, colorref(p.text), DT_LEFT | DT_VCENTER);
            ui::draw_text(
                hdc,
                "后台自动检查 GitHub 新版本并下载更新重启",
                d,
                &app.fonts.small,
                colorref(p.text_secondary),
                DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS,
            );
            draw_toggle(app, g, l.toggle_update_auto, app.config.auto_update, p, TOGGLE_UPDATE_AUTO);
            row_tint(g, l.row_update_check, CTL_UPDATE_CHECK);
            let text_r = l.btn_update_check.left - ui::px(12.0, s);
            let ut = RECT {
                left: l.row_update_check.left + ui::px(18.0, s),
                right: text_r,
                top: l.row_update_check.top + ui::px(10.0, s),
                bottom: l.row_update_check.top + ui::px(30.0, s),
            };
            let ud = RECT {
                left: l.row_update_check.left + ui::px(18.0, s),
                right: text_r,
                top: l.row_update_check.top + ui::px(30.0, s),
                bottom: l.row_update_check.top + ui::px(48.0, s),
            };
            ui::draw_text(hdc, "检查更新", ut, &app.fonts.body, colorref(p.text), DT_LEFT | DT_VCENTER);
            ui::draw_text(
                hdc,
                &app.update_status,
                ud,
                &app.fonts.small,
                colorref(if app.update_status.starts_with("更新失败") { p.danger_text } else { p.text_secondary }),
                DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS,
            );
            let (hov, prv, foc) = ctl_state(app, l, CTL_UPDATE_CHECK);
            draw_button(
                &g,
                hdc,
                l.btn_update_check,
                if app.update_busy { "检查中…" } else { "检查更新" },
                p,
                ButtonKind::Secondary,
                &app.fonts.small,
                hov,
                prv,
                foc,
            );
            // 快捷键方案：三个预设（当前为自定义时均不选中）
            let (t, d) = two_line(l.row_preset, s);
            ui::draw_text(hdc, "快捷键方案", t, &app.fonts.body, colorref(p.text), DT_LEFT | DT_VCENTER);
            ui::draw_text(hdc, "切换呼出与唤起的按键组合", d, &app.fonts.small, colorref(p.text_secondary), DT_LEFT | DT_VCENTER);
            let preset_sel = if app.settings_recording {
                999
            } else {
                app.hotkey_preset_index().unwrap_or(999)
            };
            draw_segment(
                app,
                g,
                hdc,
                &l.seg_preset,
                &["Alt+V", "Alt+Q", "Win+V"],
                preset_sel,
                p,
                SEG_PRESET,
            );
            // 窗口形态：浮窗 / 左侧栏 / 右侧栏
            let (t, d) = two_line(l.row_mode, s);
            ui::draw_text(hdc, "窗口形态", t, &app.fonts.body, colorref(p.text), DT_LEFT | DT_VCENTER);
            ui::draw_text(hdc, "剪贴板面板出现的位置与形态", d, &app.fonts.small, colorref(p.text_secondary), DT_LEFT | DT_VCENTER);
            draw_segment(
                app,
                g,
                hdc,
                &l.seg_mode,
                &["浮窗", "左侧栏", "右侧栏"],
                app.config.window_mode as usize,
                p,
                SEG_MODE,
            );
            // 浮窗位置（仅浮窗形态生效）
            let (t, d) = two_line(l.row_pos, s);
            ui::draw_text(hdc, "浮窗位置", t, &app.fonts.body, colorref(p.text), DT_LEFT | DT_VCENTER);
            ui::draw_text(hdc, "浮窗出现时参照的屏幕位置", d, &app.fonts.small, colorref(p.text_secondary), DT_LEFT | DT_VCENTER);
            draw_segment(
                app,
                g,
                hdc,
                &l.seg_pos,
                &["屏幕中心", "鼠标指针"],
                app.config.panel_pos as usize,
                p,
                SEG_POS,
            );
            // 列表分栏
            let (t, d) = two_line(l.row_cols, s);
            ui::draw_text(hdc, "列表分栏", t, &app.fonts.body, colorref(p.text), DT_LEFT | DT_VCENTER);
            ui::draw_text(hdc, "剪贴板记录在面板中的排布方式", d, &app.fonts.small, colorref(p.text_secondary), DT_LEFT | DT_VCENTER);
            draw_segment(
                app,
                g,
                hdc,
                &l.seg_cols,
                &["单栏", "双栏", "自动"],
                match ui::cols_mode(app.config.panel_cols) {
                    2 => 1,
                    0 => 2,
                    _ => 0,
                },
                p,
                SEG_COLS,
            );
            // 界面风格：苹果风（0.12 默认）/ 0.11 Rust 极简
            let (t, d) = two_line(l.row_style, s);
            ui::draw_text(hdc, "界面风格", t, &app.fonts.body, colorref(p.text), DT_LEFT | DT_VCENTER);
            ui::draw_text(hdc, "切换后重启仍保留，功能与数据完全一致", d, &app.fonts.small, colorref(p.text_secondary), DT_LEFT | DT_VCENTER);
            draw_segment(
                app,
                g,
                hdc,
                &l.seg_style,
                &["苹果风", "极简"],
                app.config.ui_style as usize,
                p,
                SEG_STYLE,
            );
        }
        1 => {
            sep_at(l.row_clean.top, l.cards[0]);
            sep_at(l.row_custom.top, l.cards[0]);
            row_tint(g, l.row_rules, ctl_toggle(TOGGLE_RULES));
            let (t, d) = two_line(l.row_rules, s);
            ui::draw_text(hdc, "自动规则", t, &app.fonts.body, colorref(p.text), DT_LEFT | DT_VCENTER);
            ui::draw_text(
                hdc,
                "按来源打标签，验证码自动置顶",
                d,
                &app.fonts.small,
                colorref(p.text_secondary),
                DT_LEFT | DT_VCENTER,
            );
            draw_toggle(app, g, l.toggle_rules, app.config.auto_rules, p, TOGGLE_RULES);
            row_tint(g, l.row_clean, ctl_toggle(TOGGLE_CLEAN));
            let (t, d) = two_line(l.row_clean, s);
            ui::draw_text(hdc, "链接净化", t, &app.fonts.body, colorref(p.text), DT_LEFT | DT_VCENTER);
            ui::draw_text(
                hdc,
                "自动去掉 utm_*、spm 等追踪参数",
                d,
                &app.fonts.small,
                colorref(p.text_secondary),
                DT_LEFT | DT_VCENTER,
            );
            draw_toggle(app, g, l.toggle_clean, app.config.clean_links, p, TOGGLE_CLEAN);
            let (t, d) = two_line(l.row_custom, s);
            ui::draw_text(hdc, "自定义规则", t, &app.fonts.body, colorref(p.text), DT_LEFT | DT_VCENTER);
            ui::draw_text(
                hdc,
                &format!(
                    "按关键词追加标签或自动置顶（已保存 {} 条）",
                    app.config.custom_rules.len()
                ),
                d,
                &app.fonts.small,
                colorref(p.text_secondary),
                DT_LEFT | DT_VCENTER,
            );
            let (hov, prv, foc) = ctl_state(app, l, CTL_CUSTOM);
            draw_button(g, hdc, l.btn_custom, "管理…", p, ButtonKind::Secondary, &app.fonts.body, hov, prv, foc);
            ui::draw_text(
                hdc,
                GROUP_1_FOOTNOTE,
                l.footnote,
                &app.fonts.small,
                colorref(p.text_secondary),
                DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS,
            );
        }
        2 => {
            sep_at(l.row_burn.top, l.cards[0]);
            row_tint(g, l.row_mask, ctl_toggle(TOGGLE_MASK));
            let (t, d) = two_line(l.row_mask, s);
            ui::draw_text(hdc, "敏感信息遮罩", t, &app.fonts.body, colorref(p.text), DT_LEFT | DT_VCENTER);
            ui::draw_text(
                hdc,
                "手机号、证件、银行卡、密钥等打码",
                d,
                &app.fonts.small,
                colorref(p.text_secondary),
                DT_LEFT | DT_VCENTER,
            );
            draw_toggle(app, g, l.toggle_mask, app.config.mask_sensitive, p, TOGGLE_MASK);
            draw_label("敏感自动清除", l.row_burn, l.seg_burn[0].left - ui::px(10.0, s), &app.fonts.body);
            let burn_selected = BURN_OPTIONS
                .iter()
                .position(|&n| n == app.config.burn_secs)
                .unwrap_or(0);
            draw_segment(
                app,
                g,
                hdc,
                &l.seg_burn,
                &["关闭", "30秒", "1分", "5分"],
                burn_selected,
                p,
                SEG_BURN,
            );
            ui::draw_text(
                hdc,
                GROUP_2_FOOTNOTE,
                l.footnote,
                &app.fonts.small,
                colorref(p.text_secondary),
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
                colorref(p.danger_text),
                DT_LEFT | DT_VCENTER,
            );
            draw_label("历史上限", l.row_limit, l.seg_limit[0].left - ui::px(10.0, s), &app.fonts.body);
            let limit_selected = HISTORY_LIMITS
                .iter()
                .position(|&n| n == app.config.history_limit)
                .unwrap_or(1);
            draw_segment(
                app,
                g,
                hdc,
                &l.seg_limit,
                &[
                    &HISTORY_LIMITS[0].to_string(),
                    &HISTORY_LIMITS[1].to_string(),
                    &HISTORY_LIMITS[2].to_string(),
                    &HISTORY_LIMITS[3].to_string(),
                ],
                limit_selected,
                p,
                SEG_LIMIT,
            );
            draw_label("历史保留", l.row_retention, l.seg_retention[0].left - ui::px(10.0, s), &app.fonts.body);
            let ret_selected = RETENTION_DAYS
                .iter()
                .position(|&n| n == app.config.retention_days)
                .unwrap_or(3);
            draw_segment(
                app,
                g,
                hdc,
                &l.seg_retention,
                &["7天", "30天", "90天", "永久"],
                ret_selected,
                p,
                SEG_RETENTION,
            );
            draw_label("容量上限", l.row_maxmb, l.seg_maxmb[0].left - ui::px(10.0, s), &app.fonts.body);
            let mb_selected = MAX_MB_OPTIONS
                .iter()
                .position(|&n| n == app.config.max_mb)
                .unwrap_or(3);
            draw_segment(
                app,
                g,
                hdc,
                &l.seg_maxmb,
                &["50M", "100M", "200M", "不限"],
                mb_selected,
                p,
                SEG_MAXMB,
            );

            let (t, d) = two_line(l.row_clear, s);
            ui::draw_text(hdc, "清空全部历史", t, &app.fonts.body, colorref(p.text), DT_LEFT | DT_VCENTER);
            ui::draw_text(
                hdc,
                "删除所有文字与图片记录，不可恢复",
                d,
                &app.fonts.small,
                colorref(p.text_secondary),
                DT_LEFT | DT_VCENTER,
            );
            let (hov, prv, foc) = ctl_state(app, l, CTL_CLEAR);
            draw_button(g, hdc, l.clear, "清空…", p, ButtonKind::Danger, &app.fonts.body, hov, prv, foc);

            let (t, d) = two_line(l.row_reset, s);
            ui::draw_text(hdc, "恢复默认设置", t, &app.fonts.body, colorref(p.text), DT_LEFT | DT_VCENTER);
            ui::draw_text(
                hdc,
                "重置全部设置项并立即生效，不删除历史",
                d,
                &app.fonts.small,
                colorref(p.text_secondary),
                DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS,
            );
            let (hov, prv, foc) = ctl_state(app, l, CTL_RESET);
            draw_button(g, hdc, l.reset, "恢复默认", p, ButtonKind::Danger, &app.fonts.body, hov, prv, foc);

            ui::draw_text(
                hdc,
                "存储位置",
                RECT {
                    left: label_left,
                    top: l.row_dir.top + ui::px(10.0, s),
                    right: l.open_dir.left - ui::px(10.0, s),
                    bottom: l.row_dir.top + ui::px(30.0, s),
                },
                &app.fonts.body,
                colorref(p.text),
                DT_LEFT | DT_VCENTER,
            );
            let path = app.store.data_dir.to_string_lossy().to_string();
            ui::draw_text(
                hdc,
                &path,
                RECT {
                    left: label_left,
                    top: l.row_dir.top + ui::px(30.0, s),
                    right: l.open_dir.left - ui::px(10.0, s),
                    bottom: l.row_dir.bottom - ui::px(4.0, s),
                },
                &app.fonts.small,
                colorref(p.text_secondary),
                DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS,
            );
            let (hov, prv, foc) = ctl_state(app, l, CTL_OPEN_DIR);
            draw_button(g, hdc, l.open_dir, "打开文件夹", p, ButtonKind::Secondary, &app.fonts.body, hov, prv, foc);
        }
        4 => {
            sep_at(l.row_offline.top, l.cards[0]);
            sep_at(l.row_license.top, l.cards[0]);
            draw_label("版本", l.row_ver, l.ver_value.left - ui::px(10.0, s), &app.fonts.body);
            let ver = format!("轻贴 v{}", env!("CARGO_PKG_VERSION"));
            ui::draw_text(hdc, &ver, l.ver_value, &app.fonts.meta, colorref(p.text_secondary), DT_RIGHT | DT_VCENTER);
            let (t, d) = two_line(l.row_offline, s);
            ui::draw_text(hdc, "数据本地化", t, &app.fonts.body, colorref(p.text), DT_LEFT | DT_VCENTER);
            ui::draw_text(
                hdc,
                "剪贴板只存本机不上云；仅更新检查/下载访问 GitHub",
                d,
                &app.fonts.small,
                colorref(p.text_secondary),
                DT_LEFT | DT_VCENTER,
            );
            let (t, d) = two_line(l.row_license, s);
            ui::draw_text(hdc, "开源许可", t, &app.fonts.body, colorref(p.text), DT_LEFT | DT_VCENTER);
            ui::draw_text(
                hdc,
                "MIT License · 源码与问题反馈见 GitHub 仓库",
                d,
                &app.fonts.small,
                colorref(p.text_secondary),
                DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS,
            );
        }
        _ => {}
    }
}

unsafe fn paint_content(app: &App, hdc: HDC, w: i32, h: i32) {
    let p = Palette::of(app.theme.dark);
    let s = app.scale;
    let group = app.settings_group.min(GROUP_COUNT - 1);
    let scroll = app.settings_scroll.clamp(0, max_scroll(w, h, s, group));
    let l = layout(w, h, s, scroll, group);

    // 外壳圆角 = ui::px(SETTINGS_SHELL_R, scale)，与窗口区域 HRGN 完全同值；
    // 不在圆角裁剪外做全矩形白底填充，玻璃/兜底色与侧栏底色全部落在圆角裁剪内，外角不残留白块。
    let shell_r = ui::px(SETTINGS_SHELL_R, s).max(1) as f32;
    let glass_on = unsafe { glass::paint_full_round(app.settings_hwnd, hdc, w, h, shell_r) };
    let g = Gfx::new(hdc);
    if let Some(g) = g.as_ref() {
        g.clip_round(0.0, 0.0, w as f32, h as f32, shell_r);
        if !glass_on {
            // 兜底底色（玻璃抓取失败 / 无缓存时整体退回不透明）
            g.fill_rect(0.0, 0.0, w as f32, h as f32, p.window_bg);
        }
    }
    let st = ui_state();

    if l.wide {
        // 侧栏：玻璃时只叠一层很淡的半透明色调；无玻璃时退回不透明
        let sidebar_fill = if glass_on { fade(p.sidebar_bg, 0.55) } else { p.sidebar_bg };
        if let Some(g) = g.as_ref() {
            g.fill_rect(0.0, 0.0, l.sidebar.right as f32, h as f32, sidebar_fill);
            // 右侧内容区高不透明，保证文字可读性
            g.fill_rect(
                l.sidebar.right as f32,
                0.0,
                (w - l.sidebar.right) as f32,
                h as f32,
                p.window_bg,
            );
        }
        let sep_w = ui::px(1.0, s).max(1);
        if let Some(g) = g.as_ref() {
            g.fill_rect(
                l.sidebar.right as f32,
                0.0,
                sep_w as f32,
                h as f32,
                p.hairline,
            );
        }
        // 品牌图标 + 标题
        let brand = RECT {
            left: ui::px(20.0, s),
            top: ui::px(25.0, s),
            right: ui::px(48.0, s),
            bottom: ui::px(53.0, s),
        };
        draw_brand(&g, brand, p);
        ui::draw_text(
            hdc,
            "轻贴设置",
            RECT {
                left: ui::px(58.0, s),
                top: brand.top,
                right: l.sidebar.right - ui::px(16.0, s),
                bottom: brand.bottom,
            },
            &app.fonts.semibold,
            colorref(p.text),
            DT_LEFT | DT_VCENTER,
        );
        // 导航 hover 底（未选中项，置于选中胶囊之下）
        for (i, item) in l.nav.iter().enumerate() {
            if st.hover_nav == Some(i) && i != group {
                if let Some(g) = g.as_ref() {
                    g.fill_round(
                        item.left as f32,
                        item.top as f32,
                        (item.right - item.left) as f32,
                        (item.bottom - item.top) as f32,
                        10.0,
                        p.hover,
                    );
                }
            }
        }
        // 导航选中胶囊（位置按组索引浮点平滑移动）
        let nav_pos = app
            .anim
            .get_or(anim::K_SET_NAV, group as f32)
            .clamp(0.0, (GROUP_COUNT - 1) as f32);
        let i0 = nav_pos.floor() as usize;
        let i1 = (i0 + 1).min(GROUP_COUNT - 1);
        let fr = nav_pos - i0 as f32;
        let cap_top = l.nav[i0].top as f32 + (l.nav[i1].top as f32 - l.nav[i0].top as f32) * fr;
        let cap_h = l.nav[0].bottom - l.nav[0].top;
        let cap = RECT {
            left: l.nav[0].left,
            top: cap_top as i32,
            right: l.nav[0].right,
            bottom: (cap_top + cap_h as f32) as i32,
        };
        if let Some(g) = g.as_ref() {
            g.fill_round(
                cap.left as f32,
                cap.top as f32,
                (cap.right - cap.left) as f32,
                (cap.bottom - cap.top) as f32,
                10.0,
                p.selected_soft,
            );
        }
        for (i, item) in l.nav.iter().enumerate() {
            let sel = i == group;
            let icon_c = if sel {
                p.accent
            } else if app.theme.dark {
                p.text_secondary
            } else {
                crate::visual::rgb(58, 58, 60) // 定稿 .nav-item color: #3A3A3C
            };
            let icon_cx = (item.left + ui::px(19.0, s)) as f32; // CSS padding-left 10 + icon 18/2 = 19
            let icon_cy = ((item.top + item.bottom) / 2) as f32;
            draw_nav_icon(&g, i, icon_cx, icon_cy, icon_c, s);
            let txt_c = if sel { p.accent } else { p.text };
            ui::draw_text(
                hdc,
                GROUP_NAMES[i],
                RECT {
                    left: item.left + ui::px(38.0, s), // CSS padding-left 10 + icon 18 + gap 10 = 38
                    top: item.top,
                    right: item.right - ui::px(10.0, s),
                    bottom: item.bottom,
                },
                &app.fonts.body_med,
                colorref(txt_c),
                DT_LEFT | DT_VCENTER,
            );
        }
        // 键盘焦点环（导航项）
        if st.focus_zone == 1 && st.focus_idx < GROUP_COUNT {
            let fr = l.nav[st.focus_idx];
            if let Some(g) = g.as_ref() {
                g.stroke_round(
                    (fr.left - 2) as f32,
                    (fr.top - 2) as f32,
                    (fr.right - fr.left + 4) as f32,
                    (fr.bottom - fr.top + 4) as f32,
                    12.0,
                    2.0,
                    p.focus_ring,
                );
            }
        }
        // 底部版本小字（取自 CARGO_PKG_VERSION，随 Cargo.toml 自动更新）
        ui::draw_text(
            hdc,
            &format!("v{}", env!("CARGO_PKG_VERSION")),
            RECT {
                left: ui::px(20.0, s),
                top: h - ui::px(30.0, s),
                right: l.sidebar.right - ui::px(16.0, s),
                bottom: h - ui::px(14.0, s),
            },
            &app.fonts.small,
            colorref(p.text_tertiary),
            DT_LEFT | DT_VCENTER,
        );
    } else {
        // 窄模式：标题行 + 顶部标签分段（整窗保持高不透明）
        if let Some(g) = g.as_ref() {
            g.fill_rect(0.0, 0.0, w as f32, h as f32, p.window_bg);
        }
        ui::draw_text(
            hdc,
            "设置",
            RECT {
                left: ui::px(24.0, s),
                top: ui::px(10.0, s),
                right: l.close.left - ui::px(12.0, s),
                bottom: ui::px(38.0, s),
            },
            &app.fonts.heading,
            colorref(p.text),
            DT_LEFT | DT_VCENTER,
        );
        let track = RECT {
            left: l.nav[0].left,
            top: l.nav[0].top,
            right: l.nav[GROUP_COUNT - 1].right,
            bottom: l.nav[0].bottom,
        };
        if let Some(g) = g.as_ref() {
            g.fill_round(
                track.left as f32,
                track.top as f32,
                (track.right - track.left) as f32,
                (track.bottom - track.top) as f32,
                10.0,
                p.track,
            );
        }
        // 标签滑块位置按 K_SET_NAV 浮点平滑移动
        let nav_pos = app
            .anim
            .get_or(anim::K_SET_NAV, group as f32)
            .clamp(0.0, (GROUP_COUNT - 1) as f32);
        let i0 = nav_pos.floor() as usize;
        let i1 = (i0 + 1).min(GROUP_COUNT - 1);
        let nfr = nav_pos - i0 as f32;
        let thumb_l = l.nav[i0].left as f32 + (l.nav[i1].left as f32 - l.nav[i0].left as f32) * nfr;
        let seg_w = (l.nav[0].right - l.nav[0].left) as f32;
        let thumb = RECT {
            left: (thumb_l + 2.0) as i32,
            top: track.top + 2,
            right: (thumb_l + seg_w - 2.0) as i32,
            bottom: track.bottom - 2,
        };
        if let Some(g) = g.as_ref() {
            g.fill_round(
                thumb.left as f32,
                thumb.top as f32,
                (thumb.right - thumb.left) as f32,
                (thumb.bottom - thumb.top) as f32,
                8.0,
                p.thumb,
            );
        }
        for (i, item) in l.nav.iter().enumerate() {
            let sel = i == group;
            if st.hover_nav == Some(i) && !sel {
                if let Some(g) = g.as_ref() {
                    g.fill_round(
                        item.left as f32,
                        item.top as f32,
                        (item.right - item.left) as f32,
                        (item.bottom - item.top) as f32,
                        8.0,
                        p.hover,
                    );
                }
            }
            let txt_c = if sel { p.text } else { p.text_secondary };
            ui::draw_text(hdc, GROUP_NAMES[i], *item, &app.fonts.badge, colorref(txt_c), DT_CENTER | DT_VCENTER);
        }
        if st.focus_zone == 1 && st.focus_idx < GROUP_COUNT {
            let fr = l.nav[st.focus_idx];
            if let Some(g) = g.as_ref() {
                g.stroke_round(
                    (fr.left - 2) as f32,
                    (fr.top - 2) as f32,
                    (fr.right - fr.left + 4) as f32,
                    (fr.bottom - fr.top + 4) as f32,
                    10.0,
                    2.0,
                    p.focus_ring,
                );
            }
        }
    }

    // 当前分组大标题与说明（标题用本地 26px 半粗字体）
    let title_h = ui::px(26.0, s);
    let face: Vec<u16> = "Microsoft YaHei UI\0".encode_utf16().collect();
    let title_font = CreateFontW(
        -title_h,
        0,
        0,
        0,
        600,
        0,
        0,
        0,
        DEFAULT_CHARSET,
        OUT_DEFAULT_PRECIS,
        CLIP_DEFAULT_PRECIS,
        CLEARTYPE_QUALITY,
        FF_DONTCARE.0 as u32,
        PCWSTR(face.as_ptr()),
    );
    ui::draw_text(hdc, GROUP_NAMES[group], l.title, &title_font, colorref(p.text), DT_LEFT | DT_VCENTER);
    ui::draw_text(
        hdc,
        GROUP_DESCS[group],
        l.desc,
        &app.fonts.meta,
        colorref(p.text_secondary),
        DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS,
    );

    // 右上角关闭 ×：定稿 settings.html 第 8 个内联 SVG（16×16 box，stroke 1.8，圆头线帽）
    let ccx = (l.close.left + l.close.right) as f32 * 0.5;
    let ccy = (l.close.top + l.close.bottom) as f32 * 0.5;
    if let Some(g) = g.as_ref() {
        crate::svg_icons::draw(
            g,
            crate::svg_icons::SvgIcon::Close,
            ccx,
            ccy,
            16.0 * s,
            p.text_secondary,
        );
    }

    // 内容区：裁剪到 viewport，滚出部分不绘制
    let saved = SaveDC(hdc);
    let _ = IntersectClipRect(
        hdc,
        l.viewport.left,
        l.viewport.top,
        l.viewport.right,
        l.viewport.bottom,
    );
    // 分组切换：内容淡入 + 轻微上移（K_SET_CONTENT）
    let ca = app.anim.get_or(anim::K_SET_CONTENT, 1.0).clamp(0.0, 1.0);
    let dy = ((1.0 - ca) * ui::px(6.0, s) as f32).round() as i32;
    if dy != 0 {
        let _ = SetWindowOrgEx(hdc, 0, dy, None);
    }
    paint_body(app, &g, hdc, &l, s, group);
    let _ = RestoreDC(hdc, saved);

    // 控件键盘焦点环（未滚出视口时绘制）
    if st.focus_zone == 2 {
        if let Some((_, r)) = targets(app, &l).get(st.focus_idx) {
            if r.right > r.left && r.bottom > r.top {
                let fr = inflate(*r, 2);
                if let Some(g) = g.as_ref() {
                    g.stroke_round(
                        fr.left as f32,
                        fr.top as f32,
                        (fr.right - fr.left) as f32,
                        (fr.bottom - fr.top) as f32,
                        12.0,
                        2.0,
                        p.focus_ring,
                    );
                }
            }
        }
    }

    // 底部操作条（固定）
    let sep_h = ui::px(1.0, s).max(1);
    if let Some(g) = g.as_ref() {
        g.fill_rect(
            l.footer.left as f32 + ui::px(24.0, s) as f32,
            l.footer.top as f32,
            (w - ui::px(48.0, s)) as f32,
            sep_h as f32,
            p.hairline,
        );
    }
    if let Some((note, is_err)) = &app.settings_note {
        ui::draw_text(
            hdc,
            note,
            l.status,
            &app.fonts.small,
            colorref(if *is_err { p.danger_text } else { p.text_secondary }),
            DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS,
        );
    } else {
        // 语义统一（Issue #5）：全部设置即时生效并落盘，「关闭」只是收起窗口
        ui::draw_text(
            hdc,
            "更改会立即生效，保存在本机",
            l.status,
            &app.fonts.small,
            colorref(p.text_tertiary),
            DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS,
        );
    }
    let (hov, prv, foc) = ctl_state(app, &l, CTL_DONE);
    draw_button(&g, hdc, l.done, "关闭", p, ButtonKind::Primary, &app.fonts.body, hov, prv, foc);

    // 自绘圆角细滚动条：仅在内容超出视口时出现
    if let Some(sb) = scrollbar(app, w, h) {
        let bw = ui::px(6.0, s).max(2);
        let cx = (sb.track.left + sb.track.right) / 2;
        let thumb = RECT {
            left: cx - bw / 2,
            top: sb.thumb.top,
            right: cx + bw / 2,
            bottom: sb.thumb.bottom,
        };
        let thumb_c = if app.settings_scroll_hover {
            mix(p.scroll, WHITE, 0.22)
        } else {
            p.scroll
        };
        if let Some(g) = g.as_ref() {
            g.fill_round(
                thumb.left as f32,
                thumb.top as f32,
                bw as f32,
                (thumb.bottom - thumb.top) as f32,
                bw as f32 / 2.0,
                thumb_c,
            );
        }
    }

    // 外框描边最后画，避免被侧栏底色盖住；先取消内容裁剪，再内缩 0.75px 画，整条线（含抗锯齿边）完整落在窗口区域内
    if let Some(g) = g.as_ref() {
        g.reset_clip();
        let inset = ui::SHELL_STROKE_INSET;
        g.stroke_round(
            inset,
            inset,
            w as f32 - inset * 2.0,
            h as f32 - inset * 2.0,
            (shell_r - inset).max(0.0),
            1.0,
            p.hairline,
        );
    }

    let _ = DeleteObject(HGDIOBJ(title_font.0));
}

pub unsafe fn paint_window(app: &App, target: HDC) {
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

/// 抓屏刷新玻璃缓存（显示 / 移动 / 缩放 / 主题切换后调用）
unsafe fn refresh_glass_hwnd(hwnd: HWND, dark: bool, scale: f32) {
    if hwnd.0.is_null() {
        return;
    }
    let mut rc = RECT::default();
    if GetWindowRect(hwnd, &mut rc).is_ok() {
        let _ = glass::refresh(hwnd, rc, dark, scale);
    }
}

/// 隐藏时清玻璃缓存
unsafe fn teardown_glass(hwnd: HWND) {
    if hwnd.0.is_null() {
        return;
    }
    glass::invalidate(hwnd);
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

    let ts = targets(app, &l);
    let acts: Vec<Act> = ts.iter().map(|(a, _)| *a).collect();
    if let Some((idx, act, _r)) = hit_target(app, &l, x, y) {
        if let Some(cid) = ctl_id(act) {
            with_ui(|st| st.press_ctl = Some(cid));
        }
        // 非快捷键目标会取消录制状态（与原逻辑一致）
        if app.settings_recording && act != Act::Hotkey {
            app.settings_recording = false;
            app.resume_hotkey();
            app.settings_note = None;
        }
        activate(app, act);
        focus_to(&acts, idx);
        return;
    }

    // 点空白处：清除录制、清除焦点与悬停
    if app.settings_recording {
        app.settings_recording = false;
        app.resume_hotkey();
        app.settings_note = None;
    }
    clear_focus();
    with_ui(|st| {
        st.hover_ctl = None;
        st.hover_nav = None;
    });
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
    let l = layout(w, h, s, app.settings_scroll, group);
    let ts = targets(app, &l);
    let acts: Vec<Act> = ts.iter().map(|(a, _)| *a).collect();
    match vk {
        0x09 => {
            // Tab / Shift+Tab：在导航与可交互控件之间移动焦点
            if acts.is_empty() {
                return true;
            }
            let shift = (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
            let cur = ui_state();
            let cur = if cur.focus_zone == 0 { None } else { Some(cur.focus_idx) };
            let next = match cur {
                None => {
                    if shift {
                        acts.len() - 1
                    } else {
                        0
                    }
                }
                Some(i) => {
                    let i = i.min(acts.len() - 1);
                    if shift {
                        (i + acts.len() - 1) % acts.len()
                    } else {
                        (i + 1) % acts.len()
                    }
                }
            };
            focus_to(&acts, next);
            invalidate(app);
            return true;
        }
        0x0D | 0x20 => {
            // Enter / Space：触发当前焦点目标
            let st = ui_state();
            if st.focus_zone == 0 {
                return false;
            }
            let idx = st.focus_idx.min(acts.len() - 1);
            let act = acts[idx];
            activate(app, act);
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
            // 首次显示或主题切换：按当前主题重抓玻璃 / 同步阴影
            let theme_changed = LAST_DARK.with(|c| c.get() != Some(app.theme.dark));
            if theme_changed {
                refresh_glass_hwnd(hwnd, app.theme.dark, app.scale);
                LAST_DARK.with(|c| c.set(Some(app.theme.dark)));
            }
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            paint_window(app, hdc);
            let _ = EndPaint(hwnd, &mut ps);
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
            // 导航 / 控件悬停态（滚动条拖拽 / 悬停时不抢控件悬停）
            if !hover {
                let s = app.scale;
                let group = app.settings_group.min(GROUP_COUNT - 1);
                let lay = layout(w, h, s, app.settings_scroll, group);
                let ts = targets(app, &lay);
                let mut new_nav: Option<usize> = None;
                let mut new_ctl: Option<u8> = None;
                for (a, r) in &ts {
                    if hits(*r, x, y) {
                        match a {
                            Act::Nav(i) => new_nav = Some(*i),
                            _ => new_ctl = ctl_id(*a),
                        }
                        break;
                    }
                }
                let cur = ui_state();
                if cur.hover_nav != new_nav || cur.hover_ctl != new_ctl {
                    with_ui(|m| {
                        m.hover_nav = new_nav;
                        m.hover_ctl = new_ctl;
                    });
                    invalidate(app);
                }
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
            with_ui(|m| {
                m.hover_nav = None;
                m.hover_ctl = None;
            });
            invalidate(app);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            with_ui(|m| m.press_ctl = None);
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
            // 圆角区域 + DWM 圆角策略统一走 corner::apply_round_region（关闭 DWM 自带 8px 圆角，避免双弧外角方块）
            crate::corner::apply_round_region(hwnd, w, h, SETTINGS_SHELL_R, app.scale);
            refresh_glass_hwnd(hwnd, app.theme.dark, app.scale);
            invalidate(app);
            LRESULT(0)
        }
        WM_MOVE => {
            refresh_glass_hwnd(hwnd, app.theme.dark, app.scale);
            LRESULT(0)
        }
        WM_DPICHANGED => {
            refresh_glass_hwnd(hwnd, app.theme.dark, app.scale);
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_SHOWWINDOW => {
            if wparam.0 != 0 {
                refresh_glass_hwnd(hwnd, app.theme.dark, app.scale);
            } else {
                teardown_glass(hwnd);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_DESTROY => {
            glass::invalidate(hwnd);
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_GETMINMAXINFO => {
            let mmi = &mut *(lparam.0 as *mut MINMAXINFO);
            mmi.ptMinTrackSize.x = ui::px(MIN_W, app.scale);
            mmi.ptMinTrackSize.y = ui::px(MIN_H, app.scale);
            LRESULT(0)
        }
        WM_EXITSIZEMOVE => {
            save_size(app);
            refresh_glass_hwnd(hwnd, app.theme.dark, app.scale);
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
    let class_name = w!("QingTieSettings");
    let wc = WNDCLASSW {
        // beta.3：去掉阴影，窗口边界靠 1px 淡描边（不再用系统类投影 CS_DROPSHADOW）
        style: WNDCLASS_STYLES(0),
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
    // 初次打开时对齐静态真值，避免分组淡入/导航胶囊动画缺省值导致闪烁
    app.anim.snap(anim::K_SET_CONTENT, 1.0);
    app.anim.snap(anim::K_SET_NAV, app.settings_group as f32);
    crate::corner::disable_dwm_rounding(hwnd);
    // 初始圆角 region + 玻璃同步
    crate::corner::apply_round_region(hwnd, w, h, SETTINGS_SHELL_R, app.scale);
    refresh_glass_hwnd(hwnd, app.theme.dark, app.scale);
    LAST_DARK.with(|c| c.set(Some(app.theme.dark)));
    hwnd
}

/// v0.12.0-beta.3 设置窗交互态（导航/控件悬停、键盘焦点、按压），由 settings.rs 维护，main.rs 仅持有默认值。
#[derive(Default, Clone, Copy)]
pub struct UiState {
    /// 鼠标悬停的左侧导航分组下标
    pub hover_nav: Option<usize>,
    /// 鼠标悬停的右侧控件 id
    pub hover_ctl: Option<u8>,
    /// 当前按压的控件 id
    pub press_ctl: Option<u8>,
    /// 键盘焦点所在环：0 无 / 1 导航 / 2 控件
    pub focus_zone: u8,
    /// 焦点元素序号（导航分组下标或控件顺序号）
    pub focus_idx: usize,
}

#[cfg(test)]
mod settings_hit_tests {
    use super::*;

    fn act_at(ts: &[(Act, RECT)], x: i32, y: i32) -> Option<Act> {
        ts.iter().find(|(_, r)| hits(*r, x, y)).map(|(a, _)| *a)
    }

    fn center(r: RECT) -> (i32, i32) {
        ((r.left + r.right) / 2, (r.top + r.bottom) / 2)
    }

    /// 标题文字区点位：行内左缩 30 逻辑像素、垂直居中
    fn row_text_point(row: RECT, s: f32) -> (i32, i32) {
        (row.left + ui::px(30.0, s), (row.top + row.bottom) / 2)
    }

    fn reserved(a: Act) -> bool {
        matches!(
            a,
            Act::Nav(_)
                | Act::Close
                | Act::BtnDone
                | Act::Hotkey
                | Act::SegPreset(_)
                | Act::SegMode(_)
                | Act::SegPos(_)
                | Act::SegCols(_)
                | Act::SegBurn(_)
                | Act::SegLimit(_)
                | Act::SegRetention(_)
                | Act::SegMaxmb(_)
                | Act::SegStyle(_)
        )
    }

    /// 5 个开关 + 4 个按钮：开关本体中心与整行文字区都要命中；按钮命中按钮矩形
    #[test]
    fn toggle_and_button_targets_hit() {
        for &s in &[1.0f32, 1.5] {
            let w = ui::px(WIN_W, s);
            let h = ui::px(WIN_H, s);

            // 通用组：开机自启动 / 暂停监听
            let l = layout(w, h, s, 0, 0);
            let ts = targets_for(0, s, &l);
            let (cx, cy) = center(l.toggle_auto);
            assert_eq!(act_at(&ts, cx, cy), Some(Act::ToggleAuto));
            let (tx, ty) = row_text_point(l.row_auto, s);
            assert_eq!(act_at(&ts, tx, ty), Some(Act::ToggleAuto));
            let (cx, cy) = center(l.toggle_pause);
            assert_eq!(act_at(&ts, cx, cy), Some(Act::TogglePause));
            let (tx, ty) = row_text_point(l.row_pause, s);
            assert_eq!(act_at(&ts, tx, ty), Some(Act::TogglePause));

            // 内容处理组：自动规则 / 链接净化 / 自定义规则按钮
            let l = layout(w, h, s, 0, 1);
            let ts = targets_for(1, s, &l);
            let (cx, cy) = center(l.toggle_rules);
            assert_eq!(act_at(&ts, cx, cy), Some(Act::ToggleRules));
            let (tx, ty) = row_text_point(l.row_rules, s);
            assert_eq!(act_at(&ts, tx, ty), Some(Act::ToggleRules));
            let (cx, cy) = center(l.toggle_clean);
            assert_eq!(act_at(&ts, cx, cy), Some(Act::ToggleClean));
            let (tx, ty) = row_text_point(l.row_clean, s);
            assert_eq!(act_at(&ts, tx, ty), Some(Act::ToggleClean));
            let (cx, cy) = center(l.btn_custom);
            assert_eq!(act_at(&ts, cx, cy), Some(Act::BtnCustom));

            // 隐私组：敏感信息遮罩
            let l = layout(w, h, s, 0, 2);
            let ts = targets_for(2, s, &l);
            let (cx, cy) = center(l.toggle_mask);
            assert_eq!(act_at(&ts, cx, cy), Some(Act::ToggleMask));
            let (tx, ty) = row_text_point(l.row_mask, s);
            assert_eq!(act_at(&ts, tx, ty), Some(Act::ToggleMask));

            // 存储与清理组：打开文件夹 / 清空历史 / 恢复默认
            let l = layout(w, h, s, 0, 3);
            let ts = targets_for(3, s, &l);
            let (cx, cy) = center(l.open_dir);
            assert_eq!(act_at(&ts, cx, cy), Some(Act::BtnOpenDir));
            let (cx, cy) = center(l.clear);
            assert_eq!(act_at(&ts, cx, cy), Some(Act::BtnClear));
            let (cx, cy) = center(l.reset);
            assert_eq!(act_at(&ts, cx, cy), Some(Act::BtnReset));
        }
    }

    /// 反向断言：上述点位不得落到导航 / 关闭 / 完成 / 快捷键 / 分段控件等大矩形上
    #[test]
    fn points_do_not_hit_reserved_targets() {
        for &s in &[1.0f32, 1.5] {
            let w = ui::px(WIN_W, s);
            let h = ui::px(WIN_H, s);
            let points: Vec<(usize, RECT)> = {
                let l0 = layout(w, h, s, 0, 0);
                let l1 = layout(w, h, s, 0, 1);
                let l2 = layout(w, h, s, 0, 2);
                let l3 = layout(w, h, s, 0, 3);
                vec![
                    (0, l0.row_auto),
                    (0, l0.row_pause),
                    (1, l1.row_rules),
                    (1, l1.row_clean),
                    (1, l1.btn_custom),
                    (2, l2.row_mask),
                    (3, l3.open_dir),
                    (3, l3.clear),
                    (3, l3.reset),
                ]
            };
            for (group, r) in points {
                let l = layout(w, h, s, 0, group);
                let ts = targets_for(group, s, &l);
                let (cx, cy) = center(r);
                if let Some(a) = act_at(&ts, cx, cy) {
                    assert!(
                        !reserved(a),
                        "group {group} 点位 ({cx},{cy}) 误命中保留目标 {a:?}"
                    );
                }
            }
        }
    }

    /// 每行一个开关目标：5 个开关在各自分组里各出现且仅出现一次
    #[test]
    fn each_toggle_appears_once() {
        for &s in &[1.0f32, 1.5] {
            let w = ui::px(WIN_W, s);
            let h = ui::px(WIN_H, s);
            let l0 = layout(w, h, s, 0, 0);
            let ts0 = targets_for(0, s, &l0);
            for a in [Act::ToggleAuto, Act::TogglePause] {
                assert_eq!(ts0.iter().filter(|(x, _)| *x == a).count(), 1, "{a:?}");
            }
            let l1 = layout(w, h, s, 0, 1);
            let ts1 = targets_for(1, s, &l1);
            for a in [Act::ToggleRules, Act::ToggleClean] {
                assert_eq!(ts1.iter().filter(|(x, _)| *x == a).count(), 1, "{a:?}");
            }
            let l2 = layout(w, h, s, 0, 2);
            let ts2 = targets_for(2, s, &l2);
            assert_eq!(
                ts2.iter().filter(|(x, _)| *x == Act::ToggleMask).count(),
                1,
                "{:?}",
                Act::ToggleMask
            );
        }
    }

    /// 通用页拆成上下两张白卡：卡 1 五行（呼出快捷键 / 开机自启动 / 暂停监听 / 自动更新 / 检查更新），
    /// 卡 2 五行（快捷键方案 / 窗口形态 / 浮窗位置 / 列表分栏 / 界面风格），两卡间距 18~20 逻辑像素
    #[test]
    fn general_group_two_cards_split() {
        for &s in &[1.0f32, 1.5] {
            let w = ui::px(WIN_W, s);
            let h = ui::px(WIN_H, s);
            let l = layout(w, h, s, 0, 0);
            assert_eq!(l.card_count, 2);
            // 卡 1：快捷键 / 自启 / 暂停监听 / 自动更新 / 检查更新
            for r in [l.row_hotkey, l.row_auto, l.row_pause, l.row_update_auto, l.row_update_check] {
                assert!(
                    r.top >= l.cards[0].top && r.bottom <= l.cards[0].bottom,
                    "行超出卡 1：{:?}",
                    r
                );
            }
            // 卡 2：方案 / 形态 / 位置 / 分栏 / 界面风格
            for r in [l.row_preset, l.row_mode, l.row_pos, l.row_cols, l.row_style] {
                assert!(
                    r.top >= l.cards[1].top && r.bottom <= l.cards[1].bottom,
                    "行超出卡 2：{:?}",
                    r
                );
            }
            // 两卡不重叠，间距落在 18~20 逻辑像素
            let gap = l.cards[1].top - l.cards[0].bottom;
            assert!(gap >= ui::px(18.0, s) && gap <= ui::px(20.0, s), "卡间距 {gap}");
        }
    }

    /// 通用页内容总高必须容纳第二张卡底部，第二卡不被视口裁掉
    #[test]
    fn general_group_content_height_fits_second_card() {
        for &s in &[1.0f32, 1.5] {
            let w = ui::px(WIN_W, s);
            let h = ui::px(WIN_H, s);
            let l = layout(w, h, s, 0, 0);
            let used = (l.cards[1].bottom - l.viewport.top) as f32 / s;
            assert!(
                used <= group_content_h(0),
                "第二卡底部 {used} 超出内容高 {}",
                group_content_h(0)
            );
        }
    }

    /// 界面风格分段命中：苹果风(0) / 极简(1) 两个按钮中心各自命中且不误命中其它控件
    #[test]
    fn ui_style_segment_hits() {
        for &s in &[1.0f32, 1.5] {
            let w = ui::px(WIN_W, s);
            let h = ui::px(WIN_H, s);
            let l = layout(w, h, s, 0, 0);
            let ts = targets_for(0, s, &l);
            for (i, r) in l.seg_style.iter().enumerate() {
                let (cx, cy) = center(*r);
                assert_eq!(act_at(&ts, cx, cy), Some(Act::SegStyle(i)));
            }
            assert!(l.row_style.bottom <= l.cards[1].bottom);
        }
    }

    /// 自动更新开关与检查更新按钮：中心命中、整行命中、互不重叠且按钮文本区不覆盖按钮矩形
    #[test]
    fn auto_update_controls_hit_and_do_not_overlap() {
        for &s in &[1.0f32, 1.5] {
            for (sw, sh) in [(WIN_W, WIN_H), (680.0, 620.0)] {
                let w = ui::px(sw, s);
                let h = ui::px(sh, s);
                let l = layout(w, h, s, 0, 0);
                let ts = targets_for(0, s, &l);
                let (tx, ty) = center(l.toggle_update_auto);
                assert_eq!(act_at(&ts, tx, ty), Some(Act::ToggleUpdateAuto));
                let (rx, ry) = row_text_point(l.row_update_auto, s);
                assert_eq!(act_at(&ts, rx, ry), Some(Act::ToggleUpdateAuto));
                let (bx, by) = center(l.btn_update_check);
                assert_eq!(act_at(&ts, bx, by), Some(Act::BtnUpdateCheck));
                assert_eq!(
                    ts.iter().filter(|(a, _)| *a == Act::ToggleUpdateAuto).count(),
                    1
                );
                assert_eq!(ts.iter().filter(|(a, _)| *a == Act::BtnUpdateCheck).count(), 1);
                // 行之间与卡内包含关系：新增行完整落在卡 1 内，且两卡底部不超过声明的内容总高
                assert!(l.row_update_check.bottom <= l.cards[0].bottom);
                assert!(l.row_update_auto.bottom <= l.row_update_check.top);
                assert!(l.cards[0].bottom <= l.cards[1].top);
                assert!(l.row_update_check.right - ui::px(70.0, s) > l.row_update_check.left);
                assert!(l.btn_update_check.left >= l.row_update_check.left + ui::px(160.0, s));
                let used = (l.cards[1].bottom - l.viewport.top) as f32 / s;
                assert!(used <= group_content_h(0));
            }
        }
    }
}
