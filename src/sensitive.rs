//! 敏感信息识别与列表遮罩：手机号、身份证、银行卡、密钥、密码

use regex::Regex;
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Api,
    Password,
    Id,
    Bank,
    Phone,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Api => "密钥",
            Kind::Password => "密码",
            Kind::Id => "身份证",
            Kind::Bank => "银行卡",
            Kind::Phone => "手机号",
        }
    }
    fn priority(self) -> u8 {
        match self {
            Kind::Api => 0,
            Kind::Password => 1,
            Kind::Id => 2,
            Kind::Bank => 3,
            Kind::Phone => 4,
        }
    }
}

#[derive(Clone, Debug)]
struct Span {
    start: usize,
    end: usize,
    kind: Kind,
}

fn re_api() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(
            r"(?i)(?:sk-[a-z0-9_\-]{16,}|sk-ant-[a-z0-9_\-]{20,}|ghp_[a-z0-9]{20,}|github_pat_[a-z0-9_]{20,}|akia[0-9a-z]{16}|xox[abprs]-[a-z0-9\-]{10,}|aiza[0-9a-z_\-]{20,}|(?:api[_\-]?key|access[_\-]?token|secret[_\-]?key|token)\s*[:=：]\s*[a-z0-9_\-]{12,})",
        )
        .unwrap()
    })
}

fn re_password() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?i)(?:password|passwd|pwd|密码|口令)\s*[:：=]\s*\S+").unwrap())
}

fn re_id() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"[1-9][0-9]{5}(?:19|20)[0-9]{2}(?:0[1-9]|1[0-2])(?:0[1-9]|[12][0-9]|3[01])[0-9]{3}[0-9Xx]")
            .unwrap()
    })
}

fn re_bank() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[0-9][0-9 \-]{14,24}[0-9]").unwrap())
}

fn re_phone() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"1[3-9][0-9]{9}").unwrap())
}

fn boundary_ok(text: &str, start: usize, end: usize, allow_hyphen_space: bool) -> bool {
    let bytes = text.as_bytes();
    let prev = if start > 0 { Some(bytes[start - 1]) } else { None };
    let next = if end < bytes.len() { Some(bytes[end]) } else { None };
    let bad = |b: u8| -> bool {
        if b.is_ascii_alphanumeric() {
            return true;
        }
        if allow_hyphen_space && (b == b'-' || b == b' ') {
            return true;
        }
        false
    };
    // 允许中文（UTF-8 字节 >= 0x80）紧邻
    !prev.map(|b| bad(b)).unwrap_or(false) && !next.map(|b| bad(b)).unwrap_or(false)
}

fn id18_valid(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 18 {
        return false;
    }
    let weights = [7u32, 9, 10, 5, 8, 4, 2, 1, 6, 3, 7, 9, 10, 5, 8, 4, 2];
    let map = b"10X98765432";
    let mut sum = 0u32;
    for i in 0..17 {
        let d = (b[i] as char).to_digit(10);
        let Some(d) = d else {
            return false;
        };
        sum += d * weights[i];
    }
    let expect = map[(sum % 11) as usize] as char;
    let last = (b[17] as char).to_ascii_uppercase();
    last == expect
}

fn luhn_ok(digits: &str) -> bool {
    let b = digits.as_bytes();
    if b.len() < 16 || b.len() > 19 {
        return false;
    }
    let mut sum = 0u32;
    let mut alt = false;
    for &c in b.iter().rev() {
        if !c.is_ascii_digit() {
            return false;
        }
        let mut d = (c - b'0') as u32;
        if alt {
            d *= 2;
            if d > 9 {
                d -= 9;
            }
        }
        sum += d;
        alt = !alt;
    }
    sum % 10 == 0
}

fn find_spans(text: &str) -> Vec<Span> {
    if text.is_empty() {
        return Vec::new();
    }
    let mut cands: Vec<Span> = Vec::new();
    for m in re_api().find_iter(text) {
        if boundary_ok(text, m.start(), m.end(), false) {
            cands.push(Span {
                start: m.start(),
                end: m.end(),
                kind: Kind::Api,
            });
        }
    }
    for m in re_password().find_iter(text) {
        cands.push(Span {
            start: m.start(),
            end: m.end(),
            kind: Kind::Password,
        });
    }
    for m in re_id().find_iter(text) {
        if boundary_ok(text, m.start(), m.end(), false) && id18_valid(m.as_str()) {
            cands.push(Span {
                start: m.start(),
                end: m.end(),
                kind: Kind::Id,
            });
        }
    }
    for m in re_bank().find_iter(text) {
        let s = m.as_str();
        if !boundary_ok(text, m.start(), m.end(), false) {
            continue;
        }
        let digits: String = s.chars().filter(|c| c.is_ascii_digit()).collect();
        // 仅允许数字、空格、连字符的卡号格式
        if !s.chars().all(|c| c.is_ascii_digit() || c == ' ' || c == '-') {
            continue;
        }
        if let Some(first_sep) = s.find([' ', '-']) {
            let _ = first_sep;
            if s.chars().filter(|c| c.is_ascii_digit()).count()
                != digits.chars().count()
            {
                continue;
            }
        }
        if luhn_ok(&digits) {
            cands.push(Span {
                start: m.start(),
                end: m.end(),
                kind: Kind::Bank,
            });
        }
    }
    for m in re_phone().find_iter(text) {
        if boundary_ok(text, m.start(), m.end(), false) {
            cands.push(Span {
                start: m.start(),
                end: m.end(),
                kind: Kind::Phone,
            });
        }
    }
    cands.sort_by(|a, b| a.kind.priority().cmp(&b.kind.priority()).then(a.start.cmp(&b.start)));
    let mut selected: Vec<Span> = Vec::new();
    for c in cands {
        if selected.iter().any(|s| c.start < s.end && s.start < c.end) {
            continue;
        }
        selected.push(c);
    }
    selected.sort_by_key(|s| s.start);
    selected
}

/// 返回命中的敏感类型标签（去重、按优先级）
pub fn detect(text: &str) -> Vec<String> {
    let mut labels: Vec<String> = Vec::new();
    let mut kinds: Vec<u8> = Vec::new();
    let spans = find_spans(text);
    let mut sorted = spans.clone();
    sorted.sort_by_key(|s| s.kind.priority());
    for s in sorted {
        let p = s.kind.priority();
        if kinds.contains(&p) {
            continue;
        }
        kinds.push(p);
        labels.push(s.kind.label().to_string());
    }
    labels
}

fn star_middle(s: &str, keep_head: usize, keep_tail: usize, min_stars: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    let n = chars.len();
    if n <= keep_head + keep_tail {
        return "*".repeat(n.max(min_stars));
    }
    let mid = n - keep_head - keep_tail;
    let mut out = String::new();
    out.extend(chars[..keep_head].iter());
    out.push_str(&"*".repeat(mid.max(min_stars)));
    out.extend(chars[n - keep_tail..].iter());
    out
}

fn mask_api(s: &str) -> String {
    // 键值形式：保留键名与分隔符，只遮住值
    if let Some(pos) = s.find([':', '：', '=']) {
        let sep_chars = s[pos..].chars().next().unwrap();
        let sep_len = sep_chars.len_utf8();
        let head_end = pos + sep_len;
        let value_start = s[head_end..]
            .char_indices()
            .find(|(_, c)| !c.is_whitespace() && *c != '：')
            .map(|(i, _)| head_end + i)
            .unwrap_or(s.len());
        if value_start < s.len() {
            let value = &s[value_start..];
            if value.starts_with("sk-") || value.starts_with("ghp_") || value.starts_with("github_pat_") {
                return format!("{}{}", &s[..value_start], star_middle(value, 4, 2, 4));
            }
            return format!("{}{}", &s[..value_start], "******");
        }
        return "******".to_string();
    }
    // 纯令牌：sk-xxxx / ghp_xxxx / AKIAxxxx 等保留前缀
    let prefix_len = if s.starts_with("sk-ant-") {
        7
    } else if s.starts_with("sk-") {
        3
    } else if s.starts_with("ghp_") {
        4
    } else if s.starts_with("github_pat_") {
        11
    } else if s.starts_with("AKIA") {
        4
    } else if s.starts_with("xox") {
        5
    } else if s.starts_with("AIza") {
        4
    } else {
        3
    };
    star_middle(s, prefix_len.min(s.chars().count()), 2, 4)
}

fn mask_password(s: &str) -> String {
    if let Some(pos) = s.find([':', '：', '=']) {
        let sep_chars = s[pos..].chars().next().unwrap();
        let head_end = pos + sep_chars.len_utf8();
        let rest = &s[head_end..];
        let ws = rest.char_indices().find(|(_, c)| !c.is_whitespace()).map(|(i, _)| i).unwrap_or(rest.len());
        return format!("{}{}******", &s[..head_end], &rest[..ws]);
    }
    "******".to_string()
}

fn mask_span(s: &str, kind: Kind) -> String {
    match kind {
        Kind::Phone => star_middle(s, 3, 4, 4),
        Kind::Id => star_middle(s, 6, 4, 8),
        Kind::Bank => {
            let chars: Vec<char> = s.chars().collect();
            let mut out = String::new();
            let n = chars.len();
            for (i, c) in chars.iter().enumerate() {
                if i < 4 || i >= n.saturating_sub(4) || !c.is_ascii_digit() {
                    out.push(*c);
                } else {
                    out.push('*');
                }
            }
            out
        }
        Kind::Api => mask_api(s),
        Kind::Password => mask_password(s),
    }
}

/// 将文本中的敏感片段替换为带掩码的形式
pub fn mask_text(text: &str) -> String {
    let spans = find_spans(text);
    if spans.is_empty() {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut last = 0usize;
    for sp in spans {
        if sp.start < last || sp.end > text.len() {
            continue;
        }
        out.push_str(&text[last..sp.start]);
        out.push_str(&mask_span(&text[sp.start..sp.end], sp.kind));
        last = sp.end;
    }
    out.push_str(&text[last..]);
    out
}
