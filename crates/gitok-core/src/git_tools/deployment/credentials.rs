//! Explicit deployment login, never serialized with the profile or formatted for logs.
use crate::GitError;
use std::{
    io::Write as _,
    path::PathBuf,
    process::{Command, Stdio},
    sync::Arc,
};
use zeroize::Zeroizing;

#[derive(Clone)]
pub struct Credentials(Source);

#[derive(Clone)]
enum Source {
    Netrc(PathBuf),
    Password(Arc<Zeroizing<String>>),
}

impl Credentials {
    pub fn netrc(path: PathBuf) -> Self {
        Self(Source::Netrc(path))
    }

    pub fn password(username: &str, password: &str) -> Result<Self, GitError> {
        let invalid = || {
            GitError::Failed("Enter a username without a colon and a password. Control characters are not supported.".into())
        };
        if username.trim().is_empty()
            || username.contains(':')
            || password.is_empty()
            || username
                .chars()
                .chain(password.chars())
                .any(char::is_control)
        {
            return Err(invalid());
        }
        // Bound the record to a single small pipe write before spawning curl.
        // Avoid process::run's regular input path, which uses a temporary file.
        let mut config = Zeroizing::new(String::with_capacity(512));
        config.push_str("user = \"");
        for ch in username.chars().chain([':']).chain(password.chars()) {
            if config.len() + ch.len_utf8() + 3 > 512 {
                return Err(GitError::Failed("The deployment login is too long.".into()));
            }
            if matches!(ch, '"' | '\\') {
                config.push('\\');
            }
            config.push(ch);
        }
        config.push_str("\"\n");
        Ok(Self(Source::Password(Arc::new(config))))
    }

    pub(super) fn configure(&self, cmd: &mut Command) -> Result<(), GitError> {
        match &self.0 {
            Source::Netrc(path) => {
                if !path.is_absolute() || !path.is_file() {
                    return Err(GitError::Failed("Choose an existing netrc file.".into()));
                }
                cmd.arg("--netrc-file").arg(path).stdin(Stdio::null());
            }
            Source::Password(config) => {
                let fail = |_| GitError::Failed("Could not pass credentials to curl.".into());
                let (reader, mut writer) = std::io::pipe().map_err(fail)?;
                writer.write_all(config.as_bytes()).map_err(fail)?;
                cmd.args(["--config", "-"]).stdin(reader);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn credentials_are_quoted_and_never_passed_as_arguments() {
        let credentials = Credentials::password("viewer", r#"ab\c"d: e"#).unwrap();
        let mut cmd = Command::new("curl");
        credentials.configure(&mut cmd).unwrap();
        assert_eq!(cmd.get_args().collect::<Vec<_>>(), ["--config", "-"]);
        assert!(cmd.get_envs().next().is_none());
        let Source::Password(value) = credentials.0 else {
            panic!()
        };
        assert_eq!(value.as_str(), "user = \"viewer:ab\\\\c\\\"d: e\"\n");
    }

    #[test]
    fn rejects_empty_fields_and_multiple_config_lines() {
        for (user, pass) in [
            ("", "test"),
            ("a:b", "test"),
            ("a", ""),
            ("a", "p\nurl = other"),
            ("a", "p\r"),
            ("a", "p\0"),
            ("a", &"x".repeat(512)[..]),
        ] {
            assert!(Credentials::password(user, pass).is_err());
        }
    }
}
