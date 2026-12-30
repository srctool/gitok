//! Resolusi konflik teks. Simpan kedua sisi index dan salinan file kerja
//! agar perubahan dari editor lain tidak tertimpa saat pengguna menyetujui.
mod memory;
mod suggestion;
use crate::{
    GitError, RepoStatus, git,
    paths::path_bytes,
    stage,
    versions::{FileContent, worktree},
};
pub use memory::RecordedResolution;
use std::{
    ffi::OsStr,
    fs,
    io::Write as _,
    path::{Path, PathBuf},
};
pub use suggestion::Suggestion;

const LIMIT: usize = 512 * 1024;
const CHANGED: &str =
    "The conflict or working file changed. Reopen it to review the latest version.";
const UNSUPPORTED: &str =
    "Use an external editor for binary files, links, files larger than 512 KiB or non-UTF-8 text.";

#[derive(Debug, PartialEq, Eq)]
pub struct Conflict {
    path: PathBuf,
    stages: Vec<u8>,
    base_oid: Option<String>,
    marker_size: usize,
    working: String,
    ours: Option<String>,
    theirs: Option<String>,
    permissions: fs::Permissions,
}

fn error(message: impl ToString) -> GitError {
    GitError::Failed(message.to_string())
}

pub(crate) fn marker_size(repo: &Path, path: &Path) -> Result<usize, GitError> {
    let args = ["check-attr", "-z", "conflict-marker-size", "--"];
    let attr = git::read(repo, args.iter().map(OsStr::new).chain([path.as_os_str()]))?;
    Ok(attr
        .split(|b| *b == 0)
        .nth(2)
        .and_then(|value| std::str::from_utf8(value).ok())
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|size| *size > 0)
        .unwrap_or(7))
}

/// Periksa tiap penanda secara terpisah. Pembuka bisa sudah dihapus
/// sementara pemisah, sisi dasar atau penutup masih ada.
pub(crate) fn has_markers(content: &[u8], width: usize) -> bool {
    content.split(|b| *b == b'\n').any(|bytes| {
        let Some(&first @ (b'<' | b'>' | b'|' | b'=')) = bytes.first() else {
            return false;
        };
        let count = bytes.iter().take_while(|&&b| b == first).count();
        count == width && bytes.get(count).is_none_or(u8::is_ascii_whitespace)
    })
}

fn text(bytes: Vec<u8>) -> Result<String, GitError> {
    if bytes.len() > LIMIT || bytes.contains(&0) {
        return Err(error(UNSUPPORTED));
    }
    String::from_utf8(bytes).map_err(|_| error(UNSUPPORTED))
}

impl Conflict {
    pub fn read(repo: &Path, path: &Path) -> Result<Self, GitError> {
        let name = path_bytes(path)?;
        let args = ["--literal-pathspecs", "ls-files", "-u", "-z", "--"];
        let stages = git::read(repo, args.iter().map(OsStr::new).chain([path.as_os_str()]))?;
        let mut base_oid = None;
        let mut ours = None;
        let mut theirs = None;
        for entry in stages.split(|b| *b == 0).filter(|s| !s.is_empty()) {
            let tab = entry
                .iter()
                .position(|b| *b == b'\t')
                .ok_or_else(|| error(CHANGED))?;
            if entry[tab + 1..] != name {
                return Err(error(CHANGED));
            }
            let info = std::str::from_utf8(&entry[..tab]).map_err(error)?;
            let mut parts = info.split_whitespace();
            if !matches!(parts.next(), Some("100644" | "100755")) {
                return Err(error(UNSUPPORTED));
            }
            let oid = parts.next().ok_or_else(|| error(CHANGED))?;
            let side = match parts.next() {
                Some("1") => {
                    base_oid = Some(oid.to_owned());
                    continue;
                }
                Some("2") => &mut ours,
                Some("3") => &mut theirs,
                _ => continue,
            };
            let bytes = git::read_up_to(repo, ["cat-file", "blob", oid], LIMIT, false)?
                .ok_or_else(|| error(UNSUPPORTED))?;
            *side = Some(text(bytes)?);
        }
        if ours.is_none() && theirs.is_none() {
            return Err(error(CHANGED));
        }
        let working = match worktree(repo, path) {
            FileContent::Bytes(bytes) => text(bytes)?,
            FileContent::Missing => {
                return Err(error(
                    "The working file was deleted. Use Mark as resolved to keep the deletion.",
                ));
            }
            _ => return Err(error(UNSUPPORTED)),
        };
        let permissions = fs::symlink_metadata(repo.join(path))
            .map_err(error)?
            .permissions();
        let marker_size = marker_size(repo, path)?;
        Ok(Self {
            marker_size,
            path: path.to_owned(),
            stages,
            base_oid,
            working,
            ours,
            theirs,
            permissions,
        })
    }

    pub fn ours(&self) -> Option<&str> {
        self.ours.as_deref()
    }
    pub fn theirs(&self) -> Option<&str> {
        self.theirs.as_deref()
    }
    pub fn working(&self) -> &str {
        &self.working
    }
    pub fn path(&self) -> &Path {
        &self.path
    }

    fn result(&self, edited: &str) -> Result<String, GitError> {
        if has_markers(edited.as_bytes(), self.marker_size) {
            return Err(error(
                "Remove the remaining conflict markers before resolving.",
            ));
        }
        let mut result = edited.to_owned();
        if self.working.contains("\r\n") && !self.working.replace("\r\n", "").contains('\n') {
            result = result.replace("\r\n", "\n").replace('\n', "\r\n");
        }
        text(result.into_bytes())
    }

    pub fn preview(&self, edited: &str, against_theirs: bool) -> Result<String, GitError> {
        let result = self.result(edited)?;
        let (label, before) = if against_theirs {
            ("theirs", self.theirs())
        } else {
            ("ours", self.ours())
        };
        Self::patch(label, before.unwrap_or_default(), &result)
    }

    fn patch(label: &str, before: &str, result: &str) -> Result<String, GitError> {
        let dir = crate::git_tools::temporary_directory().map_err(error)?;
        fs::write(dir.path().join(label), before).map_err(error)?;
        fs::write(dir.path().join("result"), result).map_err(error)?;
        let patch = git::read_up_to(
            dir.path(),
            [
                "diff",
                "--no-index",
                "--no-ext-diff",
                "--no-textconv",
                "--no-color",
                "--",
                label,
                "result",
            ],
            LIMIT * 4,
            true,
        )?
        .ok_or_else(|| error("The preview is too large."))?;
        Ok(String::from_utf8_lossy(&patch).into_owned())
    }

    pub fn resolve(&self, repo: &Path, edited: &str) -> Result<(), GitError> {
        let result = self.result(edited)?;
        let change = RepoStatus::read(repo)?
            .conflicts
            .into_iter()
            .find(|c| c.path == self.path)
            .ok_or_else(|| error(CHANGED))?;
        if &Self::read(repo, &self.path)? != self {
            return Err(error(CHANGED));
        }
        if self.permissions.readonly() {
            return Err(error("The working file is read-only."));
        }
        if result != self.working {
            let target = repo.join(&self.path);
            let mut temp =
                tempfile::NamedTempFile::new_in(target.parent().unwrap()).map_err(error)?;
            temp.write_all(result.as_bytes()).map_err(error)?;
            temp.as_file()
                .set_permissions(self.permissions.clone())
                .map_err(error)?;
            temp.as_file().sync_all().map_err(error)?;
            if &Self::read(repo, &self.path)? != self {
                return Err(error(CHANGED));
            }
            temp.persist(&target).map_err(error)?;
        }
        let saved = Self::read(repo, &self.path)?;
        if saved.working != result || saved.stages != self.stages {
            return Err(error(CHANGED));
        }
        stage(repo, &[change])
            .map_err(|e| error(format!("The result was saved but could not be staged. {e}")))
    }
}
