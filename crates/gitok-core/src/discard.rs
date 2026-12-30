//! Membuang perubahan yang belum di-stage.

use std::{
    collections::{BTreeSet, HashMap},
    fs,
    path::{Path, PathBuf},
};

use crate::{
    git::{self, GitError},
    index::with_paths,
    paths::is_read_only,
    status::{Change, ChangeKind, RepoStatus},
};

/// Tempat sampah milik sistem, yang isinya masih bisa diambil lagi.
pub trait Trash {
    /// Namanya di sistem ini, misalnya "Trash".
    fn name(&self) -> &str;

    /// Alasan `path` tidak akan bisa dipindahkan, bila sudah bisa diketahui.
    /// Tidak boleh mengubah file itu.
    fn check(&self, path: &Path) -> Result<(), String>;

    /// Pindahkan `path`. Bila gagal, filenya harus tetap di tempatnya; jangan
    /// pernah menghapusnya sebagai gantinya.
    fn put(&self, path: &Path) -> Result<(), String>;
}

/// Kembalikan file ke versi yang di-stage, atau ke commit terakhir bila tidak
/// ada yang di-stage. File yang belum dikenal git tidak punya versi lama, jadi
/// dipindahkan ke `trash` alih-alih dihapus.
///
/// `changes` adalah yang disetujui pengguna. Bila salah satunya sudah berubah
/// lagi sejak ditampilkan, atau ada hambatan yang sudah bisa diketahui, tidak
/// ada yang dibuang. Bila gagal di tengah jalan, galatnya menyebut nasib setiap
/// file.
pub fn discard(repo: &Path, changes: &[Change], trash: &impl Trash) -> Result<(), GitError> {
    if let Some(change) = changes.iter().find(|change| !change.can_discard()) {
        return Err(GitError::Failed(format!(
            "{} cannot be discarded here.",
            change.path.display()
        )));
    }
    let before = RepoStatus::read_at_root(repo)?;
    let now: HashMap<_, _> = before
        .unstaged
        .iter()
        .map(|change| (&change.path, change))
        .collect();
    if let Some(change) = changes.iter().find(|change| {
        now.get(&change.path) != Some(change)
            || (change.kind != ChangeKind::Deleted && change.snapshot.content.is_none())
    }) {
        return Err(GitError::Failed(format!(
            "{} has changed since it was shown or could not be verified, so nothing was discarded. Look at it again, then \
             retry.",
            change.path.display()
        )));
    }
    let (created, existing): (Vec<_>, Vec<_>) =
        changes.iter().cloned().partition(Change::is_created);
    refuse_obstacles(repo, &created, &existing, trash)?;

    // Lebih dulu dari pemulihan, karena file baru bisa menempati tempat file
    // yang dihapus.
    let failure = created.iter().enumerate().find_map(|(index, change)| {
        let result = trash.put(&repo.join(&change.path));
        result.err().map(|reason| (index, reason))
    });
    let moved = &created[..failure.as_ref().map_or(created.len(), |(index, _)| *index)];
    // `git add --intent-to-add` mencatat namanya di area stage.
    let recorded = moved
        .iter()
        .filter(|change| change.kind != ChangeKind::Untracked)
        .cloned()
        .collect::<Vec<_>>();
    let cleaned = with_paths(repo, &["reset", "--quiet"], &recorded);

    if let Some((index, reason)) = failure {
        let (path, name) = (created[index].path.display(), trash.name());
        if moved.is_empty() {
            return Err(GitError::Failed(format!(
                "{path} could not be moved to the {name}, so nothing was discarded. {reason}"
            )));
        }
        let untouched = created[index + 1..].iter().chain(&existing);
        return Err(GitError::WriteFailed {
            files: crate::health::FileProgress {
                completed: moved.len(),
                remaining: changes.len() - moved.len(),
                unverified: 0,
            },
            detail: outcome(
                format!("{path} could not be moved to the {name}. {reason}"),
                [
                    (format!("Already in the {name}"), moved.iter().collect()),
                    ("Not touched".into(), untouched.collect()),
                ],
            ),
        });
    }
    let restored = cleaned
        // Bisa saja baru muncul selagi file lain dipindahkan.
        .and_then(|()| refuse_replacing(repo, &[], &existing))
        .and_then(|()| with_paths(repo, &["restore", "--worktree"], &existing));
    let Err(error) = restored else { return Ok(()) };
    // Git mengerjakan file yang lain walau salah satunya gagal. Bila keadaannya
    // tidak bisa dibaca, jangan mengaku sudah mengembalikan apa pun.
    let after = RepoStatus::read_at_root(repo).ok().filter(|status| {
        status.branch.head == before.branch.head && status.branch.oid == before.branch.oid
    });
    let (mut done, mut left, mut unknown) = (Vec::new(), Vec::new(), Vec::new());
    for file in &existing {
        let Some(status) = &after else {
            unknown.push(file);
            continue;
        };
        let staged = |status: &RepoStatus| {
            status
                .staged
                .iter()
                .find(|entry| entry.path == file.path)
                .cloned()
        };
        if staged(status) != staged(&before)
            || status.conflicts.iter().any(|entry| entry.path == file.path)
        {
            unknown.push(file);
            continue;
        }
        match status.unstaged.iter().find(|entry| entry.path == file.path) {
            None => done.push(file),
            Some(now) if now == file => left.push(file),
            Some(_) => unknown.push(file),
        }
    }
    Err(GitError::WriteFailed {
        files: crate::health::FileProgress {
            completed: moved.len() + done.len(),
            remaining: left.len(),
            unverified: unknown.len(),
        },
        detail: outcome(
            format!("{error}\nReview the current files and index before retrying."),
            [
                (
                    format!("Already in the {}", trash.name()),
                    moved.iter().collect(),
                ),
                ("Restored".into(), done),
                ("Not restored".into(), left),
                ("Unverified".into(), unknown),
            ],
        ),
    })
}

/// Periksa semua yang bisa diketahui sebelum file pertama disentuh.
fn refuse_obstacles(
    repo: &Path,
    created: &[Change],
    existing: &[Change],
    trash: &impl Trash,
) -> Result<(), GitError> {
    let lock = git::directory(repo).join("index.lock");
    if lock.exists() {
        return Err(GitError::Failed(format!(
            "Another Git process is using this repository, so nothing was discarded. Retry when \
             it is done. If none is running, delete {}.",
            lock.display()
        )));
    }
    refuse_replacing(repo, created, existing)?;
    let folders = created
        .iter()
        .chain(existing)
        .filter_map(|change| change.path.parent())
        .collect::<BTreeSet<_>>();
    if let Some(folder) = folders
        .into_iter()
        .find(|folder| is_read_only(&repo.join(folder)))
    {
        return Err(GitError::Failed(format!(
            "{} is read-only, so nothing was discarded.",
            if folder.as_os_str().is_empty() {
                repo.display()
            } else {
                folder.display()
            }
        )));
    }
    for change in created {
        trash.check(&repo.join(&change.path)).map_err(|reason| {
            GitError::Failed(format!(
                "{} cannot be moved to the {}, so nothing was discarded. {reason}",
                change.path.display(),
                trash.name()
            ))
        })?;
    }
    Ok(())
}

/// Tolak bila mengembalikan file yang dihapus akan menghilangkan hal lain.
/// File di `created` boleh menempati tempatnya, karena akan dipindahkan dulu.
fn refuse_replacing(repo: &Path, created: &[Change], existing: &[Change]) -> Result<(), GitError> {
    let deleted = existing
        .iter()
        .filter(|change| change.kind == ChangeKind::Deleted);
    for change in deleted {
        if let Some(obstacle) = obstacle(repo, &change.path)
            && !created.iter().any(|created| created.path == obstacle)
        {
            return Err(GitError::Failed(format!(
                "{} cannot be brought back, because {} is in its place. Move that away first.",
                change.path.display(),
                obstacle.display()
            )));
        }
    }
    Ok(())
}

/// `problem`, diikuti daftar file untuk setiap nasib yang ada isinya.
pub(crate) fn outcome<const N: usize>(
    problem: String,
    fates: [(String, Vec<&Change>); N],
) -> String {
    let fates = fates
        .into_iter()
        .filter(|(_, changes)| !changes.is_empty())
        .map(|(label, changes)| {
            let paths = changes.iter().map(|change| change.path.as_path());
            format!("{label}: {}.", some_of(paths))
        });
    [problem]
        .into_iter()
        .chain(fates)
        .collect::<Vec<_>>()
        .join("\n")
}

/// Beberapa yang pertama saja, karena jumlahnya bisa ribuan.
pub(crate) fn some_of<'a>(paths: impl ExactSizeIterator<Item = &'a Path>) -> String {
    const SHOWN: usize = 3;
    let more = paths.len().saturating_sub(SHOWN);
    let names = paths
        .take(SHOWN)
        .map(|path| path.display().to_string())
        .collect::<Vec<_>>()
        .join(", ");
    match more {
        0 => names,
        more => format!("{names}, and {more} more"),
    }
}

/// Yang akan hilang tanpa peringatan bila git menulis file di `path`: sebuah
/// file di tempat folder induknya, atau folder berisi di tempat file itu.
/// Hasilnya relatif terhadap `repo`.
pub(crate) fn obstacle(repo: &Path, path: &Path) -> Option<PathBuf> {
    let parent = path
        .ancestors()
        .skip(1)
        .filter(|parent| !parent.as_os_str().is_empty())
        .find(|parent| {
            fs::symlink_metadata(repo.join(parent)).is_ok_and(|metadata| !metadata.is_dir())
        });
    match parent {
        Some(parent) => Some(parent.to_owned()),
        None => holds_files(&repo.join(path)).then(|| path.to_owned()),
    }
}

/// Benar bila di `path` ada file, langsung atau di dalam foldernya. Yang tidak
/// bisa dibaca dianggap berisi.
fn holds_files(path: &Path) -> bool {
    match fs::symlink_metadata(path) {
        Err(_) => false,
        Ok(metadata) if !metadata.is_dir() => true,
        Ok(_) => fs::read_dir(path).map_or(true, |entries| {
            entries
                .into_iter()
                .any(|entry| entry.map_or(true, |entry| holds_files(&entry.path())))
        }),
    }
}
