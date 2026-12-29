//! Production memakai metadata paket GitHub. Gitok Dev hanya memeriksa
//! tag di repository pengujian yang dipilih pengguna.

mod download;
mod install;
pub use install::{Installation, PrepareError, Prepared};
mod package;
pub use download::latest_package;
pub use package::{Package, Target};

use std::{fmt, str::FromStr};

use crate::git::{self, GitError};

pub const REPOSITORY: &str = "https://github.com/srctool/gitok";

/// Versi rilis `X.Y.Z`. Pra-rilis seperti `1.0.0-beta` sengaja ditolak supaya
/// tidak pernah ditawarkan sebagai update.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    major: u64,
    minor: u64,
    patch: u64,
}

impl FromStr for Version {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, ()> {
        let mut parts = text.split('.').map(|part| {
            // `u64::from_str` menerima "+1"; tag versi tidak.
            if (part == "0" || !part.starts_with('0'))
                && part.bytes().all(|byte| byte.is_ascii_digit())
            {
                part.parse::<u64>().map_err(|_| ())
            } else {
                Err(())
            }
        });
        let mut next = || parts.next().ok_or(())?;
        let version = Self {
            major: next()?,
            minor: next()?,
            patch: next()?,
        };
        if parts.next().is_some() {
            return Err(());
        }
        Ok(version)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

impl Version {
    /// Halaman rilis di GitHub untuk versi ini.
    pub fn release_url(&self) -> String {
        format!("{REPOSITORY}/releases/tag/v{self}")
    }
}

/// Versi terbaru di `repository` yang lebih tinggi dari `current`, bila ada.
/// Mengakses jaringan.
pub fn check(repository: &str, current: Version) -> Result<Option<Version>, GitError> {
    // Dijalankan di luar proyek pengguna supaya config repo itu tidak ikut
    // berlaku, dan tanpa credential helper karena repo ini publik.
    let output = git::read(
        &std::env::temp_dir(),
        [
            "-c",
            "credential.helper=",
            "ls-remote",
            "--tags",
            "--refs",
            "--",
            repository,
            "v*",
        ],
    )?;
    Ok(latest(&String::from_utf8_lossy(&output)).filter(|version| *version > current))
}

/// Versi tertinggi dari baris `<oid>\trefs/tags/<tag>`.
fn latest(output: &str) -> Option<Version> {
    output
        .lines()
        .filter_map(|line| line.split_once("\trefs/tags/v")?.1.parse().ok())
        .max()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_numerically() {
        let version = |text: &str| text.parse::<Version>().unwrap();
        assert!(version("0.10.0") > version("0.9.9"));
        assert!(version("1.0.0") > version("0.99.99"));
        assert_eq!(version("1.2.3").to_string(), "1.2.3");
    }

    #[test]
    fn only_exact_release_tags_count() {
        for invalid in [
            "",
            "1",
            "1.2",
            "1.2.3.4",
            "1.2.x",
            "1.2.3-beta",
            "+1.2.3",
            "1..3",
            "01.2.3",
            "1.02.3",
            "1.2.03",
        ] {
            assert!(invalid.parse::<Version>().is_err(), "{invalid}");
        }
        let output = "a\trefs/tags/v0.9.0\n\
                      b\trefs/tags/v0.10.0\n\
                      c\trefs/tags/v2.0.0-rc.1\n\
                      d\trefs/tags/version-9.9.9\n\
                      e\trefs/tags/v3\n";
        assert_eq!(latest(output), "0.10.0".parse().ok());
        assert_eq!(latest(""), None);
    }
}
