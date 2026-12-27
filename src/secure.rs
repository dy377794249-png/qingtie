//! history.json 落盘加密（Issue #15）
//!
//! 整份 JSON 用 Windows DPAPI（当前用户范围 + 应用固定 entropy）加密后写入
//! history.json：文件开头是 8 字节魔数 `QTHISTE1`，其后为 DPAPI 密文。
//! 密钥由 Windows 绑定当前登录用户托管，不落盘、不需要口令；删除 data 目录
//! 仍等于彻底清空（没有额外密钥文件）。旧版明文 history.json 读取时自动兼容，
//! 下一次保存即迁移为密文。

use std::ffi::c_void;
use std::ptr;
use std::slice;

use windows::Win32::Foundation::{LocalFree, HLOCAL};

/// 文件魔数：存在即表示 DPAPI 密文；旧版明文 JSON 不以它开头
pub const MAGIC: &[u8; 8] = b"QTHISTE1";
/// 应用固定附加熵，避免同用户其他程序直接以空熵调用 DPAPI 解开文件
const ENTROPY: &[u8] = b"qingtie.history.v1";
const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

#[repr(C)]
struct DataBlob {
    cb_data: u32,
    pb_data: *mut u8,
}

impl DataBlob {
    fn from_slice(bytes: &[u8]) -> Self {
        DataBlob {
            cb_data: bytes.len() as u32,
            pb_data: bytes.as_ptr() as *mut u8,
        }
    }
    fn empty() -> Self {
        DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        }
    }
    unsafe fn to_vec_and_free(&mut self) -> Vec<u8> {
        if self.pb_data.is_null() || self.cb_data == 0 {
            return Vec::new();
        }
        let v = slice::from_raw_parts(self.pb_data, self.cb_data as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(self.pb_data as *mut c_void)));
        self.pb_data = ptr::null_mut();
        self.cb_data = 0;
        v
    }
}

#[link(name = "crypt32")]
extern "system" {
    fn CryptProtectData(
        p_data_in: *const DataBlob,
        sz_data_descr: *const u16,
        p_optional_entropy: *const DataBlob,
        pv_reserved: *mut c_void,
        p_prompt_struct: *mut c_void,
        dw_flags: u32,
        p_data_out: *mut DataBlob,
    ) -> i32;
    fn CryptUnprotectData(
        p_data_in: *const DataBlob,
        pp_sz_data_descr: *mut *mut u16,
        p_optional_entropy: *const DataBlob,
        pv_reserved: *mut c_void,
        p_prompt_struct: *mut c_void,
        dw_flags: u32,
        p_data_out: *mut DataBlob,
    ) -> i32;
}

fn protect(plain: &[u8]) -> Option<Vec<u8>> {
    let input = DataBlob::from_slice(plain);
    let entropy = DataBlob::from_slice(ENTROPY);
    let mut output = DataBlob::empty();
    let ok = unsafe {
        CryptProtectData(
            &input,
            ptr::null(),
            &entropy,
            ptr::null_mut(),
            ptr::null_mut(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if ok == 0 {
        return None;
    }
    let out = unsafe { output.to_vec_and_free() };
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

fn unprotect(cipher: &[u8]) -> Option<Vec<u8>> {
    let input = DataBlob::from_slice(cipher);
    let entropy = DataBlob::from_slice(ENTROPY);
    let mut output = DataBlob::empty();
    let mut descr: *mut u16 = ptr::null_mut();
    let ok = unsafe {
        CryptUnprotectData(
            &input,
            &mut descr,
            &entropy,
            ptr::null_mut(),
            ptr::null_mut(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if !descr.is_null() {
        unsafe {
            let _ = LocalFree(Some(HLOCAL(descr as *mut c_void)));
        }
    }
    if ok == 0 {
        return None;
    }
    let out = unsafe { output.to_vec_and_free() };
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

/// 把明文 JSON 字节编码为落盘格式：`MAGIC + DPAPI 密文`
pub fn encode_history(plain: &[u8]) -> Option<Vec<u8>> {
    let cipher = protect(plain)?;
    let mut out = Vec::with_capacity(MAGIC.len() + cipher.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&cipher);
    Some(out)
}

/// 解码 history.json 原始字节：密文走 DPAPI 解密；旧版明文原样返回（由调用方按 JSON 解析）
pub fn decode_history(raw: &[u8]) -> Option<Vec<u8>> {
    if raw.starts_with(MAGIC) {
        unprotect(&raw[MAGIC.len()..])
    } else {
        Some(raw.to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_magic() {
        let plain = r#"[{"id":1,"text":"测试 13800138000"}]"#.as_bytes();
        let enc = encode_history(plain).expect("DPAPI 加密应成功");
        assert!(enc.starts_with(MAGIC));
        assert!(!enc.windows(plain.len().min(8)).any(|w| w == &plain[..plain.len().min(8)]));
        let dec = decode_history(&enc).expect("DPAPI 解密应成功");
        assert_eq!(dec, plain);
    }

    #[test]
    fn legacy_plaintext_passthrough() {
        let raw = b"[]";
        assert_eq!(decode_history(raw).unwrap(), raw);
    }

    #[test]
    fn tampered_ciphertext_rejected() {
        let mut enc = encode_history(b"[]").unwrap();
        let n = enc.len();
        enc[n - 1] ^= 0xFF;
        assert!(decode_history(&enc).is_none(), "篡改密文应解密失败");
    }

    #[test]
    fn truncated_ciphertext_rejected() {
        assert!(decode_history(b"QTHISTE1").is_none());
        assert!(decode_history(b"QTHISTE1short").is_none());
    }
}