use std::thread::sleep;
use std::time::Duration;

use windows::Win32::Foundation::{CloseHandle, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    SetClipboardData,
};
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
use windows::core::PWSTR;

pub const CF_UNICODETEXT: u32 = 13;
pub const CF_DIB: u32 = 8;
pub const CF_DIBV5: u32 = 17;

pub enum Clip {
    Text(String),
    Image {
        dib: Vec<u8>,
        width: u32,
        height: u32,
    },
}

fn open_retry(hwnd: HWND) -> bool {
    for _ in 0..8 {
        if unsafe { OpenClipboard(Some(hwnd)) }.is_ok() {
            return true;
        }
        sleep(Duration::from_millis(8));
    }
    false
}

pub fn read_clipboard(hwnd: HWND) -> Option<Clip> {
    if !open_retry(hwnd) {
        return None;
    }
    let result = unsafe {
        let mut out: Option<Clip> = None;
        if IsClipboardFormatAvailable(CF_UNICODETEXT).is_ok() {
            if let Ok(h) = GetClipboardData(CF_UNICODETEXT) {
                let hg = HGLOBAL(h.0);
                let ptr = GlobalLock(hg) as *const u16;
                if !ptr.is_null() {
                    let max = GlobalSize(hg) / 2;
                    let mut len = 0usize;
                    while len < max && *ptr.add(len) != 0 {
                        len += 1;
                    }
                    if len > 0 {
                        let slice = std::slice::from_raw_parts(ptr, len);
                        let text = String::from_utf16_lossy(slice);
                        if !text.is_empty() {
                            out = Some(Clip::Text(text));
                        }
                    }
                    let _ = GlobalUnlock(hg);
                }
            }
        }
        if out.is_none() {
            let fmt = if IsClipboardFormatAvailable(CF_DIBV5).is_ok() {
                CF_DIBV5
            } else {
                CF_DIB
            };
            if IsClipboardFormatAvailable(fmt).is_ok() {
                if let Ok(h) = GetClipboardData(fmt) {
                    let hg = HGLOBAL(h.0);
                    let size = GlobalSize(hg);
                    if size >= 40 && size <= 64 * 1024 * 1024 {
                        let ptr = GlobalLock(hg) as *const u8;
                        if !ptr.is_null() {
                            let bytes = std::slice::from_raw_parts(ptr, size).to_vec();
                            let _ = GlobalUnlock(hg);
                            if let Some((w, hgt)) = dib_dimensions(&bytes) {
                                out = Some(Clip::Image {
                                    dib: bytes,
                                    width: w,
                                    height: hgt,
                                });
                            }
                        }
                    }
                }
            }
        }
        let _ = CloseClipboard();
        out
    };
    result
}

pub fn dib_dimensions(dib: &[u8]) -> Option<(u32, u32)> {
    if dib.len() < 40 {
        return None;
    }
    let width = i32::from_le_bytes([dib[4], dib[5], dib[6], dib[7]]);
    let height = i32::from_le_bytes([dib[8], dib[9], dib[10], dib[11]]);
    let bpp = u16::from_le_bytes([dib[14], dib[15]]);
    if width <= 0 || height == 0 || bpp == 0 || width > 30000 || height.unsigned_abs() > 30000 {
        return None;
    }
    Some((width as u32, height.unsigned_abs()))
}

pub fn set_text_clipboard(hwnd: HWND, text: &str) -> bool {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = unsafe { std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2) };
    set_clipboard_bytes(hwnd, CF_UNICODETEXT, bytes)
}

pub fn set_image_clipboard(hwnd: HWND, dib: &[u8]) -> bool {
    // BITMAPV5HEADER 以 CF_DIBV5 提供，其余按 CF_DIB
    let fmt = if dib.len() >= 4 {
        let hdr = u32::from_le_bytes([dib[0], dib[1], dib[2], dib[3]]);
        if hdr >= 124 {
            CF_DIBV5
        } else {
            CF_DIB
        }
    } else {
        CF_DIB
    };
    set_clipboard_bytes(hwnd, fmt, dib)
}

fn set_clipboard_bytes(hwnd: HWND, format: u32, bytes: &[u8]) -> bool {
    for _ in 0..10 {
        if unsafe { OpenClipboard(Some(hwnd)) }.is_ok() {
            let ok = unsafe {
                let mut ok = EmptyClipboard().is_ok();
                if ok {
                    match GlobalAlloc(GMEM_MOVEABLE, bytes.len()) {
                        Ok(hg) => {
                            let ptr = GlobalLock(hg);
                            if ptr.is_null() {
                                ok = false;
                            } else {
                                std::ptr::copy_nonoverlapping(
                                    bytes.as_ptr(),
                                    ptr as *mut u8,
                                    bytes.len(),
                                );
                                let _ = GlobalUnlock(hg);
                                if SetClipboardData(format, Some(HANDLE(hg.0))).is_err() {
                                    let _ = CloseClipboard();
                                    return false;
                                }
                                ok = true;
                            }
                        }
                        Err(_) => ok = false,
                    }
                }
                let _ = CloseClipboard();
                ok
            };
            if ok {
                return true;
            }
        }
        sleep(Duration::from_millis(12));
    }
    false
}

pub fn foreground_app_name(own_panel: HWND, own_edit: HWND) -> String {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() || fg == own_panel || fg == own_edit {
            return String::new();
        }
        app_name_of_window(fg)
    }
}

unsafe fn app_name_of_window(hwnd: HWND) -> String {
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == 0 {
        return String::new();
    }
    let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
        return String::new();
    };
    let mut buf = [0u16; 520];
    let mut len = buf.len() as u32;
    let res = QueryFullProcessImageNameW(
        process,
        PROCESS_NAME_FORMAT(0),
        PWSTR(buf.as_mut_ptr()),
        &mut len,
    );
    let _ = CloseHandle(process);
    if res.is_err() || len == 0 {
        return String::new();
    }
    let path = String::from_utf16_lossy(&buf[..len as usize]);
    let stem = std::path::Path::new(&path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    friendly_name(&stem)
}

fn friendly_name(stem: &str) -> String {
    let name = match stem {
        "weixin" | "wechat" => "微信",
        "wxwork" => "企业微信",
        "qq" | "qqnt" | "qqsc" => "QQ",
        "tim" => "TIM",
        "dingtalk" => "钉钉",
        "feishu" | "lark" => "飞书",
        "chrome" => "Chrome",
        "msedge" => "Edge",
        "firefox" => "Firefox",
        "code" => "VS Code",
        "windowsterminal" | "wt" => "终端",
        "cmd" => "命令提示符",
        "powershell" | "pwsh" => "PowerShell",
        "explorer" => "资源管理器",
        "notepad" => "记事本",
        "winword" => "Word",
        "excel" => "Excel",
        "powerpnt" => "PowerPoint",
        "wps" => "WPS",
        "acrobat" | "acrord32" => "Acrobat",
        "snipaste" => "Snipaste",
        "qingtie" => "轻贴",
        _ => return stem.to_string(),
    };
    name.to_string()
}
