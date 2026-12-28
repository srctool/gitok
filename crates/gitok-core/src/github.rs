//! Identitas repo GitHub dari alamat fetch efektif. Pemilihan sumber
//! Issues dan PR terpisah dari tujuan push.
use crate::RemoteEntry;

impl RemoteEntry {
    pub fn github_repository(&self) -> Option<String> {
        let url = self.fetch.trim();
        let path = if let Some((scheme, rest)) = url.split_once("://") {
            let (host, path) = rest.split_once('/')?;
            let host = host.rsplit('@').next()?.to_ascii_lowercase();
            let supported = match scheme.to_ascii_lowercase().as_str() {
                "https" => matches!(host.as_str(), "github.com" | "github.com:443"),
                "ssh" => matches!(
                    host.as_str(),
                    "github.com" | "github.com:22" | "ssh.github.com:443"
                ),
                _ => false,
            };
            if !supported {
                return None;
            }
            path
        } else {
            let (host, path) = url.split_once(':')?;
            if !matches!(
                host.to_ascii_lowercase().as_str(),
                "git@github.com" | "github.com"
            ) {
                return None;
            }
            path
        };
        let path = path.strip_suffix('/').unwrap_or(path);
        let path = path.strip_suffix(".git").unwrap_or(path);
        let (owner, repo) = path.split_once('/')?;
        let valid = |s: &str| {
            !matches!(s, "" | "." | "..")
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        };
        (valid(owner) && valid(repo)).then(|| path.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_github_fetch_addresses_supply_an_owner_and_repository() {
        let parse = |url: &str| {
            RemoteEntry {
                name: "origin".into(),
                fetch: url.into(),
                push: Some("git@github.com:other/fork.git".into()),
            }
            .github_repository()
        };
        for address in [
            "https://github.com/org/app.git",
            "https://user:secret@GITHUB.com/org/app/",
            "git@github.com:org/app.git",
            "ssh://git@github.com:22/org/app",
            "ssh://git@ssh.github.com:443/org/app.git",
        ] {
            assert_eq!(parse(address).as_deref(), Some("org/app"));
        }
        for address in [
            "https://github.com.example.org/org/app",
            "https://github.com@other.org/org/app",
            "https://github.com/org/app?token=x",
            "git@github.com:org/app/sub",
            "https://github.com/org/..",
            "file:///org/app",
            "git@gitlab.com:org/app",
        ] {
            assert_eq!(parse(address), None);
        }
    }
}
