//! Never return CLI output, request bodies or authentication details on errors.
use super::Error;
use crate::{Cancel, environment, process};
use std::{
    path::Path,
    process::{Command, Stdio},
    time::Duration,
};

pub(super) fn command(name: &str, program: Option<&Path>) -> Result<Command, Error> {
    let program = match program {
        Some(path) if path.is_absolute() => path.to_owned(),
        Some(_) => return Err(Error::LaunchFailed),
        None => environment::find_program(name).ok_or(Error::MissingCli)?,
    };
    let mut cmd = environment::program_command(program);
    cmd.env("NO_COLOR", "1").stdin(Stdio::null());
    Ok(cmd)
}

pub(super) fn run(mut cmd: Command, input: &[u8], cancel: &Cancel) -> Result<Vec<u8>, Error> {
    if cancel.is_requested() {
        return Err(Error::Cancelled);
    }
    environment::own_group(&mut cmd);
    let result = process::run(cmd, input, Some(cancel), Some(Duration::from_secs(30))).map_err(
        |e| match e.kind() {
            std::io::ErrorKind::NotFound => Error::MissingCli,
            std::io::ErrorKind::PermissionDenied => Error::PermissionDenied,
            _ => Error::LaunchFailed,
        },
    )?;
    if cancel.is_requested() {
        return Err(Error::Cancelled);
    }
    if result.timed_out {
        return Err(Error::Offline);
    }
    if !result.output.status.success() {
        return Err(failure(&String::from_utf8_lossy(&result.output.stderr)));
    }
    Ok(result.output.stdout)
}

pub(super) fn failure(message: &str) -> Error {
    let text = message.to_ascii_lowercase();
    if ["rate limit", "rate_limit", "429"]
        .iter()
        .any(|v| text.contains(v))
    {
        Error::RateLimit
    } else if [
        "auth login",
        "authentication",
        "401",
        "bad credentials",
        "gh_token",
        "gitlab_token",
        "unauthorized",
        "not logged in",
    ]
    .iter()
    .any(|v| text.contains(v))
    {
        Error::Authentication
    } else if [
        "403",
        "404",
        "forbidden",
        "not_found",
        "could not resolve to a repository",
        "not accessible",
    ]
    .iter()
    .any(|v| text.contains(v))
    {
        Error::Access
    } else if [
        "timeout",
        "error connecting",
        "no such host",
        "connection refused",
        "network is unreachable",
        "dial tcp",
    ]
    .iter()
    .any(|v| text.contains(v))
    {
        Error::Offline
    } else {
        Error::Unavailable
    }
}
