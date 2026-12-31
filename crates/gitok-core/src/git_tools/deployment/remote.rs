//! A marker read must not create directories or fall back to a first upload
//! on login failures, unsupported protocols, malformed data or timeouts.
use super::{Destination, Plan, Transport, plan::hash};
use crate::{
    Cancel, GitError, environment,
    git_tools::{FTP, available, preview, temporary_directory},
    process,
};
use std::{path::Path, process::Stdio, time::Duration};

const READ_ERROR: &str = "Could not read .git-ftp.log. Check access, network and protocol support.";
const STALE: &str = "The destination or server revision changed. Preview the deployment again.";

fn error(reason: &str) -> GitError {
    GitError::Failed(reason.to_owned())
}

fn parse_marker(code: Option<i32>, data: &[u8]) -> Result<Option<String>, GitError> {
    match code {
        Some(0) => {
            let value = std::str::from_utf8(data).map_err(|_| error(READ_ERROR))?;
            let value = value
                .strip_suffix("\r\n")
                .or_else(|| value.strip_suffix('\n'))
                .unwrap_or(value);
            if !hash(value) {
                return Err(error(
                    "Invalid .git-ftp.log. Check the server before deploying.",
                ));
            }
            Ok(Some(value.to_owned()))
        }
        Some(78) if data.is_empty() => Ok(None),
        Some(67) => Err(error("Login failed. Check the credentials for this host.")),
        _ => Err(error(READ_ERROR)),
    }
}

fn command(
    curl: &Path,
    home: &Path,
    destination: &Destination,
    netrc: &Path,
) -> Result<std::process::Command, GitError> {
    if destination.transport() == Transport::Sftp {
        let fail = || error("SFTP requires a trusted server in ~/.ssh/known_hosts.");
        let known = std::env::home_dir()
            .ok_or_else(fail)?
            .join(".ssh/known_hosts");
        let ssh = home.join(".ssh");
        std::fs::create_dir_all(&ssh).map_err(|_| fail())?;
        std::fs::copy(known, ssh.join("known_hosts")).map_err(|_| fail())?;
    }
    let mut cmd = preview::command(curl, home, &[]);
    cmd.args([
        "--disable",
        "--silent",
        "--fail",
        "--globoff",
        "--ftp-skip-pasv-ip",
        "--connect-timeout",
        "8",
        "--netrc-file",
    ])
    .arg(netrc);
    Ok(cmd)
}

fn marker(
    repo: &Path,
    destination: &Destination,
    netrc: &Path,
    cancel: &Cancel,
) -> Result<Option<String>, GitError> {
    let endpoint = destination.endpoint()?;
    if cancel.is_requested() {
        return Err(error("Server check cancelled."));
    }
    let curl = available("curl", repo)
        .ok_or_else(|| error("Install curl with support for this protocol."))?;
    let temp = temporary_directory().map_err(|_| error(READ_ERROR))?;
    let mut cmd = command(&curl, temp.path(), destination, netrc)?;
    cmd.args(["--max-time", "20", "--max-filesize", "128"])
        .arg("--url")
        .arg(format!("{endpoint}.git-ftp.log"))
        .stdin(Stdio::null());
    environment::detach(&mut cmd);
    environment::own_group(&mut cmd);
    let result = process::run(cmd, &[], Some(cancel), Some(Duration::from_secs(25)))
        .map_err(|_| error(READ_ERROR))?;
    if cancel.is_requested() {
        return Err(error("Server check cancelled."));
    }
    if result.timed_out {
        return Err(error(READ_ERROR));
    }
    parse_marker(result.output.status.code(), &result.output.stdout)
}

impl Plan {
    /// Match the active profile before connecting. The caller must have
    /// explicit approval to use this host's netrc credentials for this check.
    pub fn verify_server(
        &self,
        repo: &Path,
        tool: &Path,
        active: &Destination,
        netrc: &Path,
        cancel: &Cancel,
    ) -> Result<(), GitError> {
        if active != &self.destination || available(FTP, repo).as_deref() != Some(tool) {
            return Err(error(STALE));
        }
        self.verify_marker(repo, active, netrc, cancel)
    }

    fn verify_marker(
        &self,
        repo: &Path,
        active: &Destination,
        netrc: &Path,
        cancel: &Cancel,
    ) -> Result<(), GitError> {
        if !netrc.is_absolute() || !netrc.is_file() {
            return Err(error("Choose an existing netrc file."));
        }
        if marker(repo, active, netrc, cancel)? != self.previous {
            return Err(error(STALE));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;

#[derive(Debug)]
pub enum TransferError {
    Blocked(GitError),
    PossiblyPartial,
}

impl From<GitError> for TransferError {
    fn from(value: GitError) -> Self {
        Self::Blocked(value)
    }
}

fn encoded_path(path: &str) -> String {
    let mut encoded = String::new();
    for b in path.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~/".contains(&b) {
            encoded.push(b as char);
        } else {
            use std::fmt::Write as _;
            let _ = write!(encoded, "%{b:02X}");
        }
    }
    encoded
}

// git-ftp 1.6 ignores some delete errors and can still update the log. Execute
// its reviewed list with curl, checking every exit status before the marker.
struct Transfer<'a> {
    curl: &'a Path,
    home: &'a Path,
    netrc: &'a Path,
    dest: &'a Destination,
    cancel: &'a Cancel,
}

impl Transfer<'_> {
    fn send(&self, path: &str, source: Option<&Path>) -> Result<(), TransferError> {
        let partial = TransferError::PossiblyPartial;
        if self.cancel.is_requested() {
            return Err(partial);
        }
        let endpoint = self
            .dest
            .endpoint()
            .map_err(|_| TransferError::PossiblyPartial)?;
        let mut cmd = command(self.curl, self.home, self.dest, self.netrc)
            .map_err(|_| TransferError::PossiblyPartial)?;
        cmd.args(["--max-time", "120"]).stdin(Stdio::null());
        if let Some(file) = source {
            cmd.args(["--ftp-create-dirs", "--upload-file"])
                .arg(file)
                .arg("--url")
                .arg(format!("{endpoint}{}", encoded_path(path)));
        } else {
            // Quote commands take a literal path, not a URL. Use the selected
            // directory and never ignore failures via curl's * prefix.
            let quote = if self.dest.transport() == Transport::Sftp {
                let full = format!("{}/{}", self.dest.folder().trim_end_matches('/'), path);
                format!("rm \"{full}\"")
            } else {
                format!("+DELE {path}")
            };
            cmd.arg("--quote")
                .arg(quote)
                .args(["--head", "--url", &endpoint]);
        }
        environment::detach(&mut cmd);
        environment::own_group(&mut cmd);
        let ran = process::run(cmd, &[], Some(self.cancel), Some(Duration::from_secs(125)))
            .map_err(|_| TransferError::PossiblyPartial)?;
        if self.cancel.is_requested() || ran.timed_out || !ran.output.status.success() {
            return Err(partial);
        }
        Ok(())
    }
}

impl Plan {
    /// Consumed once per explicit confirmation. Never repeat a transfer on failure.
    pub fn deploy(
        self,
        repo: &Path,
        tool: &Path,
        active: &Destination,
        netrc: &Path,
        cancel: &Cancel,
    ) -> Result<(), TransferError> {
        if active != &self.destination
            || self.previous.as_ref() == Some(&self.revision)
            || !hash(&self.revision)
        {
            return Err(error(STALE).into());
        }
        let (fresh, temp) = Plan::prepare(
            repo,
            tool,
            active,
            &self.revision,
            self.previous.as_deref(),
            cancel,
        )?;
        if fresh != self {
            return Err(error(STALE).into());
        }
        let curl = available("curl", repo).ok_or_else(|| error(READ_ERROR))?;
        let tree = temp
            .path()
            .join("tree")
            .canonicalize()
            .map_err(|_| error(STALE))?;
        for name in &self.uploads {
            let file = tree.join(name);
            if !file.symlink_metadata().is_ok_and(|m| m.is_file())
                || !file.canonicalize().is_ok_and(|p| p.starts_with(&tree))
            {
                return Err(error(STALE).into());
            }
        }
        let log = temp.path().join("revision");
        std::fs::write(&log, format!("{}\n", self.revision)).map_err(|_| error(READ_ERROR))?;
        self.verify_server(repo, tool, active, netrc, cancel)?;
        let transfer = Transfer {
            curl: &curl,
            home: temp.path(),
            netrc,
            dest: active,
            cancel,
        };
        for path in &self.uploads {
            transfer.send(path, Some(&tree.join(path)))?;
        }
        for path in &self.deletions {
            transfer.send(path, None)?;
        }
        transfer.send(".git-ftp.log", Some(&log))?;
        match marker(repo, active, netrc, cancel) {
            Ok(Some(id)) if id == self.revision => Ok(()),
            _ => Err(TransferError::PossiblyPartial),
        }
    }
}
