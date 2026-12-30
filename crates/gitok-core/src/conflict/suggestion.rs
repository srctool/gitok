//! A merge suggestion is never written back to the index or working tree.
use super::{CHANGED, Conflict, LIMIT, UNSUPPORTED, error, has_markers, text};
use crate::{Cancel, GitError, environment, git, git_tools, process};
use std::{fs, path::Path, time::Duration};

pub struct Suggestion {
    pub result: String,
    pub patch: String,
    pub remaining: usize,
}

impl Conflict {
    pub fn can_suggest(&self) -> bool {
        self.base_oid.is_some()
            && self.ours.is_some()
            && self.theirs.is_some()
            && self.marker_size <= 128
    }

    pub fn suggest(
        &self,
        repo: &Path,
        approved: &Path,
        draft: &str,
        cancel: &Cancel,
    ) -> Result<Suggestion, GitError> {
        const FAILED: &str =
            "Mergiraf could not prepare a suggestion. Continue with the conflict editor.";
        if !self.can_suggest() {
            return Err(error(
                "A suggestion requires the base and both sides of a text conflict.",
            ));
        }
        if draft.len() > LIMIT {
            return Err(error(UNSUPPORTED));
        }
        if cancel.is_requested() || &Self::read(repo, &self.path)? != self {
            return Err(error(CHANGED));
        }
        if git_tools::available(git_tools::MERGIRAF, repo).as_deref() != Some(approved) {
            return Err(error(
                "Mergiraf is missing or moved. Check its installation in Git Tools.",
            ));
        }
        let oid = self.base_oid.as_deref().ok_or_else(|| error(CHANGED))?;
        let base = text(
            git::read_up_to(repo, ["cat-file", "blob", oid], LIMIT, false)?
                .ok_or_else(|| error(UNSUPPORTED))?,
        )?;
        let mut builder = tempfile::Builder::new();
        builder.prefix("gitok-suggestion-");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            builder.permissions(fs::Permissions::from_mode(0o700));
        }
        let dir = builder.tempdir().map_err(error)?;
        let path = dir.path();
        for (file, content) in [
            ("base", base.as_str()),
            ("ours", self.ours().unwrap()),
            ("theirs", self.theirs().unwrap()),
        ] {
            fs::write(path.join(file), content).map_err(error)?;
        }
        let name = self
            .path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| error(UNSUPPORTED))?;
        let mut cmd = environment::program_command(approved);
        cmd.current_dir(path).env_clear();
        for key in ["PATH", "SystemRoot", "WINDIR"] {
            if let Some(value) = std::env::var_os(key) {
                cmd.env(key, value);
            }
        }
        // Even without --git, Mergiraf can store successful results for review.
        for key in [
            "HOME",
            "USERPROFILE",
            "APPDATA",
            "LOCALAPPDATA",
            "XDG_DATA_HOME",
            "XDG_CACHE_HOME",
            "XDG_CONFIG_HOME",
            "TEMP",
            "TMP",
            "TMPDIR",
        ] {
            cmd.env(key, path);
        }
        cmd.args(["merge", "--compact=false", "--conflict-marker-size"])
            .arg(self.marker_size.to_string())
            .arg(format!("--path-name={name}"))
            .args([
                "-s", "Base", "-x", "Ours", "-y", "Theirs", "base", "ours", "theirs",
            ]);
        environment::detach(&mut cmd);
        environment::own_group(&mut cmd);
        let run = process::run(cmd, &[], Some(cancel), Some(Duration::from_secs(30)))
            .map_err(|_| error(FAILED))?;
        if run.timed_out || cancel.is_requested() {
            return Err(error(FAILED));
        }
        let result = text(run.output.stdout)?;
        let markers = has_markers(result.as_bytes(), self.marker_size);
        let remaining = result
            .split('\n')
            .filter(|line| line.starts_with('<') && has_markers(line.as_bytes(), self.marker_size))
            .count();
        match (run.output.status.code(), markers) {
            (Some(0), false) => (),
            (Some(1), true) if remaining > 0 => (),
            _ => return Err(error(FAILED)),
        }
        let patch = Self::patch("editor", draft, &result)?;
        if &Self::read(repo, &self.path)? != self {
            return Err(error(CHANGED));
        }
        Ok(Suggestion {
            result,
            patch,
            remaining,
        })
    }
}
