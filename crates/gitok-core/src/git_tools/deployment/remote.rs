//! A marker read must not create directories or fall back to a first upload
//! on login failures, unsupported protocols, malformed data or timeouts.
use super::{Destination, Plan, plan::hash};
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
    let mut cmd = preview::command(&curl, temp.path(), &[]);
    cmd.args([
        "--disable",
        "--silent",
        "--fail",
        "--globoff",
        "--ftp-skip-pasv-ip",
        "--connect-timeout",
        "8",
        "--max-time",
        "20",
        "--max-filesize",
        "128",
        "--netrc-file",
    ])
    .arg(netrc)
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
