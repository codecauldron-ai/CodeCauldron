use std::sync::LazyLock;

use regex::{Captures, Regex};
use serde::{Deserialize, Serialize};

use crate::models::RedactionNotice;

pub const SECRET_PLACEHOLDER: &str = "«REDACTED:SECRET»";
pub const ENV_PLACEHOLDER: &str = "«REDACTED:ENV»";
pub const PRIVATE_KEY_PLACEHOLDER: &str = "«REDACTED:PRIVATE_KEY»";
pub const URL_CREDENTIAL_PLACEHOLDER: &str = "«REDACTED:URL_CREDENTIAL»";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RedactionOutput {
    pub text: String,
    pub notices: Vec<RedactionNotice>,
}

static PRIVATE_KEY_BLOCK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)-----BEGIN ([A-Z0-9 ]*)PRIVATE KEY-----.*?-----END ([A-Z0-9 ]*)PRIVATE KEY-----")
        .expect("valid private key regex")
});

static URL_CREDENTIALS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(https?://[^/\s:@]+:)([^@\s/]+)(@)").expect("valid url credentials regex")
});

static SENSITIVE_ASSIGNMENT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)(["']?(?:api[_-]?key|apikey|secret(?:[_-]?key)?|client[_-]?secret|token|access[_-]?token|refresh[_-]?token|pass(?:word|wd)|access[_-]?key)["']?\s*[:=]\s*["']?)([A-Za-z0-9_./+=\-$]{4,})"#,
    )
    .expect("valid sensitive assignment regex")
});

static BEARER_TOKEN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(Bearer\s+)([A-Za-z0-9._~+/-]{12,})").expect("valid bearer token regex")
});

static TOKEN_PREFIX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\b(?:sk-[A-Za-z0-9_-]{12,}|ghp_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|AKIA[0-9A-Z]{16})\b",
    )
    .expect("valid token prefix regex")
});

pub fn protected_kind(relative_path: &str) -> Option<&'static str> {
    let normalized = relative_path.replace('\\', "/").to_ascii_lowercase();
    let file_name = normalized.rsplit('/').next().unwrap_or(&normalized);

    if file_name == ".env" || file_name.starts_with(".env.") {
        return Some("env");
    }
    if file_name.ends_with(".pem")
        || file_name.ends_with(".key")
        || file_name.ends_with(".p12")
        || file_name.ends_with(".pfx")
        || ((file_name.starts_with("id_rsa") || file_name.starts_with("id_ed25519"))
            && !file_name.ends_with(".pub"))
    {
        return Some("private_key");
    }
    if file_name.starts_with("credentials")
        || file_name.starts_with("secrets.")
        || file_name == ".netrc"
        || file_name == ".npmrc"
    {
        return Some("credentials");
    }
    None
}

pub fn placeholder_for_protected(kind: &str) -> &'static str {
    match kind {
        "env" => ENV_PLACEHOLDER,
        "private_key" => PRIVATE_KEY_PLACEHOLDER,
        "url_credential" => URL_CREDENTIAL_PLACEHOLDER,
        _ => SECRET_PLACEHOLDER,
    }
}

pub fn redact_text(relative_path: &str, content: &str) -> RedactionOutput {
    let mut notices = Vec::new();

    let (mut text, private_notices) = replace_with_notice(
        content,
        &PRIVATE_KEY_BLOCK,
        relative_path,
        "private_key",
        PRIVATE_KEY_PLACEHOLDER,
        |_| PRIVATE_KEY_PLACEHOLDER.to_string(),
    );
    notices.extend(private_notices);

    let (next, url_notices) = replace_with_notice(
        &text,
        &URL_CREDENTIALS,
        relative_path,
        "url_credential",
        URL_CREDENTIAL_PLACEHOLDER,
        |caps| format!("{}@", &caps[1]),
    );
    text = next;
    notices.extend(url_notices);

    let (next, assignment_notices) = replace_with_notice(
        &text,
        &SENSITIVE_ASSIGNMENT,
        relative_path,
        "secret",
        SECRET_PLACEHOLDER,
        |caps| format!("{}{}", &caps[1], SECRET_PLACEHOLDER),
    );
    text = next;
    notices.extend(assignment_notices);

    let (next, bearer_notices) = replace_with_notice(
        &text,
        &BEARER_TOKEN,
        relative_path,
        "secret",
        SECRET_PLACEHOLDER,
        |caps| format!("{}{}", &caps[1], SECRET_PLACEHOLDER),
    );
    text = next;
    notices.extend(bearer_notices);

    let (next, token_notices) = replace_with_notice(
        &text,
        &TOKEN_PREFIX,
        relative_path,
        "secret",
        SECRET_PLACEHOLDER,
        |_| SECRET_PLACEHOLDER.to_string(),
    );
    text = next;
    notices.extend(token_notices);

    notices.sort_by_key(|notice| notice.line);
    notices.dedup_by(|left, right| {
        left.line == right.line && left.kind == right.kind && left.placeholder == right.placeholder
    });

    RedactionOutput { text, notices }
}

fn replace_with_notice<F>(
    input: &str,
    regex: &Regex,
    relative_path: &str,
    kind: &str,
    placeholder: &str,
    replacement: F,
) -> (String, Vec<RedactionNotice>)
where
    F: Fn(&Captures<'_>) -> String,
{
    let mut notices = Vec::new();
    let mut cursor = 0usize;
    let mut output = String::with_capacity(input.len());

    for captures in regex.captures_iter(input) {
        let matched = captures.get(0).expect("capture zero always exists");
        output.push_str(&input[cursor..matched.start()]);

        let line = input[..matched.start()].bytes().filter(|byte| *byte == b'\n').count() + 1;
        notices.push(RedactionNotice {
            relative_path: relative_path.to_string(),
            line,
            kind: kind.to_string(),
            placeholder: placeholder.to_string(),
        });
        output.push_str(&replacement(&captures));
        cursor = matched.end();
    }
    output.push_str(&input[cursor..]);

    (output, notices)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protects_env_and_private_key_paths() {
        assert_eq!(protected_kind(".env"), Some("env"));
        assert_eq!(protected_kind("config/.env.production"), Some("env"));
        assert_eq!(protected_kind("certs/server.key"), Some("private_key"));
        assert_eq!(protected_kind("id_rsa"), Some("private_key"));
        assert_eq!(protected_kind("id_rsa.pub"), None);
        assert_eq!(protected_kind("src/login.tsx"), None);
    }

    #[test]
    fn redacts_assignments_tokens_and_bearer_headers() {
        let token = ["sk", "abcdefghijklmnop"].join("-");
        let header = ["AbCdEfGhIjKlMnOp", "QrStUv"].join("");
        let input = format!(
            "API_KEY={token}\nAuthorization: Bearer {header}\nconst safe = 1;"
        );
        let output = redact_text("src/config.ts", &input);

        assert!(!output.text.contains(&token));
        assert!(!output.text.contains(&header));
        assert!(output.text.contains(SECRET_PLACEHOLDER));
        assert!(output.text.contains("const safe = 1;"));
        assert!(output.notices.len() >= 2);
    }

    #[test]
    fn redacts_json_secret_fields_and_preserves_other_values() {
        let value = ["local", "fixture", "value"].join("-");
        let input = format!("{{\n  \"token\": \"{value}\",\n  \"name\": \"demo\"\n}}");
        let output = redact_text("config.json", &input);

        assert!(!output.text.contains(&value));
        assert!(output.text.contains("\"token\": \"«REDACTED:SECRET»\""));
        assert!(output.text.contains("\"name\": \"demo\""));
        assert_eq!(output.notices[0].line, 2);
    }

    #[test]
    fn redacts_url_credentials_without_redacting_host_path() {
        let credential = ["fixture", "credential"].concat();
        let input = format!("https://alice:{credential}@example.test/api");
        let output = redact_text("README.md", &input);

        assert!(!output.text.contains(&credential));
        assert!(output.text.contains("https://alice:"));
        assert!(output.text.contains("@example.test/api"));
        assert_eq!(output.notices[0].kind, "url_credential");
    }

    #[test]
    fn replaces_entire_private_key_block() {
        let input = format!(
            "before\n-----BEGIN {}PRIVATE KEY-----\nZmFrZQ==\n-----END {}PRIVATE KEY-----\nafter",
            "TEST ", "TEST "
        );
        let output = redact_text("notes.md", &input);

        assert!(output.text.contains(PRIVATE_KEY_PLACEHOLDER));
        assert!(!output.text.contains("ZmFrZQ=="));
        assert!(output.text.contains("before"));
        assert!(output.text.contains("after"));
    }

    #[test]
    fn leaves_safe_source_unchanged() {
        let input = "export function LoginPage() {\n  return null;\n}";
        let output = redact_text("src/LoginPage.tsx", input);
        assert_eq!(output.text, input);
        assert!(output.notices.is_empty());
    }
}
