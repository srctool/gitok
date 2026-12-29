//! Periksa seluruh cakupan sebelum menyusun prompt. Jangan kirim ringkasan
//! sebagian yang dapat memberi kesan bahwa agent sudah melihat semua file.
use crate::{git, paths::path_bytes};
use std::path::Path;

const CHECK_FAILED: &str = "Could not verify file exclusions. No file data was sent to the agent.";
const BLOCKED: &str = "This selection includes a protected file. Choose a different file, stage only safe changes, or use No AI. No file data was sent to the agent.";

fn protected(path: &Path) -> bool {
    path.iter().any(|part| {
        let name = part.to_string_lossy().to_ascii_lowercase();
        let name = name.trim_end_matches([' ', '.']);
        matches!(
            name,
            ".env"
                | ".netrc"
                | ".npmrc"
                | ".pypirc"
                | ".git-credentials"
                | ".ssh"
                | ".aws"
                | "id_rsa"
                | "id_ed25519"
                | "id_ecdsa"
                | "id_dsa"
                | "credentials.json"
                | "secrets.json"
        ) || name.starts_with(".env.")
            || [".key", ".pem", ".p12", ".pfx"]
                .iter()
                .any(|ext| name.ends_with(ext))
    })
}

pub(crate) fn check<'a>(
    repo: &Path,
    paths: impl IntoIterator<Item = &'a Path>,
) -> Result<(), &'static str> {
    let mut input = Vec::new();
    for path in paths {
        if protected(path) {
            return Err(BLOCKED);
        }
        let bytes = path_bytes(path).map_err(|_| CHECK_FAILED)?;
        if bytes.is_empty() || bytes.contains(&0) {
            return Err(CHECK_FAILED);
        }
        input.extend(bytes);
        input.push(0);
    }
    let result = git::ask(
        repo,
        ["check-attr", "-z", "--stdin", "gitok-sensitive"],
        &input,
    )
    .map_err(|_| CHECK_FAILED)?;
    verify(&input, &result)
}

fn verify(input: &[u8], result: &[u8]) -> Result<(), &'static str> {
    let mut fields = result
        .strip_suffix(&[0])
        .ok_or(CHECK_FAILED)?
        .split(|b| *b == 0);
    for path in input
        .strip_suffix(&[0])
        .ok_or(CHECK_FAILED)?
        .split(|b| *b == 0)
    {
        if fields.next() != Some(path) || fields.next() != Some(b"gitok-sensitive") {
            return Err(CHECK_FAILED);
        }
        match fields.next() {
            Some(b"unspecified" | b"unset") => (),
            Some(_) => return Err(BLOCKED),
            None => return Err(CHECK_FAILED),
        }
    }
    if fields.next().is_some() {
        return Err(CHECK_FAILED);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn malformed_attribute_output_blocks_the_request() {
        for output in [
            b"other\0gitok-sensitive\0unset\0".as_slice(),
            b"path\0gitok-sensitive\0unspecified",
            b"path\0gitok-sensitive\0unset\0extra\0",
            b"path\0other\0unset\0",
            b"",
        ] {
            assert_eq!(verify(b"path\0", output), Err(CHECK_FAILED));
        }
    }

    #[test]
    fn protected_names_apply_in_subdirectories() {
        for path in [
            "a/.ENV.local",
            "a/.env",
            ".ssh/config",
            "key.PEM",
            "id_rsa",
            "prod.p12",
        ] {
            assert!(protected(Path::new(path)), "{path}");
        }
        for path in ["environment.rs", "keys.txt", ".environment", "key.pem.md"] {
            assert!(!protected(Path::new(path)), "{path}");
        }
    }
}
