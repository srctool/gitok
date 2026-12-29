//! Baca satu tingkat pohon Git tanpa checkout atau perubahan index.
use crate::{GitError, file_history::check_oid, git, paths::path_from_bytes};
use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug)]
pub struct TreeEntry {
    pub name: PathBuf,
    pub oid: String,
    pub kind: TreeKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeKind {
    Folder,
    File,
    Submodule,
}

pub fn browse_tree(repo: &Path, oid: &str) -> Result<Vec<TreeEntry>, GitError> {
    check_oid(oid)?;
    let raw = git::read(repo, ["ls-tree", "-z", oid, "--"])?;
    let mut entries = Vec::new();
    for record in raw.split(|b| *b == 0).filter(|r| !r.is_empty()) {
        let invalid = || GitError::Failed("Invalid Git tree entry.".into());
        let tab = record
            .iter()
            .position(|b| *b == b'\t')
            .ok_or_else(invalid)?;
        let header = std::str::from_utf8(&record[..tab]).map_err(|_| invalid())?;
        let mut parts = header.split_whitespace().skip(1);
        let kind = match parts.next() {
            Some("tree") => TreeKind::Folder,
            Some("blob") => TreeKind::File,
            Some("commit") => TreeKind::Submodule,
            _ => return Err(invalid()),
        };
        let oid = parts.next().ok_or_else(invalid)?;
        check_oid(oid)?;
        entries.push(TreeEntry {
            name: path_from_bytes(&record[tab + 1..]),
            oid: oid.into(),
            kind,
        });
    }
    entries.sort_by_key(|e| e.kind != TreeKind::Folder);
    Ok(entries)
}

const PREVIEW_LIMIT: usize = 512 * 1024;

fn preview(bytes: Option<Vec<u8>>) -> Result<String, GitError> {
    let bytes = bytes.ok_or_else(|| GitError::Failed("Preview exceeds 512 KiB.".into()))?;
    if bytes.contains(&0) {
        return Err(GitError::Failed("Binary file. No text preview.".into()));
    }
    String::from_utf8(bytes).map_err(|_| GitError::Failed("Preview requires UTF-8 text.".into()))
}

pub fn browse_blob(repo: &Path, oid: &str) -> Result<String, GitError> {
    check_oid(oid)?;
    preview(git::read_up_to(
        repo,
        ["cat-file", "blob", oid],
        PREVIEW_LIMIT,
        false,
    )?)
}

pub fn browse_diff(repo: &Path, commit: &str, path: &Path) -> Result<String, GitError> {
    check_oid(commit)?;
    crate::paths::path_bytes(path)?;
    if path.as_os_str().is_empty()
        || path
            .components()
            .any(|c| !matches!(c, std::path::Component::Normal(_)))
    {
        return Err(GitError::Failed("Select a repository file.".into()));
    }
    let args = [
        "--literal-pathspecs",
        "diff",
        "--no-color",
        "--no-ext-diff",
        "--no-textconv",
        "--no-renames",
        commit,
        "--",
    ];
    let args = args.iter().map(OsStr::new).chain([path.as_os_str()]);
    preview(git::read_up_to(repo, args, PREVIEW_LIMIT, false)?)
}
