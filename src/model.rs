use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use pinyin::ToPinyin;
use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::Storage::FileSystem::FileTimeToLocalFileTime;
use windows::Win32::System::Time::FileTimeToSystemTime;

pub const DEFAULT_MAX_ITEMS: usize = 300;
pub const HISTORY_LIMITS: [usize; 4] = [100, 300, 500, 1000];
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

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Config {
    #[serde(default = "default_hotkey_mods")]
    pub hotkey_mods: u32,
    #[serde(default = "default_hotkey_vk")]
    pub hotkey_vk: u32,
    #[serde(default = "default_history_limit")]
    pub history_limit: usize,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            hotkey_mods: default_hotkey_mods(),
            hotkey_vk: default_hotkey_vk(),
            history_limit: DEFAULT_MAX_ITEMS,
        }
    }
}

impl Config {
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
    /// "text" | "image"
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
}

impl Entry {
    pub fn is_image(&self) -> bool {
        self.kind == "image"
    }

    pub fn is_file(&self) -> bool {
        self.kind == "file"
    }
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

pub struct Store {
    pub entries: Vec<Entry>,
    pub data_dir: PathBuf,
    pub max_items: usize,
    next_id: u64,
    initials_cache: HashMap<u64, String>,
}

impl Store {
    pub fn open(data_dir: PathBuf) -> Self {
        let _ = fs::create_dir_all(data_dir.join("images"));
        let mut entries: Vec<Entry> = fs::read_to_string(data_dir.join("history.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        entries.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        let next_id = entries.iter().map(|e| e.id).max().unwrap_or(0).max(now_ms());
        let store = Store {
            entries,
            data_dir,
            max_items: DEFAULT_MAX_ITEMS,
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

    pub fn set_max_items(&mut self, n: usize) {
        self.max_items = n.max(10);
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
        if let Ok(json) = serde_json::to_string(&self.entries) {
            if fs::write(&tmp, json).is_ok() {
                let _ = fs::rename(&tmp, &path);
            }
        }
    }

    fn insert_or_bump(&mut self, mut entry: Entry) -> bool {
        // 同一内容（文本内容或图片字节）只保留最新一条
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
            entry.id = old.id;
            entry.pinned = old.pinned;
            entry.pinned_at = old.pinned_at;
            entry.created_at = now_ms();
            // 保留原来较早的创建时间用于排序：更新时间放最前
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
        if self.entries.len() <= self.max_items {
            return;
        }
        let mut excess = self.entries.len() - self.max_items;
        let mut i = self.entries.len();
        while i > 0 && excess > 0 {
            i -= 1;
            if self.entries[i].pinned {
                continue;
            }
            let gone = self.entries.remove(i);
            if !gone.image.is_empty() {
                let _ = fs::remove_file(self.data_dir.join("images").join(&gone.image));
            }
            self.initials_cache.remove(&gone.id);
            excess -= 1;
        }
    }

    pub fn add_text(&mut self, raw: &str, app: &str) -> bool {
        let text = truncate_text(raw.to_string());
        if text.trim().is_empty() {
            return false;
        }
        let hash = fnv1a(text.as_bytes());
        let entry = Entry {
            id: self.alloc_id(),
            kind: "text".into(),
            text,
            image: String::new(),
            width: 0,
            height: 0,
            bytes: 0,
            created_at: now_ms(),
            pinned: false,
            pinned_at: 0,
            app: app.to_string(),
            hash,
            paths: Vec::new(),
        };
        self.insert_or_bump(entry)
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
            let init = pinyin_initials(&text);
            self.initials_cache.insert(id, init);
        }
        self.initials_cache.get(&id).map(|s| s.as_str()).unwrap_or("")
    }

    /// 置顶优先（按置顶时间倒序），其余按时间倒序；query 为空返回全部
    pub fn visible_indices(&mut self, query: &str) -> Vec<usize> {
        let q = query.trim().to_lowercase();
        let mut pinned: Vec<usize> = Vec::new();
        let mut normal: Vec<usize> = Vec::new();
        for idx in 0..self.entries.len() {
            let (kind, pinned_flag, pinned_at, created_at, app, text, paths_lower) = {
                let e = &self.entries[idx];
                (
                    e.kind.clone(),
                    e.pinned,
                    e.pinned_at,
                    e.created_at,
                    e.app.to_lowercase(),
                    e.text.to_lowercase(),
                    e.paths.join(" ").to_lowercase(),
                )
            };
            let matches = if q.is_empty() {
                true
            } else if kind == "image" {
                "图片 image 截图 图像".contains(&q)
                    || app.contains(&q)
                    || self.initials_of(idx).to_lowercase().contains(&q)
            } else if kind == "file" {
                paths_lower.contains(&q)
                    || app.contains(&q)
                    || self.initials_of(idx).contains(&q)
                    || "文件 file 文件夹".contains(&q)
            } else {
                text.contains(&q)
                    || app.contains(&q)
                    || self.initials_of(idx).contains(&q)
            };
            if !matches {
                continue;
            }
            if pinned_flag {
                pinned.push(idx);
            } else {
                normal.push(idx);
            }
            let _ = (pinned_at, created_at);
        }
        pinned.sort_by(|&a, &b| self.entries[b].pinned_at.cmp(&self.entries[a].pinned_at));
        // entries 本身按最新在前维护；保险起见按 created_at 排一次
        normal.sort_by(|&a, &b| self.entries[b].created_at.cmp(&self.entries[a].created_at));
        pinned.extend(normal);
        pinned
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
