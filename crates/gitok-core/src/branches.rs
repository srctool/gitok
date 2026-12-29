//! Daftar branch, berpindah, membuat yang baru, menggabungkan, dan menghapus.

use std::path::{Path, PathBuf};

use crate::{
    git::{self, GitError},
    ongoing::{self, Ongoing},
    paths::path_from_bytes,
    remote::merge_message,
    status::{Branch, Head},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BranchEntry {
    /// Misalnya `main`, atau `origin/main` untuk branch di remote.
    pub name: String,
    pub is_remote: bool,
    pub is_current: bool,
    /// Worktree lain yang sedang memakainya. Git tidak mengizinkan satu
    /// branch dipakai di dua tempat.
    pub worktree: Option<PathBuf>,
    /// Umur commit terakhirnya, misalnya "3 days ago".
    pub updated: String,
    pub subject: String,
}

impl BranchEntry {
    /// Nama branch lokalnya, misalnya `main` untuk `origin/main`.
    pub fn local_name(&self) -> &str {
        match self.name.split_once('/') {
            Some((_, name)) if self.is_remote => name,
            _ => &self.name,
        }
    }
}

const FIELDS: usize = 7;

/// Branch lokal, lalu branch remote yang belum punya pasangan lokal. Di setiap
/// kelompok, yang terakhir di-commit lebih dulu.
pub fn branches(repo: &Path) -> Result<Vec<BranchEntry>, GitError> {
    let output = git::read(
        repo,
        [
            "for-each-ref",
            "--sort=-committerdate",
            "--format=%(refname)%00%(HEAD)%00%(upstream)%00%(worktreepath)%00%(symref)%00\
             %(committerdate:relative)%00%(contents:subject)%00",
            "refs/heads",
            "refs/remotes",
        ],
    )?;
    let fields = output.split(|byte| *byte == 0).collect::<Vec<_>>();
    let text = |field: &[u8]| String::from_utf8_lossy(field).into_owned();
    let (mut local, mut remote, mut tracked) = (Vec::<BranchEntry>::new(), Vec::new(), Vec::new());
    for record in fields.as_chunks::<FIELDS>().0 {
        // Baris baru penutup catatan sebelumnya ikut terbawa.
        let full_name = text(record[0].trim_ascii_start());
        if !record[4].is_empty() {
            continue;
        }
        let entry = |name: &str, is_remote| BranchEntry {
            name: name.to_owned(),
            is_remote,
            is_current: record[1] == b"*",
            worktree: Some(record[3])
                .filter(|path| !path.is_empty() && record[1] != b"*")
                .map(path_from_bytes),
            updated: text(record[5]),
            subject: text(record[6]),
        };
        if let Some(name) = full_name.strip_prefix("refs/heads/") {
            tracked.push(text(record[2]));
            local.push(entry(name, false));
        } else if let Some(name) = full_name.strip_prefix("refs/remotes/") {
            remote.push((entry(name, true), full_name));
        }
    }
    let remote = remote
        .into_iter()
        .filter(|(entry, full_name)| {
            // Yang namanya sama juga pasangannya, walau belum terhubung.
            !tracked.contains(full_name)
                && !local.iter().any(|other| other.name == entry.local_name())
        })
        .map(|(entry, _)| entry)
        .collect::<Vec<_>>();
    local.extend(remote);
    Ok(local)
}

/// Pindah ke `branch`. Branch remote dibuatkan branch lokal yang mengikutinya.
/// Git menolak bila ada perubahan lokal yang akan tertimpa.
pub fn switch(repo: &Path, branch: &BranchEntry) -> Result<(), GitError> {
    ongoing::refuse(repo)?;
    refuse_to_strand(repo, None)?;
    // Git 2.38 melaporkan "already checked out", versi baru "already used".
    // Periksa data terstruktur lagi karena worktree bisa sudah dilepas.
    if branch.worktree.is_some()
        && branches(repo)?
            .iter()
            .any(|entry| !entry.is_remote && entry.name == branch.name && entry.worktree.is_some())
    {
        return Err(GitError::Failed(
            "This branch is already used by another worktree. Open that worktree instead.".into(),
        ));
    }
    let namespace = if branch.is_remote { "remotes" } else { "heads" };
    let target = format!("refs/{namespace}/{}", branch.name);
    // Pilihan remote pada repo tanpa commit belum memiliki pohon HEAD.
    if git::read(repo, ["rev-parse", "--verify", "--quiet", "HEAD"]).is_ok() {
        git::check_tree_change(repo, &target, &branch.name)?;
    }
    let mode = if branch.is_remote {
        "--track"
    } else {
        "--no-guess"
    };
    git::write(
        repo,
        [
            "switch",
            "--quiet",
            "--no-overwrite-ignore",
            mode,
            &branch.name,
        ],
        Vec::new(),
    )
}

/// Buka commit dari History tanpa menggeser branch. `from` adalah posisi HEAD
/// saat dialog dibuka. Perubahan lokal yang tidak bertabrakan ikut terbawa.
pub fn checkout_commit(repo: &Path, from: &Branch, oid: &str) -> Result<(), GitError> {
    ongoing::refuse(repo)?;
    let now = Branch::read(repo)?;
    if now.head != from.head || now.oid != from.oid {
        return Err(GitError::Failed(
            "HEAD changed. Review the current branch and commit before checking out again.".into(),
        ));
    }
    // Hanya hash lengkap dalam format repo ini, bukan nama ref atau opsi Git.
    if now.oid.as_ref().is_none_or(|head| head.len() != oid.len())
        || !oid.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return Err(GitError::Failed("Select a commit from History.".into()));
    }
    refuse_to_strand(repo, Some(oid))?;
    git::write(
        repo,
        [
            "switch",
            "--quiet",
            "--detach",
            "--no-overwrite-ignore",
            "--no-recurse-submodules",
            oid,
        ],
        Vec::new(),
    )
}

/// Buat branch dari commit saat ini dan pindah ke sana. Perubahan yang belum
/// di-commit ikut terbawa.
pub fn create_branch(repo: &Path, name: &str) -> Result<(), GitError> {
    ongoing::refuse(repo)?;
    let arguments = [
        "-c",
        "advice.refSyntax=false",
        "switch",
        "--quiet",
        "--create",
        name,
    ];
    git::write(repo, arguments, Vec::new())
}

/// Create and switch in a single Git operation, without inheriting the base upstream.
pub fn create_branch_from(repo: &Path, name: &str, base: &BranchEntry) -> Result<(), GitError> {
    ongoing::refuse(repo)?;
    refuse_to_strand(repo, None)?;
    if name.starts_with('-') || name.starts_with("@{") || name == "HEAD" {
        return Err(GitError::Failed("Choose a valid new branch name.".into()));
    }
    git::read(repo, ["check-ref-format", &format!("refs/heads/{name}")])?;
    let namespace = if base.is_remote { "remotes" } else { "heads" };
    let target = format!("refs/{namespace}/{}", base.name);
    git::read(repo, ["check-ref-format", &target])?;
    let oid = git::read(repo, ["show-ref", "--verify", "--hash", &target])?;
    let oid = String::from_utf8_lossy(&oid);
    if git::read(repo, ["rev-parse", "--verify", "--quiet", "HEAD"]).is_ok() {
        git::check_tree_change(repo, oid.trim(), name)?;
    }
    git::write(
        repo,
        [
            "switch",
            "--quiet",
            "--no-overwrite-ignore",
            "--no-track",
            "--create",
            name,
            oid.trim(),
        ],
        Vec::new(),
    )
}

/// Akhir dari merge yang tidak gagal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Merged {
    /// Semua commit-nya sudah ada di branch aktif; tidak ada yang berubah.
    Unchanged,
    /// Branch aktif maju tanpa commit baru.
    FastForward,
    /// Commit gabungan dibuat.
    Committed,
    /// Merge berhenti di bentrok. Setelah bentroknya dibereskan, commit biasa
    /// menyelesaikannya; `message` adalah pesan yang disiapkan git.
    Conflicts { message: String },
}

/// Ganti nama branch lokal. Branch yang sedang aktif ikut berganti nama, dan
/// pesan commitnya tidak berubah.
pub fn rename_branch(repo: &Path, from: &BranchEntry, to: &str) -> Result<(), GitError> {
    ongoing::refuse(repo)?;
    refuse_worktree(from, "renamed")?;
    git::write(
        repo,
        [
            "-c",
            "advice.refSyntax=false",
            "branch",
            "--move",
            &from.name,
            to,
        ],
        Vec::new(),
    )
}

/// Hapus branch lokal. Git menolak bila commit-nya belum tergabung ke induknya.
pub fn delete_branch(repo: &Path, branch: &BranchEntry) -> Result<(), GitError> {
    ongoing::refuse(repo)?;
    refuse_worktree(branch, "deleted")?;
    git::write(repo, ["branch", "--delete", &branch.name], Vec::new())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MergePreview {
    /// Commit tujuan, lalu commit sumber.
    pub tips: [String; 2],
    pub incoming: u32,
    pub local: u32,
    pub conflicts: Vec<PathBuf>,
    pub has_conflicts: bool,
    pub changed: Vec<PathBuf>,
}

fn merge_ref(source: &BranchEntry) -> String {
    let namespace = if source.is_remote { "remotes" } else { "heads" };
    format!("refs/{namespace}/{}", source.name)
}

fn merge_tips(repo: &Path, source: &BranchEntry, into: &str) -> Result<[String; 2], GitError> {
    ongoing::refuse(repo)?;
    let now = Branch::read(repo)?;
    if now.head != Head::Branch(into.to_owned()) {
        return Err(GitError::Failed(format!(
            "This repository is on {} now, not {into}, so nothing was merged.",
            now.label()
        )));
    }
    let target = now.oid.ok_or_else(|| {
        GitError::Failed("Create the first commit before previewing a merge.".into())
    })?;
    let output = git::read(repo, ["show-ref", "--verify", "--hash", &merge_ref(source)])?;
    let tip = String::from_utf8_lossy(&output).trim().to_owned();
    crate::file_history::check_oid(&tip)?;
    Ok([target, tip])
}

/// Simulasikan dua commit yang tetap, termasuk bila branch berubah selama proses.
pub fn preview_merge(
    repo: &Path,
    source: &BranchEntry,
    into: &str,
) -> Result<MergePreview, GitError> {
    let tips = merge_tips(repo, source, into)?;
    let counts = crate::workspace::drift(repo, &tips[0], &tips[1])
        .ok_or_else(|| GitError::Failed("Could not compare the branch histories.".into()))?;
    // Untuk dua riwayat yang segaris, pohon hasil sudah tersedia.
    let (tree, conflicts, has_conflicts) = if counts.ahead == 0 {
        (tips[0].clone(), Vec::new(), false)
    } else if counts.behind == 0 {
        (tips[1].clone(), Vec::new(), false)
    } else {
        let (raw, has_conflicts) = git::merge_tree(repo, &tips[0], &tips[1])?;
        let mut fields = raw.split(|b| *b == 0);
        let tree = String::from_utf8_lossy(fields.next().unwrap_or_default()).into_owned();
        crate::file_history::check_oid(&tree)?;
        let conflicts = fields
            .take_while(|v| !v.is_empty())
            .map(path_from_bytes)
            .collect();
        (tree, conflicts, has_conflicts)
    };
    let diff = git::read(
        repo,
        [
            "diff-tree",
            "--no-commit-id",
            "--no-renames",
            "--name-only",
            "-r",
            "-z",
            &tips[0],
            &tree,
            "--",
        ],
    )?;
    let changed = diff
        .split(|b| *b == 0)
        .filter(|p| !p.is_empty())
        .map(path_from_bytes)
        .collect();
    Ok(MergePreview {
        tips,
        incoming: counts.ahead,
        local: counts.behind,
        conflicts,
        has_conflicts,
        changed,
    })
}

/// Periksa sekali lagi saat keluar dari antrean, sebelum Git mengubah repo.
pub fn merge_reviewed(
    repo: &Path,
    source: &BranchEntry,
    into: &str,
    tips: &[String; 2],
) -> Result<Merged, GitError> {
    if &merge_tips(repo, source, into)? != tips {
        return Err(GitError::Failed(
            "A branch changed while waiting. Preview the merge again.".into(),
        ));
    }
    run_merge(repo, &merge_ref(source), Some(&tips[0]))
}

/// Gabungkan `source` ke branch aktif, yang harus masih `into`. Tidak bisa
/// dimulai bila ada operasi Git lain yang belum selesai.
pub fn merge(repo: &Path, source: &BranchEntry, into: &str) -> Result<Merged, GitError> {
    ongoing::refuse(repo)?;
    let now = Branch::read(repo)?;
    if now.head != Head::Branch(into.to_owned()) {
        return Err(GitError::Failed(format!(
            "This repository is on {} now, not {into}, so nothing was merged.",
            now.label()
        )));
    }
    run_merge(repo, &merge_ref(source), now.oid.as_deref())
}

fn run_merge(repo: &Path, reference: &str, before: Option<&str>) -> Result<Merged, GitError> {
    git::protect_local_files(repo, reference, reference)?;
    let Err(error) = git::write(
        repo,
        [
            "merge",
            "--no-overwrite-ignore",
            "--quiet",
            "--no-edit",
            "--",
            reference,
        ],
        Vec::new(),
    ) else {
        return Ok(after(repo, before));
    };
    // Konflik bukan kegagalan: merge menunggu dibereskan, lalu di-commit.
    if git::has_conflicts(repo) && Ongoing::read(repo) == Some(Ongoing::Merge) {
        return Ok(Merged::Conflicts {
            message: merge_message(&git::directory(repo)),
        });
    }
    Err(error)
}

/// Bentuk akhirnya, menurut HEAD setelah digabungkan.
fn after(repo: &Path, before: Option<&str>) -> Merged {
    let text = |arguments: &[&str]| {
        git::read(repo, arguments).map(|output| String::from_utf8_lossy(&output).trim().to_owned())
    };
    let head = text(&["rev-parse", "HEAD"]).ok();
    if head.as_deref() == before {
        return Merged::Unchanged;
    }
    // Satu induk berarti hanya maju; dua berarti commit gabungan.
    match text(&["rev-list", "--parents", "--max-count=1", "HEAD"]) {
        Ok(line) if line.split(' ').count() >= 3 => Merged::Committed,
        _ => Merged::FastForward,
    }
}

/// Branch yang dipakai worktree lain tidak boleh dipindah atau dihapus: git
/// menolaknya juga, tetapi pesannya di sini sudah menyebut foldernya.
fn refuse_worktree(branch: &BranchEntry, done: &str) -> Result<(), GitError> {
    let Some(path) = &branch.worktree else {
        return Ok(());
    };
    // Pilihan ini bisa sudah lama; hanya menolak bila masih dipakai di sana.
    let head = git::read(path, ["symbolic-ref", "--quiet", "--short", "HEAD"]).ok();
    let checked = head
        .as_deref()
        .map(|output| String::from_utf8_lossy(output).trim() == branch.name)
        .unwrap_or(false);
    if checked {
        return Err(GitError::Failed(format!(
            "{} is checked out at {}, so it cannot be {done}.",
            branch.name,
            path.display()
        )));
    }
    Ok(())
}

/// Tolak meninggalkan commit yang tidak dimiliki branch mana pun: setelah
/// HEAD pindah, commit itu hanya bisa ditemukan lewat reflog. `target` adalah
/// commit tujuannya, bila bukan sebuah branch.
pub(crate) fn refuse_to_strand(repo: &Path, target: Option<&str>) -> Result<(), GitError> {
    let detached = git::read(repo, ["symbolic-ref", "--quiet", "HEAD"]).is_err();
    if !detached {
        return Ok(());
    }
    let range = ["HEAD", "--not", "--branches", "--tags", "--remotes"];
    match git::count(repo, range.into_iter().chain(target))? {
        0 => Ok(()),
        count => Err(GitError::Failed(format!(
            "{} here {} on no branch and would be lost. Create a branch first to keep {}.",
            commits(count),
            if count == 1 { "is" } else { "are" },
            if count == 1 { "it" } else { "them" },
        ))),
    }
}

pub(crate) fn commits(count: u32) -> String {
    match count {
        1 => "1 commit".into(),
        _ => format!("{count} commits"),
    }
}
