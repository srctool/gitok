//! Only a selected remote can become a GitLab source. The host is also
//! used in the login command, so never pass through raw remote text.
use crate::RemoteEntry;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Repository {
    GitHub(String),
    GitLab { host: String, path: String },
}

impl Repository {
    pub fn is_gitlab(&self) -> bool {
        matches!(self, Self::GitLab { .. })
    }

    pub fn host(&self) -> &str {
        match self {
            Self::GitHub(_) => "github.com",
            Self::GitLab { host, .. } => host,
        }
    }

    pub fn login_command(&self) -> String {
        match self {
            Self::GitHub(_) => "gh auth login --hostname github.com --web".into(),
            Self::GitLab { host, .. } => {
                let flags = if let Some((name, _)) = host.split_once(':') {
                    format!("{name} --api-host {host} --api-protocol https")
                } else {
                    host.clone()
                };
                format!("glab auth login --hostname {flags} --use-keyring")
            }
        }
    }

    pub fn path(&self) -> &str {
        match self {
            Self::GitHub(path) | Self::GitLab { path, .. } => path,
        }
    }

    pub fn url(&self) -> String {
        format!("https://{}/{}", self.host(), self.path())
    }

    /// Preserve the existing owner/repo key for GitHub settings and drafts.
    pub fn key(&self) -> String {
        match self {
            Self::GitHub(path) => path.clone(),
            Self::GitLab { .. } => self.url(),
        }
    }

    pub fn item_url(&self, change: bool, number: u64) -> String {
        let kind = match (self.is_gitlab(), change) {
            (true, true) => "-/merge_requests",
            (true, false) => "-/issues",
            (false, true) => "pull",
            (false, false) => "issues",
        };
        format!("{}/{kind}/{number}", self.url())
    }

    pub fn issue_reference(key: &str, number: u64) -> String {
        if key.starts_with("https://") {
            format!("{key}/-/issues/{number}")
        } else {
            format!("{key}#{number}")
        }
    }
}

fn valid_host(host: &str) -> bool {
    let (name, port) = host
        .split_once(':')
        .map_or((host, None), |(h, p)| (h, Some(p)));
    if let Some(port) = port
        && !valid_port(port)
    {
        return false;
    }
    !matches!(name, "github.com" | "ssh.github.com")
        && name.len() <= 253
        && name.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
}

fn valid_port(port: &str) -> bool {
    port.bytes().all(|c| c.is_ascii_digit()) && port.parse::<u16>().is_ok_and(|p| p > 0)
}

impl RemoteEntry {
    pub fn hosting_repository(&self) -> Option<Repository> {
        if let Some(slug) = self.github_repository() {
            return Some(Repository::GitHub(slug));
        }
        let url = self.fetch.trim();
        if url.contains(['?', '#', '\\']) || url.chars().any(char::is_whitespace) {
            return None;
        }
        let (host, path) = if let Some((scheme, rest)) = url.split_once("://") {
            let (authority, path) = rest.split_once('/')?;
            let host = authority.rsplit('@').next()?;
            let host = match scheme.to_ascii_lowercase().as_str() {
                "https" => host.strip_suffix(":443").unwrap_or(host),
                "ssh" => match host.split_once(':') {
                    Some((name, port)) if valid_port(port) => name,
                    None => host,
                    _ => return None,
                },
                _ => return None,
            };
            (host, path)
        } else {
            let (host, path) = url.split_once(':')?;
            (host.strip_prefix("git@").unwrap_or(host), path)
        };
        let host = host.to_ascii_lowercase();
        let path = path.strip_suffix('/').unwrap_or(path);
        let path = path.strip_suffix(".git").unwrap_or(path);
        if !valid_host(&host)
            || !path.contains('/')
            || !path.split('/').all(|part| {
                !matches!(part, "" | "." | ".." | "-")
                    && part
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
            })
        {
            return None;
        }
        Some(Repository::GitLab {
            host,
            path: path.into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn parse(url: &str) -> Option<Repository> {
        RemoteEntry {
            name: "upstream".into(),
            fetch: url.into(),
            push: Some("git@github.com:fork/repo.git".into()),
        }
        .hosting_repository()
    }

    #[test]
    fn gitlab_web_and_ssh_use_the_same_project_including_subgroups() {
        for url in [
            "https://user:secret@Code.Example.org:443/a/b/c.git/",
            "ssh://git@code.example.org:2222/a/b/c.git",
            "git@code.example.org:a/b/c",
        ] {
            let repo = parse(url).unwrap();
            assert_eq!(repo.key(), "https://code.example.org/a/b/c");
            assert_eq!(
                repo.item_url(false, 7),
                "https://code.example.org/a/b/c/-/issues/7"
            );
            assert_eq!(
                repo.item_url(true, 7),
                "https://code.example.org/a/b/c/-/merge_requests/7"
            );
        }
        assert_eq!(
            parse("https://lab.example.org:8443/a/b").unwrap().host(),
            "lab.example.org:8443"
        );
        assert_eq!(
            parse("https://lab.example.org:8443/a/b")
                .unwrap()
                .login_command(),
            "glab auth login --hostname lab.example.org --api-host lab.example.org:8443 --api-protocol https --use-keyring"
        );
        assert!(parse("git@gitlab.com:a/b").unwrap().is_gitlab());
        let github = parse("ssh://git@ssh.github.com:443/a/b.git").unwrap();
        assert_eq!(github.key(), "a/b");
        assert_eq!(github.item_url(true, 7), "https://github.com/a/b/pull/7");
    }

    #[test]
    fn malformed_hosts_and_project_paths_are_not_cli_targets() {
        for url in [
            "https://-flag/a/b",
            "https://host;echo/a/b",
            "https://host:bad/a/b",
            "https://host/a/b?token=x",
            "https://host/a/../b",
            "https://host/a/-/issues",
            "git@host:a//b",
            "ssh://git@host:0/a/b",
            "/tmp/a/b",
            "https://github.com/a/b/c",
        ] {
            assert!(parse(url).is_none(), "{url}");
        }
    }
}
