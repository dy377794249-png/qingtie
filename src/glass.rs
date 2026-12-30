//! v0.12.0-beta.2 — 真背景毛玻璃（抓屏 → 降采样 → 盒式模糊 → 饱和度/提亮 → 玻璃底色调 → 细颗粒）
//!
//! 设计要点：
//! - 只在「显示 / 移动 / 缩放 / 主题切换」时调用 [`refresh`]，结果按窗口 HWND 缓存在线程本地表里；
//!   绘制阶段 [`paint`] 只做一次 StretchDIBits，动画帧不重新抓屏、不重新模糊（空闲 CPU 为 0）。
//! - 抓屏用屏幕 DC 的 StretchBlt 到小尺寸 DIB，再在小图上做 3 遍盒式模糊（等效大半径高斯），
//!   最后烘焙色调、饱和度、提亮与细颗粒；因窗口本身隐藏时抓屏，不会抓到自身。
//! - 抓屏失败 / 系统关闭透明效果 / 高对比度 / 远程会话时 [`refresh`] 返回 false，调用方退回原有渐变玻璃。

use std::cell::RefCell;
use std::collections::HashMap;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::GdiPlus::{
    CombineModeReplace, GdipCreateBitmapFromScan0, GdipCreateFromHDC, GdipDeleteGraphics,
    GdipDeletePath, GdipDisposeImage, GdipDrawImageRectRectI, GdipResetClip, GdipSetClipPath,
    GdipSetInterpolationMode, GdipSetPixelOffsetMode, GdipSetSmoothingMode, GpBitmap, GpGraphics,
    InterpolationModeHighQualityBilinear, PixelOffsetModeHighQuality, SmoothingModeAntiAlias,
    UnitPixel,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SystemParametersInfoW, SM_REMOTESESSION, SPI_GETHIGHCONTRAST, SPI_GETUIEFFECTS,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
};

#[derive(Clone)]
struct Bg {
    /// 逻辑屏幕矩形（物理像素），抓屏来源
    screen: RECT,
    dark: bool,
    /// 降采样后的尺寸
    dw: i32,
    dh: i32,
    /// 烘焙好的小图 BGRA（32bpp，top-down）
    pixels: Vec<u8>,
    /// 顶部区域平均色（已含玻璃底色调），给 EDIT 底色融合用
    top_avg: (u8, u8, u8),
}

thread_local! {
    static CACHE: RefCell<HashMap<isize, Bg>> = RefCell::new(HashMap::new());
}

fn env_glass() -> Option<bool> {
    match std::env::var("QINGTIE_GLASS").ok()?.as_str() {
        "0" | "off" | "false" => Some(false),
        "1" | "on" | "true" => Some(true),
        _ => None,
    }
}

/// 系统是否要求降低透明效果：关闭“透明效果/动画”(SPI_GETUIEFFECTS) 或开启高对比度。
/// 每次调用都很便宜（两次 SystemParametersInfoW），供 refresh 时检查。
pub fn reduce_transparency() -> bool {
    if let Some(v) = env_glass() {
        return !v;
    }
    unsafe {
        let mut ui_fx: i32 = 1;
        let _ = SystemParametersInfoW(
            SPI_GETUIEFFECTS,
            0,
            Some(&mut ui_fx as *mut i32 as *mut core::ffi::c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
        if ui_fx == 0 {
            return true;
        }
        #[repr(C)]
        struct HighContrast {
            cb_size: u32,
            dw_flags: u32,
            default_scheme: *mut u16,
        }
        let mut hc = HighContrast {
            cb_size: std::mem::size_of::<HighContrast>() as u32,
            dw_flags: 0,
            default_scheme: std::ptr::null_mut(),
        };
        let _ = SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            hc.cb_size,
            Some(&mut hc as *mut HighContrast as *mut core::ffi::c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
        if hc.dw_flags & 0x1 != 0 {
            return true;
        }
    }
    false
}

/// 是否处于远程桌面会话（远程下 DWM 合成不同，玻璃退回渐变更稳）。
fn is_remote_session() -> bool {
    unsafe {
        let sm = GetSystemMetrics(SM_REMOTESESSION);
        sm != 0
    }
}

fn hash2(x: i32, y: i32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA6B);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    h
}

/// 抓取 `screen_rect`（物理像素）处的桌面，做模糊 + 调色 + 颗粒，缓存到 `hwnd` 名下。
/// 返回 true 表示玻璃缓存生效；false 表示应退回渐变玻璃。
pub unsafe fn refresh(hwnd: HWND, screen_rect: RECT, dark: bool, scale: f32) -> bool {
    let key = hwnd.0 as isize;
    // 窗口可见时抓屏会把自身窗口一起抓进来：此时不重抓，命中已有同主题缓存则复用，否则退回渐变
    let visible_now = windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(hwnd).as_bool();
    if visible_now {
        let ok = CACHE.with(|c| {
            c.borrow()
                .get(&key)
                .map(|b| b.dark == dark)
                .unwrap_or(false)
        });
        return ok;
    }
    if reduce_transparency() || is_remote_session() {
        CACHE.with(|c| c.borrow_mut().remove(&key));
        return false;
    }
    let w = screen_rect.right - screen_rect.left;
    let h = screen_rect.bottom - screen_rect.top;
    if w < 8 || h < 8 {
        CACHE.with(|c| c.borrow_mut().remove(&key));
        return false;
    }
    // 已有同位置、同主题的缓存：直接复用
    let hit = CACHE.with(|c| {
        c.borrow()
            .get(&key)
            .map(|b| b.screen == screen_rect && b.dark == dark)
            .unwrap_or(false)
    });
    if hit {
        return true;
    }

    let sc = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    let ds = (sc * 4.0).round().max(1.0) as i32; // 降采样倍率：100% → 4，150% → 6
    let dw = ((w + ds - 1) / ds).max(2);
    let dh = ((h + ds - 1) / ds).max(2);

    let made = capture_and_blur(screen_rect, dark, dw, dh);
    match made {
        Some((pixels, top_avg)) => {
            CACHE.with(|c| {
                c.borrow_mut().insert(
                    key,
                    Bg {
                        screen: screen_rect,
                        dark,
                        dw,
                        dh,
                        pixels,
                        top_avg,
                    },
                )
            });
            true
        }
        None => {
            CACHE.with(|c| c.borrow_mut().remove(&key));
            false
        }
    }
}

unsafe fn capture_and_blur(
    screen_rect: RECT,
    dark: bool,
    dw: i32,
    dh: i32,
) -> Option<(Vec<u8>, (u8, u8, u8))> {
    let screen_dc = GetDC(None);
    if screen_dc.0.is_null() {
        return None;
    }
    let mem_dc = CreateCompatibleDC(Some(screen_dc));
    if mem_dc.0.is_null() {
        let _ = ReleaseDC(None, screen_dc);
        return None;
    }
    let mut bmi = BITMAPINFO::default();
    bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = dw;
    bmi.bmiHeader.biHeight = -dh; // top-down
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB.0;
    let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
    let dib = match CreateDIBSection(
        Some(screen_dc),
        &bmi,
        DIB_RGB_COLORS,
        &mut bits,
        None,
        0,
    ) {
        Ok(d) if !d.0.is_null() && !bits.is_null() => d,
        _ => {
            let _ = DeleteDC(mem_dc);
            let _ = ReleaseDC(None, screen_dc);
            return None;
        }
    };
    let old = SelectObject(mem_dc, HGDIOBJ(dib.0));
    let _ = SetStretchBltMode(mem_dc, HALFTONE);
    let _ = SetBrushOrgEx(mem_dc, 0, 0, None);
    let w = screen_rect.right - screen_rect.left;
    let h = screen_rect.bottom - screen_rect.top;
    let ok = StretchBlt(
        mem_dc,
        0,
        0,
        dw,
        dh,
        Some(screen_dc),
        screen_rect.left,
        screen_rect.top,
        w,
        h,
        SRCCOPY,
    )
    .as_bool();

    let n = (dw * dh) as usize;
    let mut px: Vec<u8> = Vec::with_capacity(n * 4);
    if ok {
        std::ptr::copy_nonoverlapping(bits as *const u8, px.as_mut_ptr(), n * 4);
        px.set_len(n * 4);
    }
    SelectObject(mem_dc, old);
    let _ = DeleteObject(HGDIOBJ(dib.0));
    let _ = DeleteDC(mem_dc);
    let _ = ReleaseDC(None, screen_dc);
    if !ok {
        return None;
    }

    // 三遍盒式模糊（小图上半径 2 ≈ 原图 8~16px 等效模糊）
    for _ in 0..3 {
        box_blur_bgra(&mut px, dw as i32, dh as i32, 2);
    }

    // 调色：饱和度 + 提亮 + 玻璃底色调 + 细颗粒
    let (sat, lift, tint_r, tint_g, tint_b, tint_a) = if dark {
        // 深色：更冷更透的深色玻璃（降低底色残留，保证外壳文字/页脚对比度达标）
        (1.28f32, 0.80f32, 16u8, 18u8, 24u8, 0.76f32)
    } else {
        (1.40f32, 1.06f32, 250u8, 250u8, 253u8, 0.50f32)
    };
    let band = (dh / 8).max(2);
    let mut sum = (0u64, 0u64, 0u64, 0u64);
    for y in 0..dh {
        for x in 0..dw {
            let i = ((y * dw + x) * 4) as usize;
            let b = px[i] as f32;
            let g = px[i + 1] as f32;
            let r = px[i + 2] as f32;
            let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            let mut rr = (luma + (r - luma) * sat) * lift;
            let mut gg = (luma + (g - luma) * sat) * lift;
            let mut bb = (luma + (b - luma) * sat) * lift;
            rr = rr * (1.0 - tint_a) + tint_r as f32 * tint_a;
            gg = gg * (1.0 - tint_a) + tint_g as f32 * tint_a;
            bb = bb * (1.0 - tint_a) + tint_b as f32 * tint_a;
            // 细颗粒：±3 的确定性抖动，打破纯色带
            let hsh = hash2(x, y) & 0xFF;
            let grain = (hsh as f32 / 255.0 - 0.5) * 6.0;
            let out_r = (rr + grain).clamp(0.0, 255.0) as u8;
            let out_g = (gg + grain).clamp(0.0, 255.0) as u8;
            let out_b = (bb + grain).clamp(0.0, 255.0) as u8;
            px[i] = out_b;
            px[i + 1] = out_g;
            px[i + 2] = out_r;
            px[i + 3] = 255;
            if y < band {
                sum.0 += out_r as u64;
                sum.1 += out_g as u64;
                sum.2 += out_b as u64;
                sum.3 += 1;
            }
        }
    }
    let cnt = sum.3.max(1);
    let top = (
        (sum.0 / cnt) as u8,
        (sum.1 / cnt) as u8,
        (sum.2 / cnt) as u8,
    );
    Some((px, top))
}

fn box_blur_bgra(px: &mut [u8], w: i32, h: i32, rad: i32) {
    let w = w as usize;
    let h = h as usize;
    if rad <= 0 || w == 0 || h == 0 {
        return;
    }
    let win = (rad * 2 + 1) as i32;
    let mut tmp = vec![0u8; px.len()];
    // 横向
    for y in 0..h {
        for c in 0..3 {
            let mut acc: i32 = 0;
            for k in -rad..=rad {
                let xx = k.clamp(0, w as i32 - 1) as usize;
                acc += px[(y * w + xx) * 4 + c] as i32;
            }
            for x in 0..w {
                tmp[(y * w + x) * 4 + c] = (acc / win) as u8;
                let x_out = (x as i32 - rad).clamp(0, w as i32 - 1) as usize;
                let x_in = (x as i32 + rad + 1).clamp(0, w as i32 - 1) as usize;
                acc += px[(y * w + x_in) * 4 + c] as i32 - px[(y * w + x_out) * 4 + c] as i32;
            }
        }
    }
    // 纵向
    for x in 0..w {
        for c in 0..3 {
            let mut acc: i32 = 0;
            for k in -rad..=rad {
                let yy = k.clamp(0, h as i32 - 1) as usize;
                acc += tmp[(yy * w + x) * 4 + c] as i32;
            }
            for y in 0..h {
                px[(y * w + x) * 4 + c] = (acc / win) as u8;
                let y_out = (y as i32 - rad).clamp(0, h as i32 - 1) as usize;
                let y_in = (y as i32 + rad + 1).clamp(0, h as i32 - 1) as usize;
                acc += tmp[(y_in * w + x) * 4 + c] as i32 - tmp[(y_out * w + x) * 4 + c] as i32;
            }
        }
    }
    for i in 0..px.len() {
        if i % 4 == 3 {
            px[i] = 255;
        }
    }
}

/// 把已缓存的毛玻璃整幅铺到 `dst`（映射到缓存里记录的整窗尺寸）。
/// 返回 false 表示没有缓存，调用方应绘制渐变兜底。
pub unsafe fn paint(hwnd: HWND, hdc: HDC, dst: RECT) -> bool {
    let key = hwnd.0 as isize;
    CACHE.with(|c| {
        let map = c.borrow();
        let Some(bg) = map.get(&key) else { return false };
        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = bg.dw;
        bmi.bmiHeader.biHeight = -bg.dh;
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB.0;
        let dw = dst.right - dst.left;
        let dh = dst.bottom - dst.top;
        if dw <= 0 || dh <= 0 {
            return false;
        }
        let _ = SetStretchBltMode(hdc, HALFTONE);
        let _ = SetBrushOrgEx(hdc, 0, 0, None);
        StretchDIBits(
            hdc,
            dst.left,
            dst.top,
            dw,
            dh,
            0,
            0,
            bg.dw,
            bg.dh,
            Some(bg.pixels.as_ptr() as *const core::ffi::c_void),
            &bmi,
            DIB_RGB_COLORS,
            SRCCOPY,
        ) != 0
    })
}

/// GDI+ PixelFormat32bppARGB（0xAARRGGBB，与 windows crate 里没有导出的常量值一致）
const PIXEL_FORMAT_32BPP_ARGB: i32 = 0x0002_6200 | 0x0000_000A; // 0x0002620A

/// v0.12.0-beta.4 — 带圆角的整窗玻璃铺设。
///
/// 与 [`paint`]（矩形铺设）的区别：整张玻璃位图**只画在 (0,0,w,h)、半径 `radius` 的圆角矩形内**，
/// 圆角用 GDI+ `GraphicsPath` + `GdipSetClipPath` 抗锯齿裁剪（不是 GDI 的硬裁剪），
/// 所以四个角不再露出矩形玻璃的"方角"，而是与窗口外壳圆角严格同一条边。
/// `radius` 必须与 `SetWindowRgn` 的 `CreateRoundRectRgn(0,0,w+1,h+1,2r,2r)` 及外壳描边
/// 使用同一个 `ui::px(逻辑半径, scale)` 值，否则仍会出现错位月牙。
///
/// 返回 false 表示没有玻璃缓存（或 GDI+ 不可用导致绘制失败），调用方退回渐变玻璃。
pub unsafe fn paint_full_round(hwnd: HWND, hdc: HDC, w: i32, h: i32, radius: f32) -> bool {
    if w <= 0 || h <= 0 {
        return false;
    }
    let key = hwnd.0 as isize;
    // 取缓存（像素数组在绘制期间保持只读借用，RefCell 允许多个不可变借用）
    CACHE.with(|c| {
        let map = c.borrow();
        let Some(bg) = map.get(&key) else { return false };

        // 优先 GDI+ 圆角抗锯齿裁剪
        crate::visual::ensure_started();
        if crate::visual::started() {
            let mut g: *mut GpGraphics = std::ptr::null_mut();
            if GdipCreateFromHDC(hdc, &mut g).0 == 0 && !g.is_null() {
                let _ = GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
                let _ = GdipSetPixelOffsetMode(g, PixelOffsetModeHighQuality);
                let _ = GdipSetInterpolationMode(g, InterpolationModeHighQualityBilinear);
                let r = radius.max(0.0).min(w as f32 * 0.5).min(h as f32 * 0.5);
                let path = crate::visual::build_round_path(0.0, 0.0, w as f32, h as f32, [r, r, r, r]);
                if !path.is_null() {
                    let _ = GdipSetClipPath(g, path, CombineModeReplace);
                    let mut bmp: *mut GpBitmap = std::ptr::null_mut();
                    let st = GdipCreateBitmapFromScan0(
                        bg.dw,
                        bg.dh,
                        0,
                        PIXEL_FORMAT_32BPP_ARGB,
                        Some(bg.pixels.as_ptr()),
                        &mut bmp,
                    );
                    let mut ok = false;
                    if st.0 == 0 && !bmp.is_null() {
                        let st2 = GdipDrawImageRectRectI(
                            g,
                            bmp as *mut _,
                            0,
                            0,
                            w,
                            h,
                            0,
                            0,
                            bg.dw,
                            bg.dh,
                            UnitPixel,
                            std::ptr::null(),
                            0,
                            std::ptr::null_mut(),
                        );
                        ok = st2.0 == 0;
                        let _ = GdipDisposeImage(bmp as *mut _);
                    }
                    let _ = GdipResetClip(g);
                    GdipDeletePath(path);
                    GdipDeleteGraphics(g);
                    if ok {
                        return true;
                    }
                } else {
                    GdipDeleteGraphics(g);
                }
            }
        }

        // 兜底（GDI+ 不可用）：矩形硬铺设，再由窗口 HRGN 裁圆角
        paint(hwnd, hdc, RECT { left: 0, top: 0, right: w, bottom: h })
    })
}

/// 该窗口缓存玻璃的主题（dark?）。无缓存返回 None。
pub fn cached_dark(hwnd: HWND) -> Option<bool> {
    let key = hwnd.0 as isize;
    CACHE.with(|c| c.borrow().get(&key).map(|b| b.dark))
}

/// 该窗口缓存玻璃的顶部平均色（已含玻璃底色调）。无缓存返回 None。
pub fn top_avg(hwnd: HWND) -> Option<(u8, u8, u8)> {
    let key = hwnd.0 as isize;
    CACHE.with(|c| c.borrow().get(&key).map(|b| b.top_avg))
}

/// 给原生 EDIT 等子控件算一个与玻璃融合的不透明底色：把 `base`（带 alpha 的玻璃白/深叠层）
/// 叠到顶部平均色上。
pub fn blend_over_top(top: (u8, u8, u8), base: crate::visual::Argb) -> crate::visual::Argb {
    let opaque = 0xFF00_0000u32 | ((top.0 as u32) << 16) | ((top.1 as u32) << 8) | (top.2 as u32);
    crate::visual::over(opaque, base)
}

/// 丢弃窗口的玻璃缓存（隐藏 / 销毁 / 主题切换时调用）。
pub fn invalidate(hwnd: HWND) {
    let key = hwnd.0 as isize;
    CACHE.with(|c| {
        c.borrow_mut().remove(&key);
    });
}

/// 同 [`invalidate`]，语义别名（供窗口销毁生命周期调用保留）。
#[allow(dead_code)]
pub fn remove(hwnd: HWND) {
    invalidate(hwnd);
}