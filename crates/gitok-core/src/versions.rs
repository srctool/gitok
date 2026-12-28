//! Isi asli kedua sisi diff untuk pratinjau biner, tanpa filter atau textconv.

use std::{
    ffi::OsString,
    fs::{self, File},
    io::Read as _,
    path::{Component, Path},
};

use crate::{Area, Change, ChangeKind, Commit, git};

const LIMIT: usize = 16 * 1024 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub enum FileContent {
    Missing,
    Unavailable,
    TooLarge,
    Bytes(Vec<u8>),
}

fn blob(repo: &Path, prefix: &str, path: &Path) -> FileContent {
    let mut object = OsString::from(prefix);
    object.push(path);
    match git::read_up_to(
        repo,
        ["cat-file".into(), "blob".into(), object],
        LIMIT,
        false,
    ) {
        Ok(Some(bytes)) => FileContent::Bytes(bytes),
        Ok(None) => FileContent::TooLarge,
        Err(_) => FileContent::Unavailable,
    }
}

pub(crate) fn worktree(repo: &Path, path: &Path) -> FileContent {
    // Jangan ikuti symlink atau membaca perangkat/FIFO sebagai gambar.
    if path
        .components()
        .any(|part| !matches!(part, Component::Normal(_)))
        || path
            .ancestors()
            .skip(1)
            .filter(|p| !p.as_os_str().is_empty())
            .any(|p| !fs::symlink_metadata(repo.join(p)).is_ok_and(|meta| meta.is_dir()))
    {
        return FileContent::Unavailable;
    }
    let file = repo.join(path);
    let Ok(meta) = fs::symlink_metadata(&file) else {
        return FileContent::Unavailable;
    };
    if !meta.is_file() {
        return FileContent::Unavailable;
    }
    if meta.len() > LIMIT as u64 {
        return FileContent::TooLarge;
    }
    let mut bytes = Vec::new();
    match File::open(file).and_then(|file| file.take(LIMIT as u64 + 1).read_to_end(&mut bytes)) {
        Ok(n) if n <= LIMIT => FileContent::Bytes(bytes),
        Ok(_) => FileContent::TooLarge,
        Err(_) => FileContent::Unavailable,
    }
}

fn before(repo: &Path, prefix: &str, change: &Change) -> FileContent {
    if matches!(change.kind, ChangeKind::Added | ChangeKind::Untracked) {
        return FileContent::Missing;
    }
    let path = change.original.as_deref().unwrap_or(&change.path);
    blob(repo, prefix, path)
}

/// Versi sebelum dan sesudah, dengan pembanding yang sama seperti [`crate::diff`].
pub fn versions(repo: &Path, area: Area, change: &Change) -> [FileContent; 2] {
    let prefix = match area {
        Area::Staged => "HEAD:",
        Area::Unstaged => ":0:",
        Area::Conflicts => ":2:",
    };
    let old = before(repo, prefix, change);
    let new = if change.kind == ChangeKind::Deleted {
        FileContent::Missing
    } else if area == Area::Staged {
        blob(repo, ":0:", &change.path)
    } else {
        worktree(repo, &change.path)
    };
    [old, new]
}

/// Versi sebelum dan sesudah commit atau stash.
pub fn commit_versions(repo: &Path, commit: &Commit, change: &Change) -> [FileContent; 2] {
    let old = match commit.parents.first() {
        Some(parent) => before(repo, &format!("{parent}:"), change),
        None => FileContent::Missing,
    };
    let new = if change.kind == ChangeKind::Deleted {
        FileContent::Missing
    } else {
        let oid = if change.kind == ChangeKind::Untracked {
            commit.untracked().unwrap_or(&commit.oid)
        } else {
            &commit.oid
        };
        blob(repo, &format!("{oid}:"), &change.path)
    };
    [old, new]
}

impl crate::Comparison {
    pub fn versions(&self, repo: &Path, change: &Change) -> [FileContent; 2] {
        let old = before(repo, &format!("{}:", self.before().oid), change);
        let new = if change.kind == ChangeKind::Deleted {
            FileContent::Missing
        } else {
            blob(repo, &format!("{}:", self.after().oid), &change.path)
        };
        [old, new]
    }
}

/// Cari baris yang dibaca di diff pada file biasa di worktree.
/// Bila bergeser, hanya satu kecocokan yang aman untuk dipilih.
pub fn reviewed_line(repo: &Path, path: &Path, number: usize, expected: &str) -> Option<usize> {
    let FileContent::Bytes(bytes) = worktree(repo, path) else {
        return None;
    };
    let text = std::str::from_utf8(&bytes).ok()?;
    let mut found = None;
    let mut ambiguous = false;
    for (i, line) in text.lines().enumerate() {
        if line != expected {
            continue;
        }
        if i + 1 == number {
            return Some(number);
        }
        if found.replace(i + 1).is_some() {
            ambiguous = true;
        }
    }
    if ambiguous || expected.trim().is_empty() {
        None
    } else {
        found
    }
}
