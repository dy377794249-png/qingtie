use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use pinyin::ToPinyin;
use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::Storage::FileSystem::FileTimeToLocalFileTime;
use windows::Win32::System::Time::FileTimeToSystemTime;

use crate::rules;
use crate::secure;
use crate::sensitive;

pub const DEFAULT_MAX_ITEMS: usize = 300;
pub const HISTORY_LIMITS: [usize; 4] = [100, 300, 500, 1000];
pub const BURN_OPTIONS: [u32; 4] = [0, 30, 60, 300];
pub const RETENTION_DAYS: [u32; 4] = [7, 30, 90, 0];
pub const MAX_MB_OPTIONS: [u32; 4] = [50, 100, 200, 0];
const MAX_TEXT_BYTES: usize = 200_000;

fn default_hotkey_mods() -> u32 {
    1 // MOD_ALT
}
fn default_hotkey_vk() -> u32 {
    b'V' as u32
}
fn default_history_limit() -> usize {
    DEFAULT_MAX_ITEMS
}
fn default_true() -> bool {
    true
}

/// 自定义自动规则（Issue #16）：文本内容包含关键词时追加标签，可选自动置顶。
/// 仅作用在文本条目上；多条同时命中时全部生效，标签去重，任意一条要求置顶即置顶。
pub const MAX_CUSTOM_RULES: usize = 20;
pub const MAX_RULE_KEYWORD_CHARS: usize = 64;
pub const MAX_RULE_TAG_CHARS: usize = 16;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct CustomRule {
    #[serde(default)]
    pub keyword: String,
    #[serde(default)]
    pub tag: String,
    /// 命中该规则时自动置顶
    #[serde(default)]
    pub auto_pin: bool,
    /// 停用的规则保留在配置中但不参与匹配
    #[serde(default = "default_true")]
    pub enabled: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Config {
    #[serde(default = "default_hotkey_mods")]
    pub hotkey_mods: u32,
    #[serde(default = "default_hotkey_vk")]
    pub hotkey_vk: u32,
    #[serde(default = "default_history_limit")]
    pub history_limit: usize,
    #[serde(default = "default_true")]
    pub clean_links: bool,
    #[serde(default = "default_true")]
    pub mask_sensitive: bool,
    #[serde(default)]
    pub burn_secs: u32,
    #[serde(default)]
    pub retention_days: u32,
    #[serde(default)]
    pub max_mb: u32,
    #[serde(default = "default_true")]
    pub auto_rules: bool,
    /// 自定义自动规则（按列表顺序匹配，全部命中生效；上限 MAX_CUSTOM_RULES 条）
    #[serde(default)]
    pub custom_rules: Vec<CustomRule>,
    /// 设置窗口记忆尺寸（逻辑像素）；0 表示使用默认尺寸
    #[serde(default)]
    pub settings_w: u32,
    #[serde(default)]
    pub settings_h: u32,
    /// 主面板记忆尺寸（逻辑像素）；0 表示默认宽 560 / 自动高度（最多 7 行）
    #[serde(default)]
    pub panel_w: u32,
    #[serde(default)]
    pub panel_h: u32,
    /// 扩展视图（默认更宽、按工作区高度尽量多显示行，目标 20 行）
    #[serde(default)]
    pub panel_ext: bool,
    /// 列表分栏：0 = 自动（按面板宽度 1/2/3 列），1 = 单栏竖排（默认），2 = 双栏竖排
    #[serde(default = "default_panel_cols")]
    pub panel_cols: u32,
    /// 卡片密度：0 = 舒适（默认），1 = 紧凑，2 = 单行清单
    #[serde(default)]
    pub panel_density: u32,
    /// 浮窗位置：0 屏幕居中（默认）/ 1 鼠标指针（仅浮窗形态生效；左右位置由 window_mode 承担）
    #[serde(default)]
    pub panel_pos: u32,
    /// 窗口形态：0 标准浮窗（默认）/ 1 左侧边栏 / 2 右侧边栏
    #[serde(default)]
    pub window_mode: u32,
    /// 侧边栏宽度（逻辑像素）；0 表示默认 360，范围 300–560
    #[serde(default)]
    pub sidebar_w: u32,
    /// UI 配置版本：0/缺省 = 旧版（保存了旧版面板/设置窗尺寸），3 = 已迁移到 v0.12.0-beta.5 新行高默认尺寸
    #[serde(default)]
    pub ui_revision: u32,
    /// 界面风格：0 = 0.12 苹果风（默认），1 = 0.11 Rust 极简；功能与数据完全一致，仅 UI 外观与交互不同
    #[serde(default)]
    pub ui_style: u32,
    /// 自动检查并安装新版本（默认开启；仅更新检查/下载访问 GitHub，剪贴板功能本身不联网）
    #[serde(default = "default_true")]
    pub auto_update: bool,
    /// 更新检查/下载专用代理（如 http://127.0.0.1:7168）；留空按环境变量 HTTPS_PROXY -> 系统代理 -> 直连
    #[serde(default)]
    pub update_proxy: String,
    /// 更新是否包含预发布版本（当前处于 beta 阶段默认 true；false 时只升级正式版）
    #[serde(default = "default_true")]
    pub update_include_prerelease: bool,
}

pub const UI_STYLE_APPLE: u32 = 0;
pub const UI_STYLE_LEGACY: u32 = 1;

fn default_panel_cols() -> u32 {
    1
}

impl Default for Config {
    fn default() -> Self {
        Config {
            hotkey_mods: default_hotkey_mods(),
            hotkey_vk: default_hotkey_vk(),
            history_limit: DEFAULT_MAX_ITEMS,
            clean_links: true,
            mask_sensitive: true,
            burn_secs: 0,
            retention_days: 0,
            max_mb: 0,
            auto_rules: true,
            custom_rules: Vec::new(),
            settings_w: 0,
            settings_h: 0,
            panel_w: 0,
            panel_h: 0,
            panel_ext: false,
            panel_cols: 1,
            panel_density: 0,
            panel_pos: 0,
            window_mode: 0,
            sidebar_w: 0,
            ui_revision: 3,
            ui_style: UI_STYLE_APPLE,
            auto_update: true,
            update_proxy: String::new(),
            update_include_prerelease: true,
        }
    }
}

impl Config {
    /// 是否使用 0.11 Rust 极简 UI
    pub fn is_legacy_ui(&self) -> bool {
        self.ui_style == UI_STYLE_LEGACY
    }

    pub fn load(dir: &Path) -> Self {
        let mut cfg: Config = fs::read_to_string(dir.join("config.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        if cfg.hotkey_mods == 0 || cfg.hotkey_vk == 0 {
            cfg.hotkey_mods = default_hotkey_mods();
            cfg.hotkey_vk = default_hotkey_vk();
        }
        if !HISTORY_LIMITS.contains(&cfg.history_limit) {
            cfg.history_limit = DEFAULT_MAX_ITEMS;
        }
        if !BURN_OPTIONS.contains(&cfg.burn_secs) {
            cfg.burn_secs = 0;
        }
        if !RETENTION_DAYS.contains(&cfg.retention_days) {
            cfg.retention_days = 0;
        }
        if !MAX_MB_OPTIONS.contains(&cfg.max_mb) {
            cfg.max_mb = 0;
        }
        // 记忆尺寸超出合理范围时退回默认，交给打开时的工作区约束重新计算
        if cfg.settings_w != 0 && !(420..=4000).contains(&cfg.settings_w) {
            cfg.settings_w = 0;
        }
        if cfg.settings_h != 0 && !(360..=4000).contains(&cfg.settings_h) {
            cfg.settings_h = 0;
        }
        if cfg.panel_w != 0 && !(420..=2000).contains(&cfg.panel_w) {
            cfg.panel_w = 0;
        }
        if cfg.panel_h != 0 && !(180..=4000).contains(&cfg.panel_h) {
            cfg.panel_h = 0;
        }
        if cfg.panel_cols > 2 {
            cfg.panel_cols = 1;
        }
        if cfg.panel_density > 2 {
            cfg.panel_density = 0;
        }
        // v0.10.1 起浮窗位置只保留 0 居中 / 1 鼠标；旧配置 2 左侧 / 3 右侧退回居中
        if cfg.panel_pos > 1 {
            cfg.panel_pos = 0;
        }
        if cfg.window_mode > 2 {
            cfg.window_mode = 0;
        }
        if cfg.sidebar_w != 0 && !(300..=560).contains(&cfg.sidebar_w) {
            cfg.sidebar_w = 0;
        }
        if cfg.ui_style > UI_STYLE_LEGACY {
            cfg.ui_style = UI_STYLE_APPLE;
        }
        // v0.12.0-beta.2 起对旧版记忆尺寸作废清零；beta.5 调整行高为 62px、外壳 padding 16 后，
        // 旧记忆高度（如 beta.4 的 610）会挤压行布局，故升级到 revision 3 再清零一次回到新默认尺寸；
        // 迁移后用户手动调整仍会正常写入并记住，不会再次重置。
        if cfg.ui_revision < 3 {
            cfg.settings_w = 0;
            cfg.settings_h = 0;
            cfg.panel_w = 0;
            cfg.panel_h = 0;
            cfg.ui_revision = 3;
            cfg.save(dir);
        }
        cfg
    }

    pub fn save(&self, dir: &Path) {
        let path = dir.join("config.json");
        let tmp = dir.join("config.json.tmp");
        if let Ok(json) = serde_json::to_string(self) {
            if fs::write(&tmp, json).is_ok() {
                let _ = fs::rename(&tmp, &path);
            }
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Entry {
    pub id: u64,
    /// "text" | "image" | "file"
    pub kind: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub image: String,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    #[serde(default)]
    pub bytes: u64,
    pub created_at: u64,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub pinned_at: u64,
    #[serde(default)]
    pub app: String,
    #[serde(default)]
    pub hash: u64,
    #[serde(default)]
    pub paths: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub sensitive: Vec<String>,
    #[serde(default)]
    pub burn_at: u64,
    #[serde(default)]
    pub truncated: bool,
    /// 富文本 HTML Format 原文（base64；空 = 无）
    #[serde(default)]
    pub rich_html: String,
    /// 富文本 Rich Text Format 原文（base64；空 = 无）
    #[serde(default)]
    pub rich_rtf: String,
    /// 该条默认按纯文本粘贴（false = 有富文本时按原格式粘贴）
    #[serde(default)]
    pub rich_plain: bool,
}

impl Entry {
    pub fn is_image(&self) -> bool {
        self.kind == "image"
    }

    pub fn is_file(&self) -> bool {
        self.kind == "file"
    }

    pub fn is_text(&self) -> bool {
        self.kind == "text"
    }

    pub fn has_rich(&self) -> bool {
        self.is_text() && (!self.rich_html.is_empty() || !self.rich_rtf.is_empty())
    }

    pub fn rich_html_bytes(&self) -> Option<Vec<u8>> {
        if self.rich_html.is_empty() {
            None
        } else {
            crate::rich::decode(&self.rich_html)
        }
    }

    pub fn rich_rtf_bytes(&self) -> Option<Vec<u8>> {
        if self.rich_rtf.is_empty() {
            None
        } else {
            crate::rich::decode(&self.rich_rtf)
        }
    }
}

#[derive(Default, Debug, Clone)]
pub struct AddOutcome {
    pub changed: bool,
    pub truncated: bool,
    pub sensitive: Vec<String>,
    pub auto_pinned: bool,
    pub cleaned: bool,
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub fn pinyin_initials(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        if let Some(py) = ch.to_pinyin() {
            out.push_str(py.first_letter());
        } else if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        }
        if out.len() >= 120 {
            break;
        }
    }
    out
}

pub fn truncate_text(mut s: String) -> String {
    if s.len() <= MAX_TEXT_BYTES {
        return s;
    }
    let mut cut = MAX_TEXT_BYTES;
    while cut > 0 && !s.is_char_boundary(cut) {
        cut -= 1;
    }
    s.truncate(cut);
    s
}

// ---------- 链接净化 ----------

fn tracking_key(k: &str) -> bool {
    let k = k.to_ascii_lowercase();
    k.starts_with("utm_")
        || matches!(
            k.as_str(),
            "spm"
                | "scm"
                | "gclid"
                | "fbclid"
                | "yclid"
                | "msclkid"
                | "igshid"
                | "mc_cid"
                | "mc_eid"
                | "ttclid"
                | "twclid"
                | "mkt_tok"
                | "_hsenc"
                | "_hsmi"
                | "vd_source"
                | "share_source"
                | "share_medium"
                | "share_plat"
                | "share_session_id"
                | "share_tag"
                | "share_from"
                | "from_spmid"
                | "spm_id_from"
        )
}

pub fn clean_url(url: &str) -> Option<String> {
    let (base, frag) = match url.find('#') {
        Some(i) => (&url[..i], &url[i..]),
        None => (url, ""),
    };
    let (path, query) = match base.find('?') {
        Some(i) => (&base[..i], &base[i + 1..]),
        None => return None,
    };
    let mut kept: Vec<&str> = Vec::new();
    let mut removed = false;
    for part in query.split('&') {
        if part.is_empty() {
            continue;
        }
        let key = part.split('=').next().unwrap_or("");
        if tracking_key(key) {
            removed = true;
        } else {
            kept.push(part);
        }
    }
    if !removed {
        return None;
    }
    let mut out = String::from(path);
    if !kept.is_empty() {
        out.push('?');
        out.push_str(&kept.join("&"));
    }
    out.push_str(frag);
    Some(out)
}

pub fn clean_links_in_text(text: &str) -> Option<String> {
    let mut changed = false;
    let mut out: Vec<String> = Vec::new();
    for line in text.split('\n') {
        let t = line.trim();
        if (t.starts_with("https://") || t.starts_with("http://"))
            && !t.chars().any(|c| c.is_whitespace())
        {
            if let Some(c) = clean_url(t) {
                out.push(c);
                changed = true;
                continue;
            }
        }
        out.push(line.to_string());
    }
    if changed {
        Some(out.join("\n"))
    } else {
        None
    }
}

// ---------- 搜索解析 ----------

#[derive(Default)]
struct ParsedQuery {
    apps: Vec<String>,
    kinds: Vec<String>,
    tags: Vec<String>,
    regexes: Vec<Regex>,
    terms: Vec<String>,
    sort_time: bool,
}

fn tokenize_query(q: &str) -> Vec<String> {
    let chars: Vec<char> = q.chars().collect();
    let n = chars.len();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < n {
        while i < n && chars[i].is_whitespace() {
            i += 1;
        }
        if i >= n {
            break;
        }
        if chars[i] == '/' {
            let mut j = i + 1;
            while j < n && (chars[j] != '/' || (j > i + 1 && chars[j - 1] == '\\')) {
                j += 1;
            }
            // `/.../` 内部允许空格；结束符须位于末尾或空白之前
            if j < n && (j + 1 == n || chars[j + 1].is_whitespace()) {
                out.push(chars[i..=j].iter().collect());
                i = j + 1;
                continue;
            }
        }
        let start = i;
        while i < n && !chars[i].is_whitespace() {
            i += 1;
        }
        out.push(chars[start..i].iter().collect());
    }
    out
}

fn parse_query(query: &str) -> ParsedQuery {
    let mut pq = ParsedQuery::default();
    for tok in tokenize_query(query) {
        let low = tok.to_lowercase();
        if let Some(rest) = low.strip_prefix('@') {
            if !rest.is_empty() {
                pq.apps.push(rest.to_string());
                continue;
            }
        }
        if let Some(rest) = low.strip_prefix("type:") {
            let k = match rest {
                "image" | "图片" | "图" => Some("image"),
                "text" | "文字" | "文本" => Some("text"),
                "file" | "文件" => Some("file"),
                _ => None,
            };
            if let Some(k) = k {
                pq.kinds.push(k.to_string());
                continue;
            }
        }
        if let Some(rest) = low.strip_prefix("tag:") {
            if !rest.is_empty() {
                pq.tags.push(rest.to_string());
                continue;
            }
        }
        if let Some(rest) = low.strip_prefix('#') {
            if !rest.is_empty() {
                pq.tags.push(rest.to_string());
                continue;
            }
        }
        if let Some(rest) = low.strip_prefix("sort:") {
            if rest == "time" {
                pq.sort_time = true;
            }
            continue;
        }
        if tok.starts_with('/') && tok.ends_with('/') && tok.chars().count() >= 2 {
            let inner = &tok[1..tok.len() - 1];
            if !inner.is_empty() {
                match RegexBuilder::new(inner)
                    .case_insensitive(true)
                    .multi_line(true)
                    .build()
                {
                    Ok(re) => {
                        pq.regexes.push(re);
                        continue;
                    }
                    Err(_) => {
                        pq.terms.push(inner.to_lowercase());
                        continue;
                    }
                }
            }
        }
        if !low.is_empty() {
            pq.terms.push(low);
        }
    }
    pq
}

pub struct Store {
    pub entries: Vec<Entry>,
    pub data_dir: PathBuf,
    pub max_items: usize,
    max_bytes: u64,
    retention_ms: u64,
    next_id: u64,
    initials_cache: HashMap<u64, String>,
}

fn entry_size(e: &Entry) -> u64 {
    if e.is_image() {
        e.bytes
    } else if e.is_file() {
        e.paths.iter().map(|p| p.len() as u64 + 1).sum()
    } else {
        // 富文本以 base64 存储，按解码后的大致字节数计入容量
        e.text.len() as u64
            + e.rich_html.len() as u64 * 3 / 4
            + e.rich_rtf.len() as u64 * 3 / 4
    }
}

impl Store {
    pub fn open(data_dir: PathBuf) -> Self {
        let _ = fs::create_dir_all(data_dir.join("images"));
        // Issue #15：history.json 默认以 DPAPI 密文落盘；旧版明文文件读取后仍兼容，
        // 随后的 configure() 保存会把明文迁移为密文。
        let mut entries: Vec<Entry> = fs::read(data_dir.join("history.json"))
            .ok()
            .and_then(|raw| secure::decode_history(&raw))
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        entries.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        let next_id = entries.iter().map(|e| e.id).max().unwrap_or(0).max(now_ms());
        let store = Store {
            entries,
            data_dir,
            max_items: DEFAULT_MAX_ITEMS,
            max_bytes: 0,
            retention_ms: 0,
            next_id,
            initials_cache: HashMap::new(),
        };
        store.cleanup_orphans();
        store
    }

    fn cleanup_orphans(&self) {
        let referenced: HashSet<&str> = self
            .entries
            .iter()
            .filter(|e| !e.image.is_empty())
            .map(|e| e.image.as_str())
            .collect();
        if let Ok(rd) = fs::read_dir(self.data_dir.join("images")) {
            for f in rd.flatten() {
                if let Some(name) = f.file_name().to_str() {
                    if !referenced.contains(name) {
                        let _ = fs::remove_file(f.path());
                    }
                }
            }
        }
    }

    pub fn configure(&mut self, cfg: &Config) {
        self.max_items = cfg.history_limit.max(10);
        self.max_bytes = cfg.max_mb as u64 * 1024 * 1024;
        self.retention_ms = cfg.retention_days as u64 * 86_400_000;
        self.prune();
        self.save();
    }

    fn alloc_id(&mut self) -> u64 {
        let t = now_ms();
        self.next_id = self.next_id.max(t).saturating_add(1);
        self.next_id
    }

    pub fn image_path(&self, entry: &Entry) -> PathBuf {
        self.data_dir.join("images").join(&entry.image)
    }

    fn save(&self) {
        let path = self.data_dir.join("history.json");
        let tmp = self.data_dir.join("history.json.tmp");
        if let Ok(json) = serde_json::to_vec(&self.entries) {
            // 只写密文；DPAPI 失败时保留旧文件，绝不回退成明文落盘
            if let Some(enc) = secure::encode_history(&json) {
                if fs::write(&tmp, enc).is_ok() {
                    let _ = fs::rename(&tmp, &path);
                }
            }
        }
    }

    fn forget(&mut self, gone: &Entry) {
        if !gone.image.is_empty() {
            let _ = fs::remove_file(self.data_dir.join("images").join(&gone.image));
        }
        self.initials_cache.remove(&gone.id);
    }

    fn insert_or_bump(&mut self, mut entry: Entry) -> bool {
        // 同一内容（文本内容、图片字节或文件列表）只保留最新一条
        let existing = self
            .entries
            .iter()
            .position(|e| e.kind == entry.kind && e.hash == entry.hash && entry.hash != 0);
        if let Some(idx) = existing {
            let old = self.entries.remove(idx);
            if entry.image.is_empty() {
                entry.image = old.image;
            } else if !old.image.is_empty() && old.image != entry.image {
                let _ = fs::remove_file(self.data_dir.join("images").join(&old.image));
            }
            if entry.text.is_empty() {
                entry.text = old.text;
            }
            if entry.paths.is_empty() {
                entry.paths = old.paths;
            }
            if entry.tags.is_empty() {
                entry.tags = old.tags;
            }
            if entry.sensitive.is_empty() {
                entry.sensitive = old.sensitive;
            }
            // 重复复制同一段纯文本时不丢掉旧富文本；新内容自带富文本则用新的
            if entry.rich_html.is_empty() && entry.rich_rtf.is_empty() {
                entry.rich_html = old.rich_html;
                entry.rich_rtf = old.rich_rtf;
                entry.rich_plain = old.rich_plain;
            }
            entry.id = old.id;
            // 保留原置顶状态；新规则要求置顶时可升级
            if !entry.pinned {
                entry.pinned = old.pinned;
                entry.pinned_at = old.pinned_at;
            }
            entry.created_at = now_ms();
            self.initials_cache.remove(&entry.id);
            self.entries.insert(0, entry);
        } else {
            self.entries.insert(0, entry);
        }
        self.prune();
        self.save();
        true
    }

    fn prune(&mut self) {
        let now = now_ms();
        if self.retention_ms > 0 {
            let mut i = self.entries.len();
            while i > 0 {
                i -= 1;
                if i >= self.entries.len() {
                    continue;
                }
                let drop = {
                    let e = &self.entries[i];
                    !e.pinned && now.saturating_sub(e.created_at) > self.retention_ms
                };
                if drop {
                    let gone = self.entries.remove(i);
                    self.forget(&gone);
                }
            }
        }
        let mut total: u64 = self.entries.iter().map(entry_size).sum();
        let mut i = self.entries.len();
        while i > 0 && (self.entries.len() > self.max_items || (self.max_bytes > 0 && total > self.max_bytes)) {
            i -= 1;
            if i >= self.entries.len() {
                continue;
            }
            if self.entries[i].pinned {
                continue;
            }
            let sz = entry_size(&self.entries[i]);
            let gone = self.entries.remove(i);
            total = total.saturating_sub(sz);
            self.forget(&gone);
        }
    }

    pub fn add_text(&mut self, raw: &str, app: &str, cfg: &Config) -> AddOutcome {
        self.add_text_with_rich(raw, None, None, app, cfg)
    }

    /// 写入文本条目，同时保留可选的 HTML Format / Rich Text Format 原始字节。
    /// 超过上限或纯文本被截断时只保存纯文本，避免富文本和截断后的正文不匹配。
    pub fn add_text_with_rich(
        &mut self,
        raw: &str,
        html: Option<&[u8]>,
        rtf: Option<&[u8]>,
        app: &str,
        cfg: &Config,
    ) -> AddOutcome {
        let mut out = AddOutcome::default();
        let mut text = raw.to_string();
        if cfg.clean_links {
            if let Some(c) = clean_links_in_text(&text) {
                text = c;
                out.cleaned = true;
            }
        }
        out.truncated = text.len() > MAX_TEXT_BYTES;
        let text = truncate_text(text);
        if text.trim().is_empty() {
            out.changed = false;
            return out;
        }
        let keep_rich = !out.truncated;
        let rich_html = if keep_rich {
            html.filter(|b| !b.is_empty() && b.len() <= crate::rich::MAX_RICH_BYTES)
                .map(crate::rich::encode)
                .unwrap_or_default()
        } else {
            String::new()
        };
        let rich_rtf = if keep_rich {
            rtf.filter(|b| !b.is_empty() && b.len() <= crate::rich::MAX_RICH_BYTES)
                .map(crate::rich::encode)
                .unwrap_or_default()
        } else {
            String::new()
        };
        let sensitive_labels = sensitive::detect(&text);
        let (mut tags, auto_pin) = if cfg.auto_rules {
            rules::classify(app, "text", &text, &cfg.custom_rules)
        } else {
            (Vec::new(), false)
        };
        if out.cleaned {
            tags.push("已净化".to_string());
        }
        let hash = fnv1a(text.as_bytes());
        let now = now_ms();
        let burn_at = if !sensitive_labels.is_empty() && cfg.burn_secs > 0 {
            now + cfg.burn_secs as u64 * 1000
        } else {
            0
        };
        out.sensitive = sensitive_labels.clone();
        out.auto_pinned = auto_pin;
        let entry = Entry {
            id: self.alloc_id(),
            kind: "text".into(),
            text,
            image: String::new(),
            width: 0,
            height: 0,
            bytes: 0,
            created_at: now,
            pinned: auto_pin,
            pinned_at: if auto_pin { now } else { 0 },
            app: app.to_string(),
            hash,
            paths: Vec::new(),
            tags,
            sensitive: sensitive_labels,
            burn_at,
            truncated: out.truncated,
            rich_html,
            rich_rtf,
            rich_plain: false,
        };
        out.changed = self.insert_or_bump(entry);
        out
    }

    /// 预览窗口编辑后写回：保留 id/来源/置顶，重算标签与敏感标记
    pub fn update_text(&mut self, id: u64, raw: &str, cfg: &Config) -> Option<Entry> {
        let text = truncate_text(raw.to_string());
        if text.trim().is_empty() {
            return None;
        }
        let pos = self.entries.iter().position(|e| e.id == id && e.is_text())?;
        let app = self.entries[pos].app.clone();
        let sensitive_labels = sensitive::detect(&text);
        let (tags, _auto_pin) = if cfg.auto_rules {
            rules::classify(&app, "text", &text, &cfg.custom_rules)
        } else {
            (Vec::new(), false)
        };
        let now = now_ms();
        let truncated = raw.len() > MAX_TEXT_BYTES;
        let hash = fnv1a(text.as_bytes());
        let text_changed = self.entries[pos].text != text;
        let entry = &mut self.entries[pos];
        entry.text = text;
        entry.hash = hash;
        entry.sensitive = sensitive_labels;
        entry.tags = tags;
        entry.truncated = truncated;
        // 预览里改过纯文本后，原富文本不再与正文一致，直接丢弃
        if text_changed {
            entry.rich_html.clear();
            entry.rich_rtf.clear();
            entry.rich_plain = false;
        }
        if !entry.sensitive.is_empty() && cfg.burn_secs > 0 && entry.burn_at == 0 {
            entry.burn_at = now + cfg.burn_secs as u64 * 1000;
        }
        let clone = entry.clone();
        self.initials_cache.remove(&id);
        self.save();
        Some(clone)
    }

    pub fn add_image(&mut self, dib: &[u8], width: u32, height: u32, app: &str) -> bool {
        if dib.len() < 40 || width == 0 || height == 0 {
            return false;
        }
        let hash = fnv1a(dib);
        if self.entries.iter().any(|e| e.kind == "image" && e.hash == hash) {
            let name = self
                .entries
                .iter()
                .find(|e| e.kind == "image" && e.hash == hash)
                .map(|e| e.image.clone())
                .unwrap_or_default();
            let entry = Entry {
                id: self.alloc_id(),
                kind: "image".into(),
                text: String::new(),
                image: name,
                width,
                height,
                bytes: dib.len() as u64,
                created_at: now_ms(),
                pinned: false,
                pinned_at: 0,
                app: app.to_string(),
                hash,
                paths: Vec::new(),
                tags: Vec::new(),
                sensitive: Vec::new(),
                burn_at: 0,
                truncated: false,
                rich_html: String::new(),
                rich_rtf: String::new(),
                rich_plain: false,
            };
            return self.insert_or_bump(entry);
        }
        let id = self.alloc_id();
        let name = format!("{id}.dib");
        let path = self.data_dir.join("images").join(&name);
        if fs::write(&path, dib).is_err() {
            return false;
        }
        let entry = Entry {
            id,
            kind: "image".into(),
            text: String::new(),
            image: name,
            width,
            height,
            bytes: dib.len() as u64,
            created_at: now_ms(),
            pinned: false,
            pinned_at: 0,
            app: app.to_string(),
            hash,
            paths: Vec::new(),
            tags: Vec::new(),
            sensitive: Vec::new(),
            burn_at: 0,
            truncated: false,
            rich_html: String::new(),
            rich_rtf: String::new(),
            rich_plain: false,
        };
        self.insert_or_bump(entry)
    }

    pub fn add_files(&mut self, raw_paths: &[String], app: &str) -> bool {
        let paths: Vec<String> = raw_paths
            .iter()
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty())
            .take(200)
            .collect();
        if paths.is_empty() {
            return false;
        }
        let joined = paths.join("\n");
        let hash = fnv1a(joined.as_bytes());
        let entry = Entry {
            id: self.alloc_id(),
            kind: "file".into(),
            text: String::new(),
            image: String::new(),
            width: 0,
            height: 0,
            bytes: 0,
            created_at: now_ms(),
            pinned: false,
            pinned_at: 0,
            app: app.to_string(),
            hash,
            paths,
            tags: Vec::new(),
            sensitive: Vec::new(),
            burn_at: 0,
            truncated: false,
            rich_html: String::new(),
            rich_rtf: String::new(),
            rich_plain: false,
        };
        self.insert_or_bump(entry)
    }

    pub fn add_image_png(&mut self, png: &[u8], width: u32, height: u32, app: &str) -> bool {
        if png.len() < 8 || width == 0 || height == 0 {
            return false;
        }
        let hash = fnv1a(png);
        let id = self.alloc_id();
        let name = format!("{id}.png");
        let path = self.data_dir.join("images").join(&name);
        if fs::write(&path, png).is_err() {
            return false;
        }
        let entry = Entry {
            id,
            kind: "image".into(),
            text: String::new(),
            image: name,
            width,
            height,
            bytes: png.len() as u64,
            created_at: now_ms(),
            pinned: false,
            pinned_at: 0,
            app: app.to_string(),
            hash,
            paths: Vec::new(),
            tags: Vec::new(),
            sensitive: Vec::new(),
            burn_at: 0,
            truncated: false,
            rich_html: String::new(),
            rich_rtf: String::new(),
            rich_plain: false,
        };
        self.insert_or_bump(entry)
    }

    pub fn toggle_pin(&mut self, id: u64) {
        if let Some(e) = self.entries.iter_mut().find(|e| e.id == id) {
            e.pinned = !e.pinned;
            e.pinned_at = if e.pinned { now_ms() } else { 0 };
            self.save();
        }
    }

    /// 切换某条文本的默认粘贴格式；没有富文本时返回 None
    pub fn toggle_rich_plain(&mut self, id: u64) -> Option<bool> {
        let e = self.entries.iter_mut().find(|e| e.id == id && e.is_text())?;
        if !e.has_rich() {
            return None;
        }
        e.rich_plain = !e.rich_plain;
        let plain = e.rich_plain;
        self.save();
        Some(plain)
    }

    /// 到期自动清除“阅后即焚”条目（敏感内容定时清除）
    pub fn expire_burned(&mut self) -> usize {
        let now = now_ms();
        let mut n = 0usize;
        let mut i = self.entries.len();
        while i > 0 {
            i -= 1;
            if i >= self.entries.len() {
                continue;
            }
            let due = {
                let e = &self.entries[i];
                e.burn_at > 0 && e.burn_at <= now
            };
            if due {
                let gone = self.entries.remove(i);
                self.forget(&gone);
                n += 1;
            }
        }
        if n > 0 {
            self.save();
        }
        n
    }

    /// 取出条目用于“删除后 5 秒撤销”，暂时保留图片文件
    pub fn take_out(&mut self, id: u64) -> Option<(Entry, usize)> {
        let pos = self.entries.iter().position(|e| e.id == id)?;
        let gone = self.entries.remove(pos);
        self.initials_cache.remove(&id);
        self.save();
        Some((gone, pos))
    }

    pub fn restore(&mut self, entry: Entry, index: usize) {
        if self.entries.iter().any(|e| e.id == entry.id) {
            return;
        }
        let idx = index.min(self.entries.len());
        self.initials_cache.remove(&entry.id);
        self.entries.insert(idx, entry);
        self.prune();
        self.save();
    }

    pub fn drop_file(&self, entry: &Entry) {
        if !entry.image.is_empty() {
            let _ = fs::remove_file(self.data_dir.join("images").join(&entry.image));
        }
    }

    pub fn clear_all(&mut self) {
        for e in &self.entries {
            self.drop_file(e);
        }
        self.entries.clear();
        self.initials_cache.clear();
        self.save();
        if let Ok(rd) = fs::read_dir(self.data_dir.join("images")) {
            for f in rd.flatten() {
                let _ = fs::remove_file(f.path());
            }
        }
    }

    fn initials_of(&mut self, idx: usize) -> &str {
        let entry = &self.entries[idx];
        let id = entry.id;
        if !self.initials_cache.contains_key(&id) {
            let mut text: String = entry.text.chars().take(80).collect();
            if entry.is_image() {
                text = "图片".to_string();
            } else if entry.is_file() {
                text = entry
                    .paths
                    .iter()
                    .take(8)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .chars()
                    .take(100)
                    .collect();
            }
            for t in &entry.tags {
                text.push(' ');
                text.push_str(t);
            }
            let init = pinyin_initials(&text);
            self.initials_cache.insert(id, init);
        }
        self.initials_cache.get(&id).map(|s| s.as_str()).unwrap_or("")
    }

    /// 置顶优先（按置顶时间倒序），其余按时间倒序；支持 @来源 type: tag:/# sort:time /正则/
    pub fn visible_indices(&mut self, query: &str) -> Vec<usize> {
        let pq = parse_query(query);
        let mut pinned: Vec<usize> = Vec::new();
        let mut normal: Vec<usize> = Vec::new();
        for idx in 0..self.entries.len() {
            let (kind, pinned_flag, pinned_at, created_at, app_l, text, paths_join) = {
                let e = &self.entries[idx];
                (
                    e.kind.clone(),
                    e.pinned,
                    e.pinned_at,
                    e.created_at,
                    e.app.to_lowercase(),
                    e.text.clone(),
                    e.paths.join("\n"),
                )
            };
            let text_l = text.to_lowercase();
            let paths_l = paths_join.to_lowercase();
            let tags_l: String = self.entries[idx]
                .tags
                .iter()
                .map(|t| t.to_lowercase())
                .collect::<Vec<_>>()
                .join(" ");
            if !pq.kinds.is_empty() && !pq.kinds.iter().all(|k| k == &kind) {
                continue;
            }
            if !pq.apps.is_empty() && !pq.apps.iter().all(|a| app_l.contains(a)) {
                continue;
            }
            if !pq.tags.is_empty() {
                let entry_tags: Vec<String> = self.entries[idx]
                    .tags
                    .iter()
                    .map(|t| t.to_lowercase())
                    .collect();
                if !pq
                    .tags
                    .iter()
                    .all(|t| entry_tags.iter().any(|et| et.contains(t)))
                {
                    continue;
                }
            }
            if !pq.regexes.is_empty() {
                let e = &self.entries[idx];
                let paths_join = e.paths.join("\n");
                let tags_join = e.tags.join(" ");
                if !pq.regexes.iter().all(|r| {
                    r.is_match(&e.text)
                        || r.is_match(&paths_join)
                        || r.is_match(&e.app)
                        || r.is_match(&tags_join)
                }) {
                    continue;
                }
            }
            if !pq.terms.is_empty() {
                let initials = self.initials_of(idx).to_lowercase();
                let alias = match kind.as_str() {
                    "image" => "图片 image 截图 图像",
                    "file" => "文件 file 文件夹",
                    _ => "",
                };
                let mut ok = true;
                for t in &pq.terms {
                    let hit = text_l.contains(t)
                        || paths_l.contains(t)
                        || app_l.contains(t)
                        || tags_l.contains(t)
                        || initials.contains(t)
                        || alias.contains(t.as_str());
                    if !hit {
                        ok = false;
                        break;
                    }
                }
                if !ok {
                    continue;
                }
            }
            let _ = pinned_at;
            let _ = created_at;
            if pinned_flag {
                pinned.push(idx);
            } else {
                normal.push(idx);
            }
        }
        pinned.sort_by(|&a, &b| self.entries[b].pinned_at.cmp(&self.entries[a].pinned_at));
        normal.sort_by(|&a, &b| self.entries[b].created_at.cmp(&self.entries[a].created_at));
        if pq.sort_time {
            let mut all = pinned;
            all.extend(normal);
            all.sort_by(|&a, &b| self.entries[b].created_at.cmp(&self.entries[a].created_at));
            all
        } else {
            pinned.extend(normal);
            pinned
        }
    }
}

fn local_time(ts_ms: u64) -> Option<SYSTEMTIME> {
    let ft_ticks = ts_ms.saturating_mul(10_000).saturating_add(116_444_736_000_000_000);
    let ft = FILETIME {
        dwLowDateTime: (ft_ticks & 0xFFFF_FFFF) as u32,
        dwHighDateTime: (ft_ticks >> 32) as u32,
    };
    let mut local = FILETIME::default();
    let mut st = SYSTEMTIME::default();
    unsafe {
        FileTimeToLocalFileTime(&ft, &mut local).ok()?;
        FileTimeToSystemTime(&local, &mut st).ok()?;
    }
    Some(st)
}

pub fn format_time(ts_ms: u64, now: u64) -> String {
    let delta = now.saturating_sub(ts_ms) / 1000;
    if delta < 60 {
        return "刚刚".into();
    }
    if delta < 3600 {
        return format!("{} 分钟前", delta / 60);
    }
    if delta < 86400 {
        return format!("{} 小时前", delta / 3600);
    }
    if delta < 86400 * 7 {
        return format!("{} 天前", delta / 86400);
    }
    match local_time(ts_ms) {
        Some(st) => {
            let now_st = local_time(now);
            if let Some(n) = now_st {
                if n.wYear == st.wYear {
                    format!("{}月{}日 {:02}:{:02}", st.wMonth, st.wDay, st.wHour, st.wMinute)
                } else {
                    format!("{}年{}月{}日", st.wYear, st.wMonth, st.wDay)
                }
            } else {
                "较早".into()
            }
        }
        None => "较早".into(),
    }
}

pub fn ensure_data_dir() -> PathBuf {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));
    let candidate = exe_dir.join("data");
    if fs::create_dir_all(candidate.join("images")).is_ok()
        && fs::write(candidate.join(".probe"), b"ok").is_ok()
    {
        let _ = fs::remove_file(candidate.join(".probe"));
        return candidate;
    }
    let fallback = std::env::var("LOCALAPPDATA")
        .map(|p| Path::new(&p).join("QingTie").join("data"))
        .unwrap_or_else(|_| PathBuf::from("data"));
    let _ = fs::create_dir_all(fallback.join("images"));
    fallback
}

#[cfg(test)]
mod config_migration_tests {
    use super::*;

    fn tmp_dir(tag: &str) -> PathBuf {
        let mut d = std::env::temp_dir();
        d.push(format!("qingtie_cfg_mig_{}_{}", tag, std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn old_config_sizes_reset_on_load() {
        let dir = tmp_dir("old");
        // 旧配置：无 ui_revision，且保存了旧版面板 / 设置窗尺寸
        let json = r#"{
            "settings_w": 660,
            "settings_h": 540,
            "panel_w": 560,
            "panel_h": 400
        }"#;
        fs::write(dir.join("config.json"), json).unwrap();

        let cfg = Config::load(&dir);
        assert_eq!(cfg.ui_revision, 3);
        assert_eq!(cfg.settings_w, 0);
        assert_eq!(cfg.settings_h, 0);
        assert_eq!(cfg.panel_w, 0);
        assert_eq!(cfg.panel_h, 0);

        // 迁移结果已落盘，再次读取版本号仍是 3、尺寸保持清零
        let saved: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(dir.join("config.json")).unwrap()).unwrap();
        assert_eq!(saved["ui_revision"], serde_json::json!(3));
        let again = Config::load(&dir);
        assert_eq!(again.settings_w, 0);
        assert_eq!(again.panel_w, 0);
    }

    #[test]
    fn saved_size_kept_after_revision_two() {
        let dir = tmp_dir("keep");
        // 已是 revision 3 的配置：手动尺寸应被保留，二次加载不被重置
        let json = r#"{
            "ui_revision": 3,
            "settings_w": 800,
            "settings_h": 600,
            "panel_w": 620,
            "panel_h": 480
        }"#;
        fs::write(dir.join("config.json"), json).unwrap();

        let mut cfg = Config::load(&dir);
        assert_eq!(cfg.settings_w, 800);
        assert_eq!(cfg.panel_w, 620);

        // 模拟用户再次手动调整后保存
        cfg.settings_w = 820;
        cfg.save(&dir);
        let again = Config::load(&dir);
        assert_eq!(again.settings_w, 820);
        assert_eq!(again.settings_h, 600);
        assert_eq!(again.panel_w, 620);
        assert_eq!(again.panel_h, 480);
        assert_eq!(again.ui_revision, 3);
    }

    #[test]
    fn auto_update_defaults_and_backwards_compat() {
        let dir = tmp_dir("autoupdate");
        // 旧配置（无新字段）：auto_update=true、update_proxy 空、include_prerelease=true，且原有 hotkey 等不丢
        fs::write(
            dir.join("config.json"),
            r#"{"hotkey_vk":81,"ui_revision":3,"ui_style":0}"#,
        )
        .unwrap();
        let mut cfg = Config::load(&dir);
        assert!(cfg.auto_update);
        assert!(cfg.update_proxy.is_empty());
        assert!(cfg.update_include_prerelease);
        assert_eq!(cfg.hotkey_vk, 81);

        cfg.auto_update = false;
        cfg.update_proxy = "http://127.0.0.1:7168".into();
        cfg.update_include_prerelease = false;
        cfg.save(&dir);
        let again = Config::load(&dir);
        assert!(!again.auto_update);
        assert_eq!(again.update_proxy, "http://127.0.0.1:7168");
        assert!(!again.update_include_prerelease);
        assert_eq!(again.hotkey_vk, 81);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn ui_style_defaults_to_apple_and_persists_legacy() {
        let dir = tmp_dir("style");
        // 旧版配置没有 ui_style 字段：默认保持 0.12 苹果风
        let cfg = Config::load(&dir);
        assert_eq!(cfg.ui_style, UI_STYLE_APPLE);
        assert!(!cfg.is_legacy_ui());

        let mut cfg = Config::load(&dir);
        cfg.ui_style = UI_STYLE_LEGACY;
        cfg.save(&dir);
        let again = Config::load(&dir);
        assert_eq!(again.ui_style, UI_STYLE_LEGACY);
        assert!(again.is_legacy_ui());

        // 非法值安全回退苹果风
        fs::write(dir.join("config.json"), r#"{"ui_style":9}"#).unwrap();
        assert_eq!(Config::load(&dir).ui_style, UI_STYLE_APPLE);
    }
}
