//! Auto Commit: menyusun pesan untuk perubahan yang ada. Repo hanya dibaca;
//! yang menjalankan commit tetap pengguna.

use std::{fs, io::ErrorKind, path::Path};

use crate::{
    diff,
    git::{self, GitError},
    history,
    index::{self, path_list},
    status::{Change, ChangeKind, RepoStatus},
};

/// Yang disebut di pesannya.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// Hanya yang sudah di-stage pengguna.
    Staged,
    /// Tidak ada yang di-stage: semua perubahan pada file yang sudah dikenal
    /// git, tanpa file baru.
    Tracked,
}

impl Scope {
    /// Cakupan untuk keadaan ini, atau alasan Auto Commit tidak bisa dipakai.
    pub fn of(status: &RepoStatus) -> Result<Self, &'static str> {
        if !status.conflicts.is_empty() {
            Err("Resolve the conflicts first")
        } else if status.ongoing.is_some() {
            Err("Finish or undo the operation in progress first")
        } else if !status.staged.is_empty() {
            Ok(Self::Staged)
        } else if status.unstaged.iter().any(is_tracked) {
            Ok(Self::Tracked)
        } else if status.unstaged.is_empty() {
            Err("There is nothing to commit")
        } else if status.unstaged.iter().all(|change| change.is_submodule) {
            Err("Stage the submodule first. Auto Commit does not include it by itself")
        } else {
            Err("Stage the new files first. Auto Commit does not include them by itself")
        }
    }
}

/// Pointer submodule tidak ikut: yang tertinggal dari commit induknya terlihat
/// sama seperti yang sengaja dimajukan.
fn is_tracked(change: &Change) -> bool {
    change.kind != ChangeKind::Untracked && !change.is_submodule
}

/// Isi sebuah commit yang belum dibuat.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proposal {
    scope: Scope,
    /// Commit terakhir, atau tree kosong bila belum ada.
    pub(crate) base: String,
    /// Nama tree yang berisi semua yang akan di-commit.
    pub(crate) tree: String,
    changes: Vec<Change>,
}

impl Proposal {
    /// Untuk mode No AI, jangan izinkan Git mengambil objek yang hilang
    /// dari remote, termasuk pada partial clone.
    pub fn local(repo: &Path) -> Result<Self, GitError> {
        git::offline(|| Self::new(repo))
    }

    /// Area stage milik pengguna tidak disentuh.
    pub fn new(repo: &Path) -> Result<Self, GitError> {
        let status = RepoStatus::read(repo)?;
        let scope = Scope::of(&status).map_err(|reason| GitError::Failed(format!("{reason}.")))?;
        let index = Index::copy(repo)?;
        if scope == Scope::Tracked {
            let changes = status.unstaged.iter().filter(|change| is_tracked(change));
            let paths = path_list(changes)?;
            index.run(repo, &index::on_paths(&["add", "--all"]), paths)?;
        }
        let tree = index.tree(repo)?;
        let base = match status.branch.oid {
            Some(commit) => commit,
            None => empty_tree(repo)?,
        };
        let changes = history::changes(repo, &[&base, &tree])?;
        if changes.is_empty() {
            return Err(GitError::Failed(
                "There is nothing to commit. The files have the same content as the last commit."
                    .into(),
            ));
        }
        Ok(Self {
            scope,
            base,
            tree,
            changes,
        })
    }

    pub fn scope(&self) -> Scope {
        self.scope
    }

    pub fn changes(&self) -> &[Change] {
        &self.changes
    }

    /// Pesan yang hanya menyebut apa yang berubah, tanpa menebak tujuannya.
    pub fn plain_message(&self) -> String {
        const LISTED: usize = 50;
        if let [change] = &self.changes[..] {
            return describe(change);
        }
        let mut message = summarize(&self.changes);
        message.push('\n');
        for change in self.changes.iter().take(LISTED) {
            message.push_str(&format!("\n- {}", describe(change)));
        }
        if let Some(more @ 1..) = self.changes.len().checked_sub(LISTED) {
            message.push_str(&format!("\n- and {more} more"));
        }
        message
    }

    pub(crate) fn check_agent_files(&self, repo: &Path) -> Result<(), &'static str> {
        let paths = self.changes.iter().flat_map(|change| {
            std::iter::once(change.path.as_path()).chain(change.original.as_deref())
        });
        crate::agent_privacy::check(repo, paths)
    }

    /// Daftar perubahan dan isinya, untuk dibaca agent. Yang terlalu panjang
    /// dipotong, dan potongannya disebutkan.
    pub fn details(&self, repo: &Path) -> Result<String, GitError> {
        self.check_agent_files(repo)
            .map_err(|reason| GitError::Failed(reason.into()))?;
        const LISTED: usize = 300;
        let mut text = String::from("Changed files:\n");
        for change in self.changes.iter().take(LISTED) {
            text.push_str(&format!("- {}\n", describe(change)));
        }
        if let Some(more @ 1..) = self.changes.len().checked_sub(LISTED) {
            text.push_str(&format!("- and {more} more\n"));
        }
        text.push_str("\nDiff:\n");
        text.push_str(&diff::excerpt(repo, &self.base, &self.tree)?);
        Ok(text)
    }
}

/// Salinan area stage, supaya isinya bisa dihitung tanpa mengunci atau
/// mengubah yang asli.
pub(crate) struct Index(tempfile::TempDir);

impl Index {
    pub(crate) fn copy(repo: &Path) -> Result<Self, GitError> {
        let folder = tempfile::TempDir::new().map_err(no_temporary_file)?;
        // Git menggantinya dengan rename, jadi yang terbaca selalu utuh.
        match copy_with_time(
            &git::directory(repo).join("index"),
            &folder.path().join("index"),
        ) {
            Ok(()) => Ok(Self(folder)),
            // Belum pernah ada yang di-stage.
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(Self(folder)),
            Err(error) => Err(GitError::Failed(format!(
                "The staging area could not be read: {error}"
            ))),
        }
    }

    pub(crate) fn run(
        &self,
        repo: &Path,
        arguments: &[&str],
        input: Vec<u8>,
    ) -> Result<Vec<u8>, GitError> {
        git::with_index(repo, &self.0.path().join("index"), arguments, input)
    }

    pub(crate) fn tree(&self, repo: &Path) -> Result<String, GitError> {
        self.run(repo, &["write-tree"], Vec::new()).map(name)
    }
}

/// Git membandingkan waktu file ini dengan waktu file kerja untuk tahu mana
/// yang isinya masih harus dibaca. Dengan waktu yang lebih baru, perubahan pada
/// detik yang sama dengan `git add` terakhir bisa terlewat.
fn copy_with_time(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut from = fs::File::open(from)?;
    let time = from.metadata()?.modified()?;
    let mut to = fs::File::create(to)?;
    std::io::copy(&mut from, &mut to)?;
    to.set_modified(time)
}

/// Pembanding untuk repo yang belum punya commit. Namanya bergantung pada jenis
/// hash yang dipakai repo.
fn empty_tree(repo: &Path) -> Result<String, GitError> {
    git::read(repo, ["hash-object", "-t", "tree", "--stdin"]).map(name)
}

fn name(output: Vec<u8>) -> String {
    String::from_utf8_lossy(&output).trim().to_owned()
}

fn no_temporary_file(error: std::io::Error) -> GitError {
    GitError::Failed(format!("A temporary file could not be created: {error}"))
}

/// Kata kerja untuk pesan commit, sesuai urutan penyebutannya.
const VERBS: [&str; 4] = ["Add", "Update", "Rename", "Delete"];

fn verb(change: &Change) -> &'static str {
    match change.kind {
        ChangeKind::Added | ChangeKind::Copied | ChangeKind::Untracked => VERBS[0],
        ChangeKind::Modified | ChangeKind::TypeChanged | ChangeKind::Conflicted => VERBS[1],
        ChangeKind::Renamed => VERBS[2],
        ChangeKind::Deleted => VERBS[3],
    }
}

/// Misalnya "Update src/history.rs".
pub(crate) fn describe(change: &Change) -> String {
    let verb = verb(change);
    let noun = if change.is_submodule {
        "submodule "
    } else {
        ""
    };
    let path = one_line(&change.path);
    match &change.original {
        Some(original) if change.kind == ChangeKind::Renamed => {
            format!("{verb} {noun}{} to {path}", one_line(original))
        }
        _ => format!("{verb} {noun}{path}"),
    }
}

/// Nama file boleh berisi baris baru, yang akan memecah pesannya.
fn one_line(path: &Path) -> String {
    let text = path.to_string_lossy();
    text.replace(|letter: char| letter.is_control(), "?")
}

/// Misalnya "Update 3 files, delete 1 file".
pub(crate) fn summarize(changes: &[Change]) -> String {
    let mut parts = Vec::new();
    for word in VERBS {
        for (noun, is_submodule) in [("file", false), ("submodule", true)] {
            let same =
                |change: &&Change| verb(change) == word && change.is_submodule == is_submodule;
            let word = if parts.is_empty() {
                word.to_owned()
            } else {
                word.to_lowercase()
            };
            match changes.iter().filter(same).count() {
                0 => {}
                1 => parts.push(format!("{word} 1 {noun}")),
                count => parts.push(format!("{word} {count} {noun}s")),
            }
        }
    }
    parts.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::status::Snapshot;

    fn change(kind: ChangeKind, path: &str) -> Change {
        Change {
            path: path.into(),
            kind,
            original: (kind == ChangeKind::Renamed).then(|| "old.rs".into()),
            is_submodule: false,
            snapshot: Snapshot::default(),
        }
    }

    fn message(changes: Vec<Change>) -> String {
        let proposal = Proposal {
            scope: Scope::Staged,
            base: String::new(),
            tree: String::new(),
            changes,
        };
        proposal.plain_message()
    }

    #[test]
    fn one_change_fits_on_one_line() {
        for (kind, expected) in [
            (ChangeKind::Modified, "Update src/history.rs"),
            (ChangeKind::Added, "Add src/history.rs"),
            (ChangeKind::Deleted, "Delete src/history.rs"),
            (ChangeKind::Renamed, "Rename old.rs to src/history.rs"),
            (ChangeKind::Copied, "Add src/history.rs"),
            (ChangeKind::TypeChanged, "Update src/history.rs"),
        ] {
            assert_eq!(message(vec![change(kind, "src/history.rs")]), expected);
        }
        let submodule = Change {
            is_submodule: true,
            ..change(ChangeKind::Modified, "vendor/lib")
        };
        assert_eq!(message(vec![submodule]), "Update submodule vendor/lib");
        // Nama file tidak boleh menambah baris pada pesan.
        let odd = message(vec![change(ChangeKind::Added, "two\nlines")]);
        assert_eq!(odd, "Add two?lines");
    }

    #[test]
    fn several_changes_are_counted_and_listed() {
        let mut changes = vec![
            change(ChangeKind::Deleted, "d"),
            change(ChangeKind::Modified, "a"),
            change(ChangeKind::Modified, "b"),
            change(ChangeKind::Modified, "c"),
        ];
        assert_eq!(
            message(changes.clone()),
            "Update 3 files, delete 1 file\n\n- Delete d\n- Update a\n- Update b\n- Update c"
        );
        changes.push(Change {
            is_submodule: true,
            ..change(ChangeKind::Modified, "lib")
        });
        let text = message(changes);
        assert!(text.starts_with("Update 3 files, update 1 submodule, delete 1 file\n"));

        let many = (0..60).map(|index| change(ChangeKind::Added, &format!("{index}")));
        let text = message(many.collect());
        assert!(text.starts_with("Add 60 files\n\n- Add 0\n"), "{text}");
        assert!(text.ends_with("- Add 49\n- and 10 more"), "{text}");
    }
}
