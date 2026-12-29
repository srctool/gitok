//! Replay one file in a disposable Git repository. Running rerere in the user's
//! checkout could rewrite unrelated files and update the index before review.
use super::*;
use crate::paths::path_from_bytes;

pub struct RecordedResolution {
    pub markers: String,
    pub resolved: String,
}

fn regular(path: &Path) -> Option<Vec<u8>> {
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file() || meta.len() > LIMIT as u64 {
        return None;
    }
    fs::read(path).ok()
}

impl Conflict {
    pub fn recorded_resolution(&self, repo: &Path) -> Result<Option<RecordedResolution>, GitError> {
        if self.ours.is_none() || self.theirs.is_none() || self.marker_size > 1024 {
            return Ok(None);
        }
        let raw = git::read(repo, ["rev-parse", "--git-path", "rr-cache"])?;
        let cache = repo.join(path_from_bytes(raw.strip_suffix(b"\n").unwrap_or(&raw)));
        if !cache.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            return Ok(None);
        }
        if git::read(repo, ["config", "--bool", "--get", "rerere.enabled"])
            .is_ok_and(|v| v.trim_ascii() == b"false")
        {
            return Ok(None);
        }
        let temp = tempfile::TempDir::new().map_err(error)?;
        let dir = temp.path();
        let format = git::read(repo, ["rev-parse", "--show-object-format"])?;
        let algorithm = match format.trim_ascii() {
            b"sha1" => "sha1",
            b"sha256" => "sha256",
            _ => return Ok(None),
        };
        git::write(
            dir,
            [
                "init",
                "-q",
                "--template=",
                &format!("--object-format={algorithm}"),
            ],
            vec![],
        )?;
        let index = dir.join(".git/index");
        let run = |args: &[&str], input| git::with_index(dir, &index, args.iter(), input);
        fs::write(
            dir.join(".gitattributes"),
            format!(
                "file -text -filter conflict-marker-size={}\n",
                self.marker_size
            ),
        )
        .map_err(error)?;
        let mut rows = Vec::new();
        for entry in self.stages.split(|c| *c == 0).filter(|s| !s.is_empty()) {
            let info = entry
                .split(|c| *c == b'\t')
                .next()
                .ok_or_else(|| error(CHANGED))?;
            let header = std::str::from_utf8(info).map_err(error)?;
            let oid = header
                .split_whitespace()
                .nth(1)
                .ok_or_else(|| error(CHANGED))?;
            let Some(data) = git::read_up_to(repo, ["cat-file", "blob", oid], LIMIT, false)? else {
                return Ok(None);
            };
            if run(&["hash-object", "-w", "--stdin"], data)?.trim_ascii() != oid.as_bytes() {
                return Ok(None);
            }
            rows.extend_from_slice(info);
            rows.extend_from_slice(b"\tfile\0");
        }
        run(&["update-index", "-z", "--index-info"], rows)?;
        run(
            &[
                "-c",
                "core.hooksPath=.git/no-hooks",
                "checkout",
                "--conflict=merge",
                "--",
                "file",
            ],
            vec![],
        )?;
        let file = dir.join("file");
        let Some(markers) = regular(&file) else {
            return Ok(None);
        };
        let rerere = || {
            run(
                &[
                    "-c",
                    "rerere.enabled=true",
                    "-c",
                    "rerere.autoupdate=false",
                    "rerere",
                ],
                vec![],
            )
        };
        rerere()?;
        // Git computes its own conflict ID, including marker widths and
        // normalization. Import only complete preimage/postimage pairs.
        let generated = dir.join(".git/rr-cache");
        let Some(entry) = fs::read_dir(&generated)
            .map_err(error)?
            .next()
            .transpose()
            .map_err(error)?
        else {
            return Ok(None);
        };
        let recorded = cache.join(entry.file_name());
        if !recorded.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            return Ok(None);
        }
        // Clear the temporary in-progress resolution before introducing
        // the saved versions, so Git considers the conflict new again.
        run(&["-c", "rerere.enabled=true", "rerere", "clear"], vec![])?;
        fs::create_dir_all(entry.path()).map_err(error)?;
        let mut copied = false;
        for variant in 0..32 {
            let suffix = if variant == 0 {
                String::new()
            } else {
                format!(".{variant}")
            };
            let pre = format!("preimage{suffix}");
            let post = format!("postimage{suffix}");
            let (Some(before), Some(after)) = (
                regular(&recorded.join(&pre)),
                regular(&recorded.join(&post)),
            ) else {
                continue;
            };
            fs::write(entry.path().join(pre), before).map_err(error)?;
            fs::write(entry.path().join(post), after).map_err(error)?;
            copied = true;
        }
        if !copied {
            return Ok(None);
        }
        rerere()?;
        let Some(resolved) = regular(&file) else {
            return Ok(None);
        };
        if resolved == markers {
            return Ok(None);
        }
        let resolved = self.result(&text(resolved)?)?;
        Ok(Some(RecordedResolution {
            markers: text(markers)?,
            resolved,
        }))
    }
}
