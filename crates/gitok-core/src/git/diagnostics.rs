//! Samarkan keluaran Git yang gagal sebelum menjadi GitError. Jangan ubah
//! stdout yang berhasil karena dapat memuat nama file atau isi blob.
use regex::Regex;
use std::sync::LazyLock;

pub fn redact(message: &str) -> String {
    static RULES: LazyLock<Vec<(Regex, &str)>> = LazyLock::new(|| {
        [
            (r"\x1b\[[0-9;]*m", ""),
            (r"(?i)([a-z][a-z0-9+.-]*://)[^/\s]+@", "${1}[hidden]@"),
            (r"(?i)\b(authorization|proxy-authorization|cookie|set-cookie)\s*:[^\r\n]*", "${1}: [hidden]"),
            (r"(?i)\b(bearer|basic)[ \t]+[a-z0-9._~+/=-]{8,}", "${1} [hidden]"),
            (r#"(?i)\b([\w-]*(?:token|password|passwd|secret|api[_-]?key|signature))["']?[ \t]*[:=][ \t]*[^\r\n]*"#, "${1}=[hidden]"),
            (r"(?i)(?:gh[pousr]_|github_pat_|glpat-)[\w-]+", "[hidden]"),
            (r"(?i)(?:[a-z]:[/\\]users[/\\]|/(?:users|home)/)[^/\\\r\n]+([/\\])", "~${1}"),
        ].into_iter().map(|(pattern,replacement)| (Regex::new(pattern).unwrap(), replacement)).collect()
    });
    let mut text = message.to_owned();
    for (pattern, replacement) in RULES.iter() {
        if let std::borrow::Cow::Owned(clean) = pattern.replace_all(&text, *replacement) {
            text = clean;
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_credentials_and_home_directories_but_keeps_the_file_and_ref() {
        let text = redact(
            "https://me:p@ss@example.org/x?access_token=private\nAuthorization: Basic cHJpdmF0ZQ==\n/Users/Private User/repo/.git/index.lock\nC:\\Users\\Private User\\repo\\file.txt\nrefs/heads/main github_pat_fake123 glpat-fake123 ghp_\x1b[32mfake123",
        );
        for secret in ["me:p", "private", "Private User", "fake123", "cHJpdmF0ZQ"] {
            assert!(!text.contains(secret), "{text}");
        }
        for visible in [
            "example.org/x",
            ".git/index.lock",
            "file.txt",
            "refs/heads/main",
        ] {
            assert!(text.contains(visible), "{text}");
        }
    }
}
