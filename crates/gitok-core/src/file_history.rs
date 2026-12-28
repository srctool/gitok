//! Riwayat dan asal baris pada satu versi file. Selalu pakai hash yang
//! ditinjau agar perpindahan HEAD tidak mengubah isi di tengah pembacaan.

use std::{
    collections::HashMap,
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
    sync::Arc,
};

use crate::{Change, Commit, GitError, git, history, paths::path_from_bytes};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileRevision {
    pub commit: Commit,
    /// Nama lama dan baru pada commit ini, termasuk rename di masa lalu.
    pub change: Change,
}

#[derive(Debug, PartialEq, Eq)]
pub struct FileHistory {
    pub revisions: Vec<FileRevision>,
    pub has_more: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct BlameLine {
    pub oid: Arc<str>,
    pub author: Arc<str>,
    pub text: String,
}

pub(crate) fn check_oid(oid: &str) -> Result<(), GitError> {
    if matches!(oid.len(), 40 | 64) && oid.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(())
    } else {
        Err(GitError::Failed("Select a commit by its full hash.".into()))
    }
}

pub fn commit_by_oid(repo: &Path, oid: &str) -> Result<Commit, GitError> {
    check_oid(oid)?;
    history::commits(repo, &["--no-walk", oid])?
        .pop()
        .ok_or_else(|| GitError::Failed("This commit is no longer available.".into()))
}

/// Daftar file yang sudah masuk commit, termasuk yang kini dihapus dari index.
pub fn committed_files(repo: &Path, oid: &str) -> Result<Vec<PathBuf>, GitError> {
    check_oid(oid)?;
    let output = git::read(repo, ["ls-tree", "-r", "-z", oid, "--"])?;
    Ok(output
        .split(|b| *b == 0)
        .filter_map(|record| {
            let tab = record.iter().position(|b| *b == b'\t')?;
            let kind = record[..tab].split(|b| *b == b' ').nth(1)?;
            (kind == b"blob").then(|| path_from_bytes(&record[tab + 1..]))
        })
        .collect())
}

/// `--follow` memilih satu file berikut nama sebelumnya. Setiap path
/// dipisah NUL agar tab dan baris baru pada nama file tetap utuh.
pub fn file_history(
    repo: &Path,
    oid: &str,
    path: &Path,
    limit: usize,
) -> Result<FileHistory, GitError> {
    check_oid(oid)?;
    let mut count = limit.saturating_add(1);
    loop {
        let (mut revisions, scanned) = read_history(repo, oid, path, count)?;
        let has_more = revisions.len() > limit;
        if has_more || scanned < count {
            revisions.truncate(limit);
            return Ok(FileHistory {
                revisions,
                has_more,
            });
        }
        // Git ikut menghitung merge tanpa perubahan pada file ini.
        // Baca lebih jauh hanya jika halaman belum lengkap.
        count = count.saturating_mul(2);
    }
}

fn read_history(
    repo: &Path,
    oid: &str,
    path: &Path,
    count: usize,
) -> Result<(Vec<FileRevision>, usize), GitError> {
    let count = format!("--max-count={count}");
    let options = [
        "--follow",
        "--find-renames",
        "--raw",
        "--no-ext-diff",
        "--no-textconv",
        // Proses anak sebelum induk. Diff gabungan hanya menyertakan hasil
        // merge yang berbeda dari semua induk. Dengan begitu rename di branch
        // asal tetap terbaca dan tidak dianggap sebagai penghapusan.
        "--topo-order",
        "-c",
        &count,
        oid,
        "--",
    ];
    let args = history::LOG_OPTIONS
        .iter()
        .chain(&options)
        .map(OsStr::new)
        .chain([path.as_os_str()]);
    let output = git::read(repo, args)?;
    let mut fields = output.split(|b| *b == 0).peekable();
    let mut revisions = Vec::new();
    let mut tracked = path.to_owned();
    let mut scanned = 0;
    while fields.peek().is_some_and(|field| !field.is_empty()) {
        let data = fields
            .by_ref()
            .take(history::FIELDS)
            .map(String::from_utf8_lossy)
            .collect::<Vec<_>>();
        let record = data.iter().map(|s| s.as_ref()).collect::<Vec<_>>();
        let commit = history::parse_commit(&record)?;
        scanned += 1;
        // Git memakai NUL sebelum diff gabungan, baris baru untuk diff biasa.
        // Merge yang hanya menerima perubahan dari satu sisi tidak punya diff.
        if commit.is_merge()
            && fields.next_if(|field| field.is_empty()).is_some()
            && !fields.peek().is_some_and(|field| field.starts_with(b"::"))
        {
            continue;
        }
        let Some(first) = fields.next() else {
            return Err(GitError::Unexpected(
                "Missing file change in history.".into(),
            ));
        };
        let header = first.strip_prefix(b"\n").unwrap_or(first);
        // Jika path ini dulu folder, Git juga menuliskan anak-anaknya.
        let mut change = history::parse_change(header, &mut fields)?;
        while let Some(header) = fields.next_if(|field| field.starts_with(b":")) {
            let other = history::parse_change(header, &mut fields)?;
            if other.path == tracked {
                change = other;
            }
        }
        if change.path == tracked {
            if let Some(original) = &change.original {
                tracked.clone_from(original);
            }
            revisions.push(FileRevision { commit, change });
        }
    }
    Ok((revisions, scanned))
}

pub fn blame(repo: &Path, oid: &str, path: &Path) -> Result<Vec<BlameLine>, GitError> {
    check_oid(oid)?;
    let large = || GitError::Failed("This file is too large to show line history.".into());
    let mut object = OsString::from(format!("{oid}:"));
    object.push(path);
    let blob = git::read_up_to(
        repo,
        ["cat-file".into(), "blob".into(), object],
        4 * 1024 * 1024,
        false,
    )?
    .ok_or_else(large)?;
    if blob.contains(&0) {
        return Err(GitError::Failed(
            "Blame is only available for text files.".into(),
        ));
    }
    let options = [
        "--literal-pathspecs",
        "blame",
        "--porcelain",
        "--no-textconv",
        "--encoding=UTF-8",
        oid,
        "--",
    ];
    let args = options.iter().map(OsStr::new).chain([path.as_os_str()]);
    let output = git::read_up_to(repo, args, 16 * 1024 * 1024, false)?.ok_or_else(large)?;
    parse_blame(&output)
}

/// Git hanya menulis penulis saat hash muncul pertama kali. Isi baris
/// berawalan satu tab, termasuk jika isinya sendiri mirip metadata.
fn parse_blame(output: &[u8]) -> Result<Vec<BlameLine>, GitError> {
    let text = String::from_utf8_lossy(output);
    let mut lines = text.lines();
    let mut authors = HashMap::<Arc<str>, Arc<str>>::new();
    let mut result = Vec::new();
    let invalid = || GitError::Unexpected("Incomplete line history.".into());
    while let Some(header) = lines.next() {
        let mut fields = header.split_whitespace();
        let hash = fields.next().ok_or_else(invalid)?;
        check_oid(hash)?;
        let number = fields.nth(1).and_then(|s| s.parse::<usize>().ok());
        if number != Some(result.len() + 1) {
            return Err(invalid());
        }
        let text = loop {
            let line = lines.next().ok_or_else(invalid)?;
            if let Some(content) = line.strip_prefix('\t') {
                break content.to_owned();
            }
            if let Some(author) = line.strip_prefix("author ") {
                authors.insert(hash.into(), author.into());
            }
        };
        let (oid, author) = authors.get_key_value(hash).ok_or_else(invalid)?;
        result.push(BlameLine {
            oid: oid.clone(),
            author: author.clone(),
            text,
        });
    }
    Ok(result)
}
