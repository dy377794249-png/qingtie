//! 自动规则：按来源应用打标签，识别链接与验证码（可自动置顶）

fn push_unique(tags: &mut Vec<String>, tag: &str) {
    if !tags.iter().any(|t| t == tag) {
        tags.push(tag.to_string());
    }
}

pub fn looks_like_url(s: &str) -> bool {
    let t = s.trim();
    !t.contains(char::is_whitespace)
        && (t.starts_with("https://") || t.starts_with("http://"))
        && t.len() > 8
}

/// 验证码：4–8 位字母数字且含数字（如 123456、A1B2C3），或短信里提到“验证码”
pub fn looks_like_code(text: &str) -> bool {
    let t = text.trim();
    if t.contains("验证码") && t.chars().count() <= 200 {
        return true;
    }
    let n = t.len();
    if n < 4 || n > 8 || !t.is_ascii() {
        return false;
    }
    t.bytes().all(|b| b.is_ascii_alphanumeric())
        && t.bytes().any(|b| b.is_ascii_digit())
        && !(t.bytes().all(|b| b.is_ascii_digit()) && n <= 3)
}

/// 源码/命令片段：含典型语言关键字且具备结构特征，ASCII 占比足够高
pub fn looks_like_source(text: &str) -> bool {
    let t = text.trim();
    if t.chars().count() < 12 {
        return false;
    }
    let ascii = t.bytes().filter(|b| b.is_ascii()).count();
    if ascii * 10 < t.len() * 6 {
        return false;
    }
    let lower = t.to_lowercase();
    const SIGS: &[&str] = &[
        "select ", "insert into", "update ", "delete from", "create table", "drop table",
        "function ", "def ", "class ", "import ", "#include", "public static", "fn main",
        "console.log", "printf(", "println!", "git commit", "cargo build", "npm install",
        "sudo ", "curl ", "grep ", "awk ", "sed ",
    ];
    let hits = SIGS.iter().filter(|s| lower.contains(*s)).count();
    if hits == 0 {
        return false;
    }
    (t.contains('{') && t.contains('}'))
        || t.contains(';')
        || (t.contains('(') && t.contains(')'))
        || t.lines().count() >= 2
}

fn app_tag(app: &str) -> Option<&'static str> {
    match app {
        "微信" | "企业微信" | "QQ" | "TIM" | "钉钉" | "飞书" => Some("聊天"),
        "VS Code" | "终端" | "命令提示符" | "PowerShell" => Some("代码"),
        "Word" | "WPS" | "记事本" => Some("文档"),
        "Excel" => Some("表格"),
        "Chrome" | "Edge" | "Firefox" => Some("网页"),
        "资源管理器" => Some("文件"),
        "Snipaste" => Some("截图"),
        _ => None,
    }
}

/// 返回 (标签列表, 是否自动置顶)
pub fn classify(app: &str, kind: &str, text: &str) -> (Vec<String>, bool) {
    let mut tags: Vec<String> = Vec::new();
    let mut auto_pin = false;
    if kind == "file" {
        return (tags, false);
    }
    if let Some(t) = app_tag(app) {
        push_unique(&mut tags, t);
    }
    if kind == "text" {
        if looks_like_url(text) {
            push_unique(&mut tags, "链接");
        }
        if looks_like_code(text) {
            push_unique(&mut tags, "验证码");
            auto_pin = true;
        }
        if looks_like_source(text) {
            push_unique(&mut tags, "代码");
        }
    }
    (tags, auto_pin)
}
