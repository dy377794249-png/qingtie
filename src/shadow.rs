//! v0.12.0-beta.2 — 窗外双层柔和投影（独立逐像素透明分层窗，位于 owner 正下方）
//!
//! 用法：在 owner 显示 / 移动 / 缩放 / 主题切换后调用 [`sync`]；owner 隐藏时调用 [`hide`]；
//! owner 销毁时调用 [`remove`]。内部用线程本地表按 owner HWND 管理阴影窗与位图缓存，
//! 不占用任何 App 字段。位图只在尺寸 / 圆角 / 主题变化时重建，纯移动时仅 UpdateLayeredWindow 平移。

use std::cell::RefCell;
use std::collections::HashMap;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::*;

const SHADOW_CLASS_NAME: PCWSTR = w!("QingTieShadow");
const SHADOW_CLASS: PCWSTR = SHADOW_CLASS_NAME;

unsafe extern "system" fn shadow_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    DefWindowProcW(hwnd, msg, wp, lp)
}

struct Entry {
    hwnd: HWND,
    /// 位图缓存键：(位图宽, 位图高, 圆角px, 暗色)
    key: (i32, i32, i32, u8),
    bits: Vec<u32>,
    margin: i32,
    visible: bool,
}

thread_local! {
    static SHADOWS: RefCell<HashMap<isize, Entry>> = RefCell::new(HashMap::new());
    static CLASS_OK: RefCell<bool> = RefCell::new(false);
}

fn scale_of(owner: HWND) -> f32 {
    unsafe {
        let d = GetDpiForWindow(owner);
        if d < 72 {
            1.0
        } else {
            d as f32 / 96.0
        }
    }
}

unsafe fn ensure_class() {
    let need = CLASS_OK.with(|c| !*c.borrow());
    if !need {
        return;
    }
    let hmodule = GetModuleHandleW(None).unwrap_or_default();
    let hinstance = HINSTANCE(hmodule.0);
    let wc = WNDCLASSW {
        style: WNDCLASS_STYLES(0),
        lpfnWndProc: Some(shadow_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinstance,
        hIcon: HICON::default(),
        hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
        hbrBackground: HBRUSH::default(),
        lpszMenuName: windows::core::PCWSTR::null(),
        lpszClassName: SHADOW_CLASS,
    };
    let _ = RegisterClassW(&wc);
    CLASS_OK.with(|c| *c.borrow_mut() = true);
}

/// 圆角矩形有符号距离（负值在内部）。
fn sdf_round_box(px: f32, py: f32, w: f32, h: f32, r: f32) -> f32 {
    let cx = w * 0.5;
    let cy = h * 0.5;
    let hx = (w * 0.5 - r).max(0.0);
    let hy = (h * 0.5 - r).max(0.0);
    let qx = (px - cx).abs() - hx;
    let qy = (py - cy).abs() - hy;
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    outside + qx.max(qy).min(0.0) - r
}

/// 预乘 BGRA（黑色 + alpha）阴影位图。
fn build_shadow(sw: i32, sh: i32, margin: i32, w: i32, h: i32, radius: i32, dark: bool, sc: f32) -> Vec<u32> {
    let mut bits = vec![0u32; (sw.max(1) * sh.max(1)) as usize];
    let wf = w as f32;
    let hf = h as f32;
    let rf = radius.max(1) as f32;
    // 外层环境影（大范围淡影，重心略下）+ 贴合接触影（紧贴窗口的细暗边）
    let (sig_a, off_a, op_a) = (20.0 * sc, 10.0 * sc, if dark { 0.58 } else { 0.30 });
    let (sig_c, off_c, op_c) = (4.0 * sc, 2.0 * sc, if dark { 0.46 } else { 0.26 });
    for y in 0..sh {
        for x in 0..sw {
            // 以 owner 窗口左上角为原点
            let px = (x - margin) as f32 + 0.5;
            let py = (y - margin) as f32 + 0.5;
            let d = sdf_round_box(px, py, wf, hf, rf);
            let layer = |sigma: f32, off: f32, op: f32| -> f32 {
                let dd = d - off;
                if dd <= 0.0 {
                    op
                } else {
                    op * (-(dd * dd) / (2.0 * sigma * sigma)).exp()
                }
            };
            let a1 = layer(sig_a, off_a, op_a);
            let a2 = layer(sig_c, off_c, op_c);
            let a = 1.0 - (1.0 - a1) * (1.0 - a2);
            let a = (a * 255.0).round().clamp(0.0, 255.0) as u32;
            if a > 0 {
                // 预乘：RGB = 0 * a = 0；A 放最高字节
                bits[(y * sw + x) as usize] = a << 24;
            }
        }
    }
    bits
}

unsafe fn upload(e: &Entry, sw: i32, sh: i32) {
    let screen_dc = GetDC(None);
    if screen_dc.0.is_null() {
        return;
    }
    let mem_dc = CreateCompatibleDC(Some(screen_dc));
    if mem_dc.0.is_null() {
        let _ = ReleaseDC(None, screen_dc);
        return;
    }
    let mut bmi = BITMAPINFO::default();
    bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = sw;
    bmi.bmiHeader.biHeight = -sh;
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB.0;
    let mut bits_ptr: *mut core::ffi::c_void = std::ptr::null_mut();
    if let Ok(dib) = CreateDIBSection(Some(screen_dc), &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0) {
        if !dib.0.is_null() && !bits_ptr.is_null() {
            std::ptr::copy_nonoverlapping(e.bits.as_ptr() as *const u8, bits_ptr as *mut u8, e.bits.len() * 4);
            let old = SelectObject(mem_dc, HGDIOBJ(dib.0));
            let pt_dst = POINT { x: 0, y: 0 };
            let size = SIZE { cx: sw, cy: sh };
            let pt_src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: 0, // AC_SRC_OVER
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: 1, // AC_SRC_ALPHA
            };
            let _ = UpdateLayeredWindow(
                e.hwnd,
                Some(screen_dc),
                Some(&pt_dst as *const POINT),
                Some(&size as *const SIZE),
                Some(mem_dc),
                Some(&pt_src as *const POINT),
                COLORREF(0),
                Some(&blend as *const BLENDFUNCTION),
                ULW_ALPHA,
            );
            SelectObject(mem_dc, old);
            let _ = DeleteObject(HGDIOBJ(dib.0));
        }
    }
    let _ = DeleteDC(mem_dc);
    let _ = ReleaseDC(None, screen_dc);
}

unsafe fn ensure_entry(owner: HWND) -> Option<isize> {
    let key = owner.0 as isize;
    let exists = SHADOWS.with(|s| s.borrow().contains_key(&key));
    if exists {
        return Some(key);
    }
    ensure_class();
    let hmodule = GetModuleHandleW(None).unwrap_or_default();
    let hinstance = HINSTANCE(hmodule.0);
    let ex = WINDOW_EX_STYLE(0x0008_0000 | 0x0000_0020 | 0x0000_0080 | 0x0800_0000); // LAYERED|TRANSPARENT|TOOLWINDOW|NOACTIVATE
    let hwnd = CreateWindowExW(
        ex,
        SHADOW_CLASS,
        w!(""),
        WINDOW_STYLE(0x8000_0000), // WS_POPUP
        0,
        0,
        1,
        1,
        None,
        None,
        Some(hinstance),
        None,
    )
    .ok()?;
    SHADOWS.with(|s| {
        s.borrow_mut().insert(
            key,
            Entry {
                hwnd,
                key: (0, 0, 0, 0),
                bits: Vec::new(),
                margin: 0,
                visible: false,
            },
        )
    });
    Some(key)
}

/// 同步 owner 的窗外阴影：创建/重建位图缓存/跟随位置/置顶于 owner 之下并显示。
/// 在 owner 显示、移动、缩放、主题切换后调用即可（纯移动只重传位图，不重算像素）。
pub unsafe fn sync(owner: HWND, radius_logical: f32, dark: bool) {
    if owner.0.is_null() {
        return;
    }
    if !IsWindowVisible(owner).as_bool() {
        hide(owner);
        return;
    }
    let mut orc = RECT::default();
    if GetWindowRect(owner, &mut orc).is_err() {
        return;
    }
    let w = orc.right - orc.left;
    let h = orc.bottom - orc.top;
    if w <= 0 || h <= 0 {
        return;
    }
    let Some(key) = ensure_entry(owner) else { return };
    let sc = scale_of(owner);
    let radius = (radius_logical * sc).round().max(1.0) as i32;
    let margin = (56.0 * sc).round() as i32;
    let sw = w + margin * 2;
    let sh = h + margin * 2;
    let new_key = (sw, sh, radius, if dark { 1 } else { 0 });

    let (need_rebuild, hwnd, rebuild_bits, rebuild_margin, rebuild_key) = SHADOWS.with(|s| {
        let mut map = s.borrow_mut();
        let e = map.get_mut(&key).unwrap();
        if e.key != new_key {
            let bits = build_shadow(sw, sh, margin, w, h, radius, dark, sc);
            e.bits = bits;
            e.key = new_key;
            e.margin = margin;
            (true, e.hwnd, (), margin, new_key)
        } else {
            (false, e.hwnd, (), e.margin, e.key)
        }
    });
    let _ = (rebuild_bits, rebuild_margin, rebuild_key);

    if need_rebuild {
        // 重建后上传位图；位置由 SetWindowPos 决定
        SHADOWS.with(|s| {
            let map = s.borrow();
            if let Some(e) = map.get(&key) {
                upload(e, sw, sh);
            }
        });
    }
    let _ = hwnd;
    // 放到 owner 正下方（hWndInsertAfter = owner），不抢焦点、不激活
    let _ = SetWindowPos(
        hwnd,
        Some(owner),
        orc.left - margin,
        orc.top - margin,
        sw,
        sh,
        SWP_NOACTIVATE | SWP_SHOWWINDOW,
    );
    SHADOWS.with(|s| {
        if let Some(e) = s.borrow_mut().get_mut(&key) {
            e.visible = true;
        }
    });
}

/// 隐藏 owner 的阴影窗（owner 隐藏时调用）。
pub unsafe fn hide(owner: HWND) {
    let key = owner.0 as isize;
    SHADOWS.with(|s| {
        if let Some(e) = s.borrow_mut().get(&key) {
            if e.visible {
                let _ = ShowWindow(e.hwnd, SW_HIDE);
            }
        }
    });
    SHADOWS.with(|s| {
        if let Some(e) = s.borrow_mut().get_mut(&key) {
            e.visible = false;
        }
    });
}

/// 销毁 owner 的阴影窗（owner 销毁时调用）。
pub unsafe fn remove(owner: HWND) {
    let key = owner.0 as isize;
    let hwnd = SHADOWS.with(|s| s.borrow_mut().remove(&key).map(|e| e.hwnd));
    if let Some(h) = hwnd {
        if !h.0.is_null() {
            let _ = DestroyWindow(h);
        }
    }
}