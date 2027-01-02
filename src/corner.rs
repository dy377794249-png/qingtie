//! 自绘圆角窗口的裁剪参数统一收口。
//!
//! 根因记录（v0.12.0-beta.7）：此前设置窗/主浮窗同时设置了
//! `DWMWA_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND` 与 `SetWindowRgn(CreateRoundRectRgn(22/26px))`，
//! 再叠加 GDI+ `clip_round`。Windows 11 DWM 在 `DWMWCP_ROUND` 下按系统自身圆角半径（约 8~13 逻辑像素）
//! 合成窗口外框与背景，并不完全服从 `SetWindowRgn` 的大半径：两个不同半径的圆角弧之间残留一圈外角扇区
//! （在浅色桌面/白底下表现为四角外侧白块、双层圆角夹心）。
//!
//! 修复口径：凡是本程序自己用 `SetWindowRgn` + GDI+ 圆角路径绘制裁剪的外壳，统一关闭 DWM 自带圆角
//! （`DWMWCP_DONOTROUND`）并设 `DWMWA_BORDER_COLOR = DWMWA_COLOR_NONE`，使屏幕裁剪半径 == HRGN 半径 == 描边半径。

use std::mem::size_of;

use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWM_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DWMWCP_ROUND,
};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{CreateRoundRectRgn, SetWindowRgn};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoundRegionSpec {
    pub right: i32,
    pub bottom: i32,
    pub ellipse_diam: i32,
}

/// 与 `CreateRoundRectRgn(0, 0, w+1, h+1, 2r, 2r)` 参数完全对应的纯函数（r = round(logical_r * scale).max(1)）。
pub fn round_region_spec(w: i32, h: i32, logical_r: f32, scale: f32) -> Option<RoundRegionSpec> {
    if w <= 0 || h <= 0 || scale <= 0.0 || logical_r <= 0.0 {
        return None;
    }
    let r = ((logical_r * scale).round() as i32).max(1);
    Some(RoundRegionSpec {
        right: w + 1,
        bottom: h + 1,
        ellipse_diam: r * 2,
    })
}

/// 关闭 DWM 自带圆角与默认边框色；外角透明透出下层画面由本窗口 HRGN 决定。
pub unsafe fn disable_dwm_rounding(hwnd: HWND) {
    if hwnd.0.is_null() {
        return;
    }
    let pref: DWM_WINDOW_CORNER_PREFERENCE = DWMWCP_DONOTROUND;
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_WINDOW_CORNER_PREFERENCE,
        &pref as *const _ as *const core::ffi::c_void,
        size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
    );
    let none_color: u32 = DWMWA_COLOR_NONE;
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_BORDER_COLOR,
        &none_color as *const u32 as *const core::ffi::c_void,
        size_of::<u32>() as u32,
    );
}

/// 恢复系统圆角（用于切换到 0.11 极简矩形窗口等不用自绘 HRGN 圆角的场景）。
pub unsafe fn restore_dwm_rounding(hwnd: HWND) {
    if hwnd.0.is_null() {
        return;
    }
    let pref: DWM_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND;
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_WINDOW_CORNER_PREFERENCE,
        &pref as *const _ as *const core::ffi::c_void,
        size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
    );
}

/// 一次性设置自绘圆角窗口的 DWM 策略与 HRGN；返回是否成功设置了非空圆角区域。
/// HRGN 所有权交给系统，调用方不再 DeleteObject。
pub unsafe fn apply_round_region(hwnd: HWND, w: i32, h: i32, logical_r: f32, scale: f32) -> bool {
    disable_dwm_rounding(hwnd);
    let Some(spec) = round_region_spec(w, h, logical_r, scale) else {
        return false;
    };
    let rgn = CreateRoundRectRgn(0, 0, spec.right, spec.bottom, spec.ellipse_diam, spec.ellipse_diam);
    if rgn.0.is_null() {
        return false;
    }
    SetWindowRgn(hwnd, Some(rgn), true) != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_region_spec_matches_ui_px_and_scales() {
        for &s in &[1.0f32, 1.25, 1.5, 2.0] {
            let sp = round_region_spec(1100, 720, 22.0, s).unwrap();
            let expected_r = (22.0f32 * s).round() as i32;
            assert_eq!(sp.right, 1101);
            assert_eq!(sp.bottom, 721);
            assert_eq!(sp.ellipse_diam, expected_r * 2);
            assert_eq!(sp.ellipse_diam % 2, 0);
        }
        let panel = round_region_spec(600, 640, 26.0, 1.5).unwrap();
        assert_eq!(panel.ellipse_diam, 39 * 2);
    }

    #[test]
    fn round_region_spec_rejects_degenerate_inputs() {
        assert!(round_region_spec(0, 720, 22.0, 1.0).is_none());
        assert!(round_region_spec(1100, -1, 22.0, 1.0).is_none());
        assert!(round_region_spec(1100, 720, 0.0, 1.0).is_none());
        assert!(round_region_spec(1100, 720, 22.0, 0.0).is_none());
    }
}
