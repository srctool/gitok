//! Permintaan publik ke GitHub tanpa konfigurasi curl pengguna, kredensial Git,
//! atau token gh. Unduhan dibatasi saat dibaca, juga tanpa Content-Length.
use super::{Package, Target, Version};
use crate::environment;
use std::{
    fs::File,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const LATEST: &str = "https://api.github.com/repos/srctool/gitok/releases/latest";
const UNAVAILABLE: &str = "Could not contact GitHub. Check the connection and try again.";
const INTERRUPTED: &str = "The update download did not finish. Please try again.";

fn curl() -> Result<PathBuf, &'static str> {
    #[cfg(windows)]
    let path = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_default()
        .join("System32/curl.exe");
    #[cfg(not(windows))]
    let path = PathBuf::from("/usr/bin/curl");
    if !path.is_absolute() || !path.is_file() {
        return Err("The system curl executable is unavailable.");
    }
    Ok(path)
}

fn fetch(url: &str, output: impl Write, limit: u64, timeout: &str) -> Result<(), &'static str> {
    let mut command = Command::new(curl()?);
    command
        .args([
            "--disable",
            "--silent",
            "--fail",
            "--location",
            "--max-redirs",
            "4",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--connect-timeout",
            "10",
            "--max-time",
            timeout,
            "--user-agent",
            "Gitok-Updater",
            "--url",
            url,
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped());
    environment::detach(&mut command);
    let mut child = environment::hearing_signals(|| command.spawn()).map_err(|_| UNAVAILABLE)?;
    let result = copy_bounded(child.stdout.take().unwrap(), output, limit);
    if result.is_err() {
        let _ = child.kill();
    }
    let status = child.wait().map_err(|_| INTERRUPTED)?;
    result?;
    if !status.success() {
        return Err(UNAVAILABLE);
    }
    Ok(())
}

fn copy_bounded(source: impl Read, mut output: impl Write, limit: u64) -> Result<(), &'static str> {
    let count = io::copy(&mut source.take(limit + 1), &mut output).map_err(|_| INTERRUPTED)?;
    if count > limit {
        return Err("The server sent more data than expected.");
    }
    Ok(())
}

/// Hanya dipanggil dari Gitok production. Gitok Dev tetap memakai repo uji lokal.
pub fn latest_package(current: Version, target: Target) -> Result<Option<Package>, &'static str> {
    let mut metadata = Vec::new();
    fetch(LATEST, &mut metadata, 2 * 1024 * 1024, "30")?;
    Package::select(&metadata, current, target)
}

impl Package {
    pub(super) fn download(self, path: &Path) -> Result<(), &'static str> {
        const WRITE: &str = "Could not save the update. Check free space and folder permissions.";
        let mut file = File::create_new(path).map_err(|_| WRITE)?;
        fetch(&self.url(), &mut file, self.size, "300")?;
        file.sync_all().map_err(|_| WRITE)?;
        drop(file);
        self.verify(File::open(path).map_err(|_| WRITE)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn response_is_bounded_without_a_content_length() {
        let mut output = Vec::new();
        assert!(copy_bounded(io::repeat(0), &mut output, 32).is_err());
        assert_eq!(output.len(), 33);
        copy_bounded(&b"test"[..], io::sink(), 4).unwrap();
    }
}
