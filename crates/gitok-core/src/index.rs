//! Operasi pada area stage: stage, unstage, dan commit.

use std::{fs, path::Path};

use crate::{
    cancel::Cancel,
    git::{self, GitError},
    ongoing::Ongoing,
    paths::path_bytes,
    status::{Change, ChangeKind},
};

/// Masukkan keadaan file saat ini ke area stage, termasuk penghapusannya.
/// Untuk file yang bentrok, ini menandainya sudah selesai; ditolak selama
/// penanda konfliknya masih ada, karena akan ikut ter-commit.
pub fn stage(repo: &Path, changes: &[Change]) -> Result<(), GitError> {
    for change in changes
        .iter()
        .filter(|change| change.kind == ChangeKind::Conflicted)
    {
        let path = &change.path;
        let file = repo.join(path);
        let unreadable = |error: std::io::Error| {
            GitError::Failed(format!(
                "Cannot check {} for conflict markers. {error}",
                path.display()
            ))
        };
        match fs::symlink_metadata(&file) {
            // Penghapusan sengaja dan pointer bukan resolusi teks.
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
            Err(err) => return Err(unreadable(err)),
            Ok(meta) if !meta.is_file() => continue,
            Ok(_) => {}
        }
        let width = crate::conflict::marker_size(repo, path)?;
        if crate::conflict::has_markers(&fs::read(file).map_err(unreadable)?, width) {
            return Err(GitError::Failed(format!(
                "{} still has conflict markers. Edit the file first, then mark it as resolved.",
                path.display()
            )));
        }
    }
    with_paths(repo, &["add", "--all"], changes)
        .map_err(|error| index_failure(repo, changes, true, error))
}

/// Keluarkan dari area stage. Isi file di folder kerja tidak berubah.
pub fn unstage(repo: &Path, changes: &[Change]) -> Result<(), GitError> {
    with_paths(repo, &["reset", "--quiet"], changes)
        .map_err(|error| index_failure(repo, changes, false, error))
}

/// Kode keluar Git tidak menyatakan file mana yang berhasil ditulis.
/// Laporkan keadaan yang terbaca sekarang, tanpa mengulangi perintah.
fn index_failure(repo: &Path, changes: &[Change], staging: bool, error: GitError) -> GitError {
    if changes.len() < 2 || !matches!(error, GitError::Failed(_)) {
        return error;
    }
    let now = crate::RepoStatus::read_at_root(repo).ok();
    let (mut staged, mut unstaged, mut unknown) = (Vec::new(), Vec::new(), Vec::new());
    for file in changes {
        let Some(status) = &now else {
            unknown.push(file);
            continue;
        };
        let index = status.staged.iter().find(|entry| entry.path == file.path);
        let working = status.unstaged.iter().find(|entry| entry.path == file.path);
        if status.conflicts.iter().any(|entry| entry.path == file.path) {
            unknown.push(file);
        } else if staging && index.is_some() && working.is_none() || !staging && index == Some(file)
        {
            staged.push(file);
        } else if staging && working == Some(file) && index.is_none()
            || !staging && index.is_none() && working.is_some()
        {
            unstaged.push(file);
        } else {
            unknown.push(file);
        }
    }
    let (completed, remaining) = if staging {
        (staged.len(), unstaged.len())
    } else {
        (unstaged.len(), staged.len())
    };
    GitError::WriteFailed {
        files: crate::health::FileProgress {
            completed,
            remaining,
            unverified: unknown.len(),
        },
        detail: crate::discard::outcome(
            format!("{error}\nReview the current files and index before retrying."),
            [
                ("Staged".into(), staged),
                ("Unstaged".into(), unstaged),
                ("Unverified".into(), unknown),
            ],
        ),
    }
}

/// Commit isi area stage. Hook dan tanda tangan berlaku seperti di terminal.
///
/// `during` adalah operasi yang belum selesai menurut tampilan terakhir. Bila
/// sudah berubah, commit ini bisa berarti lain dari yang dimaksud: misalnya
/// menyelesaikan merge yang baru saja dimulai dari terminal.
///
/// Mengembalikan hash singkatnya, atau `None` bila git tidak bisa menyebutnya.
pub fn commit(
    repo: &Path,
    message: &str,
    during: Option<Ongoing>,
    cancel: &Cancel,
) -> Result<Option<String>, GitError> {
    commit_hash(repo, message, during, cancel, "--short")
}

/// Sama dengan commit, dengan hash lengkap untuk mencocokkan riwayat operasi.
pub fn commit_with_oid(
    repo: &Path,
    message: &str,
    during: Option<Ongoing>,
    cancel: &Cancel,
) -> Result<Option<String>, GitError> {
    commit_hash(repo, message, during, cancel, "--verify")
}

fn commit_hash(
    repo: &Path,
    message: &str,
    during: Option<Ongoing>,
    cancel: &Cancel,
    mode: &str,
) -> Result<Option<String>, GitError> {
    let ongoing = Ongoing::read(repo);
    if let Some(ongoing) = ongoing.filter(|ongoing| !ongoing.allows_commit()) {
        return Err(GitError::Failed(
            ongoing.next_step(git::has_conflicts(repo)),
        ));
    }
    if ongoing != during {
        let reason = match ongoing {
            Some(ongoing) => ongoing.next_step(git::has_conflicts(repo)),
            None => "It was finished or undone outside Gitok.".into(),
        };
        return Err(GitError::Failed(format!(
            "Nothing was committed, because this repository has changed since it was shown. \
             {reason}"
        )));
    }
    let before = head(repo);
    let result = git::write_until(
        repo,
        ["commit", "--quiet", "--file=-"],
        message.as_bytes().to_vec(),
        cancel,
        "The commit was cancelled. Your changes are still staged.",
    );
    match result {
        // Commit-nya sudah jadi; yang dihentikan hanya hook sesudahnya.
        Err(GitError::Cancelled(_)) if head(repo) != before => {}
        result => result?,
    }
    // Commit-nya sudah jadi, jadi kegagalan di sini bukan kegagalan commit.
    let hash = git::read(repo, ["rev-parse", mode, "HEAD"]).ok();
    Ok(hash.map(|hash| String::from_utf8_lossy(&hash).trim().to_owned()))
}

/// Commit pada HEAD; `None` bila belum ada.
fn head(repo: &Path) -> Option<Vec<u8>> {
    git::read(repo, ["rev-parse", "--verify", "--quiet", "HEAD"]).ok()
}

pub(crate) fn with_paths(
    repo: &Path,
    command: &[&str],
    changes: &[Change],
) -> Result<(), GitError> {
    // Tanpa path, `git reset` akan mengosongkan seluruh area stage.
    if changes.is_empty() {
        return Ok(());
    }
    git::write(repo, on_paths(command), path_list(changes)?)
}

/// `command` untuk path dari [`path_list`], yang dikirim lewat stdin karena
/// ribuan path tidak muat sebagai argumen. Nama file seperti `*.rs` atau
/// `:(top)` bukan pola.
pub(crate) fn on_paths<'a>(command: &[&'a str]) -> Vec<&'a str> {
    let options = ["--pathspec-from-file=-", "--pathspec-file-nul"];
    [&["--literal-pathspecs"], command, &options].concat()
}

pub(crate) fn path_list<'a>(
    changes: impl IntoIterator<Item = &'a Change>,
) -> Result<Vec<u8>, GitError> {
    let mut paths = Vec::new();
    for change in changes {
        // Rename adalah dua perubahan: file lama hilang, file baru muncul.
        let original = change
            .original
            .as_deref()
            .filter(|_| change.kind == ChangeKind::Renamed);
        for path in original.into_iter().chain([change.path.as_path()]) {
            paths.extend_from_slice(&path_bytes(path)?);
            paths.push(0);
        }
    }
    Ok(paths)
}
