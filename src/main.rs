#![windows_subsystem = "windows"]

mod anim;
mod clipboard;
mod corner;
mod glass;
mod img;
mod legacy;
mod menu;
mod model;
mod preview;
mod rich;
mod rules;
mod rulesdlg;
mod search_focus;
mod secure;
mod sensitive;
mod settings;
mod sha256;
mod svg_icons;
mod update;
mod ui;
mod uistyle;
mod visual;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::{Duration, Instant};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{
    CloseHandle, COLORREF, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWM_WINDOW_CORNER_PREFERENCE,
    DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, CreateSolidBrush, DeleteObject,
    GetMonitorInfoW, InvalidateRect, MonitorFromPoint, MonitorFromWindow, ScreenToClient, SetBkColor,
    SetTextColor, SetWindowRgn, UpdateWindow, HBRUSH, HDC,
    HGDIOBJ, HMONITOR, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, GetClipboardSequenceNumber, RemoveClipboardFormatListener,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_QUERY};
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentProcess, GetCurrentThreadId, OpenProcess, OpenProcessToken,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::HiDpi::{
    GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetFocus, GetKeyState, RegisterHotKey, ReleaseCapture, SendInput, SetCapture, SetFocus,
    TrackMouseEvent, UnregisterHotKey,
    HOT_KEY_MODIFIERS, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_KEYUP, MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN, VIRTUAL_KEY, VK_CONTROL, VK_DOWN,
    VK_ESCAPE, VK_RETURN, VK_UP,
};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIIF_WARNING, NIM_ADD,
    NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, CreateIconFromResourceEx, CreateWindowExW,
    DefWindowProcW, DestroyWindow, DispatchMessageW, GetAncestor, GetClassNameW,
    GetClientRect, GetCursorPos, GetForegroundWindow, GetGUIThreadInfo, GetMessageW,
    GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsWindow,
    IsWindowVisible, KillTimer, LoadCursorW, LoadIconW, MessageBoxW, PostMessageW, PostQuitMessage,
    BringWindowToTop, RegisterClassW, SetCursor, SetForegroundWindow, SetTimer, SetWindowLongPtrW, SetWindowPos,
    SetWindowTextW,
    ShowWindow, TranslateMessage, CS_DBLCLKS, EN_CHANGE, GA_ROOT, GWLP_USERDATA,
    GWLP_WNDPROC, HICON, HWND_TOPMOST, IDC_ARROW, IDC_SIZENS, IDC_SIZENESW, IDC_SIZENWSE, IDC_SIZEWE, IDC_SIZEALL, IDI_APPLICATION, IDYES, LR_DEFAULTCOLOR,
    MB_ICONINFORMATION, MB_ICONWARNING, MB_OK, MB_YESNO, MINMAXINFO, MSG,
    GUITHREADINFO, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, SW_SHOW, SW_SHOWNOACTIVATE,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW,
    CS_DROPSHADOW,
    WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_CHAR,
    WM_CLIPBOARDUPDATE, WM_COMMAND, WM_CONTEXTMENU, WM_CTLCOLOREDIT, WM_DESTROY, WM_DPICHANGED,
    WM_CAPTURECHANGED,
    WM_ENTERSIZEMOVE, WM_ERASEBKGND, WM_EXITSIZEMOVE, WM_GETMINMAXINFO, WM_HOTKEY, WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOVING,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_MOVE, WM_NCHITTEST, WM_PAINT, WM_RBUTTONUP, WM_SETCURSOR, WM_SETTINGCHANGE,
    WM_SETFOCUS, WM_SETFONT, WM_SIZE, WM_KILLFOCUS, WM_TIMER,
    WNDCLASSW, WNDPROC,
};

use clipboard::Clip;
use model::{
    ensure_data_dir, Config, Entry, Store, BURN_OPTIONS, HISTORY_LIMITS, MAX_MB_OPTIONS,
    RETENTION_DAYS,
};
use ui::{Fonts, Theme};

const HOTKEY_ID: i32 = 1;
const HOTKEY_QUEUE_PUSH: i32 = 2;
const HOTKEY_QUEUE_PASTE: i32 = 3;
const EDIT_ID: i32 = 100;
const WM_TRAY: u32 = WM_APP + 1;
const WM_ACTIVATE_SECOND: u32 = WM_APP + 5;
pub const WM_MENU_DONE: u32 = WM_APP + 6;
/// 设置窗里切换界面风格后，投递到主窗口异步重建两套窗口（避免在设置窗 WndProc 内销毁自身）
const WM_APPLY_UI_STYLE: u32 = WM_APP + 7;
/// 后台更新线程投递结果/进度回主线程，保证 UI 线程从不做网络请求
pub const WM_UPDATE_EVENT: u32 = WM_APP + 8;
const TIMER_UPDATE: usize = 5;
/// 开机自启动注册表 Run 键专用参数：带此参数启动时只驻留后台托盘，不弹主窗口
pub const AUTOSTART_ARG: &str = "--autostart";
const EM_SETLIMITTEXT: u32 = 0x00C5;
/// 左右内边距消息（占位文字改为 edit_proc 在原生 WM_PAINT 之后叠绘，见 ui::paint_edit_placeholder / edit_proc）
const EM_SETMARGINS: u32 = 0x00D3;
const WM_MOUSELEAVE: u32 = 0x02A3;
const TIMER_STATUS: usize = 1;
const TIMER_EDGE: usize = 2;
const TIMER_TIP: usize = 3;
/// v0.12 动效步进定时器：有活动弹簧时 16ms 一帧，静止即停
const TIMER_ANIM: usize = 4;
const UNDO_WINDOW_MS: u64 = 5000;
/// 侧边栏边缘悬停热区、唤出停留与移开收起的时长（毫秒）
const SIDEBAR_EDGE_ZONE: f32 = 6.0;
const SIDEBAR_ARM_ZONE: f32 = 24.0;
const SIDEBAR_EDGE_DELAY_MS: u64 = 120;
const SIDEBAR_RETRACT_MS: u64 = 320;
/// 粘贴队列持久化文件（Issue #14，只存有序的历史条目 id 引用）
const QUEUE_FILE: &str = "queue.json";

pub struct UndoDelete {
    pub entry: Entry,
    pub index: usize,
    pub at: u64,
}

/// 面板边缘缩放命中：客户区 6px 边缘带返回 HT* 命中码（10 左 / 11 右 / 12 上 / 15 下 / 13,14,16,17 四角），0 表示内部
fn panel_resize_hit(app: &App, x: i32, y: i32) -> i32 {
    let (w, h) = (app.client_w, app.client_h);
    if w <= 0 || h <= 0 {
        return 0;
    }
    let b = ui::px(6.0, app.scale).max(3);
    // 侧边栏形态：只允许拖内侧竖边改宽度（左栏拖右边 / 右栏拖左边），高度锁工作区
    if app.config.window_mode != 0 {
        if app.config.window_mode == 1 {
            return if x >= w - b { 11 } else { 0 };
        }
        return if x < b { 10 } else { 0 };
    }
    let left = x < b;
    let right = x >= w - b;
    let top = y < b;
    let bottom = y >= h - b;
    match (top, bottom, left, right) {
        (true, _, true, _) => 13,
        (true, _, _, true) => 14,
        (_, true, true, _) => 16,
        (_, true, _, true) => 17,
        (true, _, _, _) => 12,
        (_, true, _, _) => 15,
        (_, _, true, _) => 10,
        (_, _, _, true) => 11,
        _ => 0,
    }
}

/// 面板滚动条命中：去掉最外侧 3 逻辑像素，保留窗口右边缘缩放热区
fn panel_scroll_hit(app: &App, sb: &ui::Scrollbar, cw: i32, x: i32, y: i32) -> bool {
    let reserve = ui::px(3.0, app.scale).max(2);
    uistyle::Ui::of(app).scrollbar_hit(sb, x, y) && x < cw - reserve
}

/// 浮窗可拖动判定（纯逻辑）：仅 `window_mode == 0`（标准浮窗）可拖，左/右侧边栏贴边行为不变（false）。
/// 与 `panel_pos`（屏幕中心 0 / 鼠标指针 1）无关，两种浮窗位置下均可拖。
///
/// 热区只取三条纯壳层水平空白带，完整避开搜索框/搜索胶囊、顶部工具栏按钮、过滤分段、列表卡片、
/// 空态「清除筛选」按钮与右侧自绘滚动条；最外圈 6 逻辑像素缩放进深仍返回给 `panel_resize_hit` 处理。
pub(crate) fn panel_drag_zone(
    window_mode: u32,
    legacy: bool,
    client_w: i32,
    client_h: i32,
    scale: f32,
    x: i32,
    y: i32,
) -> bool {
    if window_mode != 0 || client_w <= 0 || client_h <= 0 || scale <= 0.0 {
        return false;
    }
    let b = ui::px(6.0, scale).max(3); // 与 panel_resize_hit 的 6 逻辑像素缩放进深一致
    if x < b || y < b || x >= client_w - b || y >= client_h - b {
        return false;
    }
    // (search_top, search_h, filter_top, filter_h, list_top) 与 ui.rs / legacy/ui.rs 常量保持一致
    let (st, sh, ft, fh, lt) = if legacy {
        (12.0, 40.0, 60.0, 28.0, 96.0)
    } else {
        (20.0, 42.0, 74.0, 34.0, 120.0)
    };
    let (st_px, sb_px, ft_px, fb_px, lt_px) = (
        ui::px(st, scale),
        ui::px(st + sh, scale),
        ui::px(ft, scale),
        ui::px(ft + fh, scale),
        ui::px(lt, scale),
    );
    // 1. 顶部工具栏/搜索框上方的壳层空白带
    if y >= b && y < st_px {
        return true;
    }
    // 2. 搜索胶囊底边与过滤分段顶边之间的空白带
    if y >= sb_px && y < ft_px {
        return true;
    }
    // 3. 过滤分段底边与列表内容面顶边之间的空白带
    if y >= fb_px && y < lt_px {
        return true;
    }
    false
}

/// 搜索胶囊保护区（外扩约 2 逻辑像素覆盖焦点蓝环最外沿），列表悬停脏矩形绝不落入此区域。
fn search_protected_rect(app: &App, client_w: i32) -> search_focus::Rect {
    let sr = if app.legacy_ui() {
        legacy::ui::search_rect(client_w, app.config.window_mode, app.scale)
    } else {
        ui::search_rect(client_w, app.config.window_mode, app.scale)
    };
    let pad = ui::px(2.0, app.scale).max(2);
    search_focus::Rect::from_win32(sr).expanded(pad)
}

/// 过滤后下标 `fi` 当前所在可视卡片的客户区矩形（与 paint 的 `fi = scroll + j*cols + col` 公式一致）。
fn hover_cell_rect(
    app: &App,
    u: &uistyle::Ui,
    fi: Option<usize>,
    cw: i32,
) -> Option<search_focus::Rect> {
    let fi = fi?;
    let cols = app.grid_cols().max(1);
    for j in 0..app.rows_visible.max(1) {
        for col in 0..cols {
            if app.scroll + j * cols + col == fi {
                return Some(search_focus::Rect::from_win32(u.cell_rect(app, j, col, cols, cw)));
            }
        }
    }
    None
}

/// 工具栏按钮悬停附加脏区（行内按钮在卡片矩形内已覆盖）；交给 `hover_dirty_rects` 扣除搜索保护区。
fn toolbar_hover_extra_rect(app: &App, ha: Option<(usize, usize)>, cw: i32) -> Option<search_focus::Rect> {
    let (row, _) = ha?;
    if row != usize::MAX {
        return None;
    }
    let left = if app.legacy_ui() {
        legacy::ui::toolbar_block_left(cw, app.config.window_mode, app.scale)
    } else {
        ui::toolbar_block_left(cw, app.config.window_mode, app.scale)
    } - ui::px(4.0, app.scale);
    let top = ui::px(4.0, app.scale);
    let bottom = ui::px(68.0, app.scale);
    Some(search_focus::Rect::new(left, top, cw, bottom))
}

fn invalidate_dirty_list_rects(hwnd: HWND, rects: Vec<search_focus::Rect>) {
    if rects.is_empty() {
        return;
    }
    unsafe {
        for r in rects {
            if !r.is_empty() {
                let wr = r.to_win32();
                let _ = InvalidateRect(Some(hwnd), Some(&wr), false);
            }
        }
    }
}

/// 拖动移动过程中把窗口夹在显示器工作区内：横向至少露出 `min_vis_x` 像素，纵向顶部不低于工作区顶边、
/// 底部至少露出 `min_vis_y` 像素，防止把无边框浮窗拖丢在屏幕外。返回新的窗口左上角 `(x, y)`。
pub(crate) fn clamp_drag_position(
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    work_l: i32,
    work_t: i32,
    work_r: i32,
    work_b: i32,
    min_vis_x: i32,
    min_vis_y: i32,
) -> (i32, i32) {
    if w <= 0 || h <= 0 || work_r <= work_l {
        return (x, y);
    }
    let mvx = min_vis_x.max(1).min(w).min(work_r - work_l);
    let mvy = min_vis_y.max(1).min(h).min((work_b - work_t).max(1));
    let min_x = work_l - (w - mvx);
    let max_x = (work_r - mvx).max(min_x);
    let min_y = work_t;
    let max_y = (work_b - mvy).max(min_y);
    (x.clamp(min_x, max_x), y.clamp(min_y, max_y))
}

// ---------- Win+V 预设 ----------
// Win+V 在 Windows 10/11 上可被 RegisterHotKey 注册成功，注册后由轻贴接管（系统剪贴板历史不弹出）；
// 退出/切换热键时 UnregisterHotKey 即可恢复系统行为，无需全局键盘钩子。

/// 设置页的三个预设快捷键：(mods, vk, 标签)。Alt+V 默认、Alt+Q、Win+V（接管系统）。
pub const HOTKEY_PRESETS: [(u32, u32, &str); 3] = [
    (MOD_ALT.0 as u32, b'V' as u32, "Alt+V"),
    (MOD_ALT.0 as u32, b'Q' as u32, "Alt+Q"),
    (MOD_WIN.0 as u32, b'V' as u32, "Win+V"),
];

pub fn is_win_v_preset(mods: u32, vk: u32) -> bool {
    mods == MOD_WIN.0 as u32 && vk == b'V' as u32
}

// ---------- 面板视图快捷键（v0.11.0） ----------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ViewShortcut {
    Density,
    Cols,
    Ext,
}

/// 面板内视图快捷键：Ctrl+Shift+D 密度（浮窗/侧边栏均可用）；
/// 浮窗下 Ctrl+Shift+L 单栏/双栏、Ctrl+Shift+E 标准/扩展。
fn view_shortcut_action(vk: u16, ctrl: bool, shift: bool, floating: bool) -> Option<ViewShortcut> {
    if !ctrl || !shift {
        return None;
    }
    if vk == b'D' as u16 {
        Some(ViewShortcut::Density)
    } else if floating && vk == b'L' as u16 {
        Some(ViewShortcut::Cols)
    } else if floating && vk == b'E' as u16 {
        Some(ViewShortcut::Ext)
    } else {
        None
    }
}

/// 读取系统“减少动画”（辅助功能 → 动画效果）；关闭时弹簧直接对齐
fn read_reduce_motion() -> bool {
    let mut enabled: i32 = 1;
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&mut enabled as *mut i32 as *mut core::ffi::c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
    }
    enabled == 0
}

fn dlog(app: &App, msg: &str) {
    if std::env::var_os("QINGTIE_DEBUG").is_some() {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(app.store.data_dir.join("debug.log"))
        {
            use std::time::{SystemTime, UNIX_EPOCH};
            let ms = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
            let _ = writeln!(f, "[{ms}] {msg}");
        }
    }
}

pub struct App {
    pub hwnd: HWND,
    pub edit: HWND,
    pub edit_old_proc: isize,
    pub store: Store,
    pub theme: Theme,
    /// 0.11 极简 UI 配色（与 theme 同步深浅，仅 legacy 模块使用）
    pub legacy_theme: legacy::ui::Theme,
    pub fonts: Fonts,
    pub query: String,
    pub filtered: Vec<usize>,
    pub selected: usize,
    pub scroll: usize,
    pub hover: Option<usize>,
    pub rows_visible: usize,
    pub scale: f32,
    pub dpi: u32,
    pub target_hwnd: HWND,
    pub target_focus: HWND,
    pub last_clipboard_seq: u32,
    pub in_menu: bool,
    pub edit_brush: HBRUSH,
    /// 搜索框背景色（融合顶部玻璃平均色后的 GDI 颜色）；无玻璃缓存时退回主题 field
    pub edit_bg: COLORREF,
    /// 收起动画播完后再真正隐藏面板（粘贴等路径仍直接 hide_panel 立即隐藏）
    pub hide_when_settled: bool,
    /// 侧边栏滑入起点 X（物理像素）；None 表示未在滑入动画中
    pub slide_from_x: Option<i32>,
    /// 侧边栏滑入目标 X（物理像素）
    pub slide_target_x: i32,
    /// 子输入框（规则窗口）背景画刷，与卡片 field 底区分开
    pub bg_brush: HBRUSH,
    pub tray_added: bool,
    pub suppress_change: bool,
    pub block_next_char: bool,
    pub config: Config,
    pub paused: bool,
    pub undo: Option<UndoDelete>,
    pub status: Option<(String, u64)>,
    pub hotkey_registered: bool,
    pub settings_hwnd: HWND,
    pub settings_recording: bool,
    pub settings_note: Option<(String, bool)>,
    pub settings_prev: HWND,
    /// 设置窗口当前分组下标（0 通用 / 1 内容处理 / 2 隐私 / 3 存储与清理 / 4 关于），重开时恢复上次查看
    pub settings_group: usize,
    /// 设置窗口内容滚动偏移（物理像素）
    pub settings_scroll: i32,
    /// 拖拽滚动条滑块时，抓取点距滑块顶部的偏移；None 表示未拖拽
    pub settings_drag: Option<i32>,
    /// 鼠标悬停在设置滚动条轨道/滑块上（悬停加宽）
    pub settings_scroll_hover: bool,
    pub thumbs: RefCell<HashMap<u64, ui::Thumb>>,
    pub queue: VecDeque<Entry>,
    pub revealed: HashSet<u64>,
    pub masks: RefCell<HashMap<u64, String>>,
    pub preview_hwnd: HWND,
    pub preview_edit: HWND,
    pub preview_edit_old_proc: isize,
    pub preview_entry_id: u64,
    pub preview_kind: String,
    pub preview_sub: String,
    pub preview_frame: Option<preview::Frame>,
    /// 预览编辑区自绘滚动条：拖拽抓取偏移与悬停态
    pub preview_drag: Option<i32>,
    pub preview_scroll_hover: bool,
    /// 过滤分段：0 全部 / 1 文本 / 2 图片 / 3 文件 / 4 置顶 / 5 队列
    pub filter: usize,
    /// 悬停的行内操作按钮 (过滤后位置, 按钮序号)
    pub hover_action: Option<(usize, usize)>,
    /// 悬停达到延迟后置 true，用于绘制工具提示（v0.11 #33）
    pub tip_ready: bool,
    /// 面板当前客户区尺寸（物理像素）；随 WM_SIZE / relayout 更新，命中判定与绘制共用
    pub client_w: i32,
    pub client_h: i32,
    /// 面板拖拽缩放开始时的客户区尺寸，用于判断松手后是否真的改变了大小
    pub panel_resize_start: Option<(i32, i32)>,
    /// 面板列表自绘滚动条：拖拽抓取偏移与悬停态
    pub panel_scroll_drag: Option<i32>,
    pub panel_scroll_hover: bool,
    /// 自绘菜单窗口与状态（v0.7.0 #8）
    pub menu_hwnd: HWND,
    pub menu_items: Vec<menu::MenuItem>,
    pub menu_selected: usize,
    pub menu_entry: Option<Entry>,
    pub menu_pending: Option<u32>,
    /// 自定义自动规则编辑窗口（Issue #16）
    pub rules_hwnd: HWND,
    pub rules_key_edit: HWND,
    pub rules_tag_edit: HWND,
    pub rules_key_old: isize,
    pub rules_tag_old: isize,
    pub rules_sel: Option<usize>,
    pub rules_pin: bool,
    pub rules_enabled: bool,
    pub rules_scroll: usize,
    pub rules_msg: Option<(String, bool)>,
    /// 最近一次绘制的富文本胶囊命中区（过滤后位置, 客户区矩形）
    pub rich_pill_rects: RefCell<Vec<(usize, RECT)>>,
    /// 侧边栏是否固定展开（固定后鼠标移开不自动收起，运行期状态）
    pub sidebar_pinned: bool,
    /// 鼠标进入过面板后再移出，才开始自动收起倒计时
    pub sidebar_mouse_entered: bool,
    /// 收起后需要先把鼠标移离边缘热区，才允许再次悬停唤出
    pub sidebar_armed: bool,
    pub sidebar_edge_since: Option<u64>,
    pub sidebar_outside_since: Option<u64>,
    /// 当前侧边栏所贴显示器的工作区（物理像素）
    pub sidebar_work: (i32, i32, i32, i32),
    /// v0.12 动效引擎状态（绘制层只读 get(key)，交互层 set/set_from，定时器 step）
    pub anim: anim::UiAnim,
    /// v0.12 当前按压的控件（绘制层据此给被按控件加深/轻微缩小）：
    /// kind: 0 行 / 1 筛选段 / 2 顶部按钮 / 3 行内按钮；index 为对应序号
    pub press_ui: Option<(u8, i32)>,
    /// 按压前的选中行（整行按下后拖出松开时回退用）
    pub press_prev: Option<usize>,
    /// 动效步进定时器上次 tick 时刻；None 表示定时器未启动
    pub anim_last_tick: Option<std::time::Instant>,
    /// 设置页「通用 → 检查更新」显示的状态文案（当前版本 / 进度 / 结果）
    pub update_status: String,
    /// 是否有后台更新检查或下载正在进行（防止自动与手动并发）
    pub update_busy: bool,
    /// 当前进行中的更新是否由自动定时触发（自动更新中途被用户关闭开关时，下载完也不强装）
    pub update_auto_in_flight: bool,
    /// 后台更新线程 -> 主线程的事件队列（配合 WM_UPDATE_EVENT 唤醒消息循环）
    pub update_events: Arc<Mutex<Vec<UpdateEvent>>>,
    pub next_auto_update_at: Instant,
    pub update_started_at: Instant,
    pub update_cleanup_done: bool,
    /// 搜索框焦点外观状态（只由 `app.edit` 的 WM_SETFOCUS / WM_KILLFOCUS 维护，列表悬停不改动）
    pub search_focus: search_focus::SearchFocusState,
}

/// 后台更新线程投递给主线程的事件（网络与哈希校验均在后台线程完成）
pub enum UpdateEvent {
    Progress(String),
    Failed(String),
    UpToDate,
    Ready { tag: String, exe_path: PathBuf },
}

/// 验收用工作区覆盖：QINGTIE_FORCE_WORK_AREA=宽x高（逻辑像素），模拟小屏/高缩放或大屏
fn forced_work_area() -> Option<(f32, f32)> {
    let v = std::env::var("QINGTIE_FORCE_WORK_AREA").ok()?;
    let (a, b) = v.split_once('x')?;
    let (w, h) = (a.trim().parse::<f32>().ok()?, b.trim().parse::<f32>().ok()?);
    if w > 0.0 && h > 0.0 { Some((w, h)) } else { None }
}

/// 主浮窗外壳圆角半径（逻辑像素）——玻璃裁剪（ui::paint 的 `px(26.0, scale)`）、
/// 外壳描边、窗口区域 HRGN 三处必须用同一个值。
pub(crate) const PANEL_SHELL_R: f32 = 26.0;

/// v0.12.0-beta.4：把主浮窗的窗口区域设成圆角矩形，半径与外壳绘制完全一致。
/// 由 relayout / reposition / WM_SIZE（无条件）调用；HRGN 交给系统后不 Delete。
pub(crate) fn apply_panel_region(app: &App, w: i32, h: i32) {
    if app.legacy_ui() {
        // 0.11 极简 UI 使用标准矩形窗口；切换风格后清掉苹果风的圆角区域并恢复 DWM 默认圆角策略
        unsafe {
            let _ = SetWindowRgn(app.hwnd, None, true);
            corner::restore_dwm_rounding(app.hwnd);
        }
        return;
    }
    // 苹果风自绘圆角：HRGN、GDI+ 裁剪与 DWM 圆角策略统一由 corner 模块管理，关闭 DWM 8px 圆角避免外角白块
    unsafe {
        corner::apply_round_region(app.hwnd, w, h, PANEL_SHELL_R, app.scale);
    }
}

// ---------------------------------------------------------------------------
// 启动来源判定与开机自启命令（纯函数，便于单测覆盖分支）
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SecondInstanceAction {
    /// 不带 --autostart 的二次手动启动：通知已运行实例前台呼出主面板后本进程退出
    NotifyForeground,
    /// 带 --autostart 的二次启动：已有实例在跑，静默退出不弹窗
    ExitSilently,
}

pub(crate) fn is_autostart_args(args: &[String]) -> bool {
    args.iter().any(|a| a == AUTOSTART_ARG)
}

pub(crate) fn second_instance_action(args: &[String]) -> SecondInstanceAction {
    if is_autostart_args(args) {
        SecondInstanceAction::ExitSilently
    } else {
        SecondInstanceAction::NotifyForeground
    }
}

/// 启动完成后是否应在主线程前台显示并激活主面板：
/// - 快照模式 false；
/// - 带 `--autostart` 且不带 `--show`：false（开机自启后台驻留）；
/// - 其它正常启动（双击 exe、退出后重启、自动更新后重启、`--show`）：true。
pub(crate) fn should_show_on_startup(args: &[String], snap_only: bool) -> bool {
    if snap_only {
        return false;
    }
    args.iter().any(|a| a == "--show") || !is_autostart_args(args)
}

pub(crate) fn autostart_run_command(exe: &Path) -> String {
    format!("\"{}\" {}", exe.display(), AUTOSTART_ARG)
}

/// 已存在的自启命令若没带独立 `--autostart` 参数（旧版写入的纯路径），需要静默纠正；不改动用户开关状态。
pub(crate) fn autostart_command_needs_fix(cmd: &str) -> bool {
    !cmd.split_whitespace().any(|tok| tok == AUTOSTART_ARG)
}

fn read_autostart_value() -> Option<String> {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ};
    use winreg::RegKey;
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags("Software\\Microsoft\\Windows\\CurrentVersion\\Run", KEY_READ)
        .and_then(|k| k.get_value::<String, _>("QingTie"))
        .ok()
}

fn write_autostart_value(on: bool) -> Result<(), String> {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_SET_VALUE};
    use winreg::RegKey;
    let key = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(
            "Software\\Microsoft\\Windows\\CurrentVersion\\Run",
            KEY_SET_VALUE,
        )
        .map_err(|e| format!("无法写入注册表：{e}"))?;
    if on {
        let exe = std::env::current_exe().map_err(|e| format!("无法确定程序路径：{e}"))?;
        let val = autostart_run_command(&exe);
        key.set_value("QingTie", &val)
            .map_err(|e| format!("写入开机自启失败：{e}"))?;
    } else {
        match key.delete_value("QingTie") {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("关闭开机自启失败：{e}")),
        }
    }
    Ok(())
}

/// 若开机自启已开启但注册表命令缺少 `--autostart`，用当前 exe 路径静默纠正为带参命令。
fn fix_legacy_autostart_command_if_needed() {
    if let Some(cmd) = read_autostart_value() {
        if autostart_command_needs_fix(&cmd) {
            let _ = write_autostart_value(true);
        }
    }
}

fn update_debug_log(data_dir: &Path, msg: &str) {
    if std::env::var_os("QINGTIE_DEBUG").is_some() {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(data_dir.join("debug.log"))
        {
            let ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0);
            let _ = writeln!(f, "[{ms}] [update] {msg}");
        }
    }
}

fn post_update_event(
    events: &Arc<Mutex<Vec<UpdateEvent>>>,
    hwnd: HWND,
    ev: UpdateEvent,
) {
    if let Ok(mut q) = events.lock() {
        q.push(ev);
    }
    unsafe {
        let _ = PostMessageW(Some(hwnd), WM_UPDATE_EVENT, WPARAM(0), LPARAM(0));
    }
}

/// 主线程执行：检查更新/下载（后台线程）或启动 updater 后优雅退出本进程（主线程）。
fn start_update_check(app: &mut App, manual: bool) {
    if !manual && !app.config.auto_update {
        return;
    }
    if app.update_busy {
        if manual {
            app.update_status = "正在检查或下载更新，请稍候…".into();
            uistyle::settings_invalidate(app);
        }
        return;
    }
    app.update_busy = true;
    app.update_auto_in_flight = !manual;
    app.update_status = "正在检查更新…".into();
    uistyle::settings_invalidate(app);

    let data_dir = app.store.data_dir.clone();
    let current_ver = env!("CARGO_PKG_VERSION").to_string();
    let include_pre = app.config.update_include_prerelease;
    let proxy_cfg = app.config.update_proxy.clone();
    let events = app.update_events.clone();
    let hwnd_raw = app.hwnd.0 as isize;
    let dbg_dir = data_dir.clone();

    std::thread::spawn(move || {
        // 后台线程不跨线程发送原生指针类型；用整数句柄值回到本线程 API 调用中投递窗口消息
        let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
        let cur = match update::Version::parse(&current_ver) {
            Some(v) => v,
            None => {
                post_update_event(&events, hwnd, UpdateEvent::Failed("当前版本号解析失败".into()));
                return;
            }
        };
        let proxy = update::effective_proxy(&proxy_cfg);
        let list_bytes = match update::github_api_get(&update::releases_api_url(), proxy.as_deref()) {
            Ok(b) => b,
            Err(e) => {
                update_debug_log(&dbg_dir, &format!("检查更新失败：{e}"));
                post_update_event(&events, hwnd, UpdateEvent::Failed(e));
                return;
            }
        };
        let releases = match update::parse_releases_json(&list_bytes) {
            Ok(r) => r,
            Err(e) => {
                update_debug_log(&dbg_dir, &format!("解析 releases 失败：{e}"));
                post_update_event(&events, hwnd, UpdateEvent::Failed(e));
                return;
            }
        };
        let cand = match update::select_update(&releases, &cur, include_pre) {
            Ok(c) => c,
            Err(e) => {
                update_debug_log(&dbg_dir, &format!("筛选版本失败：{e}"));
                post_update_event(&events, hwnd, UpdateEvent::Failed(e));
                return;
            }
        };
        let Some(cand) = cand else {
            post_update_event(&events, hwnd, UpdateEvent::UpToDate);
            return;
        };
        post_update_event(
            &events,
            hwnd,
            UpdateEvent::Progress(format!("发现 {}，下载中…", cand.tag)),
        );
        let dest = data_dir.join("update").join("qingtie-new.exe");
        let _ = std::fs::remove_file(&dest);
        match update::download_and_verify_to_file(&cand, &dest, proxy.as_deref()) {
            Ok(sha) => {
                update_debug_log(
                    &dbg_dir,
                    &format!("已下载并校验 {}（sha256={}），准备重启更新", cand.tag, sha),
                );
                post_update_event(
                    &events,
                    hwnd,
                    UpdateEvent::Ready {
                        tag: cand.tag,
                        exe_path: dest,
                    },
                );
            }
            Err(e) => {
                update_debug_log(&dbg_dir, &format!("下载/校验 {} 失败：{e}", cand.tag));
                post_update_event(&events, hwnd, UpdateEvent::Failed(e));
            }
        }
    });
}

/// 主线程：收到更新器就绪事件后，保存数据并拉起 `--apply-update` 副本，随后走正常窗口销毁流程退出。
fn apply_ready_update(app: &mut App, tag: String, exe_path: PathBuf, manual_origin: bool) {
    app.update_busy = false;
    if !manual_origin && !app.config.auto_update {
        app.update_status = format!("已下载 {tag}（自动更新已关闭，未自动重启）");
        uistyle::settings_invalidate(app);
        return;
    }
    // 双保险：新 exe 必须存在且非空，避免空文件替换目标
    let len_ok = std::fs::metadata(&exe_path).map(|m| m.len() > 0).unwrap_or(false);
    if !len_ok {
        app.update_status = "更新失败：更新包文件不存在或为空，已取消替换".into();
        uistyle::settings_invalidate(app);
        return;
    }

    // 重启前确保配置与粘贴队列落盘（剪贴板历史 Store 在每次变更时已即时 save）
    app.config.save(&app.store.data_dir);
    app.queue_save();

    let Ok(target) = std::env::current_exe() else {
        app.update_status = "更新失败：无法确定当前 exe 路径，已取消更新".into();
        uistyle::settings_invalidate(app);
        return;
    };
    let mut cmd = std::process::Command::new(&exe_path);
    cmd.arg("--apply-update")
        .arg("--pid")
        .arg(std::process::id().to_string())
        .arg("--target")
        .arg(&target)
        .arg("--data-dir")
        .arg(&app.store.data_dir);
    if let Some(dir) = target.parent() {
        cmd.current_dir(dir);
    }
    match cmd.spawn() {
        Ok(child) => {
            drop(child);
            app.update_status = format!("正在重启更新到 {tag}…");
            uistyle::settings_invalidate(app);
            // 走正常 WM_DESTROY 清理托盘/热键/监听并 PostQuitMessage，updater 等待本 PID 退出后原子替换
            unsafe {
                let _ = DestroyWindow(app.hwnd);
            }
        }
        Err(e) => {
            app.update_status = format!("更新失败：无法启动更新程序（{}）", update::brief_error(&e.to_string()));
            uistyle::settings_invalidate(app);
        }
    }
}

fn tick_update_timer(app: &mut App) {
    // 新进程启动满 15 秒且当前没有下载任务时，清理上次 updater 留下的下载副本与残留半包
    if !app.update_cleanup_done
        && !app.update_busy
        && app.update_started_at.elapsed().as_secs() >= 15
    {
        app.update_cleanup_done = true;
        let upd = app.store.data_dir.join("update");
        let _ = std::fs::remove_file(upd.join("qingtie-new.exe"));
        let _ = std::fs::remove_file(upd.join("qingtie-new.exe.part"));
    }
    let now = Instant::now();
    if now >= app.next_auto_update_at {
        app.next_auto_update_at = now + Duration::from_secs(update::CHECK_INTERVAL_SECS);
        if app.config.auto_update && !app.update_busy {
            start_update_check(app, false);
        }
    }
}

impl App {
    /// 是否使用 0.11 Rust 极简 UI（0.12 苹果风为默认）
    pub fn legacy_ui(&self) -> bool {
        self.config.is_legacy_ui()
    }

    /// 当前列表实际分栏数（1 / 2 / 3）：随窗口形态、分栏模式与当前面板宽度解析
    pub fn grid_cols(&self) -> usize {
        uistyle::Ui::of(self).grid_cols(self)
    }

    /// 当前一屏可容纳的条目数 = 每个纵列行数 × 列数
    fn capacity(&self) -> usize {
        self.rows_visible * self.grid_cols()
    }

    /// 面板当前实际宽度（物理像素）
    pub fn panel_w(&self) -> i32 {
        if self.client_w > 0 {
            self.client_w
        } else {
            ui::px(uistyle::Ui::of(self).panel_w(), self.scale)
        }
    }

    /// 目标显示器的工作区（物理像素）
    fn monitor_work_rect(&self) -> (i32, i32, i32, i32) {
        unsafe {
            let monitor = if is_usable_target(self.target_hwnd, self.hwnd, self.edit) {
                MonitorFromWindow(self.target_hwnd, MONITOR_DEFAULTTONEAREST)
            } else {
                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST)
            };
            let mut mi = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(monitor, &mut mi).as_bool() {
                (mi.rcWork.left, mi.rcWork.top, mi.rcWork.right, mi.rcWork.bottom)
            } else {
                (0, 0, 1920, 1080)
            }
        }
    }

    /// 工作区（逻辑像素），优先使用 QINGTIE_FORCE_WORK_AREA 覆盖
    pub fn work_logical(&self) -> (f32, f32) {
        if let Some(f) = forced_work_area() {
            return f;
        }
        let (l, t, r, b) = self.monitor_work_rect();
        ((r - l) as f32 / self.scale, (b - t) as f32 / self.scale)
    }

    /// 鼠标所在显示器的工作区（物理像素）
    fn work_rect_at_cursor() -> (i32, i32, i32, i32) {
        unsafe {
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
            Self::work_rect_of_monitor(mon)
        }
    }

    /// 下一次侧边栏呼出时应贴住的显示器：跟随鼠标所在屏；测试可强制虚拟工作区
    fn sidebar_work_rect_at_cursor(&self) -> (i32, i32, i32, i32) {
        if let Some((wl, wh)) = forced_work_area() {
            return (0, 0, ui::px(wl, self.scale), ui::px(wh, self.scale));
        }
        Self::work_rect_at_cursor()
    }

    /// 当前侧边栏所贴显示器的工作区（已显示后固定在该屏，避免鼠标跨屏导致窗口跳动）
    fn sidebar_work_rect(&self) -> (i32, i32, i32, i32) {
        if forced_work_area().is_some() {
            return self.sidebar_work_rect_at_cursor();
        }
        let (l, t, r, b) = self.sidebar_work;
        if r > l && b > t {
            (l, t, r, b)
        } else {
            Self::work_rect_at_cursor()
        }
    }

    /// 面板当前应有的尺寸（物理像素）：记忆尺寸优先，否则标准/扩展视图默认，并按工作区收敛
    pub fn panel_dimensions(&self, _count: usize) -> (i32, i32) {
        let sc = self.scale;
        let u = uistyle::Ui::of(self);
        // 侧边栏形态：贴边全高、宽度 300–560 逻辑像素（记住拖拽宽度），固定单栏
        if self.config.window_mode != 0 {
            let (l, t, r, b) = self.sidebar_work_rect();
            let phys_w = (r - l).max(1);
            let work_logical_w = phys_w as f32 / sc;
            let max_w = (work_logical_w - 24.0).max(u.sidebar_min_w()).min(u.sidebar_max_w());
            let min_w = u.sidebar_min_w().min(max_w);
            let lw = if self.config.sidebar_w != 0 {
                self.config.sidebar_w as f32
            } else {
                u.sidebar_w()
            };
            let lw = lw.clamp(min_w, max_w);
            let w = ui::px(lw, sc).clamp(1, phys_w);
            let h = (b - t).max(1);
            return (w, h);
        }
        let (wl, wh) = self.work_logical();
        let mode = u.cols_mode(self.config.panel_cols);
        let min_w = ui::panel_min_width(0, mode);
        let max_w = (wl - 16.0).max(min_w).min(u.panel_max_w());
        let min_h_logical = u.min_panel_h(self.filtered.is_empty());
        let max_h = (wh - 24.0).max(min_h_logical);
        let ext = self.config.panel_ext;
        // 自动与手动双栏默认 920 宽；单栏保持 560
        let def_w = if ext || mode == 0 || mode == 2 { u.ext_w() } else { u.panel_w() };
        let lw = if self.config.panel_w != 0 {
            self.config.panel_w as f32
        } else {
            def_w
        };
        let lw = lw.clamp(min_w.min(max_w), max_w);
        let cols = u.resolve_cols(0, mode, lw);
        let density = u.density_tier(self.config.panel_density);
        let raw_h = if self.config.panel_h != 0 {
            self.config.panel_h as f32
        } else if ext {
            // 扩展视图：目标显示 EXT_ROWS 行，超出工作区时收敛到工作区高度
            (u.list_top() + u.ext_rows() as f32 * u.base_row_h(density) + u.footer_h()).min(max_h)
        } else {
            u.panel_height_for(
                &self.store.entries,
                &self.filtered,
                cols,
                density,
                lw,
                sc,
            ) as f32
                / sc
        };
        let lh = raw_h.clamp(min_h_logical, max_h);
        (ui::px(lw, sc), ui::px(lh, sc))
    }

    /// 用当前宽度/高度更新 rows_visible（容量，由实际卡片行高推导）
    fn update_rows_visible(&mut self) {
        if self.filtered.is_empty() {
            self.rows_visible = 0;
            return;
        }
        let w = self.panel_w();
        let h = if self.client_h > 0 {
            self.client_h
        } else {
            self.panel_dimensions(self.filtered.len()).1
        };
        self.rows_visible = uistyle::Ui::of(self).rows_for_view(self, w, h);
    }

    /// 按当前 rows_visible 钳制 scroll（卡片高度可变时可能需要迭代稳定）
    fn clamp_scroll(&mut self) {
        for _ in 0..4 {
            self.update_rows_visible();
            let cap = self.capacity();
            if cap == 0 {
                self.scroll = 0;
                break;
            }
            let max_scroll = self.filtered.len().saturating_sub(cap);
            if self.scroll > max_scroll {
                self.scroll = max_scroll;
            } else {
                break;
            }
        }
        self.update_rows_visible();
    }

    /// 客户区尺寸变化后（拖拽缩放中 / 程序 relayout）：同步行数、钳制滚动、移动搜索框、重绘
    fn on_client_resized(&mut self) {
        let (w, h) = (self.client_w, self.client_h);
        if w <= 0 || h <= 0 {
            return;
        }
        self.rows_visible = if self.filtered.is_empty() {
            0
        } else {
            uistyle::Ui::of(self).rows_for_view(self, w, h)
        };
        if !self.filtered.is_empty() {
            self.clamp_scroll();
            self.ensure_visible();
        }
        self.hover = None;
        self.hover_action = None;
        unsafe {
            if !self.edit.0.is_null() {
                let er = uistyle::Ui::of(self).edit_rect(w, self.config.window_mode, self.scale);
                let _ = SetWindowPos(
                    self.edit,
                    None,
                    er.left,
                    er.top,
                    er.right - er.left,
                    er.bottom - er.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
        self.sync_selection_anim(false);
    }

    /// 切换扩展视图：清空记忆尺寸并写回 panel_ext，随后按新尺寸重排并重新居中
    fn toggle_extended_view(&mut self) {
        self.config.panel_ext = !self.config.panel_ext;
        self.config.panel_w = 0;
        self.config.panel_h = 0;
        self.config.save(&self.store.data_dir);
        self.hover = None;
        self.hover_action = None;
        self.refresh_list();
        self.reposition();
        self.invalidate();
        let msg = if self.config.panel_ext {
            "已进入扩展视图 · 拖动边缘可调整大小"
        } else {
            "已回到标准视图"
        };
        self.set_status(msg);
    }

    /// 切换列表分栏（单栏 → 双栏 → 自动 → 单栏）：清空记忆尺寸并写回 panel_cols，随后按新布局刷新并重新定位
    fn toggle_cols_view(&mut self) {
        let nx = uistyle::Ui::of(self).cols_mode_next(self.config.panel_cols);
        self.config.panel_cols = nx;
        self.config.panel_w = 0;
        self.config.panel_h = 0;
        self.config.save(&self.store.data_dir);
        self.hover = None;
        self.hover_action = None;
        self.refresh_list();
        self.reposition();
        self.invalidate();
        let msg = match nx {
            2 => "已切换为双栏视图 · 拖动边缘可调整大小".to_string(),
            0 => format!(
                "已切换为自动分栏（当前 {} 列）· 拖动边缘自动增减列数",
                self.grid_cols()
            ),
            _ => "已切换为单栏视图".to_string(),
        };
        self.set_status(&msg);
    }

    pub fn refresh_list(&mut self) {
        let base = self.store.visible_indices(&self.query);
        self.filtered = match self.filter {
            1 => base
                .into_iter()
                .filter(|i| self.store.entries[*i].kind == "text")
                .collect(),
            2 => base
                .into_iter()
                .filter(|i| self.store.entries[*i].is_image())
                .collect(),
            3 => base
                .into_iter()
                .filter(|i| self.store.entries[*i].is_file())
                .collect(),
            4 => base
                .into_iter()
                .filter(|i| self.store.entries[*i].pinned)
                .collect(),
            5 => base
                .into_iter()
                .filter(|i| {
                    let id = self.store.entries[*i].id;
                    self.queue.iter().any(|q| q.id == id)
                })
                .collect(),
            _ => base,
        };
        let (w_px, h_px) = self.panel_dimensions(self.filtered.len());
        self.client_w = w_px;
        self.rows_visible = if self.filtered.is_empty() {
            0
        } else {
            uistyle::Ui::of(self).rows_for_view(self, w_px, h_px)
        };
        if self.filtered.is_empty() {
            self.selected = 0;
            self.scroll = 0;
            self.hover = None;
        } else {
            if self.selected >= self.filtered.len() {
                self.selected = self.filtered.len() - 1;
            }
            let cap = self.capacity();
            if cap > 0 {
                let max_scroll = self.filtered.len().saturating_sub(cap);
                if self.scroll > max_scroll {
                    self.scroll = max_scroll;
                }
            }
        }
        self.relayout();
        self.sync_selection_anim(false);
    }

    fn ensure_visible(&mut self) {
        if self.filtered.is_empty() {
            return;
        }
        for _ in 0..4 {
            self.update_rows_visible();
            let cap = self.capacity().max(1);
            if self.selected < self.scroll {
                self.scroll = self.selected;
                continue;
            }
            let bottom = self.scroll + cap;
            if self.selected >= bottom {
                self.scroll = self.selected + 1 - cap;
                continue;
            }
            break;
        }
        self.update_rows_visible();
    }

    fn relayout(&mut self) {
        let (w, h) = self.panel_dimensions(self.filtered.len());
        self.client_w = w;
        self.client_h = h;
        self.rows_visible = if self.filtered.is_empty() {
            0
        } else {
            uistyle::Ui::of(self).rows_for_view(self, w, h)
        };
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                None,
                0,
                0,
                w,
                h,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
            // v0.12.0-beta.4：尺寸变了就立刻把窗口区域对齐到同一圆角（不依赖 WM_SIZE 的条件）
            apply_panel_region(self, w, h);
            let er = uistyle::Ui::of(self).edit_rect(w, self.config.window_mode, self.scale);
            let _ = SetWindowPos(
                self.edit,
                None,
                er.left,
                er.top,
                er.right - er.left,
                er.bottom - er.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
        if !self.filtered.is_empty() {
            self.clamp_scroll();
            self.ensure_visible();
        }
    }

    fn invalidate(&self) {
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    pub fn search_focused(&self) -> bool {
        self.search_focus.is_focused()
    }

    /// 仅重绘搜索胶囊所在区域（外扩覆盖焦点蓝环），不改变列表区
    pub fn invalidate_search_area(&self) {
        unsafe {
            let mut cr = RECT::default();
            let _ = GetClientRect(self.hwnd, &mut cr);
            let cw = (cr.right - cr.left).max(1);
            let sr = if self.legacy_ui() {
                legacy::ui::search_rect(cw, self.config.window_mode, self.scale)
            } else {
                ui::search_rect(cw, self.config.window_mode, self.scale)
            };
            let pad = ui::px(4.0, self.scale).max(4);
            let r = RECT {
                left: sr.left - pad,
                top: sr.top - pad,
                right: sr.right + pad,
                bottom: sr.bottom + pad,
            };
            let _ = InvalidateRect(Some(self.hwnd), Some(&r), false);
        }
    }

    /// 滚轮 / 滚动条 / 滚动相关局部动画 tick 共用的列表视口失效方法：
    /// 只失效列表视口与滚动条区域，并扣除搜索框保护区（搜索胶囊与上方静态工具栏均不重绘）。
    pub fn invalidate_scroll_area(&self) {
        unsafe {
            let mut cr = RECT::default();
            let _ = GetClientRect(self.hwnd, &mut cr);
            let cw = (cr.right - cr.left).max(1);
            let ch = (cr.bottom - cr.top).max(1);
            let u = uistyle::Ui::of(self);
            let lv = search_focus::Rect::from_win32(u.list_viewport_rect(cw, ch, self.scale));
            let client_r = search_focus::Rect::new(0, 0, cw, ch);
            let mut extra = Vec::new();
            if let Some(sb) = u.panel_scrollbar(self, cw) {
                extra.push(search_focus::Rect::from_win32(sb.track));
            }
            if self.tip_ready || self.anim.get_or(anim::K_TIP, 0.0) > 0.01 {
                extra.push(search_focus::Rect::new(0, lv.bottom, cw, ch));
            }
            let protected = search_protected_rect(self, cw);
            let dirty = search_focus::scroll_dirty_rects(&client_r, &protected, &lv, &extra);
            for r in dirty {
                if !r.is_empty() {
                    let wr = r.to_win32();
                    let _ = InvalidateRect(Some(self.hwnd), Some(&wr), false);
                }
            }
        }
    }

    /// 启动动效步进定时器（已在跑则不重复挂）；只有真正 set/set_from 时才应调用
    fn anim_kick(&mut self) {
        if self.anim_last_tick.is_some() {
            return;
        }
        unsafe {
            let _ = SetTimer(Some(self.hwnd), TIMER_ANIM, 16, None);
        }
        self.anim_last_tick = Some(std::time::Instant::now());
    }

    /// 动效步进：推进弹簧，静止即停；同步刷新主面板 / 设置 / 菜单 / 预览窗口
    fn anim_tick(&mut self) {
        let now = std::time::Instant::now();
        let dt = match self.anim_last_tick {
            Some(t) => now.duration_since(t).as_secs_f32().clamp(0.0, 0.05),
            None => 0.0,
        };
        self.anim_last_tick = Some(now);
        let running = self.anim.step(dt);
        if !running {
            unsafe {
                let _ = KillTimer(Some(self.hwnd), TIMER_ANIM);
            }
            self.anim_last_tick = None;
        }
        // 菜单关闭兜底：窗口不可见时把 K_MENU 对齐回 0，避免下次开屏从 1.0 跳变
        if self.anim.has(anim::K_MENU) && self.anim.get(anim::K_MENU) > 0.5 {
            let menu_vis = unsafe {
                !self.menu_hwnd.0.is_null()
                    && IsWindow(Some(self.menu_hwnd)).as_bool()
                    && IsWindowVisible(self.menu_hwnd).as_bool()
            };
            if !menu_vis {
                self.anim.snap(anim::K_MENU, 0.0);
            }
        }
        // 侧边栏滑入：按 K_PANEL 进度把窗口从起点平移到目标位置（移动中不重抓玻璃）
        if let Some(from) = self.slide_from_x {
            let target = self.slide_target_x;
            let p = self.anim.get(anim::K_PANEL).clamp(0.0, 1.0);
            let e = anim::ease_out_back(p, 1.4);
            let from_f = from as f32;
            let target_f = target as f32;
            let mut x = from_f + (target_f - from_f) * e;
            // 回弹不越过目标位置：左栏不左越目标、右栏不右越目标
            x = if self.config.window_mode == 1 { x.max(target_f) } else { x.min(target_f) };
            unsafe {
                let mut rc = RECT::default();
                let _ = GetWindowRect(self.hwnd, &mut rc);
                let _ = SetWindowPos(
                    self.hwnd,
                    None,
                    x.round() as i32,
                    rc.top,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            if !self.anim.active(anim::K_PANEL) || p >= 1.0 {
                unsafe {
                    let mut rc = RECT::default();
                    let _ = GetWindowRect(self.hwnd, &mut rc);
                    let _ = SetWindowPos(
                        self.hwnd,
                        None,
                        target,
                        rc.top,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
                self.slide_from_x = None;
            }
        }
        // 收起动画播完后再真正隐藏面板
        if self.hide_when_settled
            && (!self.anim.active(anim::K_PANEL) || self.anim.get(anim::K_PANEL) < 0.05)
        {
            self.hide_when_settled = false;
            self.hide_panel();
        }
        // 悬停 / 提示气泡 / 滚动选中条等局部动画帧与滚轮滚动共用同一套列表视口局部失效，绝不重画搜索栏；
        // 面板开合 / 位移等会影响整体布局的弹簧仍在走时才全窗失效。
        let panel_spring_active = self.slide_from_x.is_some()
            || self.anim.active(anim::K_PANEL)
            || self.anim.active(anim::K_PANEL_DY);
        if panel_spring_active {
            self.invalidate();
        } else {
            self.invalidate_scroll_area();
        }
        unsafe {
            if !self.settings_hwnd.0.is_null() && IsWindow(Some(self.settings_hwnd)).as_bool() {
                uistyle::settings_invalidate(self);
            }
            if !self.menu_hwnd.0.is_null() && IsWindow(Some(self.menu_hwnd)).as_bool() {
                let _ = InvalidateRect(Some(self.menu_hwnd), None, false);
            }
            if !self.preview_hwnd.0.is_null() && IsWindow(Some(self.preview_hwnd)).as_bool() {
                let _ = InvalidateRect(Some(self.preview_hwnd), None, false);
            }
        }
    }

    /// 选中条几何同步：animate=true 弹簧滑到目标行；animate=false 直接对齐（滚动 / 缩放 / 刷新 / 呼出）
    fn sync_selection_anim(&mut self, animate: bool) {
        let cols = self.grid_cols().max(1);
        let w = self.panel_w();
        let rect = if self.filtered.is_empty() {
            None
        } else {
            let sel = self.selected.min(self.filtered.len().saturating_sub(1));
            let off = sel.saturating_sub(self.scroll);
            let row = off / cols;
            let col = off % cols;
            Some(uistyle::Ui::of(self).cell_rect(self, row, col, cols, w))
        };
        match rect {
            Some(r) => {
                let y = r.top as f32;
                let h = (r.bottom - r.top).max(1) as f32;
                if animate {
                    self.anim.set(anim::K_SEL_Y, y);
                    self.anim.set(anim::K_SEL_H, h);
                } else {
                    self.anim.snap(anim::K_SEL_Y, y);
                    self.anim.snap(anim::K_SEL_H, h);
                }
                self.anim.set(anim::K_SEL_A, 1.0);
            }
            None => {
                self.anim.set(anim::K_SEL_A, 0.0);
            }
        }
        self.anim_kick();
        self.invalidate();
    }

    /// 记录按压起始：kind 0 行 / 1 筛选段 / 2 顶部按钮 / 3 行内按钮；index 为对应序号
    fn press_start(&mut self, kind: u8, index: i32) {
        if self.legacy_ui() {
            return;
        }
        self.press_ui = Some((kind, index));
        self.press_prev = Some(self.selected);
        self.anim.set_from(anim::K_PRESS, 0.0, 1.0);
        self.anim_kick();
    }

    /// 清理按压态：松开 / 捕获丢失 / 面板隐藏时调用
    fn clear_press(&mut self) {
        if self.legacy_ui() {
            return;
        }
        self.press_ui = None;
        self.press_prev = None;
        self.anim.set(anim::K_PRESS, 0.0);
        self.anim_kick();
    }

    fn sync_query_from_edit(&mut self) {
        if self.suppress_change {
            return;
        }
        let text = unsafe { read_window_text(self.edit) };
        if text == self.query {
            return;
        }
        let became_empty = text.is_empty();
        self.query = text;
        self.selected = 0;
        self.scroll = 0;
        self.hover = None;
        self.refresh_list();
        self.invalidate();
        if became_empty {
            unsafe {
                let _ = InvalidateRect(Some(self.edit), None, true);
            }
        }
    }

    fn clear_query(&mut self) {
        self.query.clear();
        unsafe {
            self.suppress_change = true;
            let _ = SetWindowTextW(self.edit, w!(""));
            self.suppress_change = false;
            let _ = InvalidateRect(Some(self.edit), None, true);
            let _ = SetFocus(Some(self.edit));
        }
        self.selected = 0;
        self.scroll = 0;
        self.hover = None;
        self.refresh_list();
        self.invalidate();
    }

    fn move_selection(&mut self, delta: i32) {
        if self.filtered.is_empty() {
            return;
        }
        if delta < 0 {
            self.selected = self.selected.saturating_sub(1);
        } else if self.selected + 1 < self.filtered.len() {
            self.selected += 1;
        }
        self.ensure_visible();
        self.sync_selection_anim(true);
    }

    /// 方向键上下移动：双栏下保持在同一列（跨行步长 2），单栏等价 ±1
    fn move_selection_vertical(&mut self, dir: i32) {
        if self.filtered.is_empty() {
            return;
        }
        let cols = self.grid_cols();
        let delta = dir.signum() * cols as i32;
        let cur = self.selected as i32;
        let next = cur + delta;
        if next >= 0 && (next as usize) < self.filtered.len() {
            // 行优先排列下 ±cols 仍在同一列；若目标超出尾页半行则保持不动
            let old_col = cur.rem_euclid(cols as i32);
            if (next.rem_euclid(cols as i32)) == old_col {
                self.selected = next as usize;
            }
        }
        self.ensure_visible();
        self.sync_selection_anim(true);
    }

    /// 双栏下左右切换列（仅同一视觉行内）；单栏不处理
    fn move_selection_horizontal(&mut self, dir: i32) -> bool {
        let cols = self.grid_cols();
        if cols < 2 || self.filtered.is_empty() {
            return false;
        }
        let offset = self.selected.saturating_sub(self.scroll);
        let col = offset % cols;
        let row = offset / cols;
        let ncol = col as i32 + dir.signum();
        if ncol < 0 || ncol >= cols as i32 {
            return true;
        }
        let idx = self.scroll + row * cols + ncol as usize;
        if idx < self.filtered.len() {
            self.selected = idx;
            self.ensure_visible();
            self.sync_selection_anim(true);
        }
        true
    }

    /// 切换过滤分段
    fn set_filter(&mut self, i: usize) {
        if self.filter == i {
            return;
        }
        let old_slider = self.anim.get_or(anim::K_SLIDER, self.filter as f32);
        self.filter = i;
        self.selected = 0;
        self.scroll = 0;
        self.hover = None;
        self.hover_action = None;
        self.refresh_list();
        // 滑块平移到新段（中途反向：弹簧从当前值继续）
        self.anim.set_from(anim::K_SLIDER, old_slider, i as f32);
        self.anim_kick();
        self.invalidate();
    }

    /// 行内操作按钮：0 置顶 / 1 预览 / 2 仅复制 / 3 删除
    fn row_action(&mut self, filtered_pos: usize, a: usize) {
        if filtered_pos >= self.filtered.len() {
            return;
        }
        let entry = self.store.entries[self.filtered[filtered_pos]].clone();
        self.selected = filtered_pos;
        match a {
            0 => self.toggle_pin_id(entry.id),
            1 => {
                self.hide_panel();
                unsafe { uistyle::preview_open(self, &entry) };
            }
            2 => self.copy_only_entry(&entry),
            3 => self.delete_id(entry.id),
            _ => {}
        }
        if a == 0 {
            self.sync_selection_anim(false);
        }
    }

    fn move_selection_page(&mut self, delta: i32) {
        if self.filtered.is_empty() {
            return;
        }
        let next = (self.selected as i32 + delta).clamp(0, self.filtered.len() as i32 - 1);
        self.selected = next as usize;
        self.ensure_visible();
        self.sync_selection_anim(true);
    }

    fn jump_selection(&mut self, to_end: bool) {
        if self.filtered.is_empty() {
            return;
        }
        self.selected = if to_end { self.filtered.len() - 1 } else { 0 };
        self.ensure_visible();
        self.sync_selection_anim(true);
    }

    fn show_search_help(&mut self) {
        self.set_status(
            "语法：@来源 type:image/text/file #标签 /正则/ sort:time · 视图：Ctrl+Shift+D 密度 · L 分栏 · E 扩展",
        );
    }

    /// 将列表滚动到指定首条下标（自动钳制并清理悬停态）
    fn set_scroll_index(&mut self, next: usize) {
        let cap = self.capacity();
        if cap == 0 || self.filtered.len() <= cap {
            return;
        }
        let max_scroll = self.filtered.len() - cap;
        let next = next.min(max_scroll);
        if next != self.scroll {
            self.scroll = next;
            self.hover = None;
            self.hover_action = None;
            self.update_rows_visible();
            let cap = self.capacity();
            if cap > 0 {
                let max_scroll = self.filtered.len().saturating_sub(cap);
                if self.scroll > max_scroll {
                    self.scroll = max_scroll;
                    self.update_rows_visible();
                }
            }
            // 滚轮滚动 / 滚动条拖动翻页只重绘列表视口与滚动条，不清除搜索框输入焦点外观、不重画搜索栏
            self.invalidate_scroll_area();
        }
    }

    fn scroll_by(&mut self, delta: i32) {
        let cap = self.capacity();
        if cap == 0 || self.filtered.len() <= cap {
            return;
        }
        let step = delta * self.grid_cols() as i32;
        let cur = self.scroll as i32;
        self.set_scroll_index((cur + step).max(0) as usize);
    }

    /// 点击面板滚动条轨道：按一屏容量翻页
    fn scroll_page(&mut self, dir: i32) {
        let cap = self.capacity();
        if cap == 0 || self.filtered.len() <= cap {
            return;
        }
        let cur = self.scroll as i32;
        self.set_scroll_index((cur + dir * cap as i32).max(0) as usize);
    }

    fn apply_theme(&mut self, dark: bool) {
        self.theme = if dark { Theme::dark() } else { Theme::light() };
        self.legacy_theme = if dark {
            legacy::ui::Theme::dark()
        } else {
            legacy::ui::Theme::light()
        };
        if self.legacy_ui() {
            self.refresh_legacy_brushes();
        } else {
            self.refresh_panel_glass();
        }
        self.invalidate();
        uistyle::settings_invalidate(self);
    }

    /// 0.11 极简 UI 使用纯色主题画刷（无玻璃融合）
    fn refresh_legacy_brushes(&mut self) {
        unsafe {
            let field = self.legacy_theme.field;
            let bg = self.legacy_theme.bg;
            self.edit_bg = field;
            if !self.edit_brush.0.is_null() {
                let _ = DeleteObject(HGDIOBJ(self.edit_brush.0));
            }
            self.edit_brush = CreateSolidBrush(field);
            if !self.bg_brush.0.is_null() {
                let _ = DeleteObject(HGDIOBJ(self.bg_brush.0));
            }
            self.bg_brush = CreateSolidBrush(bg);
        }
    }

    /// 应用设置窗里选择的界面风格：销毁旧风格子窗、重建画刷与面板布局，再以新风格打开设置窗。
    /// 通过 WM_APPLY_UI_STYLE 投递到主窗口消息循环调用，避免在设置窗 WndProc 内销毁自身。
    pub fn apply_ui_style(&mut self) {
        uistyle::menu_close(self);
        uistyle::rulesdlg_hide(self);
        unsafe {
            if !self.settings_hwnd.0.is_null() {
                let _ = DestroyWindow(self.settings_hwnd);
                self.settings_hwnd = HWND(ptr::null_mut());
            }
        }
        self.settings_recording = false;
        self.settings_note = None;
        self.settings_scroll = 0;
        self.settings_drag = None;
        let dark = self.theme.dark;
        self.apply_theme(dark);
        self.refresh_list();
        self.relayout();
        self.invalidate();
        self.open_settings();
    }

    /// 刷新主面板玻璃背景缓存，并按顶部平均色重建搜索框底色画刷。
    /// 只在显示 / 移动结束 / 缩放结束 / 主题切换 / DPI 变化 / 系统设置变化时调用，动画帧里不要调。
    fn refresh_panel_glass(&mut self) {
        unsafe {
            let visible = IsWindowVisible(self.hwnd).as_bool();
            if glass::reduce_transparency() {
                // 系统关闭透明效果 / 高对比度 / 远程会话：丢弃缓存，绘制层自动退回渐变玻璃
                glass::invalidate(self.hwnd);
            } else if !visible {
                // 只有隐藏状态下抓屏才不含自身窗口
                let mut rect = RECT::default();
                let _ = GetWindowRect(self.hwnd, &mut rect);
                let _ = glass::refresh(self.hwnd, rect, self.theme.dark, self.scale);
            } else if glass::cached_dark(self.hwnd) != Some(self.theme.dark) {
                // 可见状态下主题切换：不能重抓（会抓到自己），丢弃旧主题缓存退回渐变，下次隐藏后重抓
                glass::invalidate(self.hwnd);
            }
            let pal = visual::Palette::of(self.theme.dark);
            let bg = if let Some(top) = glass::top_avg(self.hwnd) {
                visual::colorref(glass::blend_over_top(top, pal.field_bg))
            } else {
                self.theme.field
            };
            self.edit_bg = bg;
            if !self.edit_brush.0.is_null() {
                let _ = DeleteObject(HGDIOBJ(self.edit_brush.0));
            }
            self.edit_brush = CreateSolidBrush(bg);
        }
    }

    fn rebuild_fonts(&mut self) {
        self.thumbs.borrow_mut().clear();
        unsafe {
            self.fonts.destroy();
            self.fonts = Fonts::new(self.scale);
            let _ = windows::Win32::UI::WindowsAndMessaging::SendMessageW(
                self.edit,
                WM_SETFONT,
                Some(WPARAM(self.fonts.body.0 as usize)),
                Some(LPARAM(1)),
            );
        }
        uistyle::settings_invalidate(self);
    }

    /// 取某个显示器的工作区（物理像素）
    fn work_rect_of_monitor(monitor: HMONITOR) -> (i32, i32, i32, i32) {
        unsafe {
            let mut mi = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(monitor, &mut mi).as_bool() {
                (mi.rcWork.left, mi.rcWork.top, mi.rcWork.right, mi.rcWork.bottom)
            } else {
                (0, 0, 1920, 1080)
            }
        }
    }

    fn reposition(&mut self) {
        // 动画期间被重新定位：放弃旧的滑入起点，直接对齐到新位置
        self.slide_from_x = None;
        unsafe {
            let (w, h) = self.panel_dimensions(self.filtered.len());
            let sc = self.scale;
            // 侧边栏形态：紧贴工作区所选侧边（0 间隙）、顶部对齐、占满工作区高度
            if self.config.window_mode != 0 {
                let (l, t, r, _b) = self.sidebar_work_rect();
                let x = if self.config.window_mode == 1 {
                    l
                } else {
                    (r - w).max(l)
                };
                let _ = SetWindowPos(
                    self.hwnd,
                    Some(HWND_TOPMOST),
                    x,
                    t,
                    w,
                    h,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
                apply_panel_region(self, w, h);
                return;
            }
            let (x, y) = match self.config.panel_pos {
                1 => {
                    // 鼠标指针位置：出现在指针右下方 12 逻辑像素，并完整钳制在指针所在显示器工作区内
                    let mut pt = POINT::default();
                    let _ = GetCursorPos(&mut pt);
                    let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
                    let (l, t, r, b) = Self::work_rect_of_monitor(mon);
                    let gap = ui::px(12.0, sc);
                    let x = (pt.x + gap).min(r - w).max(l);
                    let y = (pt.y + gap).min(b - h).max(t);
                    (x, y)
                }
                _ => {
                    // 屏幕居中（默认，保持原有水平居中 + 垂直 18% 行为）
                    let (left, top, right, bottom) = self.monitor_work_rect();
                    let x = left + ((right - left - w) / 2).max(0);
                    let max_y = bottom - h - ui::px(16.0, sc);
                    let preferred_y = top + ((bottom - top) as f32 * 0.18) as i32;
                    let y = preferred_y.min(max_y).max(top);
                    (x, y)
                }
            };
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                x,
                y,
                w,
                h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            apply_panel_region(self, w, h);
        }
    }

    fn show_panel(&mut self) {
        self.show_panel_ex(true);
    }

    /// 呼出面板：activate=false 用于侧边栏边缘悬停唤出，不抢当前应用焦点，点击面板后再激活。
    fn show_panel_ex(&mut self, activate: bool) {
        unsafe {
            if self.config.window_mode != 0 {
                // 每次呼出都贴到鼠标当前所在显示器，随后固定在这一次的屏幕
                self.sidebar_work = self.sidebar_work_rect_at_cursor();
            }
            let fg = GetForegroundWindow();
            if is_usable_target(fg, self.hwnd, self.edit) {
                self.target_hwnd = fg;
                self.target_focus = focused_window_of(fg);
            }
            self.status = None;
            self.query.clear();
            self.suppress_change = true;
            let _ = SetWindowTextW(self.edit, w!(""));
            self.suppress_change = false;
            let _ = InvalidateRect(Some(self.edit), None, true);
            self.selected = 0;
            self.scroll = 0;
            self.hover = None;
            self.hover_action = None;
            self.sidebar_mouse_entered = false;
            self.sidebar_outside_since = None;
            self.sidebar_edge_since = None;
            self.refresh_list();
            self.reposition();
            // 抓屏缓存必须在窗口隐藏且位于最终目标位置时进行（侧边栏滑入前先按目标位抓屏）
            if !self.legacy_ui() {
                self.refresh_panel_glass();
            }
            // 侧边栏：记录目标位置并先放到屏幕边缘外的起点，由 anim_tick 按 K_PANEL 进度滑入
            if self.config.window_mode != 0 {
                let mut rc = RECT::default();
                let _ = GetWindowRect(self.hwnd, &mut rc);
                let w = (rc.right - rc.left).max(1);
                let tx = rc.left;
                let from = if self.config.window_mode == 1 {
                    tx - (w as f32 * 0.5) as i32
                } else {
                    tx + (w as f32 * 0.5) as i32
                };
                self.slide_from_x = Some(from);
                self.slide_target_x = tx;
                let _ = SetWindowPos(
                    self.hwnd,
                    None,
                    from,
                    rc.top,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            } else {
                self.slide_from_x = None;
            }
            let _ = ShowWindow(self.hwnd, if activate { SW_SHOW } else { SW_SHOWNOACTIVATE });
            if activate {
                let _ = BringWindowToTop(self.hwnd);
                let _ = SetForegroundWindow(self.hwnd);
                let _ = SetFocus(Some(self.edit));
            }
            // v0.12 呼出动效：进度 0→1、位移 12*scale→0；选中条 / 滑块先对齐，不从 0 飞入
            self.anim.set_from(anim::K_PANEL, self.anim.get(anim::K_PANEL), 1.0);
            self.anim.set_from(anim::K_PANEL_DY, 12.0 * self.scale, 0.0);
            self.anim.snap(anim::K_SLIDER, self.filter as f32);
            self.anim.snap(anim::K_STATUS, 0.0);
            self.sync_selection_anim(false);
            self.clear_press();
            self.anim_kick();
            self.invalidate();
            let _ = UpdateWindow(self.hwnd);
        }
    }

    fn hide_panel(&mut self) {
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
            // 隐藏后让下次呼出重新抓屏：同位置矩形命中缓存会复用旧背景
            if !self.legacy_ui() {
                glass::invalidate(self.hwnd);
            }
        }
        self.hide_when_settled = false;
        self.slide_from_x = None;
        self.hover = None;
        self.hover_action = None;
        self.sidebar_mouse_entered = false;
        self.sidebar_outside_since = None;
        self.sidebar_edge_since = None;
        // 隐藏后必须先离开边缘热区才重新允许悬停唤出，避免刚收起就弹回来
        self.sidebar_armed = false;
        // 面板隐藏：复位入场动效并清按压态，下次呼出重新播放
        self.anim.snap(anim::K_PANEL, 0.0);
        self.anim.snap(anim::K_PANEL_DY, 0.0);
        self.anim.snap(anim::K_PANEL_DX, 0.0);
        self.anim.snap(anim::K_SEL_A, 0.0);
        self.anim.snap(anim::K_STATUS, 0.0);
        self.clear_press();
    }

    /// 带动画收起面板（非粘贴路径）：先播放淡出 / 收回动效，结束后由 anim_tick 调 hide_panel 隐藏。
    /// 窗口不可见时直接返回；粘贴、打开子窗等需要零等待的路径仍直接调 hide_panel。
    fn dismiss_panel_animated(&mut self) {
        let visible = unsafe { IsWindowVisible(self.hwnd).as_bool() };
        if !visible {
            return;
        }
        self.hide_when_settled = true;
        self.anim.set_from(anim::K_PANEL, self.anim.get(anim::K_PANEL), 0.0);
        self.anim.set_from(anim::K_PANEL_DY, self.anim.get(anim::K_PANEL_DY), 10.0 * self.scale);
        self.anim_kick();
    }

    fn sidebar_overlay_open(&self) -> bool {
        if self.in_menu {
            return true;
        }
        unsafe {
            let vis = |h: HWND| !h.0.is_null() && IsWindowVisible(h).as_bool();
            vis(self.settings_hwnd)
                || vis(self.preview_hwnd)
                || vis(self.menu_hwnd)
                || vis(self.rules_hwnd)
        }
    }

    /// 侧边栏边缘轮询（50ms）：隐藏时检测贴边悬停唤出；显示时未固定则检测鼠标移开自动收起
    fn tick_sidebar_edge(&mut self) {
        if self.config.window_mode == 0 {
            return;
        }
        if self.sidebar_overlay_open() {
            self.sidebar_edge_since = None;
            return;
        }
        unsafe {
            let mut pt = POINT::default();
            if GetCursorPos(&mut pt).is_err() {
                return;
            }
            let (l, t, r, b) = self.sidebar_work_rect_at_cursor();
            let sc = self.scale;
            let zone = ui::px(SIDEBAR_EDGE_ZONE, sc).max(3);
            let arm_zone = ui::px(SIDEBAR_ARM_ZONE, sc).max(zone + 4);
            let in_edge = (if self.config.window_mode == 1 {
                pt.x <= l + zone - 1
            } else {
                pt.x >= r - zone
            }) && pt.y >= t
                && pt.y < b;
            let near_edge = (if self.config.window_mode == 1 {
                pt.x <= l + arm_zone - 1
            } else {
                pt.x >= r - arm_zone
            }) && pt.y >= t
                && pt.y < b;
            let now = model::now_ms();
            let visible = IsWindowVisible(self.hwnd).as_bool();

            if !visible {
                if !near_edge {
                    self.sidebar_armed = true;
                }
                if !self.sidebar_armed {
                    self.sidebar_edge_since = None;
                    return;
                }
                if in_edge {
                    let since = *self.sidebar_edge_since.get_or_insert(now);
                    if now.saturating_sub(since) >= SIDEBAR_EDGE_DELAY_MS {
                        self.sidebar_edge_since = None;
                        self.sidebar_armed = false;
                        self.show_panel_ex(false);
                    }
                } else {
                    self.sidebar_edge_since = None;
                }
                return;
            }

            self.sidebar_edge_since = None;
            if self.sidebar_pinned {
                self.sidebar_outside_since = None;
                return;
            }
            if self.panel_scroll_drag.is_some() || self.panel_resize_start.is_some() {
                self.sidebar_outside_since = None;
                return;
            }
            let mut wr = windows::Win32::Foundation::RECT::default();
            let inside = GetWindowRect(self.hwnd, &mut wr).is_ok()
                && pt.x >= wr.left
                && pt.x < wr.right
                && pt.y >= wr.top
                && pt.y < wr.bottom;
            if inside {
                self.sidebar_mouse_entered = true;
                self.sidebar_outside_since = None;
            } else if self.sidebar_mouse_entered {
                let since = *self.sidebar_outside_since.get_or_insert(now);
                if now.saturating_sub(since) >= SIDEBAR_RETRACT_MS {
                    self.dismiss_panel_animated();
                }
            }
        }
    }

    fn sync_edge_timer(&self) {
        unsafe {
            if self.config.window_mode != 0 {
                SetTimer(Some(self.hwnd), TIMER_EDGE, 50, None);
            } else {
                let _ = KillTimer(Some(self.hwnd), TIMER_EDGE);
            }
        }
    }

    /// 切换窗口形态：0 标准浮窗 / 1 左侧边栏 / 2 右侧边栏
    pub fn set_window_mode(&mut self, mode: u32) {
        if mode > 2 || self.config.window_mode == mode {
            return;
        }
        self.config.window_mode = mode;
        self.config.save(&self.store.data_dir);
        self.sidebar_pinned = false;
        self.sidebar_mouse_entered = false;
        self.sidebar_armed = true;
        self.sidebar_edge_since = None;
        self.sidebar_outside_since = None;
        self.sync_edge_timer();
        self.refresh_list();
        self.invalidate();
    }

    pub fn toggle_sidebar_pin(&mut self) {
        if self.config.window_mode == 0 {
            return;
        }
        self.sidebar_pinned = !self.sidebar_pinned;
        self.sidebar_outside_since = None;
        if self.sidebar_pinned {
            self.set_status("已固定");
        } else {
            self.set_status("已取消固定");
        }
        self.invalidate();
    }

    fn dismiss_panel(&mut self) {
        let target = self.target_hwnd;
        let focus = self.target_focus;
        self.dismiss_panel_animated();
        self.restore_target(target, focus, false);
    }

    fn toggle_panel(&mut self) {
        let visible = unsafe { IsWindowVisible(self.hwnd).as_bool() };
        if visible {
            self.dismiss_panel();
        } else {
            self.show_panel();
        }
    }

    fn reset_search_input(&mut self) {
        self.query.clear();
        unsafe {
            self.suppress_change = true;
            let _ = SetWindowTextW(self.edit, w!(""));
            self.suppress_change = false;
            let _ = InvalidateRect(Some(self.edit), None, true);
        }
    }

    pub fn clipboard_put(&mut self, entry: &Entry, force_plain: bool) -> bool {
        let ok = if entry.is_file() {
            clipboard::set_files_clipboard(self.hwnd, &entry.paths)
        } else if entry.is_image() {
            match std::fs::read(self.store.image_path(entry)) {
                Ok(bytes) => {
                    if entry.image.to_ascii_lowercase().ends_with(".png") {
                        match img::decode_to_rgba(&bytes) {
                            Some((rgba, w, h)) => {
                                let dibv5 = img::rgba_to_dibv5(&rgba, w, h);
                                let dib = img::rgba_to_dib24(&rgba, w, h, [255, 255, 255]);
                                clipboard::set_image_clipboard_formats(
                                    self.hwnd,
                                    Some(&bytes),
                                    dibv5.as_deref(),
                                    dib.as_deref(),
                                )
                            }
                            None => false,
                        }
                    } else {
                        // 旧版历史里的原始 .dib：能解码就升级为 PNG + V5 + 24 位，失败则按原格式贴出
                        match img::dib_to_rgba(&bytes) {
                            Some((rgba, w, h)) => {
                                let png = img::encode_png(&rgba, w, h);
                                let dibv5 = img::rgba_to_dibv5(&rgba, w, h);
                                let dib = img::rgba_to_dib24(&rgba, w, h, [255, 255, 255]);
                                clipboard::set_image_clipboard_formats(
                                    self.hwnd,
                                    png.as_deref(),
                                    dibv5.as_deref(),
                                    dib.as_deref(),
                                )
                            }
                            None => clipboard::set_legacy_dib_clipboard(self.hwnd, &bytes),
                        }
                    }
                }
                Err(_) => false,
            }
        } else {
            // 原格式粘贴：同时写入纯文本 + HTML Format / Rich Text Format；
            // Shift+Enter 强制纯文本，或卡片胶囊切到“纯文本”时只写 CF_UNICODETEXT。
            let use_rich = !force_plain && !entry.rich_plain && entry.has_rich();
            if use_rich {
                let html = entry.rich_html_bytes();
                let rtf = entry.rich_rtf_bytes();
                if html.is_some() || rtf.is_some() {
                    clipboard::set_text_with_rich_clipboard(
                        self.hwnd,
                        &entry.text,
                        html.as_deref(),
                        rtf.as_deref(),
                    )
                } else {
                    clipboard::set_text_clipboard(self.hwnd, &entry.text)
                }
            } else {
                clipboard::set_text_clipboard(self.hwnd, &entry.text)
            }
        };
        if ok {
            unsafe {
                self.last_clipboard_seq = GetClipboardSequenceNumber();
            }
        }
        ok
    }

    pub fn notify_tray(&self, title: &str, body: &str, warning: bool) {
        if !self.tray_added {
            return;
        }
        unsafe {
            let mut nid = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: self.hwnd,
                uID: 1,
                uFlags: NIF_INFO,
                ..Default::default()
            };
            for (i, ch) in title.encode_utf16().take(63).enumerate() {
                nid.szInfoTitle[i] = ch;
            }
            for (i, ch) in body.encode_utf16().take(255).enumerate() {
                nid.szInfo[i] = ch;
            }
            nid.dwInfoFlags = if warning { NIIF_WARNING } else { NIIF_INFO };
            let ok = Shell_NotifyIconW(NIM_MODIFY, &nid).as_bool();
            dlog(
                self,
                &format!("notify_tray ok={ok} warning={warning}: {title} / {body}"),
            );
        }
    }

    pub fn restore_target(&self, target: HWND, focus: HWND, do_paste: bool) {
        unsafe {
            if target.0.is_null() || !IsWindow(Some(target)).as_bool() {
                return;
            }
            dlog(self, &format!("restore: target={:?} fg_before={:?}", target.0, GetForegroundWindow().0));
            let ok_fg = SetForegroundWindow(target);
            let mut tries = 0;
            for _ in 0..20 {
                if GetForegroundWindow() == target {
                    break;
                }
                tries += 1;
                sleep(Duration::from_millis(5));
            }
            restore_focus_across_threads(target, focus);
            sleep(Duration::from_millis(30));
            dlog(self, &format!("restore: setfg={:?} tries={tries} fg_now={:?}", ok_fg, GetForegroundWindow().0));
            if !do_paste {
                return;
            }
            let target_elevated = window_process_elevated(target);
            let self_elevated = current_process_elevated();
            let simulate_uipi = std::env::var_os("QINGTIE_SIMULATE_UIPI").is_some();
            dlog(self, &format!("restore: target_elevated={target_elevated} self_elevated={self_elevated} simulate={simulate_uipi}"));
            if (target_elevated && !self_elevated) || simulate_uipi {
                self.notify_tray(
                    "轻贴",
                    "目标窗口以管理员权限运行，无法自动粘贴。内容已复制到剪贴板，请按 Ctrl+V 手动粘贴。",
                    true,
                );
                return;
            }
            if GetForegroundWindow() != target {
                self.notify_tray(
                    "轻贴",
                    "无法切回目标窗口，内容已在剪贴板，请按 Ctrl+V 手动粘贴。",
                    true,
                );
                return;
            }
            let sent = send_ctrl_v();
            sleep(Duration::from_millis(30));
            dlog(self, &format!("restore: sendinput={sent:?} fg_after={:?}", GetForegroundWindow().0));
            if sent.0 == 0 || sent.1 == 0 {
                self.notify_tray(
                    "轻贴",
                    "自动粘贴被系统拦截，内容已在剪贴板，请按 Ctrl+V 手动粘贴。",
                    true,
                );
            }
        }
    }

    /// plain = true 对应 Shift+Enter（强制仅纯文本）；否则遵循卡片胶囊“原格式/纯文本”
    fn paste_at(&mut self, filtered_pos: usize, plain: bool) {
        if filtered_pos >= self.filtered.len() {
            return;
        }
        let entry = self.store.entries[self.filtered[filtered_pos]].clone();
        let target = self.target_hwnd;
        let focus = self.target_focus;
        self.hide_panel();
        if self.clipboard_put(&entry, plain) {
            self.restore_target(target, focus, true);
        }
        self.reset_search_input();
    }

    fn copy_only_at(&mut self, filtered_pos: usize) {
        if filtered_pos >= self.filtered.len() {
            return;
        }
        let entry = self.store.entries[self.filtered[filtered_pos]].clone();
        let target = self.target_hwnd;
        let focus = self.target_focus;
        self.hide_panel();
        if self.clipboard_put(&entry, false) {
            self.restore_target(target, focus, false);
        }
        self.reset_search_input();
    }

    fn copy_only_entry(&mut self, entry: &Entry) {
        let target = self.target_hwnd;
        let focus = self.target_focus;
        self.hide_panel();
        if self.clipboard_put(entry, false) {
            self.restore_target(target, focus, false);
        }
        self.reset_search_input();
    }

    fn pin_selected(&mut self) {
        if let Some(&idx) = self.filtered.get(self.selected) {
            let id = self.store.entries[idx].id;
            self.store.toggle_pin(id);
            self.refresh_list();
            self.invalidate();
        }
    }

    fn delete_selected(&mut self) {
        if let Some(&idx) = self.filtered.get(self.selected) {
            let id = self.store.entries[idx].id;
            self.delete_id(id);
        }
    }

    fn delete_id(&mut self, id: u64) {
        let Some((entry, index)) = self.store.take_out(id) else {
            return;
        };
        self.thumbs.borrow_mut().remove(&id);
        self.masks.borrow_mut().remove(&id);
        self.revealed.remove(&id);
        // #14：引用语义下，历史条目删除即移出队列
        if self.queue.iter().any(|q| q.id == id) {
            self.queue.retain(|q| q.id != id);
            self.queue_save();
            self.update_tray_tip();
        }
        if let Some(old) = self.undo.take() {
            self.store.drop_file(&old.entry);
        }
        self.undo = Some(UndoDelete {
            entry,
            index,
            at: model::now_ms(),
        });
        self.refresh_list();
        self.set_status("已删除 · 5 秒内 Ctrl+Z 撤销");
    }

    fn undo_delete(&mut self) -> bool {
        let Some(u) = &self.undo else {
            return false;
        };
        if model::now_ms().saturating_sub(u.at) > UNDO_WINDOW_MS {
            if let Some(u) = self.undo.take() {
                self.store.drop_file(&u.entry);
                self.thumbs.borrow_mut().remove(&u.entry.id);
            }
            self.status = None;
            self.finish_timer_if_idle();
            self.invalidate();
            return false;
        }
        let u = self.undo.take().unwrap();
        let id = u.entry.id;
        self.store.restore(u.entry, u.index);
        self.status = None;
        self.finish_timer_if_idle();
        self.refresh_list();
        if let Some(pos) = self
            .filtered
            .iter()
            .position(|&i| self.store.entries[i].id == id)
        {
            self.selected = pos;
            self.ensure_visible();
            self.sync_selection_anim(false);
        }
        self.invalidate();
        true
    }

    fn set_status(&mut self, s: &str) {
        self.status = Some((s.to_string(), model::now_ms() + UNDO_WINDOW_MS));
        unsafe {
            SetTimer(Some(self.hwnd), TIMER_STATUS, 200, None);
        }
        self.anim.set_from(anim::K_STATUS, self.anim.get(anim::K_STATUS), 1.0);
        self.anim_kick();
        self.invalidate();
    }

    fn has_pending_burn(&self) -> bool {
        self.store.entries.iter().any(|e| e.burn_at > 0)
    }

    fn finish_timer_if_idle(&mut self) {
        if self.undo.is_none() && self.status.is_none() && !self.has_pending_burn() {
            unsafe {
                let _ = KillTimer(Some(self.hwnd), TIMER_STATUS);
            }
        }
    }

    fn tick_status(&mut self) {
        let now = model::now_ms();
        let burned = self.store.expire_burned();
        if burned > 0 {
            self.cleanup_after_prune();
            self.refresh_list();
            self.status = Some(("敏感内容已到期，自动清除".to_string(), now + UNDO_WINDOW_MS));
        }
        if let Some(u) = &self.undo {
            if now.saturating_sub(u.at) > UNDO_WINDOW_MS {
                if let Some(u) = self.undo.take() {
                    self.store.drop_file(&u.entry);
                    self.thumbs.borrow_mut().remove(&u.entry.id);
                }
            }
        }
        if let Some((_, until)) = &self.status {
            if *until <= now {
                self.status = None;
            }
        }
        if self.status.is_none() {
            self.anim.set(anim::K_STATUS, 0.0);
            self.anim_kick();
        }
        self.finish_timer_if_idle();
        self.invalidate();
    }

    fn toggle_pin_id(&mut self, id: u64) {
        self.store.toggle_pin(id);
        self.refresh_list();
        self.invalidate();
    }

    fn context_menu_for_row(&mut self, filtered_pos: usize, x: i32, y: i32) {
        if filtered_pos >= self.filtered.len() {
            return;
        }
        let entry = self.store.entries[self.filtered[filtered_pos]].clone();
        let in_queue = self.queue.iter().any(|q| q.id == entry.id);
        let revealed = self.revealed.contains(&entry.id);
        let mut items = vec![
            menu::MenuItem::new(
                1,
                if entry.pinned { "取消置顶" } else { "置顶" },
                "Ctrl+P",
                menu::Icon::Pin,
            ),
            menu::MenuItem::new(4, "预览 / 编辑…", "Ctrl+E", menu::Icon::Preview),
            menu::MenuItem::new(2, "仅复制", "Ctrl+Enter", menu::Icon::Copy),
        ];
        if !entry.sensitive.is_empty() {
            items.push(menu::MenuItem::new(
                5,
                if revealed { "隐藏敏感内容" } else { "显示敏感内容" },
                "Ctrl+R",
                menu::Icon::Lock,
            ));
        }
        items.push(menu::MenuItem::new(
            6,
            if in_queue { "移出粘贴队列" } else { "加入粘贴队列" },
            "Ctrl+Q",
            menu::Icon::Queue(in_queue),
        ));
        let density_label = self.density_menu_item_label();
        items.push(
            menu::MenuItem::new(16, &density_label, "Ctrl+Shift+D", menu::Icon::Density)
                .separated(),
        );
        items.push(
            menu::MenuItem::new(3, "删除", "Ctrl+D", menu::Icon::Trash)
                .danger()
                .separated(),
        );
        self.anim.set_from(anim::K_MENU, self.anim.get(anim::K_MENU), 1.0);
        self.anim_kick();
        uistyle::menu_open(self, items, Some(entry), x, y);
    }

    fn tray_menu(&mut self) {
        let hotkey = self.hotkey_text();
        let density_label = self.density_menu_item_label();
        let pause_label = if self.paused { "恢复监听" } else { "暂停监听" };
        let pause_icon = if self.paused { menu::Icon::Play } else { menu::Icon::Pause };
        let items = vec![
            menu::MenuItem::new(10, "打开轻贴", &hotkey, menu::Icon::Window),
            menu::MenuItem::new(16, &density_label, "Ctrl+Shift+D", menu::Icon::Density),
            menu::MenuItem::new(12, pause_label, "", pause_icon).separated(),
            menu::MenuItem::new(13, "清空历史…", "", menu::Icon::Trash).danger(),
            menu::MenuItem::new(14, "设置…", "", menu::Icon::Gear).separated(),
            menu::MenuItem::new(15, "关于轻贴", "", menu::Icon::Info),
            menu::MenuItem::new(11, "退出", "", menu::Icon::Quit).separated(),
        ];
        let mut pt = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut pt);
        }
        self.anim.set_from(anim::K_MENU, self.anim.get(anim::K_MENU), 1.0);
        self.anim_kick();
        uistyle::menu_open(self, items, None, pt.x, pt.y);
    }

    fn execute_menu_cmd(&mut self, cmd: u32) {
        let entry = self.menu_entry.take();
        match cmd {
            1 => {
                if let Some(e) = entry {
                    self.toggle_pin_id(e.id);
                }
            }
            2 => {
                if let Some(e) = entry {
                    self.copy_only_entry(&e);
                }
            }
            3 => {
                if let Some(e) = entry {
                    self.delete_id(e.id);
                }
            }
            4 => {
                if let Some(e) = entry {
                    self.hide_panel();
                    unsafe {
                        uistyle::preview_open(self, &e);
                    }
                }
            }
            5 => {
                if let Some(e) = entry {
                    self.toggle_reveal_id(e.id);
                }
            }
            6 => {
                if let Some(e) = entry {
                    self.toggle_queue_entry(&e);
                }
            }
            10 => self.show_panel(),
            12 => {
                self.toggle_paused();
                if unsafe { IsWindowVisible(self.hwnd).as_bool() } {
                    let msg = if self.paused {
                        "剪贴板监听已暂停"
                    } else {
                        "剪贴板监听已恢复"
                    };
                    self.set_status(msg);
                }
            }
            13 => {
                let _ = self.clear_all_with_confirm(self.hwnd);
            }
            14 => self.open_settings(),
            15 => self.show_about(),
            16 => self.cycle_density_view(),
            11 => unsafe {
                let _ = DestroyWindow(self.hwnd);
            },
            _ => {}
        }
    }

    fn on_clipboard_update(&mut self) {
        unsafe {
            let seq = GetClipboardSequenceNumber();
            if seq == self.last_clipboard_seq {
                return;
            }
            if self.paused {
                self.last_clipboard_seq = seq;
                return;
            }
            let app_name = clipboard::foreground_app_name(self.hwnd, self.edit);
            let Some(clip) = clipboard::read_clipboard(self.hwnd) else {
                return;
            };
            let changed = match clip {
                Clip::Text { text, html, rtf } => {
                    let outcome = self.store.add_text_with_rich(
                        &text,
                        html.as_deref(),
                        rtf.as_deref(),
                        &app_name,
                        &self.config,
                    );
                    if outcome.changed {
                        if outcome.truncated && IsWindowVisible(self.hwnd).as_bool() {
                            self.status = Some((
                                "内容超长，仅保留前 200 KB".to_string(),
                                model::now_ms() + UNDO_WINDOW_MS,
                            ));
                            SetTimer(Some(self.hwnd), TIMER_STATUS, 200, None);
                        }
                        if self.store.entries.iter().any(|e| e.burn_at > 0) {
                            SetTimer(Some(self.hwnd), TIMER_STATUS, 200, None);
                        }
                        if outcome.sensitive.is_empty() == false {
                            self.masks.borrow_mut().remove(
                                &self.store.entries.first().map(|e| e.id).unwrap_or(0),
                            );
                        }
                    }
                    outcome.changed
                }
                Clip::Files(paths) => self.store.add_files(&paths, &app_name),
                Clip::Png(bytes) => match img::decode_to_rgba(&bytes) {
                    Some((_, w, h)) => self.store.add_image_png(&bytes, w, h, &app_name),
                    None => false,
                },
                Clip::Jpeg(bytes) => match img::decode_to_rgba(&bytes) {
                    Some((rgba, w, h)) => match img::encode_png(&rgba, w, h) {
                        Some(png) => self.store.add_image_png(&png, w, h, &app_name),
                        None => false,
                    },
                    None => false,
                },
                Clip::Image {
                    dib,
                    width,
                    height,
                } => match img::dib_to_rgba(&dib) {
                    Some((rgba, w, h)) => match img::encode_png(&rgba, w, h) {
                        Some(png) => self.store.add_image_png(&png, w, h, &app_name),
                        None => self.store.add_image(&dib, width, height, &app_name),
                    },
                    None => self.store.add_image(&dib, width, height, &app_name),
                },
            };
            if changed {
                if IsWindowVisible(self.hwnd).as_bool() {
                    self.refresh_list();
                    self.invalidate();
                } else {
                    self.filtered.clear();
                }
            }
        }
    }

    // ---------- 快捷键 ----------

    pub fn hotkey_text(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        let m = self.config.hotkey_mods;
        if m & MOD_CONTROL.0 != 0 {
            parts.push("Ctrl".into());
        }
        if m & MOD_ALT.0 != 0 {
            parts.push("Alt".into());
        }
        if m & MOD_SHIFT.0 != 0 {
            parts.push("Shift".into());
        }
        if m & MOD_WIN.0 != 0 {
            parts.push("Win".into());
        }
        parts.push(key_name(self.config.hotkey_vk));
        parts.join("+")
    }

    pub fn hotkey_preset_index(&self) -> Option<usize> {
        HOTKEY_PRESETS
            .iter()
            .position(|(m, v, _)| *m == self.config.hotkey_mods && *v == self.config.hotkey_vk)
    }

    /// 设置页切换浮窗位置：0 居中 / 1 鼠标（左右位置由窗口形态的左右侧边栏承担）
    pub fn set_panel_pos(&mut self, pos: u32) {
        if pos > 1 || self.config.panel_pos == pos {
            return;
        }
        self.config.panel_pos = pos;
        self.config.save(&self.store.data_dir);
        unsafe {
            if IsWindowVisible(self.hwnd).as_bool() {
                self.reposition();
            }
        }
        self.invalidate();
    }

    /// 设置页切换列表分栏：0 自动 / 1 单栏 / 2 双栏
    pub fn set_panel_cols(&mut self, cols: u32) {
        if cols > 2 {
            return;
        }
        if self.config.panel_cols == cols {
            return;
        }
        self.config.panel_cols = cols;
        self.config.panel_w = 0;
        self.config.panel_h = 0;
        self.config.save(&self.store.data_dir);
        self.hover = None;
        self.hover_action = None;
        self.refresh_list();
        unsafe {
            if IsWindowVisible(self.hwnd).as_bool() {
                self.reposition();
            }
        }
        self.invalidate();
        let msg = match cols {
            2 => "已切换为双栏视图 · 拖动边缘可调整大小".to_string(),
            0 => format!(
                "已切换为自动分栏（当前 {} 列）· 拖动边缘自动增减列数",
                self.grid_cols()
            ),
            _ => "已切换为单栏视图".to_string(),
        };
        self.set_status(&msg);
    }

    pub fn set_panel_density(&mut self, density: u32) {
        let u = uistyle::Ui::of(self);
        let density = u.density_tier(density);
        if self.config.panel_density == density {
            return;
        }
        self.config.panel_density = density;
        self.config.save(&self.store.data_dir);
        self.hover = None;
        self.hover_action = None;
        self.refresh_list();
        unsafe {
            if IsWindowVisible(self.hwnd).as_bool() {
                self.reposition();
            }
        }
        self.invalidate();
        let msg = format!(
            "密度：{}（再点切{} · Ctrl+Shift+D）",
            u.density_label(density),
            u.density_next_label(density)
        );
        self.set_status(&msg);
    }

    /// 卡片密度循环：舒适 → 紧凑 → 单行 → 舒适
    pub fn cycle_density_view(&mut self) {
        let u = uistyle::Ui::of(self);
        let next = u.density_next(self.config.panel_density);
        self.set_panel_density(next);
    }

    /// 处理面板内视图快捷键，返回是否已消费该按键
    pub fn handle_view_shortcut(&mut self, vk: u16, ctrl: bool, shift: bool) -> bool {
        let floating = self.config.window_mode == 0;
        match view_shortcut_action(vk, ctrl, shift, floating) {
            Some(ViewShortcut::Density) => {
                self.cycle_density_view();
                true
            }
            Some(ViewShortcut::Cols) => {
                self.toggle_cols_view();
                true
            }
            Some(ViewShortcut::Ext) => {
                self.toggle_extended_view();
                true
            }
            None => false,
        }
    }

    fn density_menu_item_label(&self) -> String {
        format!(
            "卡片密度：{} → {}",
            uistyle::Ui::of(self).density_label(self.config.panel_density),
            uistyle::Ui::of(self).density_next_label(self.config.panel_density)
        )
    }

    pub fn suspend_hotkey(&mut self) {
        if self.hotkey_registered {
            unsafe {
                let _ = UnregisterHotKey(Some(self.hwnd), HOTKEY_ID);
            }
            self.hotkey_registered = false;
        }
    }

    pub fn resume_hotkey(&mut self) {
        if self.hotkey_registered {
            return;
        }
        unsafe {
            if RegisterHotKey(
                Some(self.hwnd),
                HOTKEY_ID,
                HOT_KEY_MODIFIERS(self.config.hotkey_mods),
                self.config.hotkey_vk,
            )
            .is_ok()
            {
                self.hotkey_registered = true;
            }
        }
    }

    pub fn apply_hotkey(&mut self, mods: u32, vk: u32) -> Result<(), String> {
        if mods == 0 {
            return Err("请至少按住 Alt / Ctrl / Shift / Win 中的一键".into());
        }
        if vk == 0 || vk == 0x1B {
            return Err("该按键不能作为快捷键".into());
        }
        if mods == self.config.hotkey_mods && vk == self.config.hotkey_vk {
            self.resume_hotkey();
            return Ok(());
        }
        self.suspend_hotkey();
        // Win+V 同样走 RegisterHotKey：注册成功后系统剪贴板历史的同名热键会被本程序接管
        let ok = unsafe {
            RegisterHotKey(Some(self.hwnd), HOTKEY_ID, HOT_KEY_MODIFIERS(mods), vk).is_ok()
        };
        if ok {
            self.hotkey_registered = true;
            self.config.hotkey_mods = mods;
            self.config.hotkey_vk = vk;
            self.config.save(&self.store.data_dir);
            Ok(())
        } else {
            // 恢复旧快捷键
            self.resume_hotkey();
            Err("该快捷键已被其他程序占用，未更改".into())
        }
    }

    // ---------- 设置相关 ----------

    pub fn set_history_limit(&mut self, n: usize) {
        if !HISTORY_LIMITS.contains(&n) {
            return;
        }
        self.config.history_limit = n;
        self.config.save(&self.store.data_dir);
        self.store.configure(&self.config);
        self.cleanup_after_prune();
        self.refresh_list();
        self.invalidate();
    }

    pub fn set_retention_days(&mut self, days: u32) {
        if !RETENTION_DAYS.contains(&days) {
            return;
        }
        self.config.retention_days = days;
        self.config.save(&self.store.data_dir);
        self.store.configure(&self.config);
        self.cleanup_after_prune();
        self.refresh_list();
        self.invalidate();
    }

    pub fn set_max_mb(&mut self, mb: u32) {
        if !MAX_MB_OPTIONS.contains(&mb) {
            return;
        }
        self.config.max_mb = mb;
        self.config.save(&self.store.data_dir);
        self.store.configure(&self.config);
        self.cleanup_after_prune();
        self.refresh_list();
        self.invalidate();
    }

    pub fn set_clean_links(&mut self, on: bool) {
        self.config.clean_links = on;
        self.config.save(&self.store.data_dir);
        uistyle::settings_invalidate(self);
    }

    pub fn set_mask_sensitive(&mut self, on: bool) {
        self.config.mask_sensitive = on;
        self.config.save(&self.store.data_dir);
        self.invalidate();
    }

    pub fn set_auto_rules(&mut self, on: bool) {
        self.config.auto_rules = on;
        self.config.save(&self.store.data_dir);
    }

    pub fn set_burn_secs(&mut self, secs: u32) {
        if !BURN_OPTIONS.contains(&secs) {
            return;
        }
        self.config.burn_secs = secs;
        self.config.save(&self.store.data_dir);
    }

    fn cleanup_after_prune(&mut self) {
        let live: HashSet<u64> = self.store.entries.iter().map(|e| e.id).collect();
        self.thumbs.borrow_mut().retain(|k, _| live.contains(k));
        self.masks.borrow_mut().retain(|k, _| live.contains(k));
        self.revealed.retain(|k| live.contains(k));
        // #14：队列采用历史条目引用语义；被清理/到期/删除的条目同步移出队列并持久化
        let before = self.queue.len();
        self.queue.retain(|q| live.contains(&q.id));
        if self.queue.len() != before || !self.queue.is_empty() {
            self.queue_save();
        } else if self.store.data_dir.join(QUEUE_FILE).exists() {
            self.queue_save();
        }
    }

    // ---------- 粘贴队列（Issue #14：data/queue.json 持久化，存历史条目 id 引用） ----------

    fn queue_load(&mut self) {
        let path = self.store.data_dir.join(QUEUE_FILE);
        let raw = match std::fs::read(&path) {
            Ok(b) => b,
            Err(_) => return,
        };
        let ids: Vec<u64> = serde_json::from_slice(&raw).unwrap_or_default();
        let stored_len = ids.len();
        self.queue.clear();
        let mut seen: HashSet<u64> = HashSet::new();
        for id in ids {
            if !seen.insert(id) {
                continue;
            }
            if let Some(e) = self.store.entries.iter().find(|e| e.id == id) {
                self.queue.push_back(e.clone());
            }
        }
        // 若文件里含有已被历史清理掉的旧 id，启动后顺手把 queue.json 归一化
        if stored_len != self.queue.len() {
            self.queue_save();
        }
    }

    fn queue_save(&self) {
        let path = self.store.data_dir.join(QUEUE_FILE);
        let tmp = self.store.data_dir.join("queue.json.tmp");
        let ids: Vec<u64> = self.queue.iter().map(|q| q.id).collect();
        if let Ok(json) = serde_json::to_vec(&ids) {
            if std::fs::write(&tmp, json).is_ok() {
                let _ = std::fs::rename(&tmp, &path);
            }
        }
    }

    // ---------- 粘贴队列 / 敏感遮罩 / 预览 ----------

    fn tray_tip_for(&self) -> String {
        if self.paused {
            "轻贴 · 已暂停监听".into()
        } else if !self.queue.is_empty() {
            format!("轻贴 · 队列 {} 条", self.queue.len())
        } else {
            "轻贴 · 剪贴板".into()
        }
    }

    pub fn queue_add_current(&mut self) {
        let visible = unsafe { IsWindowVisible(self.hwnd).as_bool() };
        let Some(entry) = self.store.entries.first().cloned() else {
            if visible {
                self.set_status("没有可加入队列的内容");
            }
            return;
        };
        if self.queue.iter().any(|q| q.id == entry.id) {
            if visible {
                self.set_status("该条已在粘贴队列中");
            }
            return;
        }
        self.queue.push_back(entry);
        self.queue_save();
        self.update_tray_tip();
        if visible {
            self.set_status(&format!("已加入粘贴队列，共 {} 条", self.queue.len()));
        }
        self.invalidate();
    }

    pub fn queue_paste_next(&mut self) {
        let visible = unsafe { IsWindowVisible(self.hwnd).as_bool() };
        let Some(mut entry) = self.queue.pop_front() else {
            if visible {
                self.set_status("粘贴队列为空");
            } else {
                self.notify_tray("轻贴", "粘贴队列为空，先用 Ctrl+Alt+C 采集内容", false);
            }
            self.update_tray_tip();
            self.invalidate();
            return;
        };
        self.queue_save();
        // 队列里存的是入队时的副本；贴出前按 id 取历史里的最新版本（保留最新原文/富文本）
        if let Some(cur) = self.store.entries.iter().find(|e| e.id == entry.id) {
            entry = cur.clone();
        }
        unsafe {
            wait_hotkey_released();
        }
        let target = unsafe {
            let fg = GetForegroundWindow();
            if IsWindow(Some(fg)).as_bool()
                && fg != self.hwnd
                && fg != self.edit
                && fg != self.preview_hwnd
            {
                fg
            } else {
                self.target_hwnd
            }
        };
        if self.clipboard_put(&entry, false) {
            self.restore_target(target, HWND(ptr::null_mut()), true);
        }
        self.update_tray_tip();
        if visible {
            let msg = if self.queue.is_empty() {
                "已贴出队列最后一条".to_string()
            } else {
                format!("已贴出 1 条，队列剩余 {} 条", self.queue.len())
            };
            self.set_status(&msg);
        }
        self.invalidate();
    }

    fn toggle_queue_entry(&mut self, entry: &Entry) {
        if let Some(pos) = self.queue.iter().position(|q| q.id == entry.id) {
            self.queue.remove(pos);
            self.queue_save();
            self.update_tray_tip();
            self.set_status("已移出粘贴队列");
        } else {
            self.queue.push_back(entry.clone());
            self.queue_save();
            self.update_tray_tip();
            self.set_status(&format!("已加入粘贴队列，共 {} 条", self.queue.len()));
        }
        self.invalidate();
    }

    fn toggle_queue_selected(&mut self) {
        if let Some(&idx) = self.filtered.get(self.selected) {
            let entry = self.store.entries[idx].clone();
            self.toggle_queue_entry(&entry);
        }
    }

    fn toggle_reveal_id(&mut self, id: u64) {
        if !self.store.entries.iter().any(|e| e.id == id && !e.sensitive.is_empty()) {
            return;
        }
        if self.revealed.remove(&id) {
            self.set_status("已重新遮罩敏感内容");
        } else {
            self.revealed.insert(id);
            self.set_status("已显示敏感内容，仅本次有效");
        }
        self.invalidate();
    }

    fn toggle_reveal_selected(&mut self) {
        if let Some(&idx) = self.filtered.get(self.selected) {
            let id = self.store.entries[idx].id;
            self.toggle_reveal_id(id);
        }
    }

    /// 点击卡片上的“原格式/纯文本”胶囊：只改粘贴格式，不触发粘贴
    fn toggle_rich_plain_at(&mut self, filtered_pos: usize) {
        let Some(&idx) = self.filtered.get(filtered_pos) else {
            return;
        };
        let id = self.store.entries[idx].id;
        match self.store.toggle_rich_plain(id) {
            Some(true) => self.set_status("该条已改为纯文本粘贴 · 再点胶囊可切回原格式"),
            Some(false) => self.set_status("该条已改为原格式粘贴 · 再点胶囊可切换纯文本"),
            None => return,
        }
        self.refresh_list();
        self.invalidate();
    }

    fn preview_selected(&mut self) {
        let Some(&idx) = self.filtered.get(self.selected) else {
            return;
        };
        let entry = self.store.entries[idx].clone();
        self.hide_panel();
        unsafe {
            uistyle::preview_open(self, &entry);
        }
    }

    pub fn toggle_paused(&mut self) {
        self.paused = !self.paused;
        unsafe {
            if !self.paused {
                self.last_clipboard_seq = GetClipboardSequenceNumber();
            }
        }
        self.update_tray_tip();
        self.invalidate();
        uistyle::settings_invalidate(self);
    }

    fn update_tray_tip(&self) {
        if !self.tray_added {
            return;
        }
        unsafe {
            let mut nid = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: self.hwnd,
                uID: 1,
                uFlags: NIF_TIP,
                ..Default::default()
            };
            let tip: Vec<u16> = self.tray_tip_for().encode_utf16().collect();
            for (i, c) in tip.iter().enumerate().take(127) {
                nid.szTip[i] = *c;
            }
            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    pub fn autostart_enabled(&self) -> bool {
        read_autostart_value().is_some()
    }

    pub fn set_autostart(&mut self, on: bool) -> Result<(), String> {
        write_autostart_value(on)
    }

    /// 设置页「自动更新」开关：写入 config.json 立即生效；开启后尽快触发一次后台检查。
    pub fn set_auto_update_enabled(&mut self, on: bool) {
        self.config.auto_update = on;
        self.config.save(&self.store.data_dir);
        if on {
            self.next_auto_update_at = Instant::now();
            if self.update_status.starts_with("当前 ") || self.update_status.starts_with("已关闭") {
                self.update_status = format!("当前 v{}", env!("CARGO_PKG_VERSION"));
            }
        } else {
            self.update_status = format!("已关闭自动更新（当前 v{}）", env!("CARGO_PKG_VERSION"));
        }
        uistyle::settings_invalidate(self);
    }

    /// 设置页「检查更新」按钮：后台线程检查 + 下载 + 校验，发现新版后同样自动安装重启。
    pub fn manual_check_update(&mut self) {
        start_update_check(self, true);
    }

    pub fn open_data_dir(&self) {
        let _ = std::process::Command::new("explorer.exe")
            .arg(&self.store.data_dir)
            .spawn();
    }

    pub fn clear_all_with_confirm(&mut self, owner: HWND) -> bool {
        let text: Vec<u16> = "将删除全部剪贴板历史（文字与图片），此操作不可恢复。\n\n确定继续？"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let cap: Vec<u16> = "清空全部历史"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let res = unsafe {
            MessageBoxW(
                Some(owner),
                PCWSTR(text.as_ptr()),
                PCWSTR(cap.as_ptr()),
                MB_YESNO | MB_ICONWARNING,
            )
        };
        if res != IDYES {
            return false;
        }
        if let Some(u) = self.undo.take() {
            self.store.drop_file(&u.entry);
        }
        self.store.clear_all();
        self.thumbs.borrow_mut().clear();
        self.masks.borrow_mut().clear();
        self.revealed.clear();
        self.queue.clear();
        self.queue_save();
        self.update_tray_tip();
        self.status = None;
        self.finish_timer_if_idle();
        self.refresh_list();
        self.invalidate();
        uistyle::settings_invalidate(self);
        true
    }

    /// 恢复默认设置（Issue #4）：二次确认后把 Config 全字段重置为默认值并即时应用。
    /// 复位热键注册（回到默认 Alt+V）、暂停监听、上限/保留/容量与各开关；不删除数据目录、不改注册表自启动项。
    pub fn restore_defaults_with_confirm(&mut self, owner: HWND) -> bool {
        let text: Vec<u16> = "将把呼出快捷键、历史上限、历史保留、容量上限、敏感自动清除与各项开关恢复为默认值，并立即生效。\n\n不会清空历史记录（超出默认上限的旧条目会按规则清理），也不改动开机自启动。\n\n确定继续？"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let cap: Vec<u16> = "恢复默认设置"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let res = unsafe {
            MessageBoxW(
                Some(owner),
                PCWSTR(text.as_ptr()),
                PCWSTR(cap.as_ptr()),
                MB_YESNO | MB_ICONWARNING,
            )
        };
        if res != IDYES {
            return false;
        }
        if self.settings_recording {
            self.settings_recording = false;
        }
        // 暂停监听是运行时状态，默认恢复为正常监听
        if self.paused {
            self.paused = false;
            unsafe {
                self.last_clipboard_seq = GetClipboardSequenceNumber();
            }
        }
        self.config = Config::default();
        self.config.save(&self.store.data_dir);
        // 窗口形态回默认浮窗，清理侧边栏运行期状态与边缘轮询
        self.sidebar_pinned = false;
        self.sidebar_mouse_entered = false;
        self.sidebar_armed = true;
        self.sidebar_edge_since = None;
        self.sidebar_outside_since = None;
        self.sync_edge_timer();
        // 热键回到默认 Alt+V：注销当前热键后按新配置重新注册
        self.suspend_hotkey();
        self.resume_hotkey();
        // 上限 / 保留天数 / 容量上限立即生效并清理超限条目
        self.store.configure(&self.config);
        self.cleanup_after_prune();
        self.refresh_list();
        self.update_tray_tip();
        self.invalidate();
        uistyle::settings_invalidate(self);
        true
    }

    pub fn open_settings(&mut self) {
        let visible = unsafe { IsWindowVisible(self.hwnd).as_bool() };
        if visible {
            self.hide_panel();
        }
        unsafe {
            if self.settings_hwnd.0.is_null() {
                self.settings_hwnd = uistyle::settings_create_window(self as *mut App);
                if self.settings_hwnd.0.is_null() {
                    return;
                }
            }
            let fg = GetForegroundWindow();
            if is_usable_target(fg, self.hwnd, self.edit) {
                self.settings_prev = fg;
            }
            self.settings_recording = false;
            self.settings_note = None;
            self.settings_scroll = 0;
            self.settings_drag = None;
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let (mut l, mut t, mut r, mut b) = (0, 0, 1920, 1080);
            if GetMonitorInfoW(mon, &mut mi).as_bool() {
                l = mi.rcWork.left;
                t = mi.rcWork.top;
                r = mi.rcWork.right;
                b = mi.rcWork.bottom;
            }
            // 高度随工作区收敛，避免 125%/200% 缩放下底部「关闭」落到屏幕外
            let scale = self.scale;
            let mut work_w = (r - l) as f32 / scale;
            let mut work_h = (b - t) as f32 / scale;
            // 验收用：QINGTIE_FORCE_WORK_AREA=宽x高（逻辑像素）模拟小屏/高缩放工作区
            if let Some((ow, oh)) = forced_work_area() {
                work_w = ow;
                work_h = oh;
            }
            let (lw, lh) = uistyle::settings_initial_size(
                self.legacy_ui(),
                work_w,
                work_h,
                self.config.settings_w,
                self.config.settings_h,
            );
            let w = ui::px(lw, scale);
            let h = ui::px(lh, scale);
            let x = l + ((r - l - w) / 2).max(0);
            let y = t + ((b - t - h) / 2).max(0);
            // 先隐藏态定位并抓屏做玻璃背景（抓屏时不含自身），再显示并挂上阴影
            let _ = SetWindowPos(
                self.settings_hwnd,
                Some(HWND_TOPMOST),
                x,
                y,
                w,
                h,
                SWP_NOACTIVATE,
            );
            let sr = RECT {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            };
            if !self.legacy_ui() {
                let _ = glass::refresh(self.settings_hwnd, sr, self.theme.dark, self.scale);
            }
            let _ = ShowWindow(self.settings_hwnd, SW_SHOW);
            let _ = SetForegroundWindow(self.settings_hwnd);
            let _ = InvalidateRect(Some(self.settings_hwnd), None, false);
            // v0.12：设置窗分组切换 / 开关 / 分段的动效由 B 在 settings.rs 里驱动，这里先启动步进定时器
            self.anim_kick();
            dlog(
                self,
                &format!(
                    "open_settings work={:.0}x{:.0} -> {:.0}x{:.0} at ({},{}) px={}x{} scale={}",
                    work_w, work_h, lw, lh, x, y, w, h, scale
                ),
            );
        }
    }

    pub fn close_settings(&mut self) {
        if self.settings_recording {
            self.settings_recording = false;
            self.resume_hotkey();
        }
        uistyle::rulesdlg_hide(self);
        self.settings_note = None;
        if !self.settings_hwnd.0.is_null() {
            self.settings_scroll = 0;
            self.settings_drag = None;
            unsafe {
                let _ = ShowWindow(self.settings_hwnd, SW_HIDE);
            }
        }
        if !self.settings_prev.0.is_null()
            && unsafe { IsWindow(Some(self.settings_prev)).as_bool() }
        {
            unsafe {
                let _ = SetForegroundWindow(self.settings_prev);
            }
        }
        self.invalidate();
    }

    fn show_about(&self) {
        let text = format!(
            "轻贴 v{}\n中文 Windows 轻量剪贴板工具\n\n{} 呼出 · 单击选中，双击或回车粘贴\n纯本地离线，不联网、无账号",
            env!("CARGO_PKG_VERSION"),
            self.hotkey_text()
        );
        let body: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let cap: Vec<u16> = "关于轻贴".encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            let _ = MessageBoxW(
                Some(self.hwnd),
                PCWSTR(body.as_ptr()),
                PCWSTR(cap.as_ptr()),
                MB_OK | MB_ICONINFORMATION,
            );
        }
    }
}

unsafe fn token_elevated(process: HANDLE) -> Option<bool> {
    let mut tok = HANDLE(ptr::null_mut());
    if OpenProcessToken(process, TOKEN_QUERY, &mut tok).is_err() {
        return None;
    }
    let mut elev: u32 = 0;
    let mut ret: u32 = 0;
    let res = GetTokenInformation(
        tok,
        TokenElevation,
        Some(&mut elev as *mut u32 as *mut core::ffi::c_void),
        size_of::<u32>() as u32,
        &mut ret,
    );
    let _ = CloseHandle(tok);
    if res.is_ok() {
        Some(elev != 0)
    } else {
        None
    }
}

unsafe fn current_process_elevated() -> bool {
    token_elevated(GetCurrentProcess()).unwrap_or(false)
}

unsafe fn window_process_elevated(hwnd: HWND) -> bool {
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == 0 {
        return false;
    }
    match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
        Ok(p) => {
            let e = token_elevated(p).unwrap_or(false);
            let _ = CloseHandle(p);
            e
        }
        Err(_) => false,
    }
}

/// 记录目标窗口当前聚焦的子控件（例如输入框），粘贴前尽力还原
unsafe fn focused_window_of(root: HWND) -> HWND {
    let tid = GetWindowThreadProcessId(root, None);
    if tid == 0 {
        return HWND(ptr::null_mut());
    }
    let mut gi = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    if GetGUIThreadInfo(tid, &mut gi).is_ok() {
        gi.hwndFocus
    } else {
        HWND(ptr::null_mut())
    }
}

/// 若目标应用重新激活后没有把焦点还给原来的输入框，则附加输入队列后补设焦点
unsafe fn restore_focus_across_threads(target: HWND, focus: HWND) {
    if focus.0.is_null() || !IsWindow(Some(focus)).as_bool() {
        return;
    }
    if GetAncestor(focus, GA_ROOT) != target {
        return;
    }
    let tid = GetWindowThreadProcessId(focus, None);
    let cur = GetCurrentThreadId();
    if tid == 0 || tid == cur {
        return;
    }
    let mut gi = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    if GetGUIThreadInfo(tid, &mut gi).is_err() {
        return;
    }
    if gi.hwndFocus == focus {
        return;
    }
    if AttachThreadInput(cur, tid, true).as_bool() {
        let _ = SetFocus(Some(focus));
        let _ = AttachThreadInput(cur, tid, false);
    }
}

unsafe fn read_window_text(hwnd: HWND) -> String {
    let len = GetWindowTextLengthW(hwnd);
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; len as usize + 1];
    let n = GetWindowTextW(hwnd, &mut buf);
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

unsafe fn window_class(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let n = GetClassNameW(hwnd, &mut buf);
    if n <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..n as usize])
}

unsafe fn is_usable_target(hwnd: HWND, own: HWND, edit: HWND) -> bool {
    if hwnd.0.is_null() || hwnd == own || hwnd == edit {
        return false;
    }
    if IsWindow(Some(hwnd)).as_bool() == false {
        return false;
    }
    let class = window_class(hwnd);
    !matches!(
        class.as_str(),
        "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Progman" | "WorkerW" | "Windows.UI.Core.CoreWindow"
    )
}

fn kb_input(vk: u16, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: 0,
                dwFlags: if up {
                    KEYEVENTF_KEYUP
                } else {
                    KEYBD_EVENT_FLAGS(0)
                },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

unsafe fn send_ctrl_v() -> (u32, u32) {
    // 先按下 Ctrl+V，再释放，留出短暂间隔兼容对时序敏感的应用
    let down = [
        kb_input(VK_CONTROL.0, false),
        kb_input(b'V' as u16, false),
    ];
    let up = [kb_input(b'V' as u16, true), kb_input(VK_CONTROL.0, true)];
    let a = SendInput(&down, size_of::<INPUT>() as i32);
    sleep(Duration::from_millis(15));
    let b = SendInput(&up, size_of::<INPUT>() as i32);
    (a, b)
}

unsafe fn key_down(vk: i32) -> bool {
    (GetKeyState(vk) as u16 & 0x8000) != 0
}

/// 全局热键在按下瞬间即触发；发送模拟 Ctrl+V 前先等用户松开热键修饰键，
/// 否则 Alt/Ctrl/Shift 仍处于按下状态，会把 Ctrl+V 变成组合键（甚至再次触发队列热键）
unsafe fn wait_hotkey_released() {
    for _ in 0..100 {
        let down = |vk: i32| (GetAsyncKeyState(vk) as u16 & 0x8000) != 0;
        if !(down(0x11) || down(0x12) || down(0x10) || down(0x5B) || down(0x5C) || down(0x56)) {
            break;
        }
        sleep(Duration::from_millis(10));
    }
    sleep(Duration::from_millis(25));
}

fn key_name(vk: u32) -> String {
    match vk {
        0x30..=0x39 => ((vk as u8) as char).to_string(),
        0x41..=0x5A => ((vk as u8) as char).to_string(),
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        0x20 => "Space".into(),
        0x09 => "Tab".into(),
        0x0D => "Enter".into(),
        0x24 => "Home".into(),
        0x23 => "End".into(),
        0x21 => "PgUp".into(),
        0x22 => "PgDn".into(),
        0x2D => "Insert".into(),
        0x2E => "Delete".into(),
        0x26 => "Up".into(),
        0x28 => "Down".into(),
        0x25 => "Left".into(),
        0x27 => "Right".into(),
        0xC0 => "`".into(),
        0xBD => "-".into(),
        0xBB => "=".into(),
        0xDB => "[".into(),
        0xDD => "]".into(),
        0xDC => "\\".into(),
        0xBA => ";".into(),
        0xDE => "'".into(),
        0xBC => ",".into(),
        0xBE => ".".into(),
        0xBF => "/".into(),
        _ => format!("键{:02X}", vk),
    }
}

unsafe extern "system" fn edit_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut App;
    if !ptr.is_null() {
        let app = &mut *ptr;
        if msg == WM_SETFOCUS || msg == WM_KILLFOCUS {
            let sig = if msg == WM_SETFOCUS {
                search_focus::FocusSignal::EditSetFocus
            } else if wparam.0 == app.hwnd.0 as usize {
                search_focus::FocusSignal::EditKillFocusToOwnPanel
            } else {
                search_focus::FocusSignal::EditKillFocusElsewhere
            };
            if app.search_focus.apply_focus_signal(sig) {
                // 只有真实焦点外观变化才重绘搜索胶囊区；列表悬停从不触发此分支
                app.invalidate_search_area();
            }
            // 不拦截焦点消息，继续交原生 EDIT 处理光标/选区
        }
        if msg == WM_KEYDOWN {
            let vk = wparam.0 as u16;
            let ctrl = key_down(VK_CONTROL.0 as i32);
            let shift = key_down(0x10);
            if app.handle_view_shortcut(vk, ctrl, shift) {
                app.block_next_char = true;
                return LRESULT(0);
            }
            if ctrl && (b'1' as u16..=b'9' as u16).contains(&vk) {
                app.block_next_char = true;
                let idx = (vk - b'1' as u16) as usize;
                if idx < app.filtered.len() {
                    app.paste_at(idx, false);
                }
                return LRESULT(0);
            }
            if ctrl && vk == b'P' as u16 {
                app.block_next_char = true;
                app.pin_selected();
                return LRESULT(0);
            }
            if ctrl && !shift && vk == b'D' as u16 {
                app.block_next_char = true;
                app.delete_selected();
                return LRESULT(0);
            }
            if ctrl && !shift && vk == b'E' as u16 {
                app.block_next_char = true;
                app.preview_selected();
                return LRESULT(0);
            }
            if ctrl && vk == b'R' as u16 {
                app.block_next_char = true;
                app.toggle_reveal_selected();
                return LRESULT(0);
            }
            if ctrl && vk == b'Q' as u16 {
                app.block_next_char = true;
                app.toggle_queue_selected();
                return LRESULT(0);
            }
            if ctrl && vk == 0xBC {
                app.block_next_char = true;
                app.open_settings();
                return LRESULT(0);
            }
            if ctrl && vk == b'Z' as u16 && app.undo.is_some() {
                if app.undo_delete() {
                    app.block_next_char = true;
                    return LRESULT(0);
                }
            }
            if app.grid_cols() > 1 && app.query.is_empty() && !ctrl && (vk == 0x25 || vk == 0x27) {
                // 双栏且搜索框为空时：← / → 在同一视觉行内左右切换列
                if app.move_selection_horizontal(if vk == 0x25 { -1 } else { 1 }) {
                    return LRESULT(0);
                }
            }
            if vk == VK_UP.0 {
                app.move_selection_vertical(-1);
                return LRESULT(0);
            }
            if vk == VK_DOWN.0 {
                app.move_selection_vertical(1);
                return LRESULT(0);
            }
            if ctrl && vk == 0x09 {
                // Ctrl+Tab / Ctrl+Shift+Tab 循环过滤分段
                app.block_next_char = true;
                let n = ui::FILTERS.len();
                let next = if shift {
                    (app.filter + n - 1) % n
                } else {
                    (app.filter + 1) % n
                };
                app.set_filter(next);
                return LRESULT(0);
            }
            if vk == 0x09 {
                // Tab / Shift+Tab 在列表内移动
                app.block_next_char = true;
                app.move_selection(if shift { -1 } else { 1 });
                return LRESULT(0);
            }
            let page = app.capacity().max(1) as i32;
            if vk == 0x21 {
                app.move_selection_page(-page);
                return LRESULT(0);
            }
            if vk == 0x22 {
                app.move_selection_page(page);
                return LRESULT(0);
            }
            if (vk == 0x24 || vk == 0x23) && app.query.is_empty() {
                app.jump_selection(vk == 0x23);
                return LRESULT(0);
            }
            if vk == 0x70 {
                app.block_next_char = true;
                app.show_search_help();
                return LRESULT(0);
            }
            if vk == VK_RETURN.0 {
                app.block_next_char = true;
                if !app.filtered.is_empty() {
                    if ctrl {
                        app.copy_only_at(app.selected);
                    } else {
                        app.paste_at(app.selected, shift);
                    }
                }
                return LRESULT(0);
            }
            if vk == VK_ESCAPE.0 {
                if !app.query.is_empty() {
                    app.clear_query();
                } else if app.filter != 0 {
                    app.set_filter(0);
                } else {
                    app.dismiss_panel();
                }
                return LRESULT(0);
            }
        } else if msg == WM_CHAR {
            // 拦截被用于快捷键的 Ctrl+1..9 / Ctrl+P 随后生成的 WM_CHAR
            if app.block_next_char {
                app.block_next_char = false;
                return LRESULT(0);
            }
        } else if msg == WM_ERASEBKGND {
            // 搜索框底色始终用与玻璃融合的动态画刷
            let hdc = HDC(wparam.0 as *mut core::ffi::c_void);
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let _ = windows::Win32::Graphics::Gdi::FillRect(hdc, &rc, app.edit_brush);
            return LRESULT(1);
        } else if msg == WM_PAINT {
            if app.legacy_ui() {
                // 0.11 极简 UI：空搜索时由 legacy::ui 绘制占位提示
                if app.query.is_empty() && GetWindowTextLengthW(hwnd) <= 0 {
                    let mut ps = windows::Win32::Graphics::Gdi::PAINTSTRUCT::default();
                    let hdc = windows::Win32::Graphics::Gdi::BeginPaint(hwnd, &mut ps);
                    let mut rc = RECT::default();
                    let _ = GetClientRect(hwnd, &mut rc);
                    uistyle::Ui::of(app).paint_edit_placeholder(app, hdc, rc);
                    let _ = windows::Win32::Graphics::Gdi::EndPaint(hwnd, &ps);
                    return LRESULT(0);
                }
                let old: WNDPROC = std::mem::transmute::<isize, WNDPROC>(app.edit_old_proc);
                return CallWindowProcW(old, hwnd, msg, wparam, lparam);
            }
            // 先让原生 EDIT 正常绘制文字 / 光标，再在空搜索时叠加占位提示（水平垂直居中）
            let old: WNDPROC = std::mem::transmute::<isize, WNDPROC>(app.edit_old_proc);
            let res = CallWindowProcW(old, hwnd, msg, wparam, lparam);
            if app.query.is_empty() && GetWindowTextLengthW(hwnd) == 0 {
                let mut rc = RECT::default();
                let _ = GetClientRect(hwnd, &mut rc);
                rc.left += ui::px(1.0, app.scale);
                rc.right -= ui::px(4.0, app.scale);
                let hdc = windows::Win32::Graphics::Gdi::GetDC(Some(hwnd));
                if !hdc.0.is_null() {
                    let pal = crate::visual::Palette::of(app.theme.dark);
                    let ph_col = if app.theme.dark {
                        pal.text_tertiary
                    } else {
                        crate::visual::rgb(134, 134, 139) // 定稿 CSS `.ph` #86868B
                    };
                    ui::draw_text(
                        hdc,
                        "搜索内容、拼音首字母、来源或标签",
                        rc,
                        &app.fonts.ph,
                        crate::visual::colorref(ph_col),
                        windows::Win32::Graphics::Gdi::DRAW_TEXT_FORMAT(
                            windows::Win32::Graphics::Gdi::DT_LEFT.0
                                | windows::Win32::Graphics::Gdi::DT_VCENTER.0
                                | windows::Win32::Graphics::Gdi::DT_SINGLELINE.0
                                | windows::Win32::Graphics::Gdi::DT_END_ELLIPSIS.0
                                | windows::Win32::Graphics::Gdi::DT_NOPREFIX.0,
                        ),
                    );
                    let _ = windows::Win32::Graphics::Gdi::ReleaseDC(Some(hwnd), hdc);
                }
            }
            return res;
        }
        let old: WNDPROC = std::mem::transmute::<isize, WNDPROC>(app.edit_old_proc);
        return CallWindowProcW(old, hwnd, msg, wparam, lparam);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn wnd_proc(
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
    let u = uistyle::Ui::of(app);
    match msg {
        WM_HOTKEY => {
            match wparam.0 as i32 {
                HOTKEY_ID => app.toggle_panel(),
                HOTKEY_QUEUE_PUSH => app.queue_add_current(),
                HOTKEY_QUEUE_PASTE => app.queue_paste_next(),
                _ => {}
            }
            LRESULT(0)
        }
        WM_CLIPBOARDUPDATE => {
            app.on_clipboard_update();
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            let ctrl = key_down(VK_CONTROL.0 as i32);
            let shift = key_down(0x10);
            if app.handle_view_shortcut(vk, ctrl, shift) {
                LRESULT(0)
            } else {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
        WM_TIMER => {
            if wparam.0 == TIMER_STATUS {
                app.tick_status();
            } else if wparam.0 == TIMER_EDGE {
                app.tick_sidebar_edge();
            } else if wparam.0 == TIMER_ANIM {
                if !app.legacy_ui() {
                    app.anim_tick();
                }
            } else if wparam.0 == TIMER_TIP {
                let _ = KillTimer(Some(app.hwnd), TIMER_TIP);
                if app.hover_action.is_some() && !app.tip_ready {
                    app.tip_ready = true;
                    if !app.legacy_ui() {
                        app.anim.set_from(anim::K_TIP, 0.0, 1.0);
                        app.anim_kick();
                    }
                    app.invalidate();
                }
            } else if wparam.0 == TIMER_UPDATE {
                tick_update_timer(app);
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as i32;
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            if id == EDIT_ID && code == EN_CHANGE {
                app.sync_query_from_edit();
            }
            LRESULT(0)
        }
        WM_CTLCOLOREDIT => {
            // WM_CTLCOLOREDIT 的 wParam 才是 HDC，lParam 是子控件 HWND（此前取反导致深色搜索框仍被按白底绘制）
            let hdc = HDC(wparam.0 as *mut core::ffi::c_void);
            let text_col = if u.legacy {
                app.legacy_theme.text
            } else {
                app.theme.text
            };
            SetTextColor(hdc, text_col);
            SetBkColor(hdc, app.edit_bg);
            LRESULT(app.edit_brush.0 as isize)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = windows::Win32::Graphics::Gdi::PAINTSTRUCT::default();
            let hdc = windows::Win32::Graphics::Gdi::BeginPaint(hwnd, &mut ps);
            u.paint_window(app, hdc);
            let _ = windows::Win32::Graphics::Gdi::EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut cr = windows::Win32::Foundation::RECT::default();
            let _ = GetClientRect(hwnd, &mut cr);
            let cw = (cr.right - cr.left).max(1);
            // 拖拽滚动条滑块：按抓取偏移反推首条下标
            if app.config.window_mode != 0 {
                app.sidebar_mouse_entered = true;
                app.sidebar_outside_since = None;
            }
            if let Some(grab) = app.panel_scroll_drag {
                if let Some(sb) = u.panel_scrollbar(app, cw) {
                    let target = u.scroll_from_thumb_top(
                        sb.track,
                        sb.content_h,
                        sb.view_h,
                        y - grab,
                        app.scale,
                    );
                    app.set_scroll_index(target.max(0) as usize);
                }
                return LRESULT(0);
            }
            let sb_hover = u.panel_scrollbar(app, cw)
                .map(|sb| panel_scroll_hit(app, &sb, cw, x, y))
                .unwrap_or(false);
            let mut extra_dirty: Vec<search_focus::Rect> = Vec::new();
            if sb_hover != app.panel_scroll_hover {
                app.panel_scroll_hover = sb_hover;
                if let Some(sb) = u.panel_scrollbar(app, cw) {
                    let pad = ui::px(4.0, app.scale).max(4);
                    extra_dirty.push(search_focus::Rect::from_win32(sb.track).expanded(pad));
                    extra_dirty.push(search_focus::Rect::from_win32(sb.thumb).expanded(pad));
                }
            }
            let h = if sb_hover { None } else { u.row_index_at(app, x, y) };
            let ha = if sb_hover {
                None
            } else if let Some(hit) = u.row_action_at(app, x, y) {
                Some(hit)
            } else if u.hit_settings(app, x, y, cr.bottom - cr.top) {
                Some((usize::MAX, 0))
            } else if u.hit_ext(app, x, y, cr.bottom - cr.top) {
                Some((usize::MAX, 1))
            } else if u.hit_cols(app, x, y, cr.bottom - cr.top) {
                Some((usize::MAX, 2))
            } else if u.hit_density(app, x, y, cr.bottom - cr.top) {
                Some((usize::MAX, 4))
            } else if u.hit_pin(app, x, y, cr.bottom - cr.top) {
                Some((usize::MAX, 3))
            } else {
                None
            };
            let prev_hover = app.hover;
            let prev_ha = app.hover_action;
            let tip_was_active = app.tip_ready || app.anim.get_or(anim::K_TIP, 0.0) > 0.01;
            if prev_hover != h || prev_ha != ha {
                // 先按旧状态取旧行矩形，再更新状态后取新行矩形，合并为一次局部脏矩形重绘
                let prev_row_rect = hover_cell_rect(app, &u, prev_hover, cw);
                app.hover = h;
                app.hover_action = ha;
                app.tip_ready = false;
                if !u.legacy {
                    app.anim.set(anim::K_TIP, 0.0);
                    if tip_was_active {
                        app.anim_kick();
                    }
                }
                let _ = KillTimer(Some(hwnd), TIMER_TIP);
                if ha.is_some() {
                    SetTimer(Some(hwnd), TIMER_TIP, 450, None);
                }
                let next_row_rect = hover_cell_rect(app, &u, h, cw);
                if let Some(r) = toolbar_hover_extra_rect(app, prev_ha, cw) {
                    extra_dirty.push(r);
                }
                if let Some(r) = toolbar_hover_extra_rect(app, ha, cw) {
                    extra_dirty.push(r);
                }
                if tip_was_active {
                    extra_dirty.push(search_focus::Rect::new(
                        0,
                        search_protected_rect(app, cw).bottom,
                        cw,
                        cr.bottom - cr.top,
                    ));
                }
                let dirty = search_focus::hover_dirty_rects(
                    prev_row_rect,
                    next_row_rect,
                    &extra_dirty,
                    search_protected_rect(app, cw),
                    search_focus::Rect::new(0, 0, cw, cr.bottom - cr.top),
                );
                invalidate_dirty_list_rects(hwnd, dirty);
            } else if !extra_dirty.is_empty() {
                // 仅滚动条悬停变化：滚动条轨道本就在搜索框下方，直接局部失效
                invalidate_dirty_list_rects(hwnd, extra_dirty);
            }
            let mut tme = windows::Win32::UI::Input::KeyboardAndMouse::TRACKMOUSEEVENT {
                cbSize: size_of::<windows::Win32::UI::Input::KeyboardAndMouse::TRACKMOUSEEVENT>()
                    as u32,
                dwFlags: windows::Win32::UI::Input::KeyboardAndMouse::TME_LEAVE,
                hwndTrack: app.hwnd,
                dwHoverTime: 0,
            };
            let _ = TrackMouseEvent(&mut tme);
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            let had = app.hover.is_some()
                || app.hover_action.is_some()
                || app.panel_scroll_hover;
            if had {
                let prev_row_rect = hover_cell_rect(app, &u, app.hover, app.client_w.max(1));
                let prev_tool_extra = toolbar_hover_extra_rect(app, app.hover_action, app.client_w.max(1));
                let tip_was_active = app.tip_ready || app.anim.get_or(anim::K_TIP, 0.0) > 0.01;
                app.hover = None;
                app.hover_action = None;
                app.tip_ready = false;
                let _ = KillTimer(Some(hwnd), TIMER_TIP);
                app.panel_scroll_hover = false;
                if !u.legacy {
                    app.anim.set(anim::K_TIP, 0.0);
                    if tip_was_active {
                        app.anim_kick();
                    }
                }
                let mut extra: Vec<search_focus::Rect> = Vec::new();
                if let Some(r) = prev_tool_extra {
                    extra.push(r);
                }
                if tip_was_active {
                    extra.push(search_focus::Rect::new(
                        0,
                        search_protected_rect(app, app.client_w.max(1)).bottom,
                        app.client_w.max(1),
                        app.client_h.max(1),
                    ));
                }
                let dirty = search_focus::hover_dirty_rects(
                    prev_row_rect,
                    None,
                    &extra,
                    search_protected_rect(app, app.client_w.max(1)),
                    search_focus::Rect::new(0, 0, app.client_w.max(1), app.client_h.max(1)),
                );
                invalidate_dirty_list_rects(hwnd, dirty);
            } else {
                app.hover = None;
                app.hover_action = None;
                app.tip_ready = false;
                let _ = KillTimer(Some(hwnd), TIMER_TIP);
                app.panel_scroll_hover = false;
            }
            LRESULT(0)
        }
        WM_SETFOCUS => {
            // 焦点落到主面板本体（如点到浮窗拖动空白带）时交还给搜索框，避免键盘输入丢失与蓝环跳变
            if !app.edit.0.is_null() {
                let _ = SetFocus(Some(app.edit));
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            app.tip_ready = false;
            let _ = KillTimer(Some(hwnd), TIMER_TIP);
            let mut cr = windows::Win32::Foundation::RECT::default();
            let _ = GetClientRect(hwnd, &mut cr);
            let cw = (cr.right - cr.left).max(1);
            let ch = cr.bottom - cr.top;
            // 自绘滚动条：优先于行命中，滑块拖拽 / 轨道翻页
            if let Some(sb) = u.panel_scrollbar(app, cw) {
                if panel_scroll_hit(app, &sb, cw, x, y) {
                    if y >= sb.thumb.top && y < sb.thumb.bottom {
                        app.panel_scroll_drag = Some(y - sb.thumb.top);
                        SetCapture(hwnd);
                    } else if y < sb.thumb.top {
                        app.scroll_page(-1);
                    } else {
                        app.scroll_page(1);
                    }
                    app.invalidate_scroll_area();
                    return LRESULT(0);
                }
            }
            if u.hit_clear(app, x, y) {
                app.clear_query();
            } else if !u.legacy && ui::hit_empty_clear(app, x, y) {
                // v0.12 空态「清除筛选」：清空搜索词并把分类重置为「全部」
                if !app.query.trim().is_empty() {
                    app.clear_query();
                }
                if app.filter != 0 {
                    app.set_filter(0);
                }
                let _ = SetFocus(Some(app.edit));
            } else if let Some(fi) = u.hit_rich_pill(app, x, y) {
                app.toggle_rich_plain_at(fi);
                // 点击胶囊后把焦点还给搜索框，保证 Enter/方向键继续可用
                let _ = SetFocus(Some(app.edit));
            } else if let Some(i) = u.hit_filter(app, x, y) {
                app.press_start(1, i as i32);
                app.set_filter(i);
                let _ = SetFocus(Some(app.edit));
            } else if u.hit_ext(app, x, y, ch) {
                app.press_start(2, 2);
                app.toggle_extended_view();
                let _ = SetFocus(Some(app.edit));
            } else if u.hit_cols(app, x, y, ch) {
                app.press_start(2, 1);
                app.toggle_cols_view();
                let _ = SetFocus(Some(app.edit));
            } else if u.hit_density(app, x, y, ch) {
                app.press_start(2, 0);
                app.cycle_density_view();
                let _ = SetFocus(Some(app.edit));
            } else if u.hit_pin(app, x, y, ch) {
                app.press_start(2, 4);
                app.toggle_sidebar_pin();
                let _ = SetFocus(Some(app.edit));
            } else if u.hit_settings(app, x, y, ch) {
                app.press_start(2, 3);
                app.open_settings();
            } else if let Some((row, a)) = u.row_action_at(app, x, y) {
                app.press_start(3, a as i32);
                app.row_action(row, a);
            } else if let Some(row) = u.row_index_at(app, x, y) {
                if u.legacy {
                    // 0.11 极简 UI：单击整行直接粘贴
                    app.paste_at(row, false);
                } else {
                    // v0.12：单击整行只选中；双击或 Enter 才粘贴
                    app.press_start(0, row as i32);
                    app.selected = row;
                    app.sync_selection_anim(true);
                    let _ = SetFocus(Some(app.edit));
                }
            } else {
                let _ = SetFocus(Some(app.edit));
            }
            LRESULT(0)
        }
        WM_LBUTTONDBLCLK => {
            if u.legacy {
                return LRESULT(0);
            }
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            app.tip_ready = false;
            let _ = KillTimer(Some(hwnd), TIMER_TIP);
            // 双击行内按钮 / 筛选段 / 顶部按钮不触发粘贴；仅整行双击粘贴
            if u.row_action_at(app, x, y).is_none() {
                if let Some(row) = u.row_index_at(app, x, y) {
                    app.selected = row;
                    app.clear_press();
                    app.paste_at(row, false);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if app.panel_scroll_drag.take().is_some() {
                let _ = ReleaseCapture();
                app.invalidate();
            }
            // 整行按下后拖出再松开：回退到按下前选中；留在同行则保持选中。绝不粘贴
            if !u.legacy {
            if let Some((kind, idx)) = app.press_ui {
                if kind == 0 {
                    let ux = (lparam.0 & 0xFFFF) as i16 as i32;
                    let uy = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                    if u.row_index_at(app, ux, uy) != Some(idx as usize) {
                        if let Some(prev) = app.press_prev {
                            app.selected = prev;
                            app.sync_selection_anim(false);
                        }
                    }
                }
            }
            }
            app.clear_press();
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            if app.panel_scroll_drag.take().is_some() {
                app.invalidate();
            }
            app.clear_press();
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            if let Some(row) = u.row_index_at(app, x, y) {
                app.selected = row;
                if u.legacy {
                    app.invalidate();
                } else {
                    app.sync_selection_anim(true);
                }
                let mut pt = POINT { x, y };
                let _ = ClientToScreen(app.hwnd, &mut pt);
                app.context_menu_for_row(row, pt.x, pt.y);
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xFFFF) as i16 as i32;
            if delta != 0 {
                app.scroll_by(if delta > 0 { -2 } else { 2 });
            }
            LRESULT(0)
        }
        WM_SETTINGCHANGE => {
            if lparam.0 != 0 {
                let ptr_str = lparam.0 as *const u16;
                let mut len = 0usize;
                while len < 64 && *ptr_str.add(len) != 0 {
                    len += 1;
                }
                let s = String::from_utf16_lossy(std::slice::from_raw_parts(ptr_str, len));
                if s == "ImmersiveColorSet" {
                    let dark = ui::system_uses_dark();
                    app.apply_theme(dark);
                }
            }
            if !u.legacy {
                // 重读系统“减少动画”，并按当前位置重抓玻璃背景
                app.anim.reduce_motion = read_reduce_motion();
                app.refresh_panel_glass();
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let new_dpi = (wparam.0 & 0xFFFF) as u32;
            if new_dpi >= 72 {
                app.dpi = new_dpi;
                app.scale = new_dpi as f32 / 96.0;
                app.rebuild_fonts();
                app.relayout();
                if !u.legacy {
                    app.sync_selection_anim(false);
                    app.refresh_panel_glass();
                }
            }
            LRESULT(0)
        }
        WM_GETMINMAXINFO => {
            let mmi = &mut *(lparam.0 as *mut MINMAXINFO);
            let sc = app.scale;
            let u = uistyle::Ui::of(app);
            if app.config.window_mode != 0 {
                // 侧边栏：宽 300–560 逻辑像素可拖，高度锁死为工作区全高
                let (l, t, r, b) = app.sidebar_work_rect();
                let phys_w = (r - l).max(1);
                let min_w = ui::px(u.sidebar_min_w(), sc).min(phys_w);
                let max_w = ui::px(u.sidebar_max_w(), sc)
                    .min((phys_w - ui::px(24.0, sc)).max(min_w))
                    .max(min_w);
                let h = (b - t).max(1);
                mmi.ptMinTrackSize.x = min_w;
                mmi.ptMinTrackSize.y = h;
                mmi.ptMaxTrackSize.x = max_w;
                mmi.ptMaxTrackSize.y = h;
                return LRESULT(0);
            }
            let (wl, wh) = app.work_logical();
            let min_w = u.panel_min_width(0, app.config.panel_cols);
            let max_w = (wl - 16.0).max(min_w).min(u.panel_max_w());
            let min_h_logical = u.min_panel_h(app.filtered.is_empty());
            let max_h = (wh - 24.0).max(min_h_logical);
            mmi.ptMinTrackSize.x = ui::px(min_w, sc);
            mmi.ptMinTrackSize.y = ui::px(min_h_logical, sc);
            mmi.ptMaxTrackSize.x = ui::px(max_w, sc);
            mmi.ptMaxTrackSize.y = ui::px(max_h, sc);
            LRESULT(0)
        }
        WM_ENTERSIZEMOVE => {
            app.panel_resize_start = Some((app.client_w, app.client_h));
            LRESULT(0)
        }
        WM_EXITSIZEMOVE => {
            let u = uistyle::Ui::of(app);
            let start = app.panel_resize_start.take();
            let (w, h) = (app.client_w, app.client_h);
            if let Some((sw, sh)) = start {
                if app.config.window_mode != 0 {
                    if sw != w && w > 0 {
                        let nw = ((w as f32 / app.scale).round() as u32)
                            .clamp(u.sidebar_min_w() as u32, u.sidebar_max_w() as u32);
                        app.config.sidebar_w = nw;
                        app.config.save(&app.store.data_dir);
                        app.relayout();
                        app.reposition();
                    }
                } else if (sw != w || sh != h) && w > 0 && h > 0 {
                    app.config.panel_w = (w as f32 / app.scale).round() as u32;
                    app.config.panel_h = (h as f32 / app.scale).round() as u32;
                    app.config.save(&app.store.data_dir);
                }
            }
            if !u.legacy {
                app.refresh_panel_glass();
            }
            LRESULT(0)
        }
        WM_SIZE => {
            let w = (lparam.0 & 0xFFFF) as i32;
            let h = ((lparam.0 >> 16) & 0xFFFF) as i32;
            if w > 0 && h > 0 {
                if u.legacy {
                    // 0.11 极简 UI：矩形窗口，无玻璃与圆角裁剪
                    if w != app.client_w || h != app.client_h {
                        app.client_w = w;
                        app.client_h = h;
                        app.on_client_resized();
                    }
                } else {
                    // v0.12.0-beta.4：圆角窗口区域**无条件**跟随客户区尺寸刷新。
                    // 以前放在 `w != client_w || h != client_h` 条件里，而 relayout() 会先把 client_w/h
                    // 同步成新值再 SetWindowPos，WM_SIZE 里条件恒假 → 区域从未被设置 → 窗口实际是矩形，
                    // 只被 DWM 按系统 8dip 圆角硬裁，四角露出矩形玻璃（双层圆角 / 蓝灰月牙）。
                    unsafe {
                        // 圆角裁剪（HRGN 交给系统后不再 Delete），关闭 DWM 自带圆角防止双半径夹心白块
                        corner::apply_round_region(app.hwnd, w, h, PANEL_SHELL_R, app.scale);
                    }
                    if w != app.client_w || h != app.client_h {
                        app.client_w = w;
                        app.client_h = h;
                        app.on_client_resized();
                        app.refresh_panel_glass();
                    }
                }
            }
            LRESULT(0)
        }
        WM_MOVE => LRESULT(0),
        WM_NCHITTEST => {
            let sx = (lparam.0 & 0xFFFF) as i16 as i32;
            let sy = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut pt = POINT { x: sx, y: sy };
            let _ = ScreenToClient(hwnd, &mut pt);
            // 滚动条热区位于右侧缩放手势带内；最外侧 3 逻辑像素仍留给窗口右边缘缩放
            if let Some(sb) = u.panel_scrollbar(app, app.client_w.max(1)) {
                if panel_scroll_hit(app, &sb, app.client_w.max(1), pt.x, pt.y) {
                    return LRESULT(1); // HTCLIENT（保持箭头、不触发缩放）
                }
            }
            let code = panel_resize_hit(app, pt.x, pt.y);
            if code != 0 {
                return LRESULT(code as isize);
            }
            // 浮窗模式下的非交互空白带返回 HTCAPTION，由系统原生无边框拖动（不抢列表/按钮/搜索框点击）
            if panel_drag_zone(
                app.config.window_mode,
                u.legacy,
                app.client_w,
                app.client_h,
                app.scale,
                pt.x,
                pt.y,
            ) {
                return LRESULT(2); // HTCAPTION
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_MOVING => {
            // 系统拖动模态循环中实时夹紧，保证窗口始终至少有一部分留在当前显示器工作区内
            if lparam.0 != 0 {
                unsafe {
                    let rc = &mut *(lparam.0 as *mut RECT);
                    let w = rc.right - rc.left;
                    let h = rc.bottom - rc.top;
                    if w > 0 && h > 0 {
                        let center = POINT {
                            x: rc.left + w / 2,
                            y: rc.top + (h / 4),
                        };
                        let mon = MonitorFromPoint(center, MONITOR_DEFAULTTONEAREST);
                        let mut mi = MONITORINFO {
                            cbSize: size_of::<MONITORINFO>() as u32,
                            ..Default::default()
                        };
                        if GetMonitorInfoW(mon, &mut mi).as_bool() {
                            let work = mi.rcWork;
                            let (nx, ny) = clamp_drag_position(
                                rc.left,
                                rc.top,
                                w,
                                h,
                                work.left,
                                work.top,
                                work.right,
                                work.bottom,
                                ui::px(80.0, app.scale),
                                ui::px(40.0, app.scale),
                            );
                            rc.left = nx;
                            rc.top = ny;
                            rc.right = nx + w;
                            rc.bottom = ny + h;
                        }
                    }
                }
                return LRESULT(1);
            }
            LRESULT(0)
        }
        WM_SETCURSOR => {
            let hit = ((lparam.0 >> 16) & 0xFFFF) as u32;
            if hit == 2 {
                // HTCAPTION 可拖空白带：四向箭头光标提示可拖动（返回非零阻止默认箭头覆盖）
                if let Ok(cur) = LoadCursorW(None, IDC_SIZEALL) {
                    SetCursor(Some(cur));
                    return LRESULT(1);
                }
            }
            if hit == 1 {
                // HTCLIENT：靠近面板四边时切换缩放光标；滚动条热区内保持箭头
                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                let _ = ScreenToClient(hwnd, &mut pt);
                let over_scroll = u.panel_scrollbar(app, app.client_w.max(1))
                    .map(|sb| panel_scroll_hit(app, &sb, app.client_w.max(1), pt.x, pt.y))
                    .unwrap_or(false);
                let code = if over_scroll { 0 } else { panel_resize_hit(app, pt.x, pt.y) };
                if code != 0 {
                    let id = match code {
                        10 | 11 => IDC_SIZEWE,
                        12 | 15 => IDC_SIZENS,
                        13 | 17 => IDC_SIZENWSE,
                        _ => IDC_SIZENESW,
                    };
                    if let Ok(cur) = LoadCursorW(None, id) {
                        SetCursor(Some(cur));
                        return LRESULT(1);
                    }
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_TRAY => {
            let ev = (lparam.0 & 0xFFFF) as u32;
            if ev == WM_RBUTTONUP || ev == WM_CONTEXTMENU {
                app.tray_menu();
            } else if ev == WM_LBUTTONUP && !IsWindowVisible(app.hwnd).as_bool() {
                app.show_panel();
            }
            LRESULT(0)
        }
        WM_ACTIVATE_SECOND => {
            app.show_panel();
            LRESULT(0)
        }
        WM_MENU_DONE => {
            app.execute_menu_cmd(wparam.0 as u32);
            LRESULT(0)
        }
        WM_APPLY_UI_STYLE => {
            app.apply_ui_style();
            LRESULT(0)
        }
        WM_UPDATE_EVENT => {
            let pending: Vec<UpdateEvent> = match app.update_events.lock() {
                Ok(mut q) => std::mem::take(&mut *q),
                Err(_) => Vec::new(),
            };
            for ev in pending {
                match ev {
                    UpdateEvent::Progress(s) => {
                        app.update_status = s;
                        uistyle::settings_invalidate(app);
                    }
                    UpdateEvent::UpToDate => {
                        app.update_busy = false;
                        app.update_auto_in_flight = false;
                        app.update_status = format!("当前 v{} · 已是最新", env!("CARGO_PKG_VERSION"));
                        uistyle::settings_invalidate(app);
                    }
                    UpdateEvent::Failed(e) => {
                        app.update_busy = false;
                        app.update_auto_in_flight = false;
                        app.update_status = format!("更新失败：{}", update::brief_error(&e));
                        uistyle::settings_invalidate(app);
                    }
                    UpdateEvent::Ready { tag, exe_path } => {
                        let manual_origin = !app.update_auto_in_flight;
                        app.update_auto_in_flight = false;
                        apply_ready_update(app, tag, exe_path, manual_origin);
                        return LRESULT(0);
                    }
                }
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            // beta.3：不再有窗外分层阴影窗，无需 remove
            if !u.legacy {
                glass::invalidate(app.hwnd);
                app.anim.snap(anim::K_MENU, 0.0);
            }
            uistyle::menu_close(app);
            if app.tray_added {
                let nid = NOTIFYICONDATAW {
                    cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                    hWnd: app.hwnd,
                    uID: 1,
                    ..Default::default()
                };
                let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
                app.tray_added = false;
            }
            let _ = RemoveClipboardFormatListener(app.hwnd);
            let _ = UnregisterHotKey(Some(app.hwnd), HOTKEY_ID);
            let _ = UnregisterHotKey(Some(app.hwnd), HOTKEY_QUEUE_PUSH);
            let _ = UnregisterHotKey(Some(app.hwnd), HOTKEY_QUEUE_PASTE);
            if !app.settings_hwnd.0.is_null() {
                let _ = DestroyWindow(app.settings_hwnd);
                app.settings_hwnd = HWND(ptr::null_mut());
            }
            if !app.preview_hwnd.0.is_null() {
                let _ = DestroyWindow(app.preview_hwnd);
                app.preview_hwnd = HWND(ptr::null_mut());
            }
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => {
            // 失去激活时收起面板（打开右键菜单期间除外）
            if msg == windows::Win32::UI::WindowsAndMessaging::WM_ACTIVATE {
                let active = (wparam.0 & 0xFFFF) as u32;
                // 侧边栏固定展开时，点击其他窗口不自动收起；浮窗与未固定的侧边栏仍按原逻辑收起
                let pinned_sidebar = app.config.window_mode != 0 && app.sidebar_pinned;
                if active == 0 && !app.in_menu && !pinned_sidebar && IsWindowVisible(hwnd).as_bool() {
                    if app.legacy_ui() {
                        app.hide_panel();
                    } else {
                        app.dismiss_panel_animated();
                    }
                }
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
    }
}

unsafe fn load_app_icon() -> HICON {
    let bytes: &[u8] = include_bytes!("../assets/icon.ico");
    if bytes.len() > 22 {
        let size = u32::from_le_bytes([bytes[14], bytes[15], bytes[16], bytes[17]]) as usize;
        let off = u32::from_le_bytes([bytes[18], bytes[19], bytes[20], bytes[21]]) as usize;
        if off + size <= bytes.len() && size > 0 {
            if let Ok(icon) = CreateIconFromResourceEx(
                &bytes[off..off + size],
                true,
                0x00030000,
                32,
                32,
                LR_DEFAULTCOLOR,
            ) {
                return icon;
            }
        }
    }
    LoadIconW(None, IDI_APPLICATION).unwrap_or_default()
}

unsafe fn add_tray_icon(app: &mut App) {
    let icon = load_app_icon();
    let mut nid = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: app.hwnd,
        uID: 1,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: WM_TRAY,
        hIcon: icon,
        ..Default::default()
    };
    let tip: Vec<u16> = "轻贴 · 剪贴板".encode_utf16().collect();
    for (i, c) in tip.iter().enumerate().take(127) {
        nid.szTip[i] = *c;
    }
    if Shell_NotifyIconW(NIM_ADD, &nid).as_bool() {
        app.tray_added = true;
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    // 自动更新替换进程模式：必须在单实例窗口检测、互斥体、剪贴板监听与全局热键注册之前执行并退出，
    // 不触碰 data/history/queue/config 等用户数据文件。
    if let Some(parsed) = update::parse_updater_args(&args) {
        let code = match parsed {
            Ok(uargs) => update::run_updater(&uargs),
            Err(_) => 40,
        };
        std::process::exit(code);
    }

    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        // 已有实例：手动二次启动通知它前台打开面板后退出；--autostart 二次启动静默退出；离屏截图模式跳过单例
        let snap_only = std::env::var("QINGTIE_SNAPSHOT_DIR").map(|v| !v.trim().is_empty()).unwrap_or(false)
            || std::env::var("QINGTIE_SNAPSHOT_EMPTY_DIR").map(|v| !v.trim().is_empty()).unwrap_or(false)
            || std::env::var("QINGTIE_SNAPSHOT_LEGACY_DIR").map(|v| !v.trim().is_empty()).unwrap_or(false);
        if !snap_only {
            if let Ok(existing) = windows::Win32::UI::WindowsAndMessaging::FindWindowW(
                w!("QingTiePanel"),
                w!("轻贴"),
            ) {
                if !existing.0.is_null() {
                    match second_instance_action(&args) {
                        SecondInstanceAction::NotifyForeground => {
                            let _ = PostMessageW(Some(existing), WM_ACTIVATE_SECOND, WPARAM(0), LPARAM(0));
                        }
                        SecondInstanceAction::ExitSilently => {}
                    }
                    return;
                }
            }
        }

        let data_dir = ensure_data_dir();
        // 已开启开机自启但注册表命令还是旧的无参数写法：静默补上 --autostart（不改用户开关状态；快照测试不碰注册表）
        if !snap_only {
            fix_legacy_autostart_command_if_needed();
        }
        let cfg = Config::load(&data_dir);
        let legacy_ui = cfg.is_legacy_ui();
        let hmodule = GetModuleHandleW(None).unwrap_or_default();
        let hinstance = HINSTANCE(hmodule.0);
        let class_name = w!("QingTiePanel");
        let cursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
        let icon = load_app_icon();
        let wc = WNDCLASSW {
            // 0.11 极简 UI 恢复系统窗口投影；0.12 苹果风按用户要求不加阴影
            style: if legacy_ui { CS_DBLCLKS | CS_DROPSHADOW } else { CS_DBLCLKS },
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: icon,
            hCursor: cursor,
            hbrBackground: HBRUSH(ptr::null_mut()),
            lpszMenuName: PCWSTR::null(),
            lpszClassName: class_name,
        };
        RegisterClassW(&wc);

        let hwnd = match CreateWindowExW(
            WINDOW_EX_STYLE(0x00000008 | 0x00000080), // WS_EX_TOPMOST | WS_EX_TOOLWINDOW
            class_name,
            w!("轻贴"),
            WINDOW_STYLE(0x80000000), // WS_POPUP
            0,
            0,
            ui::px(if legacy_ui { legacy::ui::PANEL_W } else { ui::PANEL_W }, 1.0),
            400,
            None,
            None,
            Some(hinstance),
            None,
        ) {
            Ok(h) => h,
            Err(_) => return,
        };

        let dpi = {
            let d = GetDpiForWindow(hwnd);
            if d < 72 {
                96
            } else {
                d
            }
        };
        let scale = dpi as f32 / 96.0;
        let mut store = Store::open(data_dir);
        store.configure(&cfg);
        // 若上次自动更新在替换阶段失败/回滚，在设置页显示原因供查看（一次性读取后清除标记文件）
        let mut init_update_status = format!("当前 v{}", env!("CARGO_PKG_VERSION"));
        let last_err_path = store.data_dir.join("update").join("last_update_error.txt");
        if let Ok(msg) = std::fs::read_to_string(&last_err_path) {
            if !msg.trim().is_empty() {
                init_update_status = format!("更新失败：{}", update::brief_error(&msg));
            }
            let _ = std::fs::remove_file(&last_err_path);
        }
        let force_dark = std::env::var_os("QINGTIE_FORCE_DARK").is_some();
        let force_light = std::env::var_os("QINGTIE_FORCE_LIGHT").is_some();
        let dark = (ui::system_uses_dark() || force_dark) && !force_light;
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let legacy_theme = if dark {
            legacy::ui::Theme::dark()
        } else {
            legacy::ui::Theme::light()
        };
        let fonts = Fonts::new(scale);
        let edit_brush = CreateSolidBrush(if legacy_ui { legacy_theme.field } else { theme.field });
        let bg_brush = CreateSolidBrush(if legacy_ui { legacy_theme.bg } else { theme.bg });

        let mut boxed = Box::new(App {
            hwnd,
            edit: HWND(ptr::null_mut()),
            edit_old_proc: 0,
            store,
            theme,
            legacy_theme,
            fonts,
            query: String::new(),
            filtered: Vec::new(),
            selected: 0,
            scroll: 0,
            hover: None,
            rows_visible: 0,
            scale,
            dpi,
            target_hwnd: HWND(ptr::null_mut()),
            target_focus: HWND(ptr::null_mut()),
            last_clipboard_seq: GetClipboardSequenceNumber(),
            in_menu: false,
            edit_brush,
            edit_bg: if legacy_ui { legacy_theme.field } else { theme.field },
            hide_when_settled: false,
            slide_from_x: None,
            slide_target_x: 0,
            bg_brush,
            tray_added: false,
            suppress_change: false,
            block_next_char: false,
            config: cfg,
            paused: false,
            undo: None,
            status: None,
            hotkey_registered: false,
            settings_hwnd: HWND(ptr::null_mut()),
            settings_recording: false,
            settings_note: None,
            settings_prev: HWND(ptr::null_mut()),
            settings_group: 0,
            settings_scroll: 0,
            settings_drag: None,
            settings_scroll_hover: false,
            thumbs: RefCell::new(HashMap::new()),
            queue: VecDeque::new(),
            revealed: HashSet::new(),
            masks: RefCell::new(HashMap::new()),
            preview_hwnd: HWND(ptr::null_mut()),
            preview_edit: HWND(ptr::null_mut()),
            preview_edit_old_proc: 0,
            preview_entry_id: 0,
            preview_kind: String::new(),
            preview_sub: String::new(),
            preview_frame: None,
            preview_drag: None,
            preview_scroll_hover: false,
            filter: 0,
            hover_action: None,
            tip_ready: false,
            client_w: 0,
            client_h: 0,
            panel_resize_start: None,
            panel_scroll_drag: None,
            panel_scroll_hover: false,
            menu_hwnd: HWND(ptr::null_mut()),
            menu_items: Vec::new(),
            menu_selected: 0,
            menu_entry: None,
            menu_pending: None,
            rules_hwnd: HWND(ptr::null_mut()),
            rules_key_edit: HWND(ptr::null_mut()),
            rules_tag_edit: HWND(ptr::null_mut()),
            rules_key_old: 0,
            rules_tag_old: 0,
            rules_sel: None,
            rules_pin: true,
            rules_enabled: true,
            rules_scroll: 0,
            rules_msg: None,
            rich_pill_rects: RefCell::new(Vec::new()),
            sidebar_pinned: false,
            sidebar_mouse_entered: false,
            sidebar_armed: true,
            sidebar_edge_since: None,
            sidebar_outside_since: None,
            sidebar_work: (0, 0, 0, 0),
            anim: anim::UiAnim::new(),
            press_ui: None,
            press_prev: None,
            anim_last_tick: None,
            update_status: init_update_status,
            update_busy: false,
            update_auto_in_flight: false,
            update_events: Arc::new(Mutex::new(Vec::new())),
            next_auto_update_at: Instant::now() + Duration::from_secs(update::DEFAULT_CHECK_DELAY_SECS),
            update_started_at: Instant::now(),
            update_cleanup_done: false,
            search_focus: search_focus::SearchFocusState::new(true),
        });
        let app_ptr: *mut App = &mut *boxed;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, app_ptr as isize);

        // 圆角（Windows 11）
        #[cfg(target_os = "windows")]
        {
            let pref = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &pref as *const _ as *const core::ffi::c_void,
                size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
            );
        }

        // 子控件：搜索输入框（Edit，原生支持中文输入法）
        let edit = match CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("EDIT"),
            w!(""),
            WINDOW_STYLE(0x4000_0000 | 0x1000_0000 | 0x0000_0080), // WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL
            0,
            0,
            100,
            24,
            Some(hwnd),
            Some(windows::Win32::UI::WindowsAndMessaging::HMENU(EDIT_ID as isize as *mut core::ffi::c_void)),
            Some(hinstance),
            None,
        ) {
            Ok(e) => e,
            Err(_) => return,
        };
        boxed.edit = edit;
        SetWindowLongPtrW(edit, GWLP_USERDATA, app_ptr as isize);
        let old_proc = SetWindowLongPtrW(edit, GWLP_WNDPROC, edit_proc as *const () as usize as isize);
        boxed.edit_old_proc = old_proc;

        // 搜索框字体、提示语、长度上限
        windows::Win32::UI::WindowsAndMessaging::SendMessageW(
            edit,
            WM_SETFONT,
            Some(WPARAM(boxed.fonts.body.0 as usize)),
            Some(LPARAM(1)),
        );
        let _ = windows::Win32::UI::WindowsAndMessaging::SendMessageW(
            edit,
            EM_SETLIMITTEXT,
            Some(WPARAM(128)),
            Some(LPARAM(0)),
        );
        // 占位文字改为 edit_proc 在原生 WM_PAINT 之后叠加绘制（EM_SETCUEBANNER 在无 v6 清单/深色场景下不可靠），
        // 这里仅设置左右内边距与自绘占位左缘对齐（左 2 逻辑像素）
        let edit_left = ui::px(2.0, scale);
        let _ = windows::Win32::UI::WindowsAndMessaging::SendMessageW(
            edit,
            EM_SETMARGINS,
            None,
            Some(LPARAM((edit_left & 0xFFFF) as isize)),
        );

        let app = &mut *boxed;
        // v0.12：跟随系统“减少动画”设置；开启后弹簧直接对齐目标
        app.anim.reduce_motion = read_reduce_motion();
        add_tray_icon(app);
        let _ = AddClipboardFormatListener(app.hwnd);
        // 启动时应用配置中的热键：Win+V 走键盘钩子，其余走 RegisterHotKey
        app.resume_hotkey();
        let mut ok = app.hotkey_registered;
        if !ok {
            // 配置中的快捷键被占用：回退 Alt+V，再回退 Ctrl+Alt+V，并记录实际生效值
            for (m, v) in [
                (MOD_ALT.0 as u32, b'V' as u32),
                ((MOD_ALT | MOD_CONTROL).0 as u32, b'V' as u32),
            ] {
                if RegisterHotKey(Some(app.hwnd), HOTKEY_ID, HOT_KEY_MODIFIERS(m), v).is_ok() {
                    ok = true;
                    app.hotkey_registered = true;
                    if app.config.hotkey_mods != m || app.config.hotkey_vk != v {
                        app.config.hotkey_mods = m;
                        app.config.hotkey_vk = v;
                        app.config.save(&app.store.data_dir);
                    }
                    break;
                }
            }
        }
        app.hotkey_registered = ok;
        let _ = RegisterHotKey(
            Some(app.hwnd),
            HOTKEY_QUEUE_PUSH,
            MOD_CONTROL | MOD_ALT,
            b'C' as u32,
        );
        let _ = RegisterHotKey(
            Some(app.hwnd),
            HOTKEY_QUEUE_PASTE,
            MOD_CONTROL | MOD_ALT,
            b'V' as u32,
        );
        app.queue_load();
        app.sync_edge_timer();
        app.update_tray_tip();
        app.refresh_list();

        // 开发/验收用离屏截图（QINGTIE_SNAPSHOT_DIR=输出目录）：不显示窗口、不抢焦点，画完即退出
        if snapshot_if_requested(app) {
            let _ = DeleteObject(HGDIOBJ(app.edit_brush.0));
            let _ = DeleteObject(HGDIOBJ(app.bg_brush.0));
            app.fonts.destroy();
            return;
        }

        // 手动正常启动（双击 exe、退出后重启、自动更新后重启、--show）：启动完成在主线程前台呼出主面板；
        // --autostart 开机自启保持后台/托盘驻留，不弹主窗口、不抢前台。快照模式已在上面提前退出。
        let _ = SetTimer(Some(app.hwnd), TIMER_UPDATE, 5000, None);
        if should_show_on_startup(&args, false) {
            app.show_panel();
        }
        // 启动完成后对齐一次初始焦点态，之后只由 WM_SETFOCUS / WM_KILLFOCUS 增量维护
        app.search_focus.sync_initial(GetFocus() == app.edit);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        // 清理字体与画刷（进程退出前）
        let _ = DeleteObject(HGDIOBJ(app.edit_brush.0));
        let _ = DeleteObject(HGDIOBJ(app.bg_brush.0));
        app.fonts.destroy();
        let _ = boxed;
    }
}

// ---------------------------------------------------------------------------
// v0.12.0-beta.2 真桌面截图（仅当环境变量 QINGTIE_SNAPSHOT_DIR 指向目录时启用）
// 在当前桌面短暂显示真实窗口（SW_SHOWNOACTIVATE 不抢焦点、不注入键鼠、不读写剪贴板），
// 再用 BitBlt 抓取包含桌面壁纸与窗外投影的整块屏幕区域存 PNG，拍完即退出。
// ---------------------------------------------------------------------------

#[cfg(target_os = "windows")]
fn snapshot_if_requested(app: &mut App) -> bool {
    if let Ok(d) = std::env::var("QINGTIE_SNAPSHOT_EMPTY_DIR") {
        if !d.trim().is_empty() {
            let _ = std::fs::create_dir_all(&d);
            unsafe { snapshot_empty_run(app, &d) };
            return true;
        }
    }
    if let Ok(d) = std::env::var("QINGTIE_SNAPSHOT_LEGACY_DIR") {
        if !d.trim().is_empty() {
            let _ = std::fs::create_dir_all(&d);
            unsafe { snapshot_legacy_run(app, &d) };
            return true;
        }
    }
    let dir = match std::env::var("QINGTIE_SNAPSHOT_DIR") {
        Ok(d) if !d.trim().is_empty() => d,
        _ => return false,
    };
    let _ = std::fs::create_dir_all(&dir);
    unsafe { snapshot_run(app, &dir) };
    true
}

#[cfg(target_os = "windows")]
unsafe fn snap_set_query(app: &mut App, q: &str) {
    app.suppress_change = true;
    let mut w: Vec<u16> = q.encode_utf16().collect();
    w.push(0);
    let _ = SetWindowTextW(app.edit, windows::core::PCWSTR(w.as_ptr()));
    app.suppress_change = false;
    app.query = q.to_string();
}

/// v0.12.0-beta.6 空态专项快照（QINGTIE_SNAPSHOT_EMPTY_DIR 指定目录时只跑这几张）：
/// 仅通过 SW_SHOWNOACTIVATE + PostMessageW / UpdateWindow + BitBlt 完成，不移动鼠标、不注入键盘、不读写剪贴板。
#[cfg(target_os = "windows")]
unsafe fn snapshot_empty_run(app: &mut App, dir: &str) {
    use crate::model::Entry;
    let now = model::now_ms();
    let mk = |id: u64, kind: &str, text: &str| -> Entry {
        serde_json::from_str(&format!(
            r#"{{"id":{id},"kind":"{kind}","text":"{text}","app":"终端","tags":[],"sensitive":[],"created_at":{now}}}"#
        ))
        .unwrap()
    };
    let sample = vec![
        mk(7, "text", "ORIGINAL"),
        mk(6, "text", "https://example.com/release"),
        mk(5, "text", "验证码 483920，5 分钟内有效"),
        mk(4, "text", "明天上午十点开会改到下午两点"),
        mk(3, "file", "报告_2026.pdf"),
    ];
    for id in [TIMER_STATUS, TIMER_EDGE, TIMER_TIP] {
        let _ = KillTimer(Some(app.hwnd), id);
    }
    app.config.window_mode = 0;
    app.config.panel_cols = 1;
    app.config.panel_density = 0;
    app.config.panel_ext = false;
    app.config.panel_w = 600;
    app.config.panel_h = 0; // 空态走真实自动高度计算
    app.sidebar_pinned = false;
    app.theme = Theme::light();

    let sc = app.scale;
    let margin = ui::px(24.0, sc).max(16);
    let (dis_l, _dis_t, dis_r, _dis_b) = app.monitor_work_rect();
    let mut report = String::new();

    // (文件名, filter 索引, 搜索词, 记忆高度 panel_h（0 = 走自动高度）, 是否清空全部记录)
    let scenes: Vec<(&str, usize, &str, u32, bool)> = vec![
        ("v012b6_01_empty_image.png", 2, "", 0, false),
        ("v012b6_02_empty_search.png", 0, "zzqx不存在的词987", 0, false),
        ("v012b6_03_empty_all.png", 0, "", 0, true),
        ("v012b6_04_normal_list.png", 0, "", 640, false),
        ("v012b6_05_empty_short_440.png", 2, "", 440, false),
    ];

    for (idx, (name, filter, query, panel_h_cfg, clear_store)) in scenes.iter().enumerate() {
        if *clear_store {
            app.store.entries.clear();
        } else {
            app.store.entries = sample.clone();
        }
        app.filter = *filter;
        app.selected = 0;
        app.scroll = 0;
        app.hover = None;
        app.hover_action = None;
        app.status = None;
        snap_set_query(app, query);
        app.config.panel_w = 600;
        app.config.panel_h = *panel_h_cfg;
        app.refresh_list();
        let (pw, ph) = app.panel_dimensions(app.filtered.len());
        let tx = (dis_r - pw - 120).max(dis_l);
        let ty = 160;
        let _ = ShowWindow(app.hwnd, SW_HIDE);
        glass::invalidate(app.hwnd);
        let _ = SetWindowPos(app.hwnd, None, tx, ty, pw, ph, SWP_NOZORDER | SWP_NOACTIVATE);
        app.client_w = pw;
        app.client_h = ph;
        app.rows_visible = ui::rows_for_view(app, pw, ph);
        apply_panel_region(app, pw, ph);
        app.anim.snap(anim::K_SLIDER, app.filter as f32);
        app.refresh_panel_glass();
        let _ = ShowWindow(app.hwnd, SW_SHOWNOACTIVATE);
        snap_settle(app, app.hwnd);
        app.anim.snap(anim::K_SLIDER, app.filter as f32);
        app.hover = None;
        app.hover_action = None;
        let _ = InvalidateRect(Some(app.hwnd), None, false);
        let _ = UpdateWindow(app.hwnd);
        // 先做截图，再做端到端按钮点击测试（避免第一张空态图在点击后变成列表图）
        snap_window(app.hwnd, &format!("{}\\{}", dir, name), margin);

        let mut cr = RECT::default();
        let _ = GetClientRect(app.hwnd, &mut cr);
        let (cw, ch) = (cr.right - cr.left, cr.bottom - cr.top);
        let surf = ui::content_surface_rect(cw, ch, sc, 0.0);
        let can_clear = !app.query.trim().is_empty() || app.filter != 0;
        let lay = ui::empty_state_layout(surf, can_clear, sc);
        report.push_str(&format!(
            "{name}: filtered={} client_log={:.0}x{:.0} surface_log={:.1}..{:.1}\n",
            app.filtered.len(),
            cw as f32 / sc,
            ch as f32 / sc,
            surf.top as f32 / sc,
            surf.bottom as f32 / sc,
        ));
        if app.filtered.is_empty() {
            let clear_info = match lay.clear {
                Some(r) => format!(
                    "clear_log={:.1}..{:.1} sub_to_clear_gap={:.2} clear_to_surf_bottom={:.2}",
                    r.top as f32 / sc,
                    r.bottom as f32 / sc,
                    (r.top - lay.sub.bottom) as f32 / sc,
                    (surf.bottom - r.bottom) as f32 / sc,
                ),
                None => format!(
                    "clear=None sub_to_surf_bottom={:.2}",
                    (surf.bottom - lay.sub.bottom) as f32 / sc,
                ),
            };
            report.push_str(&format!(
                "  icon={:.1}..{:.1} title={:.1}..{:.1} sub={:.1}..{:.1} {clear_info}\n",
                lay.icon.top as f32 / sc,
                lay.icon.bottom as f32 / sc,
                lay.title.top as f32 / sc,
                lay.title.bottom as f32 / sc,
                lay.sub.top as f32 / sc,
                lay.sub.bottom as f32 / sc,
            ));
            // 验证绘制与命中使用同一矩形：按钮中心命中、标题中心与副文案中心均不误命中
            if let Some(r) = lay.clear {
                let bx = (r.left + r.right) / 2;
                let by = (r.top + r.bottom) / 2;
                let hit_btn = ui::hit_empty_clear(app, bx, by);
                let hit_title = ui::hit_empty_clear(
                    app,
                    (lay.title.left + lay.title.right) / 2,
                    (lay.title.top + lay.title.bottom) / 2,
                );
                report.push_str(&format!(
                    "  hit_btn_center={hit_btn} hit_title_center={hit_title}\n"
                ));
                // 第一张图拍完后再做端到端按钮点击验证（投递消息到窗口自身，不动真实鼠标键盘）
                if idx == 0 {
                    let lp = (((by as u32) & 0xFFFF) << 16) | ((bx as u32) & 0xFFFF);
                    let _ = PostMessageW(Some(app.hwnd), WM_LBUTTONDOWN, WPARAM(1), LPARAM(lp as isize));
                    let _ = PostMessageW(Some(app.hwnd), WM_LBUTTONUP, WPARAM(0), LPARAM(lp as isize));
                    snap_pump(150);
                    report.push_str(&format!(
                        "  after_button_click: filter={} filtered_len={} client_h={}\n",
                        app.filter,
                        app.filtered.len(),
                        app.client_h
                    ));
                }
            } else {
                report.push_str(&format!(
                    "  hit_title_center={}\n",
                    ui::hit_empty_clear(
                        app,
                        (lay.title.left + lay.title.right) / 2,
                        (lay.title.top + lay.title.bottom) / 2
                    )
                ));
            }
        }
        let _ = ShowWindow(app.hwnd, SW_HIDE);
        glass::invalidate(app.hwnd);
    }
    let _ = std::fs::write(format!("{}\\empty_snapshot_report.txt", dir), report);
}

/// v0.11 极简 UI 专项离屏快照（QINGTIE_SNAPSHOT_LEGACY_DIR）：
/// 仅用 ShowWindow(SW_SHOWNOACTIVATE) + 投递消息 + BitBlt 验证极简 UI 渲染与风格切换命中，
/// 不抢鼠标键盘、不抢前台焦点、不污染真实剪贴板历史；结束后还原 config.json。
#[cfg(target_os = "windows")]
unsafe fn snapshot_legacy_run(app: &mut App, dir: &str) {
    for id in [TIMER_STATUS, TIMER_EDGE, TIMER_TIP] {
        let _ = KillTimer(Some(app.hwnd), id);
    }
    let cfg_path = app.store.data_dir.join("config.json");
    let original_cfg = std::fs::read(&cfg_path).ok();
    app.config.ui_style = model::UI_STYLE_LEGACY;
    app.config.window_mode = 0;
    app.config.panel_cols = 1;
    app.config.panel_density = 0;
    app.config.panel_ext = false;
    app.config.panel_w = 0;
    app.config.panel_h = 0;
    app.sidebar_pinned = false;
    app.filter = 0;
    app.query.clear();
    let mut report = String::new();

    let sc = app.scale;
    let margin = ui::px(24.0, sc).max(16);
    let (dis_l, _dis_t, dis_r, _dis_b) = app.monitor_work_rect();
    // 供快照使用的示例列表（直接放在内存里，不改磁盘历史）
    if app.store.entries.is_empty() {
        let now = model::now_ms();
        let mk = |id: u64, kind: &str, text: &str| -> model::Entry {
            serde_json::from_str(&format!(
                r#"{{"id":{id},"kind":"{kind}","text":"{text}","app":"终端","tags":[],"sensitive":[],"created_at":{now}}}"#
            ))
            .unwrap()
        };
        app.store.entries = vec![
            mk(5, "text", "ORIGINAL"),
            mk(4, "text", "https://example.com/release"),
            mk(3, "text", "验证码 483920，5 分钟内有效"),
            mk(2, "text", "明天上午十点开会改到下午两点"),
            mk(1, "file", "报告_2026.pdf"),
        ];
    }

    // 主浮窗浅色 / 深色
    for dark in [false, true] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let ltheme = if dark {
            legacy::ui::Theme::dark()
        } else {
            legacy::ui::Theme::light()
        };
        app.theme = theme;
        app.legacy_theme = ltheme;
        app.refresh_legacy_brushes();
        app.refresh_list();
        let (pw, ph) = app.panel_dimensions(app.filtered.len());
        let tx = (dis_r - pw - 120).max(dis_l);
        let ty = 160;
        let _ = SetWindowPos(app.hwnd, None, tx, ty, pw, ph, SWP_NOZORDER | SWP_NOACTIVATE);
        app.client_w = pw;
        app.client_h = ph;
        app.rows_visible = uistyle::Ui::of(app).rows_for_view(app, pw, ph);
        apply_panel_region(app, pw, ph);
        let _ = ShowWindow(app.hwnd, SW_SHOWNOACTIVATE);
        let _ = InvalidateRect(Some(app.hwnd), None, false);
        let _ = UpdateWindow(app.hwnd);
        snap_pump(120);
        let name = if dark {
            "v011_panel_dark.png"
        } else {
            "v011_panel_light.png"
        };
        snap_window(app.hwnd, &format!("{}\\{}", dir, name), margin);
        report.push_str(&format!("{name}: client={pw}x{ph} filtered={}\n", app.filtered.len()));
        let _ = ShowWindow(app.hwnd, SW_HIDE);
    }

    // 设置窗浅色 + 界面风格分段端到端点击验证
    app.theme = Theme::light();
    app.legacy_theme = legacy::ui::Theme::light();
    app.refresh_legacy_brushes();
    app.settings_hwnd = uistyle::settings_create_window(app as *mut App);
    if !app.settings_hwnd.0.is_null() {
        let (lw, lh) = legacy::settings::initial_size(1200.0, 900.0, 0, 0);
        let sw = ui::px(lw, sc);
        let sh = ui::px(lh, sc);
        let sx = dis_l + ((dis_r - dis_l - sw) / 2).max(0);
        let sy = _dis_t + ((_dis_b - _dis_t - sh) / 2).max(0);
        app.settings_group = 0;
        app.settings_scroll = 0;
        let _ = SetWindowPos(app.settings_hwnd, Some(HWND_TOPMOST), sx, sy, sw, sh, SWP_NOACTIVATE);
        let _ = ShowWindow(app.settings_hwnd, SW_SHOWNOACTIVATE);
        uistyle::settings_invalidate(app);
        snap_pump(160);
        snap_window(app.settings_hwnd, &format!("{}\\v011_settings_light.png", dir), margin);

        let mut cr = RECT::default();
        let _ = GetClientRect(app.settings_hwnd, &mut cr);
        // 通用页新增自动更新两行后「界面风格」位于卡内下方，先滚动到可见位置再按当前滚动偏移计算点击坐标
        app.settings_scroll = legacy::settings::max_scroll(cr.right, cr.bottom, sc, 0);
        let lay = legacy::settings::layout(cr.right, cr.bottom, sc, app.settings_scroll, 0);
        // 点击「苹果风」段：命中表 -> config 持久化 -> WM_APPLY_UI_STYLE -> 重建设置窗
        let cx = (lay.seg_style[0].left + lay.seg_style[0].right) / 2;
        let cy = (lay.seg_style[0].top + lay.seg_style[0].bottom) / 2;
        let lp = (((cy as u32) & 0xFFFF) << 16) | ((cx as u32) & 0xFFFF);
        let _ = PostMessageW(Some(app.settings_hwnd), WM_LBUTTONDOWN, WPARAM(1), LPARAM(lp as isize));
        let _ = PostMessageW(Some(app.settings_hwnd), WM_LBUTTONUP, WPARAM(0), LPARAM(lp as isize));
        snap_pump(220);
        report.push_str(&format!(
            "click_apple_seg: ui_style={} settings_class_switched={}\n",
            app.config.ui_style,
            !app.settings_hwnd.0.is_null()
        ));
        // 再点「极简」段切回 0.11
        if !app.settings_hwnd.0.is_null() {
            let mut cr = RECT::default();
            let _ = GetClientRect(app.settings_hwnd, &mut cr);
            app.settings_scroll = settings::max_scroll(cr.right, cr.bottom, sc, 0);
            let lay = settings::layout(cr.right, cr.bottom, sc, app.settings_scroll, 0);
            let cx = (lay.seg_style[1].left + lay.seg_style[1].right) / 2;
            let cy = (lay.seg_style[1].top + lay.seg_style[1].bottom) / 2;
            let lp = (((cy as u32) & 0xFFFF) << 16) | ((cx as u32) & 0xFFFF);
            let _ = PostMessageW(Some(app.settings_hwnd), WM_LBUTTONDOWN, WPARAM(1), LPARAM(lp as isize));
            let _ = PostMessageW(Some(app.settings_hwnd), WM_LBUTTONUP, WPARAM(0), LPARAM(lp as isize));
            snap_pump(220);
            report.push_str(&format!("click_legacy_seg: ui_style={}\n", app.config.ui_style));
        }
        let _ = ShowWindow(app.settings_hwnd, SW_HIDE);
    }
    let _ = std::fs::write(format!("{}\\legacy_snapshot_report.txt", dir), report);
    // 快照模式不改动用户真实配置
    if let Some(bytes) = original_cfg {
        let _ = std::fs::write(&cfg_path, bytes);
    } else {
        let _ = std::fs::remove_file(&cfg_path);
    }
}

#[cfg(not(target_os = "windows"))]
fn snapshot_if_requested(_app: &mut App) -> bool {
    false
}

#[cfg(target_os = "windows")]
unsafe fn snap_pump(ms: u64) {
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, PeekMessageW, TranslateMessage, PM_REMOVE,
    };
    let end = std::time::Instant::now() + std::time::Duration::from_millis(ms);
    loop {
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if std::time::Instant::now() >= end {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(4));
    }
}

/// 抓取屏幕区域（物理像素，裁到虚拟屏幕范围）存 PNG。
#[cfg(target_os = "windows")]
unsafe fn snap_grab(rect: RECT, path: &str) {
    use windows::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, GetDC, ReleaseDC,
        SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, SRCCOPY,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
    };
    let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
    let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
    let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1);
    let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1);
    let l = rect.left.max(vx);
    let t = rect.top.max(vy);
    let r = rect.right.min(vx + vw);
    let b = rect.bottom.min(vy + vh);
    let w = (r - l).max(1);
    let h = (b - t).max(1);
    let screen = GetDC(None);
    let mem = CreateCompatibleDC(Some(screen));
    let bmp = CreateCompatibleBitmap(screen, w, h);
    let old = SelectObject(mem, HGDIOBJ(bmp.0));
    let _ = BitBlt(mem, 0, 0, w, h, Some(screen), l, t, SRCCOPY);
    let mut bmi = BITMAPINFO::default();
    bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = w;
    bmi.bmiHeader.biHeight = -h;
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB.0;
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let _ = windows::Win32::Graphics::Gdi::GetDIBits(
        mem,
        bmp,
        0,
        h as u32,
        Some(buf.as_mut_ptr() as *mut core::ffi::c_void),
        &mut bmi,
        DIB_RGB_COLORS,
    );
    SelectObject(mem, old);
    let _ = DeleteObject(HGDIOBJ(bmp.0));
    let _ = DeleteDC(mem);
    let _ = ReleaseDC(None, screen);
    for px in buf.chunks_exact_mut(4) {
        px.swap(0, 2);
        px[3] = 255;
    }
    if let Some(img) = image::RgbaImage::from_raw(w as u32, h as u32, buf) {
        let _ = img.save(path);
    }
}

/// 抓 owner 窗口矩形 ± margin（物理像素）存 PNG：包含窗外阴影与桌面壁纸。
#[cfg(target_os = "windows")]
unsafe fn snap_window(owner: HWND, path: &str, margin: i32) {
    let mut rc = RECT::default();
    if GetWindowRect(owner, &mut rc).is_err() {
        return;
    }
    let r = RECT {
        left: rc.left - margin,
        top: rc.top - margin,
        right: rc.right + margin,
        bottom: rc.bottom + margin,
    };
    snap_grab(r, path);
    // 记录每张快照里窗口客户/外框矩形在 PNG 中的精确偏移，供外角像素/布局自动核对
    if let Some(dir) = std::path::Path::new(path).parent() {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("windows_manifest.txt"))
        {
            let fname = std::path::Path::new(path)
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            let _ = writeln!(
                f,
                "{fname} offset_x={margin} offset_y={margin} win_w={} win_h={}",
                rc.right - rc.left,
                rc.bottom - rc.top
            );
        }
    }
}

/// 把握手/入场动效对齐到终态并重绘，等一帧合成稳定。
#[cfg(target_os = "windows")]
unsafe fn snap_settle(app: &mut App, hwnd: HWND) {
    app.anim.snap(anim::K_PANEL, 1.0);
    app.anim.snap(anim::K_PANEL_DY, 0.0);
    app.anim
        .snap(anim::K_STATUS, if app.status.is_some() { 1.0 } else { 0.0 });
    app.anim.snap(anim::K_TIP, 0.0);
    app.sync_selection_anim(false);
    let _ = InvalidateRect(Some(hwnd), None, false);
    let _ = UpdateWindow(hwnd);
    snap_pump(90);
}

#[cfg(target_os = "windows")]
unsafe fn snapshot_run(app: &mut App, dir: &str) {
    use crate::model::Entry;
    let now = model::now_ms();
    let mk = |id: u64, kind: &str, text: &str, appname: &str, ago: u64| Entry {
        id,
        kind: kind.to_string(),
        text: text.to_string(),
        image: String::new(),
        width: 0,
        height: 0,
        bytes: 0,
        created_at: now.saturating_sub(ago),
        pinned: false,
        pinned_at: 0,
        app: appname.to_string(),
        hash: id,
        paths: Vec::new(),
        tags: Vec::new(),
        sensitive: Vec::new(),
        burn_at: 0,
        truncated: false,
        rich_html: String::new(),
        rich_rtf: String::new(),
        rich_plain: false,
    };
    let mut e1 = mk(7, "text", "ORIGINAL", "终端", 8_000);
    e1.rich_html = rich::encode(b"<b>ORIGINAL</b>");
    let mut e2 = mk(6, "file", "", "资源管理器", 9_000);
    e2.paths = vec![
        r"C:\Users\MechRevo\Desktop\a.txt".to_string(),
        r"C:\Users\MechRevo\Desktop\b.txt".to_string(),
    ];
    let e3 = mk(5, "text", "SELECT id, name FROM orders;", "终端", 20_000);
    let mut e4 = mk(4, "text", "13800138000", "终端", 60_000);
    e4.sensitive = vec!["phone".to_string()];
    let e5 = mk(3, "text", "验证码 483920，5 分钟内有效", "终端", 120_000);
    let e6 = mk(2, "text", "https://example.com/a", "浏览器", 180_000);
    let e7 = mk(1, "text", "明天上午十点开会改到下午两点", "备忘录", 300_000);
    app.store.entries = vec![e1, e2, e3, e4, e5, e6, e7];
    app.refresh_list();
    app.selected = 0;
    app.scroll = 0;
    // 快照期间停掉真实环境的边缘呼出 / 状态 / 托盘提示定时器，防止窗口在场景切换时被定时器重新呼出
    for id in [TIMER_STATUS, TIMER_EDGE, TIMER_TIP] {
        let _ = KillTimer(Some(app.hwnd), id);
    }

    let sc = app.scale;
    let margin = (72.0 * sc).round() as i32;
    let (wl, wh) = app.work_logical();
    let (dis_l, dis_t, dis_r, dis_b) = app.monitor_work_rect();
    let dis_w = (dis_r - dis_l).max(1);

    // ---------- 1~3 主浮窗：浅色 / 浅色 hover+状态 / 深色 ----------
    app.config.window_mode = 0;
    app.sidebar_pinned = false;
    // 快照尺寸固定为定稿标准 600×640 逻辑像素（不受本机 config.json 记忆尺寸影响）
    app.config.panel_w = 600;
    app.config.panel_h = 640;
    let (pw, ph) = app.panel_dimensions(app.filtered.len());
    let px0 = dis_l + ((dis_w - pw) / 2).max(0);
    let py0 = dis_t + (((dis_b - dis_t - ph) as f32 * 0.20).max(0.0) as i32);
    let _ = ShowWindow(app.hwnd, SW_HIDE);
    glass::invalidate(app.hwnd);
    let _ = SetWindowPos(app.hwnd, None, px0, py0, pw, ph, SWP_NOZORDER | SWP_NOACTIVATE);
    app.client_w = pw;
    app.client_h = ph;
    app.rows_visible = ui::rows_for_view(app, pw, ph);

    for (dark, name, hover, status) in [
        (false, "v012b5_panel_light.png", false, false),
        (false, "v012b5_panel_light_hover_status.png", true, true),
        (true, "v012b5_panel_dark.png", false, false),
    ] {
        let _ = ShowWindow(app.hwnd, SW_HIDE);
        app.theme = if dark { Theme::dark() } else { Theme::light() };
        app.hover = if hover { Some(2) } else { None };
        app.hover_action = if hover { Some((2, 3)) } else { None };
        app.status = if status {
            Some(("已复制，请手动 Ctrl+V".to_string(), now + 60_000))
        } else {
            None
        };
        app.selected = 0;
        let (tx, ty) = if hover {
            (px0, py0)
        } else {
            // 放到工作区右上方并避开屏幕顶边（留出完整 margin），避免鼠标静止悬停产生干扰底色
            ((dis_r - pw - 48).max(dis_l), dis_t + 200)
        };
        let _ = ShowWindow(app.hwnd, SW_HIDE);
        let _ = SetWindowPos(app.hwnd, None, tx, ty, pw, ph, SWP_NOZORDER | SWP_NOACTIVATE);
        app.client_w = pw;
        app.client_h = ph;
        app.rows_visible = ui::rows_for_view(app, pw, ph);
        // v0.12.0-beta.4：走真实流程用的同一个 apply_panel_region（而不是在快照里特判 SetWindowRgn），
        // 保证快照里看到的就是用户真实运行时的圆角裁剪。
        apply_panel_region(app, pw, ph);
        // 隐藏态：抓屏做玻璃 + 更新搜索框底色画刷
        app.refresh_panel_glass();
        let _ = ShowWindow(app.hwnd, SW_SHOWNOACTIVATE);
        snap_settle(app, app.hwnd);
        // 在抓屏前同步锁定 hover 状态并立即重绘（UpdateWindow 同步发 WM_PAINT、不泵消息，避免被真实鼠标位置覆盖）
        app.hover = if hover { Some(2) } else { None };
        app.hover_action = None;
        let _ = InvalidateRect(Some(app.hwnd), None, false);
        let _ = UpdateWindow(app.hwnd);
        snap_window(app.hwnd, &format!("{}\\{}", dir, name), margin);
    }
    let _ = ShowWindow(app.hwnd, SW_HIDE);
    glass::invalidate(app.hwnd);
    app.hover = None;
    app.hover_action = None;
    app.status = None;

    // ---------- 4~5 侧边栏：左固定 / 右未固定 ----------
    for (mode, pinned, name) in [
        (1u32, true, "v012b5_sidebar_left_pinned.png"),
        (2u32, false, "v012b5_sidebar_right_unpinned.png"),
    ] {
        app.config.window_mode = mode;
        app.sidebar_pinned = pinned;
        app.sidebar_work = (dis_l, dis_t, dis_r, dis_b);
        app.theme = Theme::light();
        let sw = ui::px(360.0, sc);
        let sh = (dis_b - dis_t).max(240);
        let sx = if mode == 1 { dis_l } else { dis_r - sw };
        app.refresh_list();
        app.selected = 0;
        let _ = SetWindowPos(app.hwnd, None, sx, dis_t, sw, sh, SWP_NOZORDER | SWP_NOACTIVATE);
        app.client_w = sw;
        app.client_h = sh;
        app.rows_visible = ui::rows_for_view(app, sw, sh);
        apply_panel_region(app, sw, sh);
        app.refresh_panel_glass();
        let _ = ShowWindow(app.hwnd, SW_SHOWNOACTIVATE);
        snap_settle(app, app.hwnd);
        snap_window(app.hwnd, &format!("{}\\{}", dir, name), margin);
        let _ = ShowWindow(app.hwnd, SW_HIDE);
        glass::invalidate(app.hwnd);
    }
    app.config.window_mode = 0;
    app.sidebar_pinned = false;

    // ---------- 6 设置窗：浅色 / 深色 ----------
    if app.settings_hwnd.0.is_null() {
        app.settings_hwnd = settings::create_window(app as *mut App);
    }
    if !app.settings_hwnd.0.is_null() {
        let (lw, lh) = settings::initial_size(wl, wh, 0, 0);
        let sw = ui::px(lw, sc);
        let sh = ui::px(lh, sc);
        let sx = dis_l + ((dis_w - sw) / 2).max(0);
        let sy = dis_t + ((dis_b - dis_t - sh) / 2).max(0);
        for dark in [false, true] {
            let _ = ShowWindow(app.settings_hwnd, SW_HIDE);
            app.theme = if dark { Theme::dark() } else { Theme::light() };
            app.settings_group = 0;
            app.settings_scroll = 0;
            app.anim.snap(anim::K_SET_NAV, 0.0);
            app.anim.snap(anim::K_SET_CONTENT, 1.0);
            let _ = SetWindowPos(
                app.settings_hwnd,
                Some(HWND_TOPMOST),
                sx,
                sy,
                sw,
                sh,
                SWP_NOACTIVATE,
            );
            let sr = RECT {
                left: sx,
                top: sy,
                right: sx + sw,
                bottom: sy + sh,
            };
            let _ = glass::refresh(app.settings_hwnd, sr, app.theme.dark, sc);
            let _ = ShowWindow(app.settings_hwnd, SW_SHOWNOACTIVATE);
            settings::invalidate(app);
            snap_pump(160);
            // 浅色那张把鼠标悬停在「开机自启动」整行上，用于展示整行 hover 反馈（只投窗口消息，不动真实鼠标）
            if !dark {
                let mut cr = RECT::default();
                let _ = GetClientRect(app.settings_hwnd, &mut cr);
                let lay = settings::layout(cr.right, cr.bottom, sc, 0, 0);
                let cx = (lay.row_auto.left + lay.row_auto.right) / 2;
                let cy = (lay.row_auto.top + lay.row_auto.bottom) / 2;
                let lp = (((cy as u32) & 0xFFFF) << 16) | ((cx as u32) & 0xFFFF);
                let _ = PostMessageW(Some(app.settings_hwnd), WM_MOUSEMOVE, WPARAM(0), LPARAM(lp as isize));
                snap_pump(140);
            }
            let name = if dark {
                "v012b5_settings_dark.png"
            } else {
                "v012b5_settings_light.png"
            };
            snap_window(app.settings_hwnd, &format!("{}\\{}", dir, name), margin);
            // 悬停态只留在浅色截图里，后续场景清掉
            let _ = PostMessageW(Some(app.settings_hwnd), WM_MOUSELEAVE, WPARAM(0), LPARAM(0));
            snap_pump(60);
        }
        let _ = ShowWindow(app.settings_hwnd, SW_HIDE);
        glass::invalidate(app.settings_hwnd);
    }

    // ---------- 6b 端到端点击验证（仅 debug 构建，QINGTIE_SNAP_CLICK=1 时运行） ----------
    // 向设置窗自身投递按下/抬起消息（不注入真实鼠标、不抢焦点），读取状态变化，结果写入 click_test.txt
    #[cfg(debug_assertions)]
    if std::env::var_os("QINGTIE_SNAP_CLICK").is_some() && !app.settings_hwnd.0.is_null() {
        let mut cr = RECT::default();
        let _ = GetClientRect(app.settings_hwnd, &mut cr);
        let lay = settings::layout(cr.right, cr.bottom, sc, 0, 0);
        let _ = ShowWindow(app.settings_hwnd, SW_SHOWNOACTIVATE);
        snap_pump(100);
        let p0 = app.paused;
        let cy = (lay.row_pause.top + lay.row_pause.bottom) / 2;
        // 1) 点整行左侧标题文字区（不是开关本体）
        let tx = lay.row_pause.left + ui::px(40.0, sc);
        let lp1 = (((cy as u32) & 0xFFFF) << 16) | ((tx as u32) & 0xFFFF);
        let _ = PostMessageW(Some(app.settings_hwnd), WM_LBUTTONDOWN, WPARAM(1), LPARAM(lp1 as isize));
        let _ = PostMessageW(Some(app.settings_hwnd), WM_LBUTTONUP, WPARAM(0), LPARAM(lp1 as isize));
        snap_pump(140);
        let p1 = app.paused;
        // 2) 点开关本体中心，再切回原状
        let sx_ = (lay.toggle_pause.left + lay.toggle_pause.right) / 2;
        let lp2 = (((cy as u32) & 0xFFFF) << 16) | ((sx_ as u32) & 0xFFFF);
        let _ = PostMessageW(Some(app.settings_hwnd), WM_LBUTTONDOWN, WPARAM(1), LPARAM(lp2 as isize));
        let _ = PostMessageW(Some(app.settings_hwnd), WM_LBUTTONUP, WPARAM(0), LPARAM(lp2 as isize));
        snap_pump(140);
        let p2 = app.paused;
        let note = app.settings_note.clone().map(|(t, _)| t).unwrap_or_default();
        let _ = std::fs::write(
            format!("{}\\click_test.txt", dir),
            format!(
                "paused {p0} -> {p1} (点整行标题) -> {p2} (点开关本体)\nlast_note={note}\n\
                 row_pause={:?}\ntoggle_pause={:?}\n",
                lay.row_pause, lay.toggle_pause
            ),
        );
        let _ = ShowWindow(app.settings_hwnd, SW_HIDE);
        glass::invalidate(app.settings_hwnd);
    }
    // 设置窗场景结束后把主浮窗隐藏，避免它出现在后面的弹窗截图背景里
    let _ = ShowWindow(app.hwnd, SW_HIDE);
    glass::invalidate(app.hwnd);
    app.theme = Theme::light();
    snap_pump(60);

    // ---------- 7 预览窗（浅色 / 深色） ----------
    let _ = ShowWindow(app.hwnd, SW_HIDE);
    glass::invalidate(app.hwnd);
    app.config.window_mode = 0;
    app.filter = 0;
    app.query.clear();
    app.refresh_list();
    app.selected = 0;
    let sample = app.store.entries.iter().find(|e| e.id == 5).cloned();
    if let Some(entry) = sample {
        for dark in [false, true] {
            app.theme = if dark { Theme::dark() } else { Theme::light() };
            let _ = ShowWindow(app.hwnd, SW_HIDE);
            preview::open(app, &entry);
            let _ = ShowWindow(app.hwnd, SW_HIDE);
            snap_pump(120);
            // 桌面中央有正在运行的旧实例窗口，预览窗改放右下角避免叠在它上面
            let phwnd = app.preview_hwnd;
            if !phwnd.0.is_null() {
                let mut pr = RECT::default();
                let _ = GetWindowRect(phwnd, &mut pr);
                let nx = dis_r - 70 - (pr.right - pr.left);
                let ny = dis_b - 70 - (pr.bottom - pr.top);
                let _ = SetWindowPos(
                    phwnd,
                    Some(HWND_TOPMOST),
                    nx,
                    ny,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
                snap_pump(160);
            }
            let _ = ShowWindow(app.hwnd, SW_HIDE);
            let phwnd = app.preview_hwnd;
            if !phwnd.0.is_null() && IsWindowVisible(phwnd).as_bool() {
                let name = if dark {
                    "v012b5_preview_dark.png"
                } else {
                    "v012b5_preview_light.png"
                };
                snap_window(phwnd, &format!("{}\\{}", dir, name), margin);
            }
            preview::close(app, 2);
            snap_pump(80);
        }
    }

    // ---------- 8 自动规则窗（浅色） ----------
    let _ = ShowWindow(app.hwnd, SW_HIDE);
    glass::invalidate(app.hwnd);
    app.theme = Theme::light();
    rulesdlg::open(app);
    let _ = ShowWindow(app.hwnd, SW_HIDE);
    snap_pump(200);
    if !app.rules_hwnd.0.is_null() {
        let mut rr = RECT::default();
        let _ = GetWindowRect(app.rules_hwnd, &mut rr);
        let nx = dis_l + 60;
        let ny = dis_b - 60 - (rr.bottom - rr.top);
        let _ = SetWindowPos(
            app.rules_hwnd,
            Some(HWND_TOPMOST),
            nx,
            ny,
            0,
            0,
            SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        snap_pump(160);
    }
    if !app.rules_hwnd.0.is_null() && IsWindowVisible(app.rules_hwnd).as_bool() {
        snap_window(
            app.rules_hwnd,
            &format!("{}\\v012b5_rules_light.png", dir),
            margin,
        );
    }
    rulesdlg::hide(app);
    snap_pump(80);

    // ---------- 9 右键菜单（浅色） ----------
    menu::dismiss(app);
    snap_pump(60);
    let _ = SetWindowPos(app.hwnd, None, px0, py0, pw, ph, SWP_NOZORDER | SWP_NOACTIVATE);
    app.context_menu_for_row(1, px0 + pw / 2, py0 + ph / 2);
    snap_pump(280);
    if !app.menu_hwnd.0.is_null() && IsWindowVisible(app.menu_hwnd).as_bool() {
        snap_window(
            app.menu_hwnd,
            &format!("{}\\v012b5_menu_light.png", dir),
            margin,
        );
    }
    menu::dismiss(app);
    snap_pump(80);
}

#[cfg(test)]
mod view_shortcut_tests {
    use super::*;

    #[test]
    fn density_shortcut_works_in_all_window_modes() {
        assert_eq!(
            view_shortcut_action(b'D' as u16, true, true, true),
            Some(ViewShortcut::Density)
        );
        assert_eq!(
            view_shortcut_action(b'D' as u16, true, true, false),
            Some(ViewShortcut::Density)
        );
    }

    #[test]
    fn cols_and_ext_shortcuts_only_apply_in_floating_mode() {
        assert_eq!(
            view_shortcut_action(b'L' as u16, true, true, true),
            Some(ViewShortcut::Cols)
        );
        assert_eq!(
            view_shortcut_action(b'E' as u16, true, true, true),
            Some(ViewShortcut::Ext)
        );
        assert_eq!(view_shortcut_action(b'L' as u16, true, true, false), None);
        assert_eq!(view_shortcut_action(b'E' as u16, true, true, false), None);
    }

    #[test]
    fn view_shortcuts_require_ctrl_and_shift() {
        assert_eq!(view_shortcut_action(b'D' as u16, true, false, true), None);
        assert_eq!(view_shortcut_action(b'D' as u16, false, true, true), None);
        assert_eq!(view_shortcut_action(b'P' as u16, true, true, true), None);
    }
}

#[cfg(test)]
mod startup_and_drag_tests {
    use super::*;

    fn svec(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn autostart_and_foreground_launch_modes_distinguished() {
        // 双击 / 手动重启 / 更新器重启（updater 只传无 --autostart 参数）→ 前台显示
        assert!(should_show_on_startup(&svec(&[]), false));
        assert!(should_show_on_startup(&svec(&["--show"]), false));
        // 开机自启动 --autostart → 后台驻留不弹窗
        assert!(!should_show_on_startup(&svec(&["--autostart"]), false));
        assert!(should_show_on_startup(&svec(&["--autostart", "--show"]), false));
        // 离屏快照模式永不弹窗
        assert!(!should_show_on_startup(&svec(&[]), true));

        // 二次实例：手动二次启动通知已有实例前台显示；--autostart 二次启动静默退出
        assert_eq!(
            second_instance_action(&svec(&[])),
            SecondInstanceAction::NotifyForeground
        );
        assert_eq!(
            second_instance_action(&svec(&["--autostart"])),
            SecondInstanceAction::ExitSilently
        );
    }

    #[test]
    fn autostart_registry_command_includes_flag_and_detects_legacy() {
        let exe = Path::new(r"E:\工作区\Orca工作区\轻贴\dist\qingtie.exe");
        let cmd = autostart_run_command(exe);
        assert!(cmd.starts_with('"'));
        assert!(cmd.ends_with("\" --autostart"));
        assert!(cmd.contains("qingtie.exe\""));
        assert!(!autostart_command_needs_fix(&cmd));

        // 旧写法（纯路径无参数）需要纠正
        assert!(autostart_command_needs_fix(r#""E:\工作区\轻贴\dist\qingtie.exe""#));
        // 文件名里恰好含 --autostart 字样不算独立参数
        assert!(autostart_command_needs_fix(r#""C:\tools\--autostart-helper.exe""#));
    }

    #[test]
    fn drag_zone_only_for_floating_mode_and_both_positions() {
        for legacy in [false, true] {
            for &s in &[1.0f32, 1.25, 1.5, 2.0] {
                let w = ui::px(600.0, s);
                let h = ui::px(640.0, s);
                // 侧边栏模式 1/2：全窗口所有采样点均不可拖（保持贴边不变）
                for &mode in &[1u32, 2] {
                    for y in (0..h).step_by(3) {
                        for x in (0..w).step_by(5) {
                            assert!(
                                !panel_drag_zone(mode, legacy, w, h, s, x, y),
                                "sidebar mode {mode} must not drag at ({x},{y})"
                            );
                        }
                    }
                }
                // 浮窗模式：panel_pos = 0（屏幕中心）与 1（鼠标指针）共享同一套空白热区判定
                let (b, st, sb, ft, fb, lt) = if legacy {
                    (
                        ui::px(6.0, s),
                        ui::px(12.0, s),
                        ui::px(52.0, s),
                        ui::px(60.0, s),
                        ui::px(88.0, s),
                        ui::px(96.0, s),
                    )
                } else {
                    (
                        ui::px(6.0, s),
                        ui::px(20.0, s),
                        ui::px(62.0, s),
                        ui::px(74.0, s),
                        ui::px(108.0, s),
                        ui::px(120.0, s),
                    )
                };
                let cx = w / 2;
                let top_band_y = (b + st) / 2;
                let gap1_y = (sb + ft) / 2;
                let gap2_y = (fb + lt) / 2;
                for _panel_pos in [0u32, 1u32] {
                    assert!(panel_drag_zone(0, legacy, w, h, s, cx, top_band_y));
                    assert!(panel_drag_zone(0, legacy, w, h, s, cx, gap1_y));
                    assert!(panel_drag_zone(0, legacy, w, h, s, cx, gap2_y));
                }

                // 不抢搜索框、工具栏按钮、过滤分段、列表区点击：这些点一律不可作为拖动热区
                let sr = if legacy {
                    legacy::ui::search_rect(w, 0, s)
                } else {
                    ui::search_rect(w, 0, s)
                };
                assert!(!panel_drag_zone(0, legacy, w, h, s, (sr.left + sr.right) / 2, (sr.top + sr.bottom) / 2));
                for i in 0..4 {
                    let tr = if legacy {
                        legacy::ui::toolbar_btn_rect(w, s, i)
                    } else {
                        ui::toolbar_btn_rect(w, s, i)
                    };
                    assert!(!panel_drag_zone(0, legacy, w, h, s, (tr.left + tr.right) / 2, (tr.top + tr.bottom) / 2));
                }
                for i in 0..6 {
                    let fr = if legacy {
                        legacy::ui::filter_seg_rect(w, s, i)
                    } else {
                        ui::filter_seg_rect(w, s, i)
                    };
                    assert!(!panel_drag_zone(0, legacy, w, h, s, (fr.left + fr.right) / 2, (fr.top + fr.bottom) / 2));
                }
                // 列表中部区域与最外侧缩放进深均不可拖
                assert!(!panel_drag_zone(0, legacy, w, h, s, cx, ui::px(300.0, s)));
                assert!(!panel_drag_zone(0, legacy, w, h, s, 1, cx));
                assert!(!panel_drag_zone(0, legacy, w, h, s, w - 2, cx));
            }
        }
    }

    #[test]
    fn list_viewport_clip_and_dirty_excludes_search_filter_toolbar_and_footer() {
        for &s in &[1.0f32, 1.25, 1.5, 2.0] {
            for w_logical in [460.0f32, 600.0, 920.0, 1100.0] {
                let w = ui::px(w_logical, s);
                let h = ui::px(720.0, s);
                for legacy in [false, true] {
                    let lv = if legacy {
                        legacy::ui::list_viewport_rect(w, h, s)
                    } else {
                        ui::list_viewport_rect(w, h, s)
                    };
                    let sr = if legacy {
                        legacy::ui::search_rect(w, 0, s)
                    } else {
                        ui::search_rect(w, 0, s)
                    };
                    let fr = if legacy {
                        legacy::ui::filter_rect(w, s)
                    } else {
                        ui::filter_rect(w, s)
                    };
                    let tb = if legacy {
                        legacy::ui::toolbar_btn_rect(w, s, 0)
                    } else {
                        ui::toolbar_btn_rect(w, s, 0)
                    };
                    let overlap = |a: windows::Win32::Foundation::RECT, b: windows::Win32::Foundation::RECT| {
                        a.left.max(b.left) < a.right.min(b.right) && a.top.max(b.top) < a.bottom.min(b.bottom)
                    };
                    assert!(!overlap(lv, sr), "legacy={legacy} list viewport overlaps search: {:?}", lv);
                    assert!(!overlap(lv, fr), "legacy={legacy} list viewport overlaps filter bar: {:?}", lv);
                    assert!(!overlap(lv, tb), "legacy={legacy} list viewport overlaps toolbar btn: {:?}", lv);
                    assert!(lv.left >= 0 && lv.right <= w && lv.top >= 0 && lv.bottom < h);
                    assert!(lv.top >= sr.bottom && lv.bottom < h, "list viewport within list area below search & above footer");

                    // 校验视口与滚动保护矩形（模拟 set_scroll_index / WM_MOUSEWHEEL 调用的 scroll_dirty_rects）不相交于搜索保护区
                    let protected = search_focus::Rect::from_win32(sr).expanded(ui::px(2.0, s).max(2));
                    let dirty = search_focus::scroll_dirty_rects(
                        &search_focus::Rect::new(0, 0, w, h),
                        &protected,
                        &search_focus::Rect::from_win32(lv),
                        &[],
                    );
                    assert!(!dirty.is_empty());
                    let prot_win = protected.to_win32();
                    for d in dirty {
                        assert!(!overlap(d.to_win32(), prot_win));
                        assert!(!overlap(d.to_win32(), sr));
                    }
                }
            }
        }
    }

    #[test]
    fn clamp_drag_position_keeps_window_reachable_on_work_area() {
        let (wl, wt, wr, wb) = (0, 0, 1920, 1040);
        // 拖到左上角屏幕外很远：顶部不低于 0，右侧至少露出 min_vis_x=80
        let (x, y) = clamp_drag_position(-2000, -500, 800, 600, wl, wt, wr, wb, 80, 40);
        assert_eq!(y, 0);
        assert!(x + 800 >= wl + 80, "right edge must remain visible: x={x}");
        // 拖到右下角屏幕外很远：左侧至少露出 80px，底部至少露出 40px
        let (x2, y2) = clamp_drag_position(5000, 5000, 800, 600, wl, wt, wr, wb, 80, 40);
        assert!(x2 <= wr - 80);
        assert!(y2 <= wb - 40);
        assert!(x2 + 800 > wr || x2 + 800 > 0);
        // 工作区内部正常位置不被修改
        assert_eq!(clamp_drag_position(300, 120, 800, 600, wl, wt, wr, wb, 80, 40), (300, 120));
    }
}
