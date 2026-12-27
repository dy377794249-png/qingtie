//! 自动规则：按来源应用打标签，识别链接与验证码（可自动置顶），并应用用户自定义规则

use crate::model::CustomRule;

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
/// 内置规则先应用，自定义规则按配置顺序追加；多条命中全部生效，标签去重，
/// 任意一条要求置顶即置顶（Issue #16：只支持关键词匹配、打标签、自动置顶）。
pub fn classify(app: &str, kind: &str, text: &str, custom: &[CustomRule]) -> (Vec<String>, bool) {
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
        let lower = text.to_lowercase();
        for r in custom {
            if !r.enabled {
                continue;
            }
            let kw = r.keyword.trim();
            let tag = r.tag.trim();
            if kw.is_empty() || tag.is_empty() {
                continue;
            }
            if lower.contains(&kw.to_lowercase()) {
                push_unique(&mut tags, tag);
                if r.auto_pin {
                    auto_pin = true;
                }
            }
        }
    }
    (tags, auto_pin)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(keyword: &str, tag: &str, auto_pin: bool, enabled: bool) -> CustomRule {
        CustomRule {
            keyword: keyword.into(),
            tag: tag.into(),
            auto_pin,
            enabled,
        }
    }

    #[test]
    fn builtin_rules_still_work() {
        let (tags, pin) = classify("微信", "text", "今晚八点见", &[]);
        assert_eq!(tags, vec!["聊天"]);
        assert!(!pin);
        let (tags, pin) = classify("记事本", "text", "您的验证码是 839201", &[]);
        assert!(tags.iter().any(|t| t == "验证码"));
        assert!(pin);
        let (tags, _) = classify("微信", "text", "SELECT id FROM users;", &[]);
        assert!(tags.contains(&"代码".to_string()));
    }

    #[test]
    fn custom_keyword_is_case_insensitive_and_trims() {
        let rules = [rule("  invoice ", " 发票 ", true, true)];
        let (tags, pin) = classify("微信", "text", "请查收 INVOICE-2026-001", &rules);
        assert_eq!(tags, vec!["聊天", "发票"]);
        assert!(pin);
    }

    #[test]
    fn disabled_or_empty_rules_skipped() {
        let rules = [
            rule("订单", "订单", true, false),
            rule("   ", "空", true, true),
            rule("合同", "  ", true, true),
        ];
        let (tags, pin) = classify("微信", "text", "订单与合同", &rules);
        assert_eq!(tags, vec!["聊天"]);
        assert!(!pin);
    }

    #[test]
    fn multiple_hits_all_apply_and_dedupe() {
        let rules = [
            rule("合同", "待办", false, true),
            rule("合同", "合同", false, true),
            rule("公章", "待办", true, true),
        ];
        let (tags, pin) = classify("资源管理器", "text", "合同扫描件需要盖公章", &rules);
        assert_eq!(tags, vec!["文件", "待办", "合同"]);
        assert!(pin);
    }

    #[test]
    fn builtin_tag_dedup_with_custom() {
        let rules = [rule("https://", "链接", false, true)];
        let (tags, pin) = classify("Chrome", "text", "https://example.com/a", &rules);
        assert_eq!(tags, vec!["网页", "链接"]);
        assert!(!pin);
    }

    #[test]
    fn custom_rules_not_applied_to_file_kind() {
        let rules = [rule("合同", "合同", true, true)];
        let (tags, pin) = classify("资源管理器", "file", "合同", &rules);
        assert!(tags.is_empty());
        assert!(!pin);
    }
}
