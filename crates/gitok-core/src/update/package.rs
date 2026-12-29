//! Metadata rilis production. Jangan mengikuti URL, nama file atau perintah
//! dari metadata. Bentuk URL sendiri dari versi dan target yang sudah dikenal.
use super::{REPOSITORY, Version};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::io::Read;

const MAX_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Mac,
    Windows,
    Portable,
    Linux,
    AppImage,
}

impl Target {
    pub(super) fn name(self, version: Version) -> String {
        let suffix = match self {
            Self::Mac => "macos-universal.zip",
            Self::Windows => "windows-x64.zip",
            Self::Portable => "windows-x64-portable.zip",
            Self::Linux => "linux-x86_64.tar.gz",
            Self::AppImage => "linux-x86_64.AppImage",
        };
        format!("Gitok-{version}-{suffix}")
    }
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    state: String,
    size: u64,
    digest: Option<String>,
    browser_download_url: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Package {
    pub(super) target: Target,
    pub(super) version: Version,
    pub(super) size: u64,
    digest: [u8; 32],
}

impl Package {
    pub fn version(self) -> Version {
        self.version
    }

    pub(super) fn url(self) -> String {
        let name = self.target.name(self.version);
        format!("{REPOSITORY}/releases/download/v{}/{name}", self.version)
    }

    pub(super) fn select(
        metadata: &[u8],
        current: Version,
        target: Target,
    ) -> Result<Option<Self>, &'static str> {
        const INVALID: &str = "GitHub returned incomplete or inconsistent release information.";
        let release: Release = serde_json::from_slice(metadata).map_err(|_| INVALID)?;
        let Some(version) = release
            .tag_name
            .strip_prefix('v')
            .and_then(|v| v.parse().ok())
        else {
            return Ok(None);
        };
        if release.draft || release.prerelease || version <= current {
            return Ok(None);
        }
        let name = target.name(version);
        let mut matches = release.assets.into_iter().filter(|a| a.name == name);
        let Some(asset) = matches.next() else {
            return Ok(None);
        };
        if matches.next().is_some()
            || asset.state != "uploaded"
            || !(1..=MAX_BYTES).contains(&asset.size)
        {
            return Err(INVALID);
        }
        let hex = asset
            .digest
            .as_deref()
            .and_then(|s| s.strip_prefix("sha256:"))
            .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or(INVALID)?;
        let mut digest = [0; 32];
        for (byte, pair) in digest.iter_mut().zip(hex.as_bytes().as_chunks::<2>().0) {
            *byte = u8::from_str_radix(std::str::from_utf8(pair).map_err(|_| INVALID)?, 16)
                .map_err(|_| INVALID)?;
        }
        let package = Self {
            version,
            target,
            size: asset.size,
            digest,
        };
        if asset.browser_download_url != package.url() {
            return Err(INVALID);
        }
        Ok(Some(package))
    }

    pub(super) fn verify(self, mut source: impl Read) -> Result<(), &'static str> {
        let mut hash = Sha256::new();
        let mut size = 0;
        let mut buf = [0; 65536];
        loop {
            let n = source
                .read(&mut buf)
                .map_err(|_| "Could not read the downloaded package.")?;
            if n == 0 {
                break;
            }
            size += n as u64;
            if size > self.size {
                return Err("The update is larger than expected.");
            }
            hash.update(&buf[..n]);
        }
        if size != self.size {
            return Err("The update download was interrupted.");
        }
        if hash.finalize()[..] != self.digest {
            return Err("The download does not match the SHA-256 digest on GitHub.");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn release(target: Target) -> Value {
        let name = target.name("1.2.3".parse().unwrap());
        json!({
            "tag_name": "v1.2.3", "draft": false, "prerelease": false,
            "assets": [{
                "name": name, "state": "uploaded", "size": 3,
                "browser_download_url": format!("{REPOSITORY}/releases/download/v1.2.3/{name}"),
                "digest": "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
            }]
        })
    }

    fn select(value: &Value, target: Target) -> Result<Option<Package>, &'static str> {
        Package::select(
            value.to_string().as_bytes(),
            "1.2.2".parse().unwrap(),
            target,
        )
    }

    #[test]
    fn exact_package_and_complete_verified_bytes_are_required() {
        let targets = [
            Target::Mac,
            Target::Windows,
            Target::Portable,
            Target::Linux,
            Target::AppImage,
        ];
        for target in targets {
            let value = release(target);
            for other in targets {
                let found = select(&value, other).unwrap();
                assert_eq!(found.is_some(), target == other);
            }
            let package = select(&value, target).unwrap().unwrap();
            package.verify(&b"abc"[..]).unwrap();
            for bytes in [b"ab".as_slice(), b"abcd", b"abd"] {
                assert!(package.verify(bytes).is_err());
            }
        }
    }

    #[test]
    fn never_offer_same_older_preview_or_missing_packages() {
        for tag in ["v1.2.2", "v0.9.0", "v1.2.3-beta", "v01.2.3", "1.2.3"] {
            let mut meta = release(Target::Mac);
            meta["tag_name"] = json!(tag);
            assert_eq!(select(&meta, Target::Mac), Ok(None));
        }
        for field in ["draft", "prerelease"] {
            let mut meta = release(Target::Mac);
            meta[field] = json!(true);
            assert_eq!(select(&meta, Target::Mac), Ok(None));
        }
        let mut meta = release(Target::Mac);
        meta["assets"] = json!([]);
        assert_eq!(select(&meta, Target::Mac), Ok(None));
    }

    #[test]
    fn invalid_metadata_never_selects_a_download() {
        for (field, value) in [
            (
                "browser_download_url",
                json!("https://example.invalid/file"),
            ),
            ("digest", Value::Null),
            ("digest", json!("sha256:abcd")),
            ("digest", json!(format!("sha256:{}", "zz".repeat(32)))),
            ("size", json!(0)),
            ("size", json!(MAX_BYTES + 1)),
            ("state", json!("new")),
        ] {
            let mut meta = release(Target::Linux);
            meta["assets"][0][field] = value;
            assert!(select(&meta, Target::Linux).is_err());
        }
        let mut meta = release(Target::Linux);
        let duplicate = meta["assets"][0].clone();
        meta["assets"].as_array_mut().unwrap().push(duplicate);
        assert!(select(&meta, Target::Linux).is_err());
    }
}
