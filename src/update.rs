//! 自动更新：GitHub Releases 检查、semver 比较、代理解析、WinHTTP 下载与 SHA-256 校验、
//! 以及独立 `--apply-update` 进程自替换与重启逻辑。
//!
//! 设计约束：
//! - 网络失败/代理关闭/离线只返回错误文本，由主程序写入设置页状态，绝不弹窗、绝不影响剪贴板功能。
//! - 只有严格大于当前版本的候选才会被选中，绝不降级（例如 main 上 Latest 仍是 v0.11.1 时不会退回 0.11）。
//! - SHA-256 优先取 GitHub asset `digest`（`sha256:...`），缺失时解析 Release body 中的 64 位十六进制哈希；
//!   两者都没有则拒绝安装。
//! - 所有路径与文件替换均走宽字符 API（`std::fs` / `*W`），兼容中文安装目录。

use std::cmp::Ordering;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::Deserialize;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::Storage::FileSystem::{
    CopyFileW, MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
};
use windows::Win32::System::Threading::{
    CreateMutexW, OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE,
};

use crate::sha256::sha256_file_hex;

pub const REPO_OWNER: &str = "dy377794249-png";
pub const REPO_NAME: &str = "qingtie";
pub const ASSET_NAME: &str = "qingtie.exe";
pub const MAX_ASSET_BYTES: u64 = 100 * 1024 * 1024; // 100 MB 上限保护
pub const DEFAULT_CHECK_DELAY_SECS: u64 = 20;
pub const CHECK_INTERVAL_SECS: u64 = 6 * 60 * 60; // 6 小时

// ---------------------------------------------------------------------------
// 语义化版本（SemVer）解析与比较
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PreId {
    Num(u64),
    Alpha(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: Vec<PreId>,
}

fn parse_digits_u64(s: &str) -> Option<u64> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse::<u64>().ok()
}

impl Version {
    /// 解析 `0.12.0-beta.7`、`v0.11.1`、`0.12.0` 等；忽略 `+build` 元数据（按 SemVer 不参与比较）。
    pub fn parse(input: &str) -> Option<Self> {
        let mut s = input.trim();
        if let Some(rest) = s.strip_prefix('v').or_else(|| s.strip_prefix('V')) {
            s = rest;
        }
        if let Some((core_pre, _build)) = s.split_once('+') {
            s = core_pre;
        }
        let (core, pre_part) = match s.split_once('-') {
            Some((c, p)) => (c, Some(p)),
            None => (s, None),
        };
        let mut it = core.split('.');
        let major = parse_digits_u64(it.next()?)?;
        let minor = parse_digits_u64(it.next()?)?;
        let patch = parse_digits_u64(it.next()?)?;
        if it.next().is_some() {
            return None;
        }
        let mut pre = Vec::new();
        if let Some(p) = pre_part {
            for ident in p.split('.') {
                if ident.is_empty() || !ident.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
                    return None;
                }
                if let Some(n) = parse_digits_u64(ident) {
                    pre.push(PreId::Num(n));
                } else {
                    pre.push(PreId::Alpha(ident.to_string()));
                }
            }
        }
        Some(Version { major, minor, patch, pre })
    }

    pub fn is_prerelease(&self) -> bool {
        !self.pre.is_empty()
    }
}

impl Ord for PreId {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (PreId::Num(a), PreId::Num(b)) => a.cmp(b),
            (PreId::Num(_), PreId::Alpha(_)) => Ordering::Less,
            (PreId::Alpha(_), PreId::Num(_)) => Ordering::Greater,
            (PreId::Alpha(a), PreId::Alpha(b)) => a.cmp(b),
        }
    }
}

impl PartialOrd for PreId {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                // 正式版 0.12.0 大于预发布版 0.12.0-beta.x
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => cmp_pre(&self.pre, &other.pre),
            })
    }
}

fn cmp_pre(a: &[PreId], b: &[PreId]) -> Ordering {
    for (x, y) in a.iter().zip(b.iter()) {
        let c = x.cmp(y);
        if c != Ordering::Equal {
            return c;
        }
    }
    a.len().cmp(&b.len())
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

// ---------------------------------------------------------------------------
// GitHub Releases 数据结构与筛选
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Deserialize)]
pub struct GhAsset {
    pub name: String,
    /// GitHub API asset URL（可用 `Accept: application/octet-stream` 下载）
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub browser_download_url: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub digest: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct GhRelease {
    pub tag_name: String,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub prerelease: bool,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub assets: Vec<GhAsset>,
}

#[derive(Clone, Debug)]
pub struct UpdateCandidate {
    pub tag: String,
    pub version: Version,
    pub release: GhRelease,
    pub asset: GhAsset,
}

pub fn releases_api_url() -> String {
    format!(
        "https://api.github.com/repos/{}/{}/releases?per_page=30",
        REPO_OWNER, REPO_NAME
    )
}

/// 从候选列表中挑出严格大于当前版本的最高可安装版本（必须有 `qingtie.exe` 资产且非 draft）。
pub fn select_update(
    releases: &[GhRelease],
    current: &Version,
    include_prerelease: bool,
) -> Result<Option<UpdateCandidate>, String> {
    let mut best: Option<UpdateCandidate> = None;
    for r in releases {
        if r.draft {
            continue;
        }
        let Some(ver) = Version::parse(&r.tag_name) else {
            continue;
        };
        if !include_prerelease && (r.prerelease || ver.is_prerelease()) {
            continue;
        }
        if &ver <= current {
            continue;
        }
        let Some(asset) = r.assets.iter().find(|a| a.name == ASSET_NAME) else {
            continue;
        };
        if asset.url.trim().is_empty() && asset.browser_download_url.trim().is_empty() {
            continue;
        }
        let replace = match &best {
            Some(b) => ver > b.version,
            None => true,
        };
        if replace {
            best = Some(UpdateCandidate {
                tag: r.tag_name.clone(),
                version: ver,
                release: r.clone(),
                asset: asset.clone(),
            });
        }
    }
    Ok(best)
}

pub fn parse_releases_json(bytes: &[u8]) -> Result<Vec<GhRelease>, String> {
    serde_json::from_slice::<Vec<GhRelease>>(bytes)
        .map_err(|e| format!("解析 GitHub 返回数据失败：{e}"))
}

fn normalize_sha_hex(s: &str) -> Option<String> {
    let t = s.trim().to_ascii_lowercase();
    if t.len() == 64 && t.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(t)
    } else {
        None
    }
}

/// 期望的 SHA-256：优先 asset.digest（`sha256:<64hex>`），缺失则解析 body 中含 sha-256/sha256 行的 64 位十六进制串。
pub fn expected_sha256_hex(asset: &GhAsset, body: &str) -> Option<String> {
    if let Some(d) = asset.digest.as_deref() {
        let t = d.trim();
        if let Some((prefix, rest)) = t.split_once(':') {
            if prefix.eq_ignore_ascii_case("sha256") {
                if let Some(h) = normalize_sha_hex(rest) {
                    return Some(h);
                }
            }
        } else if let Some(h) = normalize_sha_hex(t) {
            return Some(h);
        }
    }
    for line in body.lines() {
        let lower = line.to_ascii_lowercase();
        if !lower.contains("sha-256") && !lower.contains("sha256") {
            continue;
        }
        let bytes = line.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i].is_ascii_hexdigit() {
                let start = i;
                while i < bytes.len() && bytes[i].is_ascii_hexdigit() {
                    i += 1;
                }
                if i - start == 64 {
                    if let Some(h) = normalize_sha_hex(&line[start..i]) {
                        return Some(h);
                    }
                }
            } else {
                i += 1;
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// 代理解析（配置 -> 环境变量 -> 系统注册表 -> 直连）与 URL 解析
// ---------------------------------------------------------------------------

/// 把 `ProxyServer`（`host:port` 或 `http=...;https=...`）或用户填写的代理地址规整为命名代理参数。
/// WinHTTP `WinHttpOpen` 的 `pszProxy` 推荐 `host:port`（或带 `http://`）格式。
pub fn normalize_proxy_arg(raw: &str) -> Option<String> {
    let t = raw.trim();
    if t.is_empty() {
        return None;
    }
    // 形如 http=host:1;https=host:2 的 IE/系统代理分段串：优先 https=，其次 http=
    if t.contains('=') {
        let mut http_entry: Option<&str> = None;
        for seg in t.split(';') {
            if let Some((k, v)) = seg.trim().split_once('=') {
                let v = v.trim();
                if v.is_empty() {
                    continue;
                }
                match k.trim().to_ascii_lowercase().as_str() {
                    "https" => return normalize_single_proxy(v),
                    "http" => {
                        if http_entry.is_none() {
                            http_entry = Some(v);
                        }
                    }
                    _ => {}
                }
            }
        }
        if let Some(v) = http_entry {
            return normalize_single_proxy(v);
        }
        return None;
    }
    normalize_single_proxy(t)
}

fn normalize_single_proxy(v: &str) -> Option<String> {
    let v = v.trim();
    if v.is_empty() {
        return None;
    }
    if let Some(rest) = v.strip_prefix("http://") {
        let rest = rest.trim_end_matches('/');
        if rest.is_empty() {
            None
        } else {
            Some(rest.to_string())
        }
    } else if let Some(rest) = v.strip_prefix("https://") {
        let rest = rest.trim_end_matches('/');
        if rest.is_empty() {
            None
        } else {
            Some(rest.to_string())
        }
    } else if v.contains("://") {
        // socks5 等其它协议原样传给 WinHTTP（若系统不支持会在连接阶段报网络错误）
        Some(v.to_string())
    } else {
        Some(v.trim_end_matches('/').to_string())
    }
}

/// 解析代理优先级（纯函数便于单测）：update_proxy 配置 -> HTTPS_PROXY / https_proxy -> 系统代理 -> None 直连。
pub fn resolve_proxy_choice(
    config_proxy: &str,
    env_https_proxy: Option<&str>,
    env_https_lower: Option<&str>,
    system_proxy_server: Option<&str>,
    system_proxy_enabled: bool,
) -> Option<String> {
    if let Some(p) = normalize_proxy_arg(config_proxy) {
        return Some(p);
    }
    for env_val in [env_https_proxy, env_https_lower].into_iter().flatten() {
        if let Some(p) = normalize_proxy_arg(env_val) {
            return Some(p);
        }
    }
    if system_proxy_enabled {
        if let Some(sp) = system_proxy_server {
            if let Some(p) = normalize_proxy_arg(sp) {
                return Some(p);
            }
        }
    }
    None
}

pub fn system_proxy_from_registry() -> (bool, Option<String>) {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ};
    use winreg::RegKey;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let Ok(key) = hkcu.open_subkey_with_flags(
        "Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings",
        KEY_READ,
    ) else {
        return (false, None);
    };
    let enabled = key.get_value::<u32, _>("ProxyEnable").unwrap_or(0) != 0;
    let server = key.get_value::<String, _>("ProxyServer").ok();
    (enabled, server)
}

pub fn effective_proxy(config_proxy: &str) -> Option<String> {
    let env_upper = std::env::var("HTTPS_PROXY").ok();
    let env_lower = std::env::var("https_proxy").ok();
    let (sys_on, sys_server) = system_proxy_from_registry();
    resolve_proxy_choice(
        config_proxy,
        env_upper.as_deref(),
        env_lower.as_deref(),
        sys_server.as_deref(),
        sys_on,
    )
}

/// 解析 URL 为 `(is_https, host, port, path_and_query)`；拒绝内嵌用户名密码与空路径。
pub fn split_url(url: &str) -> Result<(bool, String, u16, String), String> {
    let t = url.trim();
    let (is_https, rest, def_port) = if let Some(r) = t.strip_prefix("https://") {
        (true, r, 443u16)
    } else if let Some(r) = t.strip_prefix("http://") {
        (false, r, 80u16)
    } else {
        return Err("仅支持 HTTP/HTTPS 地址".into());
    };
    let (authority, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    if authority.is_empty() || authority.contains('@') {
        return Err("下载地址无效（缺少主机或含凭据信息）".into());
    }
    let (host, port) = if authority.starts_with('[') {
        let close = authority
            .find(']')
            .ok_or_else(|| "IPv6 地址缺少右括号".to_string())?;
        let h = authority[..=close].to_string();
        let after = &authority[close + 1..];
        let p = if let Some(ps) = after.strip_prefix(':') {
            ps.parse::<u16>().map_err(|_| "端口号无效".to_string())?
        } else if after.is_empty() {
            def_port
        } else {
            return Err("地址端口格式无效".into());
        };
        (h, p)
    } else if let Some((h, ps)) = authority.rsplit_once(':') {
        if h.contains(':') {
            return Err("IPv6 地址需加方括号".into());
        }
        let p = ps.parse::<u16>().map_err(|_| "端口号无效".to_string())?;
        (h.to_string(), p)
    } else {
        (authority.to_string(), def_port)
    };
    if host.is_empty() {
        return Err("主机名为空".into());
    }
    Ok((is_https, host, port, path.to_string()))
}

// ---------------------------------------------------------------------------
// WinHTTP 网络请求（带超时、大小上限、代理失败回退直连）
// ---------------------------------------------------------------------------

const MAX_ERR_TEXT_LEN: usize = 120;

fn http_status_hint(status: u32) -> &'static str {
    match status {
        403 => "GitHub 频率限制或拒绝访问（未认证每小时 60 次）",
        404 => "未找到对应 Release 或资产",
        407 => "代理需要身份验证",
        429 => "GitHub 请求过于频繁",
        _ => "服务器返回错误状态码",
    }
}

#[derive(Debug)]
enum HttpError {
    /// 网络/代理层失败（连接超时、无法连接代理、收发中断等），可回退直连重试
    Network(String),
    /// 服务器明确响应了 HTTP 状态码（非 200），重试直连一般无意义
    HttpStatus(u32),
}

impl HttpError {
    fn into_message(self) -> String {
        match self {
            HttpError::Network(m) => m,
            HttpError::HttpStatus(code) => {
                format!("HTTP {}（{}）", code, http_status_hint(code))
            }
        }
    }
}

struct HGuard(*mut c_void);

impl Drop for HGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

fn wide_nul(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn last_os_err(context: &str) -> HttpError {
    let code = unsafe { GetLastError() }.0;
    HttpError::Network(format!("{context}（系统错误码 {code}）"))
}

fn do_http_get(
    url: &str,
    headers: &str,
    proxy: Option<&str>,
    connect_timeout_ms: i32,
    receive_timeout_ms: i32,
    overall_timeout_ms: u64,
    max_bytes: u64,
) -> Result<(u32, Vec<u8>), HttpError> {
    let (is_https, host, port, path_q) =
        split_url(url).map_err(|e| HttpError::Network(format!("地址解析失败：{e}")))?;

    unsafe {
        let (access_type, proxy_w) = match proxy {
            Some(p) => (WINHTTP_ACCESS_TYPE_NAMED_PROXY, wide_nul(p)),
            None => (WINHTTP_ACCESS_TYPE_NO_PROXY, Vec::new()),
        };
        let agent = wide_nul(&format!("QingTie/{}", env!("CARGO_PKG_VERSION")));
        let proxy_ptr = if proxy.is_some() {
            PCWSTR(proxy_w.as_ptr())
        } else {
            PCWSTR::null()
        };
        let session = HGuard(WinHttpOpen(
            PCWSTR(agent.as_ptr()),
            access_type,
            proxy_ptr,
            PCWSTR::null(),
            0,
        ));
        if session.0.is_null() {
            return Err(last_os_err("初始化 WinHTTP 失败"));
        }
        let _ = WinHttpSetTimeouts(
            session.0,
            connect_timeout_ms,
            connect_timeout_ms,
            receive_timeout_ms,
            receive_timeout_ms,
        );

        let host_w = wide_nul(&host);
        let conn = HGuard(WinHttpConnect(session.0, PCWSTR(host_w.as_ptr()), port, 0));
        if conn.0.is_null() {
            return Err(last_os_err(&format!("连接服务器 {host} 失败")));
        }

        let verb = wide_nul("GET");
        let path_w = wide_nul(&path_q);
        let mime = wide_nul(if headers.contains("application/octet-stream") {
            "application/octet-stream"
        } else {
            "application/vnd.github+json"
        });
        let accept_arr = [PCWSTR(mime.as_ptr()), PCWSTR::null()];
        let flags = if is_https {
            WINHTTP_FLAG_SECURE
        } else {
            WINHTTP_OPEN_REQUEST_FLAGS(0)
        };
        let req = HGuard(WinHttpOpenRequest(
            conn.0,
            PCWSTR(verb.as_ptr()),
            PCWSTR(path_w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            accept_arr.as_ptr(),
            flags,
        ));
        if req.0.is_null() {
            return Err(last_os_err("创建 HTTP 请求失败"));
        }

        // 只允许 HTTPS 或明文跟随到 HTTPS；禁止 HTTPS 降级跳转 HTTP
        let policy: u32 = WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP;
        let _ = WinHttpSetOption(
            Some(req.0),
            WINHTTP_OPTION_REDIRECT_POLICY,
            Some(&policy.to_ne_bytes()),
        );
        if is_https {
            let tls = WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2 | WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3;
            let _ = WinHttpSetOption(
                Some(req.0),
                WINHTTP_OPTION_SECURE_PROTOCOLS,
                Some(&tls.to_ne_bytes()),
            );
        }

        let hdr_w: Vec<u16> = headers.encode_utf16().collect();
        if WinHttpSendRequest(req.0, Some(&hdr_w), None, 0, 0, 0).is_err() {
            return Err(last_os_err("发送 HTTPS 请求失败（网络或代理不可用）"));
        }
        if WinHttpReceiveResponse(req.0, std::ptr::null_mut()).is_err() {
            return Err(last_os_err("接收服务器响应失败（网络或代理中断/超时）"));
        }

        let mut status: u32 = 0;
        let mut slen = std::mem::size_of::<u32>() as u32;
        let mut idx = 0u32;
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status as *mut u32 as *mut c_void),
            &mut slen,
            &mut idx,
        )
        .map_err(|_| last_os_err("读取 HTTP 状态码失败"))?;
        if status != 200 {
            return Err(HttpError::HttpStatus(status));
        }

        let mut content_len: u32 = 0;
        let mut clen = std::mem::size_of::<u32>() as u32;
        let mut cidx = 0u32;
        if WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_CONTENT_LENGTH | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut content_len as *mut u32 as *mut c_void),
            &mut clen,
            &mut cidx,
        )
        .is_ok()
            && content_len as u64 > max_bytes
        {
            return Err(HttpError::Network(format!("响应大小 {content_len} 字节超过上限")));
        }

        let start = Instant::now();
        let mut out: Vec<u8> = Vec::new();
        let mut buf = vec![0u8; 65536];
        loop {
            if start.elapsed() > Duration::from_millis(overall_timeout_ms) {
                return Err(HttpError::Network("下载超时（超过总时限）".into()));
            }
            let mut read: u32 = 0;
            if WinHttpReadData(
                req.0,
                buf.as_mut_ptr() as *mut c_void,
                buf.len() as u32,
                &mut read,
            )
            .is_err()
            {
                return Err(last_os_err("读取数据流失败"));
            }
            if read == 0 {
                break;
            }
            if out.len() as u64 + read as u64 > max_bytes {
                return Err(HttpError::Network("下载内容超过大小上限".into()));
            }
            out.extend_from_slice(&buf[..read as usize]);
        }
        Ok((status, out))
    }
}

fn api_headers(extra: &[(&str, &str)]) -> String {
    let mut s = format!(
        "User-Agent: QingTie/{}\r\nAccept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28\r\n",
        env!("CARGO_PKG_VERSION")
    );
    for (k, v) in extra {
        s.push_str(&format!("{k}: {v}\r\n"));
    }
    s
}

/// 请求 GitHub API JSON；若配置了代理且代理层连接失败，自动回退直连一次（应对 Owner 关闭代理软件的场景）。
pub fn github_api_get(url: &str, proxy: Option<&str>) -> Result<Vec<u8>, String> {
    let headers = api_headers(&[]);
    match do_http_get(url, &headers, proxy, 15000, 20000, 45000, 16 * 1024 * 1024) {
        Ok((_, body)) => Ok(body),
        Err(HttpError::HttpStatus(code)) => Err(format!("HTTP {code}（{}）", http_status_hint(code))),
        Err(HttpError::Network(m)) => {
            if proxy.is_some() {
                match do_http_get(url, &headers, None, 15000, 20000, 45000, 16 * 1024 * 1024) {
                    Ok((_, body)) => Ok(body),
                    Err(e2) => Err(format!(
                        "{}；直连回退也失败：{}",
                        m,
                        e2.into_message()
                    )),
                }
            } else {
                Err(m)
            }
        }
    }
}

/// 下载并校验 SHA-256 到目标路径 `dest`（通过同目录 `.part` 临时文件 + 重命名，绝不留下半包）。
/// 返回实际校验通过的 SHA-256 hex。
pub fn download_and_verify_to_file(
    candidate: &UpdateCandidate,
    dest: &Path,
    proxy: Option<&str>,
) -> Result<String, String> {
    if candidate.asset.size > MAX_ASSET_BYTES {
        return Err("资产大小超过 100 MB 上限，已拒绝下载".into());
    }
    let body = candidate.release.body.as_deref().unwrap_or("");
    let expected = expected_sha256_hex(&candidate.asset, body)
        .ok_or_else(|| "Release 未提供 SHA-256 校验值，已拒绝安装（安全优先）".to_string())?;

    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("无法创建更新目录：{e}"))?;
    }
    let part_path = dest.with_extension("exe.part");
    let _ = std::fs::remove_file(&part_path);

    let headers = format!(
        "User-Agent: QingTie/{}\r\nAccept: application/octet-stream\r\n",
        env!("CARGO_PKG_VERSION")
    );
    let api_url = candidate.asset.url.trim();
    let browser_url = candidate.asset.browser_download_url.trim();
    let mut urls: Vec<&str> = Vec::new();
    if !api_url.is_empty() {
        urls.push(api_url);
    }
    if !browser_url.is_empty() {
        urls.push(browser_url);
    }
    if urls.is_empty() {
        return Err("资产缺少下载地址".into());
    }

    let mut last_err = String::new();
    for u in urls {
        match fetch_url_to_file(u, &headers, proxy, &part_path) {
            Ok(()) => {
                let actual = sha256_file_hex(&part_path, MAX_ASSET_BYTES)
                    .map_err(|e| format!("计算下载文件 SHA-256 失败：{e}"))?
                    .ok_or_else(|| "下载文件大小超限".to_string())?;
                if actual == expected {
                    std::fs::rename(&part_path, dest)
                        .map_err(|e| format!("保存更新包失败：{e}"))?;
                    return Ok(actual);
                } else {
                    let _ = std::fs::remove_file(&part_path);
                    last_err = format!(
                        "SHA-256 校验不一致（期望 {}…，实际 {}…）",
                        &expected[..12],
                        &actual[..12]
                    );
                    // 哈希不一致说明内容不可信，不跨地址重试掩盖问题，直接报错
                    return Err(last_err);
                }
            }
            Err(e) => {
                let _ = std::fs::remove_file(&part_path);
                last_err = e;
            }
        }
    }
    Err(last_err)
}

fn fetch_url_to_file(
    url: &str,
    headers: &str,
    proxy: Option<&str>,
    part_path: &Path,
) -> Result<(), String> {
    match fetch_to_file_inner(url, headers, proxy, part_path) {
        Ok(()) => Ok(()),
        Err(HttpError::Network(m)) if proxy.is_some() => {
            // 代理关闭/代理连接失败时回退直连
            fetch_to_file_inner(url, headers, None, part_path).map_err(|e2| {
                format!("{m}；代理不可用回退直连也失败：{}", e2.into_message())
            })
        }
        Err(e) => Err(e.into_message()),
    }
}

fn fetch_to_file_inner(
    url: &str,
    headers: &str,
    proxy: Option<&str>,
    part_path: &Path,
) -> Result<(), HttpError> {
    // 与 do_http_get 相同的请求流程，但边下边写盘并做 SHA-256 流式哈希，内存占用恒定。
    let (is_https, host, port, path_q) =
        split_url(url).map_err(|e| HttpError::Network(format!("地址解析失败：{e}")))?;
    unsafe {
        let (access_type, proxy_w) = match proxy {
            Some(p) => (WINHTTP_ACCESS_TYPE_NAMED_PROXY, wide_nul(p)),
            None => (WINHTTP_ACCESS_TYPE_NO_PROXY, Vec::new()),
        };
        let agent = wide_nul(&format!("QingTie/{}", env!("CARGO_PKG_VERSION")));
        let proxy_ptr = if proxy.is_some() {
            PCWSTR(proxy_w.as_ptr())
        } else {
            PCWSTR::null()
        };
        let session = HGuard(WinHttpOpen(
            PCWSTR(agent.as_ptr()),
            access_type,
            proxy_ptr,
            PCWSTR::null(),
            0,
        ));
        if session.0.is_null() {
            return Err(last_os_err("初始化 WinHTTP 失败"));
        }
        let _ = WinHttpSetTimeouts(session.0, 15000, 15000, 30000, 30000);
        let host_w = wide_nul(&host);
        let conn = HGuard(WinHttpConnect(session.0, PCWSTR(host_w.as_ptr()), port, 0));
        if conn.0.is_null() {
            return Err(last_os_err(&format!("连接服务器 {host} 失败")));
        }
        let verb = wide_nul("GET");
        let path_w = wide_nul(&path_q);
        let mime = wide_nul("application/octet-stream");
        let accept_arr = [PCWSTR(mime.as_ptr()), PCWSTR::null()];
        let flags = if is_https {
            WINHTTP_FLAG_SECURE
        } else {
            WINHTTP_OPEN_REQUEST_FLAGS(0)
        };
        let req = HGuard(WinHttpOpenRequest(
            conn.0,
            PCWSTR(verb.as_ptr()),
            PCWSTR(path_w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            accept_arr.as_ptr(),
            flags,
        ));
        if req.0.is_null() {
            return Err(last_os_err("创建下载请求失败"));
        }
        let policy: u32 = WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP;
        let _ = WinHttpSetOption(
            Some(req.0),
            WINHTTP_OPTION_REDIRECT_POLICY,
            Some(&policy.to_ne_bytes()),
        );
        let tls = WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2 | WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3;
        if is_https {
            let _ = WinHttpSetOption(
                Some(req.0),
                WINHTTP_OPTION_SECURE_PROTOCOLS,
                Some(&tls.to_ne_bytes()),
            );
        }
        let hdr_w: Vec<u16> = headers.encode_utf16().collect();
        if WinHttpSendRequest(req.0, Some(&hdr_w), None, 0, 0, 0).is_err() {
            return Err(last_os_err("发送下载请求失败（网络或代理不可用）"));
        }
        if WinHttpReceiveResponse(req.0, std::ptr::null_mut()).is_err() {
            return Err(last_os_err("接收下载响应失败（代理或网络中断）"));
        }
        let mut status: u32 = 0;
        let mut slen = 4u32;
        let mut idx = 0u32;
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status as *mut u32 as *mut c_void),
            &mut slen,
            &mut idx,
        )
        .map_err(|_| last_os_err("读取下载状态码失败"))?;
        if status != 200 {
            return Err(HttpError::HttpStatus(status));
        }

            let mut f = std::fs::File::create(part_path)
            .map_err(|e| HttpError::Network(format!("无法写入临时下载文件：{e}")))?;
        let start = Instant::now();
        let mut total: u64 = 0;
        let mut buf = vec![0u8; 65536];
        loop {
            if start.elapsed() > Duration::from_secs(180) {
                return Err(HttpError::Network("下载超时（超过 180 秒）".into()));
            }
            let mut read: u32 = 0;
            if WinHttpReadData(
                req.0,
                buf.as_mut_ptr() as *mut c_void,
                buf.len() as u32,
                &mut read,
            )
            .is_err()
            {
                return Err(last_os_err("下载数据读取中断"));
            }
            if read == 0 {
                break;
            }
            total += read as u64;
            if total > MAX_ASSET_BYTES {
                return Err(HttpError::Network("下载文件超过 100 MB 大小上限".into()));
            }
            use std::io::Write;
            f.write_all(&buf[..read as usize])
                .map_err(|e| HttpError::Network(format!("写入下载文件失败：{e}")))?;
        }
        drop(f);
        Ok(())
    }
}

/// 对超长错误信息做折叠，避免设置页状态文本过长。
pub fn brief_error(msg: &str) -> String {
    let one_line = msg.replace(['\r', '\n'], " ");
    if one_line.chars().count() <= MAX_ERR_TEXT_LEN {
        one_line
    } else {
        let mut s: String = one_line.chars().take(MAX_ERR_TEXT_LEN - 1).collect();
        s.push('…');
        s
    }
}

// ---------------------------------------------------------------------------
// --apply-update 独立更新器逻辑（必须在单实例检测与热键注册之前执行并退出）
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdaterArgs {
    pub pid: u32,
    pub target: PathBuf,
    pub data_dir: PathBuf,
}

pub fn parse_updater_args(args: &[String]) -> Option<Result<UpdaterArgs, String>> {
    if !args.iter().any(|a| a == "--apply-update") {
        return None;
    }
    let mut pid: Option<u32> = None;
    let mut target: Option<PathBuf> = None;
    let mut data_dir: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--pid" => {
                if let Some(v) = args.get(i + 1).and_then(|s| s.parse::<u32>().ok()) {
                    pid = Some(v);
                    i += 2;
                    continue;
                }
                return Some(Err("--pid 参数缺失或不是有效数字".into()));
            }
            "--target" => match args.get(i + 1) {
                Some(p) if !p.trim().is_empty() => {
                    target = Some(PathBuf::from(p));
                    i += 2;
                    continue;
                }
                _ => return Some(Err("--target 参数缺失".into())),
            },
            "--data-dir" => match args.get(i + 1) {
                Some(p) if !p.trim().is_empty() => {
                    data_dir = Some(PathBuf::from(p));
                    i += 2;
                    continue;
                }
                _ => return Some(Err("--data-dir 参数缺失".into())),
            },
            _ => i += 1,
        }
    }
    let Some(pid) = pid.filter(|p| *p != 0) else {
        return Some(Err("缺少有效的 --pid".into()));
    };
    let Some(target) = target else {
        return Some(Err("缺少 --target".into()));
    };
    let data_dir = data_dir.unwrap_or_else(|| {
        target
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("data")
    });
    Some(Ok(UpdaterArgs { pid, target, data_dir }))
}

fn write_wide_pcwsz(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
}

fn copy_file_w(from: &Path, to: &Path) -> std::io::Result<()> {
    let from_w = write_wide_pcwsz(from);
    let to_w = write_wide_pcwsz(to);
    unsafe {
        CopyFileW(
            PCWSTR(from_w.as_ptr()),
            PCWSTR(to_w.as_ptr()),
            false, // 允许覆盖备份文件
        )
        .map_err(|e| std::io::Error::from_raw_os_error(e.code().0 & 0xFFFF))
    }
}

fn move_replace_w(from: &Path, to: &Path) -> std::io::Result<()> {
    let from_w = write_wide_pcwsz(from);
    let to_w = write_wide_pcwsz(to);
    unsafe {
        MoveFileExW(
            PCWSTR(from_w.as_ptr()),
            PCWSTR(to_w.as_ptr()),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
        .map_err(|e| std::io::Error::from_raw_os_error(e.code().0 & 0xFFFF))
    }
}

fn write_update_error(update_dir: &Path, msg: &str) {
    let _ = std::fs::create_dir_all(update_dir);
    let _ = std::fs::write(update_dir.join("last_update_error.txt"), msg);
}

/// 在目标目录内生成同卷临时替换文件（MoveFileExW 同卷原子重命名）。
fn staged_target_path(target: &Path, tag: &str) -> PathBuf {
    let parent = target.parent().unwrap_or_else(|| Path::new("."));
    parent.join(format!("qingtie-update-{}-{}.tmp.exe", std::process::id(), tag))
}

fn replace_target_atomic(new_src: &Path, target: &Path, tag: &str) -> std::io::Result<()> {
    let staged = staged_target_path(target, tag);
    let _ = std::fs::remove_file(&staged);
    if let Err(e) = copy_file_w(new_src, &staged) {
        let _ = std::fs::remove_file(&staged);
        return Err(e);
    }
    if let Err(e) = move_replace_w(&staged, target) {
        let _ = std::fs::remove_file(&staged);
        return Err(e);
    }
    Ok(())
}

fn spawn_target(target: &Path) -> Result<u32, String> {
    let mut cmd = std::process::Command::new(target);
    if let Some(dir) = target.parent() {
        cmd.current_dir(dir);
    }
    // 不带 --autostart：更新重启后必须在前台弹出主面板；同时去掉快照环境变量防止误继承
    cmd.env_remove("QINGTIE_SNAPSHOT_DIR")
        .env_remove("QINGTIE_SNAPSHOT_LEGACY_DIR")
        .env_remove("QINGTIE_SNAPSHOT_EMPTY_DIR");
    let child = cmd.spawn().map_err(|e| format!("启动新版本失败：{e}"))?;
    let pid = child.id();
    drop(child); // 不等待，让新进程独立驻留
    Ok(pid)
}

fn process_exited_within(pid: u32, timeout_ms: u32) -> bool {
    unsafe {
        match OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            Ok(h) => {
                let ev = WaitForSingleObject(h, timeout_ms);
                let _ = CloseHandle(h);
                ev == WAIT_OBJECT_0
            }
            Err(_) => true, // 进程已不存在
        }
    }
}

/// 执行更新器主流程，返回进程退出码。
pub fn run_updater(args: &UpdaterArgs) -> i32 {
    let update_dir = args.data_dir.join("update");
    let _ = std::fs::create_dir_all(&update_dir);

    // 防并发更新互斥体：若已有另一个 updater 在跑则直接退出
    unsafe {
        let mutex_name = wide_nul("Local\\QingTieApplyUpdateMutex");
        let mutex_handle = CreateMutexW(None, false, PCWSTR(mutex_name.as_ptr()));
        if let Ok(h) = mutex_handle {
            if GetLastError() == ERROR_ALREADY_EXISTS {
                let _ = CloseHandle(h);
                return 20;
            }
            // 句柄随本进程退出自动释放
        }
    }

    // 1. 等待旧进程退出（最多 30 秒），超时不覆盖运行中的文件
    if args.pid != std::process::id() {
        match unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, args.pid) } {
            Ok(h) => {
                let ev = unsafe { WaitForSingleObject(h, 30_000) };
                unsafe {
                    let _ = CloseHandle(h);
                }
                if ev == WAIT_TIMEOUT {
                    write_update_error(
                        &update_dir,
                        "等待旧进程退出超时（30 秒），已取消本次更新；备份与目标文件未改动。",
                    );
                    return 21;
                }
            }
            Err(_) => {} // OpenProcess 失败通常意味着旧进程已退出
        }
    }

    // 2. 备份旧 target 到 data/update/qingtie.prev.exe
    let backup_path = update_dir.join("qingtie.prev.exe");
    let _ = std::fs::remove_file(&backup_path);
    if let Err(e) = copy_file_w(&args.target, &backup_path) {
        write_update_error(
            &update_dir,
            &format!("备份旧程序到 {} 失败：{e}；已取消更新。", backup_path.display()),
        );
        return 22;
    }

    // 3. 将更新器自身（即下载并校验过的新 qingtie-new.exe）复制到 target 同卷暂存文件后原子覆盖
    let self_exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(e) => {
            write_update_error(&update_dir, &format!("获取更新器路径失败：{e}"));
            return 23;
        }
    };
    if let Err(e) = replace_target_atomic(&self_exe, &args.target, "apply") {
        write_update_error(
            &update_dir,
            &format!("替换目标程序 {} 失败：{e}；旧程序未损坏，备份在 {}。", args.target.display(), backup_path.display()),
        );
        return 24;
    }

    // 4. 启动新 target（不带 --autostart，前台显示）
    let new_pid = match spawn_target(&args.target) {
        Ok(p) => p,
        Err(e) => {
            // 启动失败：尝试用备份回滚并重启旧版
            let rollback_ok = replace_target_atomic(&backup_path, &args.target, "rollback").is_ok();
            let relaunch_ok = if rollback_ok { spawn_target(&args.target).is_ok() } else { false };
            write_update_error(
                &update_dir,
                &format!(
                    "{e}；{}。备份路径：{}",
                    if rollback_ok && relaunch_ok {
                        "已回滚到旧版本并重新启动"
                    } else {
                        "回滚或重启失败，请手动将备份复制回 qingtie.exe"
                    },
                    backup_path.display()
                ),
            );
            return 25;
        }
    };

    // 5. 新进程若在 1.5 秒内异常退出，回滚到备份并重新拉起旧版
    if process_exited_within(new_pid, 1500) {
        let rollback_ok = replace_target_atomic(&backup_path, &args.target, "rollback2").is_ok();
        let relaunch_ok = if rollback_ok { spawn_target(&args.target).is_ok() } else { false };
        write_update_error(
            &update_dir,
            &format!(
                "新版本启动后立即异常退出；{}。备份路径：{}",
                if rollback_ok && relaunch_ok {
                    "已自动回滚到旧版本并重启"
                } else {
                    "自动回滚未完全成功，请手动从备份恢复"
                },
                backup_path.display()
            ),
        );
        return 26;
    }

    let _ = std::fs::remove_file(update_dir.join("last_update_error.txt"));
    // 下载的 qingtie-new.exe 即当前运行中的 updater 本体，进程退出后由新启动的主程序延迟清理
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ver(s: &str) -> Version {
        Version::parse(s).unwrap()
    }

    #[test]
    fn semver_beta_and_release_ordering_follows_spec() {
        assert!(ver("0.12.0-beta.7") > ver("0.12.0-beta.6"));
        assert!(ver("0.12.0") > ver("0.12.0-beta.7"));
        assert!(ver("0.12.0-beta.10") > ver("0.12.0-beta.2"));
        // 完整 SemVer 11.4 优先级链
        let chain = [
            "1.0.0-alpha",
            "1.0.0-alpha.1",
            "1.0.0-alpha.beta",
            "1.0.0-beta",
            "1.0.0-beta.2",
            "1.0.0-beta.11",
            "1.0.0-rc.1",
            "1.0.0",
        ];
        for w in chain.windows(2) {
            assert!(ver(w[0]) < ver(w[1]), "{} should be < {}", w[0], w[1]);
        }
        assert!(ver("v0.11.1") < ver("0.12.0-beta.6"));
        assert!(ver("v0.12.0-beta.6") > ver("0.11.1"));
        assert!(Version::parse("v0.12.0-beta").is_some());
        assert!(Version::parse("not-a-version").is_none());
        assert!(Version::parse("0.12").is_none());
        assert_eq!(ver("v0.12.0-beta.7+build.5").pre, vec![PreId::Alpha("beta".into()), PreId::Num(7)]);
    }

    fn sample_asset(url_api: bool) -> GhAsset {
        GhAsset {
            name: "qingtie.exe".into(),
            url: if url_api { "https://api.github.com/assets/1".into() } else { String::new() },
            browser_download_url: "https://github.com/dy377794249-png/qingtie/releases/download/x/qingtie.exe".into(),
            size: 2954752,
            digest: None,
        }
    }

    fn rel(tag: &str, draft: bool, prerelease: bool, with_exe: bool) -> GhRelease {
        let mut a = sample_asset(true);
        a.name = if with_exe { "qingtie.exe".into() } else { "other.zip".into() };
        GhRelease {
            tag_name: tag.into(),
            draft,
            prerelease,
            body: None,
            assets: vec![a],
        }
    }

    #[test]
    fn select_update_never_downgrades_and_filters_draft_and_prerelease() {
        let cur = ver("0.12.0-beta.6");
        // Latest 仍是 v0.11.1：绝不降级到 0.11.1
        let only_old = vec![rel("v0.11.1", false, false, true)];
        assert!(select_update(&only_old, &cur, true).unwrap().is_none());

        let list = vec![
            rel("v0.11.1", false, false, true),
            rel("v0.12.0-beta.6", false, true, true), // 等于当前，跳过
            rel("v0.12.0-beta.7", false, true, true), // 可选 beta.7
            rel("v0.12.0-beta.8", true, true, true),  // draft 跳过
            rel("v0.13.0", false, false, false),      // 无 qingtie.exe 资产跳过
        ];
        let c = select_update(&list, &cur, true).unwrap().unwrap();
        assert_eq!(c.tag, "v0.12.0-beta.7");

        // 关闭预发布：跳过 beta.7，选正式版 0.12.0
        let list2 = vec![list[2].clone(), rel("v0.12.0", false, false, true)];
        let c2 = select_update(&list2, &cur, false).unwrap().unwrap();
        assert_eq!(c2.tag, "v0.12.0");

        // 关闭预发布且只有 beta：无更新
        assert!(select_update(&[list[2].clone()], &cur, false).unwrap().is_none());
    }

    #[test]
    fn sha256_digest_prefers_asset_then_body() {
        let mut a = sample_asset(true);
        a.digest = Some("sha256:A784C5421E07EFDE1E18474109705F843E8D06AE33DC70B71CC2CDD74A73012E".into());
        assert_eq!(
            expected_sha256_hex(&a, "SHA-256: deadbeef"),
            Some("a784c5421e07efde1e18474109705f843e8d06ae33dc70b71cc2cdd74a73012e".into())
        );

        a.digest = None;
        let body = "## 轻贴\n- 字节数：2954752\n- SHA-256：`a784c5421e07efde1e18474109705f843e8d06ae33dc70b71cc2cdd74a73012e`\n";
        assert_eq!(
            expected_sha256_hex(&a, body),
            Some("a784c5421e07efde1e18474109705f843e8d06ae33dc70b71cc2cdd74a73012e".into())
        );
        // 无 SHA-256 时返回 None -> 上层拒绝安装
        assert_eq!(expected_sha256_hex(&a, "没有哈希的说明"), None);
    }

    #[test]
    fn proxy_priority_and_winhttp_proxy_string_parsing() {
        // 配置优先于环境变量与系统代理
        let p = resolve_proxy_choice(
            "http://127.0.0.1:7168/",
            Some("http://127.0.0.1:7890"),
            None,
            Some("127.0.0.1:1080"),
            true,
        );
        assert_eq!(p.as_deref(), Some("127.0.0.1:7168"));

        // 无配置时走环境变量（大小写均识别）
        let p2 = resolve_proxy_choice("", None, Some("http://127.0.0.1:7890"), Some("10.0.0.1:80"), true);
        assert_eq!(p2.as_deref(), Some("127.0.0.1:7890"));

        // 无配置无环境变量时读系统代理（ProxyEnable=1 的 ProxyServer 分段格式）
        let p3 = resolve_proxy_choice("", None, None, Some("http=10.0.0.1:80;https=10.0.0.2:443"), true);
        assert_eq!(p3.as_deref(), Some("10.0.0.2:443"));

        // 系统代理未启用（ProxyEnable=0）则直连，即使残留 ProxyServer
        let p4 = resolve_proxy_choice("", None, None, Some("10.0.0.2:443"), false);
        assert_eq!(p4, None);
        assert_eq!(normalize_proxy_arg(""), None);
        assert_eq!(normalize_proxy_arg("   ").as_deref(), None);
    }

    #[test]
    fn url_split_handles_https_ports_and_paths() {
        assert_eq!(
            split_url("https://api.github.com/repos/a/b/releases?per_page=30").unwrap(),
            (true, "api.github.com".into(), 443, "/repos/a/b/releases?per_page=30".into())
        );
        assert_eq!(
            split_url("http://127.0.0.1:8080/").unwrap(),
            (false, "127.0.0.1".into(), 8080, "/".into())
        );
        assert!(split_url("ftp://example.com/x").is_err());
        assert!(split_url("https://user:pass@example.com/x").is_err());
    }

    #[test]
    fn updater_arg_parser_handles_chinese_paths_and_missing_args() {
        let args = vec![
            "qingtie-new.exe".to_string(),
            "--apply-update".to_string(),
            "--pid".to_string(),
            "12345".to_string(),
            "--target".to_string(),
            "E:\\工作区\\轻贴\\dist\\qingtie.exe".to_string(),
            "--data-dir".to_string(),
            "E:\\工作区\\轻贴\\dist\\data".to_string(),
        ];
        let parsed = parse_updater_args(&args).unwrap().unwrap();
        assert_eq!(parsed.pid, 12345);
        assert_eq!(parsed.target, PathBuf::from("E:\\工作区\\轻贴\\dist\\qingtie.exe"));
        assert_eq!(parsed.data_dir, PathBuf::from("E:\\工作区\\轻贴\\dist\\data"));

        assert!(parse_updater_args(&["qingtie.exe".into()]).is_none());
        assert!(parse_updater_args(&["qingtie.exe".into(), "--apply-update".into()]).is_some_and(|r| r.is_err()));
    }

    #[test]
    fn brief_error_truncates_and_flattens_newlines() {
        let long = "a".repeat(300) + "\n第二行";
        let b = brief_error(&long);
        assert!(b.chars().count() <= 120);
        assert!(!b.contains('\n'));
    }

    /// 真实网络集成测试（手动运行：cargo test real_network_download_and_verify -- --ignored --nocapture）
    /// 覆盖：releases 列表 -> 指定 tag -> qingtie.exe 资产 -> 下载 -> SHA-256 校验 -> 清理临时文件。
    /// 分别测试走代理与直连（无代理）两种路径。
    #[test]
    #[ignore]
    fn real_network_download_and_verify() {
        let tag = std::env::var("QINGTIE_TEST_TAG").unwrap_or_else(|_| "v0.12.0-beta.6".into());
        let base_tmp = std::env::temp_dir().join(format!("qt-net-it-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&base_tmp);

        for (mode, proxy_opt) in [
            ("走代理 http://127.0.0.1:7168", Some("127.0.0.1:7168".to_string())),
            ("直连（不使用代理）", None),
        ] {
            println!("\n=== 模式：{mode} ===");
            let list_bytes = github_api_get(&releases_api_url(), proxy_opt.as_deref())
                .expect("获取 releases 列表应成功");
            let releases = parse_releases_json(&list_bytes).expect("解析 releases JSON");
            println!("releases 列表返回 {} 条（含 draft 前由 API 过滤情况可见）", releases.len());
            let target_rel = releases
                .iter()
                .find(|r| r.tag_name == tag)
                .unwrap_or_else(|| panic!("未在列表中找到目标 tag {tag}"))
                .clone();
            let current = ver("0.0.1"); // 测试用低当前版本让目标版本可选
            let cand = select_update(&[target_rel], &current, true)
                .expect("select_update 不应报错")
                .expect("应选中目标 Release 的 qingtie.exe");
            assert_eq!(cand.tag, tag);
            let body_sha = expected_sha256_hex(&cand.asset, cand.release.body.as_deref().unwrap_or(""))
                .expect("资产 digest 或 body 必须提供 SHA-256");
            println!("选中资产 {} size={} 期望SHA={}", cand.asset.name, cand.asset.size, body_sha);

            let dest = base_tmp.join(if proxy_opt.is_some() { "proxy_qingtie.exe" } else { "direct_qingtie.exe" });
            let t0 = Instant::now();
            let actual_sha = download_and_verify_to_file(&cand, &dest, proxy_opt.as_deref())
                .expect("下载并校验 SHA-256 应成功");
            let size = std::fs::metadata(&dest).unwrap().len();
            println!(
                "下载完成：{} 字节，耗时 {:.2}s，实际 SHA-256={}",
                size,
                t0.elapsed().as_secs_f64(),
                actual_sha
            );
            assert_eq!(actual_sha, body_sha);
            if cand.asset.size > 0 {
                assert_eq!(size, cand.asset.size, "文件大小应与 API size 一致");
            }
            std::fs::remove_file(&dest).expect("删除临时下载文件");
            assert!(!dest.exists());
        }
        let _ = std::fs::remove_dir_all(&base_tmp);
        println!("\n真实网络测试全部通过，临时文件已清理。");
    }
}
