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
            (r"(?i)/(?:private/)?var/folders/[^/\r\n]+/[^/\r\n]+/", "[temp]/"),
            (r"(?im)(^|[^\w.-])/root/", "${1}~/"),
            (r"(?im)(^|[^\w.-])(?:[a-z]:[/\\]users[/\\]|/(?:users|home)/)[^/\\\r\n]+$", "${1}~"),
            (r"(?im)(^|[^\w.-])(?:[a-z]:[/\\]users[/\\]|/(?:users|home)/)[^/\\\r\n]+([/\\])", "${1}~${2}"),
        ].into_iter().map(|(pattern,replacement)| (Regex::new(pattern).unwrap(), replacement)).collect()
    });
    let mut text = message.to_owned();
    static HOMES: LazyLock<Vec<Regex>> = LazyLock::new(|| {
        ["HOME", "USERPROFILE"]
            .iter()
            .filter_map(|key| home_pattern(&std::env::var(key).ok()?))
            .collect()
    });
    for home in HOMES.iter() {
        if let std::borrow::Cow::Owned(clean) = home.replace_all(&text, "$1~$2") {
            text = clean;
        }
    }
    for (pattern, replacement) in RULES.iter() {
        if let std::borrow::Cow::Owned(clean) = pattern.replace_all(&text, *replacement) {
            text = clean;
        }
    }
    text
}

// HOME bisa berada di volume lain. Cocokkan batas direktori agar nama yang
// kebetulan memiliki awalan sama tetap utuh.
fn home_pattern(home: &str) -> Option<Regex> {
    let home = home.trim_end_matches(['/', '\\']);
    if home.len() <= 2 {
        return None;
    }
    let path = regex::escape(home).replace(r"\\", r"[/\\]");
    Regex::new(&format!(r"(?m)(^|[^\w.-]){path}([/\\]|$)")).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_custom_home_paths_and_private_temporary_folders() {
        let mask_home = |text: &str, home: &str| {
            home_pattern(home)
                .unwrap()
                .replace_all(text, "$1~$2")
                .into_owned()
        };
        for url in [
            "https://github.com/root/app",
            "https://github.com/users/app",
            "https://github.com/home/app",
        ] {
            assert_eq!(redact(url), url);
        }
        assert_eq!(
            mask_home("/vol/me/project /vol/media/x", "/vol/me/"),
            "~/project /vol/media/x"
        );
        assert_eq!(
            mask_home(r"D:\Staff\Ada\repo D:/Staff/Ada/repo", r"D:\Staff\Ada"),
            r"~\repo ~/repo"
        );
        let clean = redact(
            "/private/var/folders/aa/privateId/T/work/index.lock\n/root/secret/file\nC:\\Users\\Jane",
        );
        for name in ["privateId", "/root/", "Jane"] {
            assert!(!clean.contains(name), "{clean}");
        }
        assert!(clean.contains("index.lock"));
    }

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
