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

pub(super) type Fetch<'a> =
    dyn Fn(&str, &mut dyn Write, u64, &str) -> Result<(), &'static str> + 'a;

pub(super) fn fetch(
    url: &str,
    output: &mut dyn Write,
    limit: u64,
    timeout: &str,
) -> Result<(), &'static str> {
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
    latest_with(current, target, &fetch)
}

pub(super) fn latest_with(
    current: Version,
    target: Target,
    transfer: &Fetch<'_>,
) -> Result<Option<Package>, &'static str> {
    let mut metadata = Vec::new();
    transfer(LATEST, &mut metadata, 2 * 1024 * 1024, "30")?;
    Package::select(&metadata, current, target)
}

impl Package {
    pub(super) fn download(self, path: &Path, transfer: &Fetch<'_>) -> Result<(), &'static str> {
        const WRITE: &str = "Could not save the update. Check free space and folder permissions.";
        let mut file = File::create_new(path).map_err(|_| WRITE)?;
        transfer(&self.url(), &mut file, self.size, "300")?;
        file.sync_all().map_err(|_| WRITE)?;
        drop(file);
        self.verify(File::open(path).map_err(|_| WRITE)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires public GitHub access and downloads the historical macOS ZIP without running it"]
    fn github_release_matches_recorded_digest() {
        let mut metadata = Vec::new();
        fetch(
            "https://api.github.com/repos/srctool/gitok/releases/tags/v0.2.0",
            &mut metadata,
            2 * 1024 * 1024,
            "30",
        )
        .unwrap();
        let package = Package::select(&metadata, "0.1.0".parse().unwrap(), Target::Mac)
            .unwrap()
            .expect("missing macOS asset");
        assert_eq!(package.version().to_string(), "0.2.0");
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("release.zip");
        package.download(&path, &fetch).unwrap();
        use sha2::{Digest, Sha256};
        assert_eq!(
            Sha256::digest(std::fs::read(path).unwrap())
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>(),
            "a596e9bcee0623f4ce8f54fa9530f23dc6edcb8366fb72175b7c226272cfb395"
        );
    }

    #[test]
    fn response_is_bounded_without_a_content_length() {
        let mut output = Vec::new();
        assert!(copy_bounded(io::repeat(0), &mut output, 32).is_err());
        assert_eq!(output.len(), 33);
        copy_bounded(&b"test"[..], io::sink(), 4).unwrap();
    }
}
