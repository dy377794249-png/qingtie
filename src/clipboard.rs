use std::sync::OnceLock;
use std::thread::sleep;
use std::time::Duration;

use windows::core::w;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

pub const CF_UNICODETEXT: u32 = 13;
pub const CF_DIB: u32 = 8;
pub const CF_DIBV5: u32 = 17;
pub const CF_HDROP: u32 = 15;

pub enum Clip {
    Text {
        text: String,
        html: Option<Vec<u8>>,
        rtf: Option<Vec<u8>>,
    },
    Files(Vec<String>),
    Png(Vec<u8>),
    Jpeg(Vec<u8>),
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

pub fn png_format() -> u32 {
    static FMT: OnceLock<u32> = OnceLock::new();
    *FMT.get_or_init(|| unsafe { RegisterClipboardFormatW(w!("PNG")) })
}

pub fn jfif_format() -> u32 {
    static FMT: OnceLock<u32> = OnceLock::new();
    *FMT.get_or_init(|| unsafe { RegisterClipboardFormatW(w!("JFIF")) })
}

pub fn html_format() -> u32 {
    static FMT: OnceLock<u32> = OnceLock::new();
    *FMT.get_or_init(|| unsafe { RegisterClipboardFormatW(w!("HTML Format")) })
}

pub fn rtf_format() -> u32 {
    static FMT: OnceLock<u32> = OnceLock::new();
    *FMT.get_or_init(|| unsafe { RegisterClipboardFormatW(w!("Rich Text Format")) })
}

/// 读取已打开剪贴板中的自定义格式原始字节；去掉尾部 NUL，超过上限则放弃该格式。
unsafe fn read_rich_locked(fmt: u32, max: usize) -> Option<Vec<u8>> {
    if IsClipboardFormatAvailable(fmt).is_err() {
        return None;
    }
    let h = GetClipboardData(fmt).ok()?;
    let hg = HGLOBAL(h.0);
    let size = GlobalSize(hg);
    if size == 0 || size > max + 64 {
        return None;
    }
    let ptr = GlobalLock(hg) as *const u8;
    if ptr.is_null() {
        return None;
    }
    let raw = std::slice::from_raw_parts(ptr, size);
    let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len()).min(max);
    let bytes = if end > 0 { Some(raw[..end].to_vec()) } else { None };
    let _ = GlobalUnlock(hg);
    bytes
}

unsafe fn read_format_bytes(h: HANDLE, max: usize) -> Option<Vec<u8>> {
    let hg = HGLOBAL(h.0);
    let size = GlobalSize(hg);
    if size == 0 || size > max {
        return None;
    }
    let ptr = GlobalLock(hg) as *const u8;
    if ptr.is_null() {
        return None;
    }
    let bytes = std::slice::from_raw_parts(ptr, size).to_vec();
    let _ = GlobalUnlock(hg);
    Some(bytes)
}

unsafe fn read_hdrop(h: HANDLE) -> Vec<String> {
    let hdrop = HDROP(h.0);
    let count = DragQueryFileW(hdrop, 0xFFFF_FFFF, None);
    let mut out = Vec::new();
    for i in 0..count.min(200) {
        let len = DragQueryFileW(hdrop, i, None);
        if len == 0 || len > 4096 {
            continue;
        }
        let mut buf = vec![0u16; len as usize + 1];
        let n = DragQueryFileW(hdrop, i, Some(&mut buf));
        if n > 0 {
            out.push(String::from_utf16_lossy(&buf[..n as usize]));
        }
    }
    out
}

pub fn read_clipboard(hwnd: HWND) -> Option<Clip> {
    if !open_retry(hwnd) {
        return None;
    }
    let result = unsafe {
        let mut out: Option<Clip> = None;

        // 1. 文本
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
                            // 富文本格式与纯文本在同一段剪贴板事务里读取，避免二次打开丢失格式
                            let html = read_rich_locked(html_format(), crate::rich::MAX_RICH_BYTES);
                            let rtf = read_rich_locked(rtf_format(), crate::rich::MAX_RICH_BYTES);
                            out = Some(Clip::Text { text, html, rtf });
                        }
                    }
                    let _ = GlobalUnlock(hg);
                }
            }
        }

        // 2. 文件/文件夹（资源管理器复制）
        if out.is_none() && IsClipboardFormatAvailable(CF_HDROP).is_ok() {
            if let Ok(h) = GetClipboardData(CF_HDROP) {
                let paths = read_hdrop(h);
                if !paths.is_empty() {
                    out = Some(Clip::Files(paths));
                }
            }
        }

        // 3. PNG（浏览器/截图工具的透明图）
        if out.is_none() {
            let fmt = png_format();
            if IsClipboardFormatAvailable(fmt).is_ok() {
                if let Ok(h) = GetClipboardData(fmt) {
                    if let Some(bytes) = read_format_bytes(h, 64 * 1024 * 1024) {
                        if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
                            out = Some(Clip::Png(bytes));
                        }
                    }
                }
            }
        }

        // 4. JPEG（"JFIF"）
        if out.is_none() {
            let fmt = jfif_format();
            if IsClipboardFormatAvailable(fmt).is_ok() {
                if let Ok(h) = GetClipboardData(fmt) {
                    if let Some(bytes) = read_format_bytes(h, 64 * 1024 * 1024) {
                        if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
                            out = Some(Clip::Jpeg(bytes));
                        }
                    }
                }
            }
        }

        // 5. DIBV5 / DIB
        if out.is_none() {
            let fmt = if IsClipboardFormatAvailable(CF_DIBV5).is_ok() {
                CF_DIBV5
            } else {
                CF_DIB
            };
            if IsClipboardFormatAvailable(fmt).is_ok() {
                if let Ok(h) = GetClipboardData(fmt) {
                    if let Some(dib) = read_format_bytes(h, 64 * 1024 * 1024) {
                        if let Some((w, hgt)) = dib_dimensions(&dib) {
                            out = Some(Clip::Image {
                                dib,
                                width: w,
                                height: hgt,
                            });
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

unsafe fn put_format(format: u32, bytes: &[u8]) -> bool {
    match GlobalAlloc(GMEM_MOVEABLE, bytes.len()) {
        Ok(hg) => {
            let ptr = GlobalLock(hg);
            if ptr.is_null() {
                return false;
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr as *mut u8, bytes.len());
            let _ = GlobalUnlock(hg);
            SetClipboardData(format, Some(HANDLE(hg.0))).is_ok()
        }
        Err(_) => false,
    }
}

/// 一次打开剪贴板写入多种格式；任一格式成功即返回 true
fn write_clipboard_formats(hwnd: HWND, items: &[(u32, &[u8])]) -> bool {
    for _ in 0..10 {
        if unsafe { OpenClipboard(Some(hwnd)) }.is_ok() {
            let ok = unsafe {
                let mut any = false;
                if EmptyClipboard().is_ok() {
                    for (fmt, bytes) in items {
                        if !bytes.is_empty() && put_format(*fmt, bytes) {
                            any = true;
                        }
                    }
                }
                let _ = CloseClipboard();
                any
            };
            if ok {
                return true;
            }
        }
        sleep(Duration::from_millis(12));
    }
    false
}

pub fn set_text_clipboard(hwnd: HWND, text: &str) -> bool {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = unsafe { std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2) };
    write_clipboard_formats(hwnd, &[(CF_UNICODETEXT, bytes)])
}

/// 一次写入纯文本 + 可选的 HTML Format / Rich Text Format（原格式粘贴）。
/// 纯文本始终存在，目标软件不支持富文本时会自动退回纯文本。
pub fn set_text_with_rich_clipboard(
    hwnd: HWND,
    text: &str,
    html: Option<&[u8]>,
    rtf: Option<&[u8]>,
) -> bool {
    if html.is_none() && rtf.is_none() {
        return set_text_clipboard(hwnd, text);
    }
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let text_bytes: Vec<u8> = wide.iter().flat_map(|u| u.to_le_bytes()).collect();
    let html_buf = html.filter(|b| !b.is_empty()).map(|b| {
        let mut v = Vec::with_capacity(b.len() + 1);
        v.extend_from_slice(b);
        v.push(0);
        v
    });
    let rtf_buf = rtf.filter(|b| !b.is_empty()).map(|b| {
        let mut v = Vec::with_capacity(b.len() + 1);
        v.extend_from_slice(b);
        v.push(0);
        v
    });
    let mut items: Vec<(u32, &[u8])> = vec![(CF_UNICODETEXT, text_bytes.as_slice())];
    if let Some(ref v) = html_buf {
        items.push((html_format(), v.as_slice()));
    }
    if let Some(ref v) = rtf_buf {
        items.push((rtf_format(), v.as_slice()));
    }
    write_clipboard_formats(hwnd, &items)
}

/// 文件：CF_HDROP（资源管理器/聊天窗口可粘贴文件）+ 路径文本回退
pub fn set_files_clipboard(hwnd: HWND, paths: &[String]) -> bool {
    if paths.is_empty() {
        return false;
    }
    let mut wide: Vec<u16> = Vec::new();
    for p in paths {
        wide.extend(p.encode_utf16());
        wide.push(0);
    }
    wide.push(0);
    let mut drop = Vec::with_capacity(20 + wide.len() * 2);
    drop.extend(20u32.to_le_bytes()); // pFiles
    drop.extend(0i32.to_le_bytes()); // pt.x
    drop.extend(0i32.to_le_bytes()); // pt.y
    drop.extend(0u32.to_le_bytes()); // fNC
    drop.extend(1u32.to_le_bytes()); // fWide
    for u in &wide {
        drop.extend(u.to_le_bytes());
    }
    let text = paths.join("\r\n");
    let text_wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let text_bytes =
        unsafe { std::slice::from_raw_parts(text_wide.as_ptr() as *const u8, text_wide.len() * 2) };
    write_clipboard_formats(hwnd, &[(CF_HDROP, &drop), (CF_UNICODETEXT, text_bytes)])
}

/// 新图片：优先 PNG（保留透明），同时给 CF_DIBV5（带 alpha）与 CF_DIB（透明处合成白底）
pub fn set_image_clipboard_formats(
    hwnd: HWND,
    png: Option<&[u8]>,
    dibv5: Option<&[u8]>,
    dib: Option<&[u8]>,
) -> bool {
    let mut items: Vec<(u32, &[u8])> = Vec::new();
    if let Some(b) = png {
        items.push((png_format(), b));
    }
    if let Some(b) = dibv5 {
        items.push((CF_DIBV5, b));
    }
    if let Some(b) = dib {
        items.push((CF_DIB, b));
    }
    if items.is_empty() {
        return false;
    }
    write_clipboard_formats(hwnd, &items)
}

/// 旧版历史里的原始 DIB 字节（无法解码时）
pub fn set_legacy_dib_clipboard(hwnd: HWND, dib: &[u8]) -> bool {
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
    write_clipboard_formats(hwnd, &[(fmt, dib)])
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
        windows::core::PWSTR(buf.as_mut_ptr()),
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
