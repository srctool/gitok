//! Petunjuk untuk stderr Git yang sudah disamarkan. Jangan menyimpulkan
//! keberhasilan atau kegagalan penulisan dari petunjuk ini.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccessProblem {
    Connection,
    Authentication,
    ExpiredCredential,
    SshKey,
    HostKey,
    WriteDenied,
    BranchRule,
}

impl AccessProblem {
    pub(crate) fn detect(message: &str) -> Option<Self> {
        let lower = message.to_ascii_lowercase();
        let has = |parts: &[&str]| parts.iter().any(|part| lower.contains(part));
        let remote = |parts: &[&str]| {
            lower.lines().any(|line| {
                let line = line.trim_start();
                (line.starts_with("remote:") || line.starts_with("! [remote rejected]"))
                    && parts.iter().any(|p| line.contains(p))
            })
        };
        if remote(&[
            "gh006:",
            "gh013:",
            "protected branch hook declined",
            "protected branch update failed",
            "not allowed to push code to protected branches",
            "branch is protected",
            "changes must be made through a pull request",
            "repository rule violations",
        ]) {
            Some(Self::BranchRule)
        } else if remote(&[
            "write access to repository not granted",
            "you are not allowed to push code",
            "you do not have permission to push",
            "write access denied",
        ]) || lower
            .lines()
            .any(|line| line.starts_with("remote: permission to ") && line.contains(" denied to "))
        {
            Some(Self::WriteDenied)
        } else if has(&[
            "remote host identification has changed",
            "host key verification failed",
        ]) {
            Some(Self::HostKey)
        } else if lower.contains("permission denied (publickey") {
            Some(Self::SshKey)
        } else if remote(&[
            "token has expired",
            "token is expired",
            "token expired",
            "credentials have expired",
            "password has expired",
        ]) {
            Some(Self::ExpiredCredential)
        } else if has(&[
            "terminal prompts disabled",
            "authentication failed for",
            "requested url returned error: 401",
        ]) {
            Some(Self::Authentication)
        } else if has(&[
            "could not resolve host:",
            "could not resolve hostname ",
            "could not resolve proxy:",
            "failed to connect to ",
            "network is unreachable",
            "connection timed out",
            "connection reset by peer",
            "connection refused",
            "unexpected disconnect while reading sideband packet",
        ]) {
            Some(Self::Connection)
        } else {
            None
        }
    }

    pub fn advice(self) -> &'static str {
        match self {
            Self::Connection => {
                "Check the remote address, network and VPN. If a Push was interrupted, use Check remote before sending again."
            }
            Self::Authentication => {
                "Git could not authenticate. Check the account in your Git credential helper or sign in from a terminal."
            }
            Self::ExpiredCredential => {
                "The server reported an expired credential. Renew it and update the Git credential helper for this host."
            }
            Self::SshKey => {
                "The server did not accept SSH authentication. Check your account and use ssh-add -l to see which keys are loaded."
            }
            Self::HostKey => {
                "Verify the SSH host fingerprint with the server administrator before connecting again."
            }
            Self::WriteDenied => {
                "The server denied write access. Check the signed-in account and repository permissions, or select a writable fork."
            }
            Self::BranchRule => {
                "The server rejected this update under a repository rule. Review the rule and use a pull request if required."
            }
        }
    }
}
