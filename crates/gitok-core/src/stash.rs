//! Stash: perubahan yang disisihkan di luar branch mana pun.

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

use crate::{
    discard::{obstacle, some_of},
    git::{self, GitError},
    history::{self, Commit, CommitDetails},
    ongoing,
    paths::path_from_bytes,
    status::{ChangeKind, RepoStatus},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stash {
    /// Git menyimpan stash sebagai merge dari commit asalnya, isi area stage,
    /// dan file yang belum dilacak bila ada.
    pub commit: Commit,
    /// Branch tempat stash ini dibuat; `None` bila HEAD terlepas saat itu.
    pub branch: Option<String>,
    /// `None` bila dibuat tanpa pesan.
    pub message: Option<String>,
}

/// Akhir dari mengembalikan stash yang tidak gagal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Restored {
    Done,
    /// Sebagian file bentrok dengan isi branch ini. Stash-nya tidak dihapus.
    Conflicts,
}

const GONE: &str = "This stash is no longer in the list.";
const HAS_CONFLICTS: &str = "Some files are still in conflict. Resolve them first.";

/// Semua stash, yang terbaru lebih dulu. Dipakai bersama oleh semua worktree.
pub fn stashes(repo: &Path) -> Result<Vec<Stash>, GitError> {
    if current(repo)?.is_none() {
        return Ok(Vec::new());
    }
    let commits = history::commits(repo, &["--walk-reflogs", "refs/stash"])?;
    Ok(commits.into_iter().map(Stash::new).collect())
}

/// Sisihkan semua perubahan, termasuk file baru, dan kembalikan folder kerja
/// ke commit terakhir. Pointer submodule tidak ikut disentuh.
pub fn stash(repo: &Path, message: &str) -> Result<(), GitError> {
    if git::has_conflicts(repo) {
        return Err(GitError::Failed(HAS_CONFLICTS.into()));
    }
    // Git akan melupakan bahwa ini sedang berlangsung, tanpa peringatan.
    ongoing::refuse(repo)?;
    // Isi folder yang menempati tempat file terhapus tidak ikut disimpan,
    // tetapi ikut hilang.
    let status = RepoStatus::read(repo)?;
    let deleted = status
        .unstaged
        .iter()
        .filter(|change| change.kind == ChangeKind::Deleted && !change.is_submodule);
    for change in deleted {
        if let Some(obstacle) = obstacle(repo, &change.path).filter(|path| *path == change.path) {
            return Err(GitError::Failed(format!(
                "{} is a folder now, and stashing would delete what is inside. Move it away \
                 first.",
                obstacle.display()
            )));
        }
    }
    // Git menolaknya juga, tetapi alasannya sulit dipahami.
    if let Some(change) = status
        .unstaged
        .iter()
        .find(|change| change.kind == ChangeKind::Added)
    {
        return Err(GitError::Failed(format!(
            "{} is only marked to be added (git add --intent-to-add). Stage it first.",
            change.path.display()
        )));
    }
    let before = current(repo)?;
    let mut arguments = vec!["stash", "push", "--quiet", "--include-untracked"];
    let message = message.trim();
    let option = format!("--message={message}");
    if !message.is_empty() {
        arguments.push(&option);
    }
    git::write(repo, arguments, Vec::new())?;
    // Git menganggap ini berhasil.
    if current(repo)? == before {
        return Err(GitError::Failed(
            "There is nothing to stash. Changes inside a submodule are stashed from that \
             submodule."
                .into(),
        ));
    }
    Ok(())
}

/// Kembalikan isi stash ke folder kerja tanpa menghapusnya dari daftar.
pub fn apply_stash(repo: &Path, stash: &Stash) -> Result<Restored, GitError> {
    if git::has_conflicts(repo) {
        return Err(GitError::Failed(HAS_CONFLICTS.into()));
    }
    // Isinya akan tercampur ke dalam commit yang menyelesaikannya.
    ongoing::refuse(repo)?;
    let blocking = blocking(repo, stash)?;
    if !blocking.is_empty() {
        // A partial selection can leave other lines in the same file. Only
        // apply the patch if the whole file still matches the selection base.
        if crate::selective::restore_remaining(repo, stash)? {
            return Ok(Restored::Done);
        }
        return Err(GitError::Failed(format!(
            "Nothing was changed, because this stash would overwrite what you have in {}. Stash \
             or move that first.",
            some_of(blocking.iter().map(PathBuf::as_path))
        )));
    }
    let apply = |options: &[&str]| {
        let arguments = ["stash", "apply", "--quiet"]
            .iter()
            .chain(options)
            .chain([&stash.commit.oid.as_str()])
            .copied()
            .collect::<Vec<_>>();
        match git::write(repo, arguments, Vec::new()) {
            Ok(()) => Ok(Restored::Done),
            Err(_) if git::has_conflicts(repo) => Ok(Restored::Conflicts),
            Err(error) => Err(error),
        }
    };
    // Yang tadinya di-stage dikembalikan ke area stage. Bila area stage sudah
    // terlalu berbeda, git menolak tanpa mengubah apa pun; isinya masih bisa
    // dikembalikan sebagai perubahan biasa.
    apply(&["--index"]).or_else(|_| apply(&[]))
}

/// Seperti [`apply_stash`], lalu hapus dari daftar bila tidak ada bentrok.
pub fn pop_stash(repo: &Path, stash: &Stash) -> Result<Restored, GitError> {
    // Diperiksa dulu, supaya yang sudah dipakai tidak dikembalikan dua kali.
    selector(repo, stash)?;
    let restored = apply_stash(repo, stash)?;
    if restored == Restored::Done {
        drop_stash(repo, stash)?;
    }
    Ok(restored)
}

/// Hapus stash beserta isinya.
pub fn drop_stash(repo: &Path, stash: &Stash) -> Result<(), GitError> {
    let selector = selector(repo, stash)?;
    git::write(repo, ["stash", "drop", "--quiet", &selector], Vec::new())
}

/// File di dalam stash. Yang belum dilacak ditandai [`ChangeKind::Untracked`].
pub fn stash_details(repo: &Path, stash: &Stash) -> Result<CommitDetails, GitError> {
    let mut details = history::details(repo, &stash.commit)?;
    if let Some(oid) = stash.commit.untracked() {
        let mut created = history::changes(repo, &["--root", "--no-commit-id", oid])?;
        for change in &mut created {
            change.kind = ChangeKind::Untracked;
        }
        details.changes.extend(created);
    }
    Ok(details)
}

impl Stash {
    fn new(commit: Commit) -> Self {
        // `On main: pesan` atau `WIP on main: 1a2b3c4 Judul commit`.
        let subject = commit.subject.as_str();
        let (named, rest) = match subject.strip_prefix("WIP on ") {
            Some(rest) => (false, Some(rest)),
            None => (true, subject.strip_prefix("On ")),
        };
        // Nama branch tidak bisa mengandung titik dua.
        let (branch, text) = match rest.and_then(|rest| rest.split_once(": ")) {
            Some((branch, text)) => (Some(branch), text),
            None => (None, subject),
        };
        Self {
            branch: branch
                .filter(|branch| *branch != "(no branch)")
                .map(str::to_owned),
            message: (named || branch.is_none()).then(|| text.to_owned()),
            commit,
        }
    }
}

/// Stash terbaru, bila ada.
fn current(repo: &Path) -> Result<Option<String>, GitError> {
    let output = git::read(
        repo,
        ["for-each-ref", "--format=%(objectname)", "refs/stash"],
    )?;
    let oid = String::from_utf8_lossy(&output).trim().to_owned();
    Ok(Some(oid).filter(|oid| !oid.is_empty()))
}

/// Nama `stash@{n}` untuk stash ini. Nomornya bergeser setiap kali ada stash
/// yang dibuat atau dihapus, juga dari terminal, jadi dicari saat dipakai.
fn selector(repo: &Path, stash: &Stash) -> Result<String, GitError> {
    let index = stashes(repo)?
        .iter()
        .position(|other| other.commit.oid == stash.commit.oid)
        .ok_or_else(|| GitError::Failed(GONE.into()))?;
    Ok(format!("stash@{{{index}}}"))
}

/// Yang ada di folder kerja, belum tersimpan di mana pun, dan akan tertimpa
/// oleh isi stash.
///
/// Tidak bisa diserahkan ke git: file yang diabaikan ditimpanya tanpa
/// peringatan, dan bila menolak pun file baru dari stash sudah terlanjur
/// ditaruh, sehingga percobaan berikutnya terhalang olehnya.
fn blocking(repo: &Path, stash: &Stash) -> Result<BTreeSet<PathBuf>, GitError> {
    // File baru di stash tidak pernah digabung, jadi folder kosong atau file
    // yang isinya sama pun menghalangi.
    let mut blocking = match stash.commit.untracked() {
        Some(oid) => paths(repo, &["ls-tree", "-r", "-z", "--name-only", oid])?
            .into_iter()
            .filter_map(|path| {
                obstacle(repo, &path)
                    .or_else(|| repo.join(&path).symlink_metadata().is_ok().then_some(path))
            })
            .collect::<BTreeSet<_>>(),
        None => BTreeSet::new(),
    };
    let present = history::changes(repo, &stash.commit.range())?
        .into_iter()
        .filter(|change| !change.is_submodule)
        .flat_map(|change| [Some(change.path), change.original])
        .flatten()
        .filter_map(|path| obstacle(repo, &path))
        .collect::<BTreeSet<_>>();
    if !present.is_empty() {
        // Yang sudah ada di area stage dan tidak berubah sejak itu digabung
        // oleh git seperti saat merge.
        let mut saved = paths(repo, &["ls-files", "-z"])?;
        for change in RepoStatus::read(repo)?.unstaged {
            saved.remove(&change.path);
        }
        blocking.extend(present.difference(&saved).cloned());
    }
    Ok(blocking)
}

fn paths(repo: &Path, command: &[&str]) -> Result<BTreeSet<PathBuf>, GitError> {
    Ok(git::read(repo, command)?
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
        .map(path_from_bytes)
        .collect())
}
