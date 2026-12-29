//! Worktree: folder kerja tambahan untuk repo yang sama, dengan branch lain.

use std::{
    fs,
    path::{Path, PathBuf},
};

use crate::{
    branches::{commits, refuse_to_strand},
    git::{self, GitError},
    paths::{allowed_name, path_from_bytes},
    workspace::{RepoKind, RepoState, Workspace},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Worktree {
    pub path: PathBuf,
    /// `None` bila HEAD-nya terlepas.
    pub branch: Option<String>,
    pub oid: String,
    /// Folder asal repo, yang tidak bisa dihapus sebagai worktree.
    pub is_main: bool,
    /// Yang sedang dibuka.
    pub is_current: bool,
    /// Dikunci pengguna supaya tidak terhapus.
    pub is_locked: bool,
    /// Foldernya sudah tidak ada, atau ada di disk yang sedang tidak terpasang.
    pub is_missing: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Worktrees {
    /// Yang utama lebih dulu.
    pub entries: Vec<Worktree>,
    /// Tempat worktree baru dibuat.
    folder: PathBuf,
}

impl Worktrees {
    /// Folder untuk worktree baru dengan branch `name`.
    pub fn path_for(&self, name: &str) -> PathBuf {
        // Satu tingkat saja, supaya tidak ada folder kosong yang tertinggal
        // setelah worktree-nya dihapus. Karakter terlarang lainnya, seperti `?`
        // dan `*`, juga ditolak git sebagai nama branch.
        let name = name
            .trim()
            .replace(['/', '\\', ':', '"', '<', '>', '|'], "-");
        self.folder.join(allowed_name(name))
    }
}

/// Worktree milik `repo`, yaitu proyek `root` sendiri atau submodule-nya.
pub fn worktrees(root: &Path, repo: &Path) -> Result<Worktrees, GitError> {
    let entries = list(repo)?;
    let project = if root == repo {
        main_folder(&entries, repo)
    } else {
        main_folder(&list(root)?, root)
    };
    let mut name = project.file_name().unwrap_or_default().to_owned();
    // Di sebelah proyeknya, bukan di sebelah submodule: di sana folder baru
    // akan muncul sebagai file yang belum dikenal di repo induk.
    if let Ok(inside) = repo.strip_prefix(root) {
        for part in inside {
            name.push("-");
            name.push(part);
        }
    }
    name.push(".worktrees");
    Ok(Worktrees {
        folder: project.with_file_name(name),
        entries,
    })
}

fn main_folder(entries: &[Worktree], repo: &Path) -> PathBuf {
    entries
        .iter()
        .find(|entry| entry.is_main)
        .map_or_else(|| repo.to_owned(), |entry| entry.path.clone())
}

fn list(repo: &Path) -> Result<Vec<Worktree>, GitError> {
    // Hanya format NUL dapat membedakan nama folder yang berisi baris baru.
    let output = git::read(repo, ["worktree", "list", "--porcelain", "-z"])?;
    let current = real(repo);
    let mut entries: Vec<Worktree> = Vec::new();
    let (mut is_first, mut is_bare) = (true, false);
    for line in output.split(|byte| *byte == 0) {
        let split = line.iter().position(|byte| *byte == b' ');
        let (key, value) = split.map_or((line, &b""[..]), |at| (&line[..at], &line[at + 1..]));
        let text = || String::from_utf8_lossy(value).into_owned();
        if key == b"worktree" {
            let listed = path_from_bytes(value);
            let path = if is_first {
                working_folder(listed)
            } else {
                listed
            };
            entries.push(Worktree {
                is_current: real(&path) == current,
                is_main: is_first,
                is_locked: false,
                is_missing: !path.exists(),
                branch: None,
                oid: String::new(),
                path,
            });
            is_first = false;
            continue;
        }
        let Some(entry) = entries.last_mut() else {
            continue;
        };
        match key {
            b"HEAD" => entry.oid = text(),
            b"branch" => {
                let name = text();
                entry.branch = Some(name.strip_prefix("refs/heads/").unwrap_or(&name).to_owned());
            }
            b"locked" => entry.is_locked = true,
            b"bare" => is_bare = true,
            _ => {}
        }
    }
    // Repo bare tidak punya folder kerja untuk dibuka.
    if is_bare {
        entries.remove(0);
    }
    Ok(entries)
}

/// Untuk submodule, git menyebut folder datanya di `.git/modules` alih-alih
/// folder kerjanya.
fn working_folder(listed: PathBuf) -> PathBuf {
    if listed.join(".git").exists() {
        return listed;
    }
    match git::read(&listed, ["rev-parse", "--show-toplevel"]) {
        Ok(output) if !output.is_empty() => {
            path_from_bytes(output.strip_suffix(b"\n").unwrap_or(&output))
        }
        _ => listed,
    }
}

fn real(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_owned())
}

/// Buat worktree di `path`. Branch yang sudah ada dipakai, yang hanya ada di
/// remote diikuti, dan selain itu dibuat dari commit saat ini.
pub fn add_worktree(repo: &Path, path: &Path, branch: &str) -> Result<(), GitError> {
    let local = format!("refs/heads/{branch}");
    let found = git::read(
        repo,
        [
            "for-each-ref",
            "--format=%(refname)",
            &local,
            &format!("refs/remotes/*/{branch}"),
        ],
    )
    .unwrap_or_default();
    // Pola tanpa `*` juga cocok dengan isinya. `feature` menemukan `feature/a`.
    let known = String::from_utf8_lossy(&found)
        .lines()
        .any(|name| name == local || name.starts_with("refs/remotes/"));
    let mut arguments = vec![
        "-c".as_ref(),
        "advice.refSyntax=false".as_ref(),
        "worktree".as_ref(),
        "add".as_ref(),
        "--quiet".as_ref(),
    ];
    if known {
        arguments.extend(["--".as_ref(), path.as_os_str(), branch.as_ref()]);
    } else {
        arguments.extend([
            "-b".as_ref(),
            branch.as_ref(),
            "--".as_ref(),
            path.as_os_str(),
        ]);
    }
    git::write(repo, arguments, Vec::new())
}

/// Hapus folder worktree dan catatannya. Branch dan commit-nya tetap ada.
/// Ditolak bila ada pekerjaan yang hanya tersimpan di sana.
pub fn remove_worktree(repo: &Path, path: &Path) -> Result<(), GitError> {
    let mut arguments = vec!["worktree".as_ref(), "remove".as_ref()];
    if path.exists() {
        let workspace = Workspace::open(path)?;
        let at_risk = at_risk(&workspace)?;
        if !at_risk.is_empty() {
            return Err(GitError::Failed(format!(
                "Not removed, because this worktree has work that is saved nowhere else: {}.",
                at_risk.join(", ")
            )));
        }
        // Git selalu menolak worktree yang submodule-nya aktif, bersih atau
        // tidak. Yang di atas sudah memeriksanya lebih teliti.
        if workspace
            .repos
            .iter()
            .any(|repo| repo.depth > 0 && repo.status().is_some())
        {
            arguments.push("--force".as_ref());
        }
    }
    arguments.extend(["--".as_ref(), path.as_os_str()]);
    git::write(repo, arguments, Vec::new())
}

/// Yang akan hilang untuk selamanya bila worktree ini dihapus. Data git
/// submodule-nya ikut terhapus, jadi commit yang belum di-push pun hilang.
fn at_risk(workspace: &Workspace) -> Result<Vec<String>, GitError> {
    let mut found = Vec::new();
    for repo in &workspace.repos {
        let name = match &repo.kind {
            RepoKind::Root => String::new(),
            RepoKind::Submodule { .. } => format!(" in {}", repo.name()),
        };
        let status = match &repo.state {
            RepoState::Ready(status) => status,
            RepoState::Failed(_) => {
                found.push(format!("unreadable files{name}"));
                continue;
            }
            // Pernah dipakai lalu dilepas; data git-nya masih tersimpan.
            RepoState::Uninitialized => {
                if let RepoKind::Submodule { parent, path, .. } = &repo.kind
                    && git::directory(parent).join("modules").join(path).exists()
                {
                    found.push(format!("earlier Git data{name}"));
                }
                continue;
            }
        };
        if !status.is_clean() || has_hidden_changes(&repo.path)? {
            found.push(format!("uncommitted changes{name}"));
        }
        if repo.depth == 0 {
            // Branch dan stash dipakai bersama oleh semua worktree.
            if refuse_to_strand(&repo.path, None).is_err() {
                found.push("commits on no branch".into());
            }
            continue;
        }
        let unpushed = git::count(&repo.path, ["HEAD", "--branches", "--not", "--remotes"])?;
        if unpushed > 0 {
            found.push(format!("{}{name} on no remote", commits(unpushed)));
        }
        if git::read(
            &repo.path,
            ["rev-parse", "--verify", "--quiet", "refs/stash"],
        )
        .is_ok()
        {
            found.push(format!("stashed changes{name}"));
        }
        if list(&repo.path)?.len() > 1 {
            found.push(format!("other worktrees{name}"));
        }
    }
    Ok(found)
}

/// Perubahan yang sengaja tidak dilaporkan [`crate::RepoStatus`], misalnya di
/// dalam submodule yang tidak terdaftar.
fn has_hidden_changes(repo: &Path) -> Result<bool, GitError> {
    let arguments = [
        "status",
        "--porcelain",
        "-z",
        "--untracked-files=all",
        "--ignore-submodules=none",
    ];
    Ok(!git::read(repo, arguments)?.is_empty())
}

/// Proyek paling luar yang memuat `repo` sebagai submodule, atau `repo`
/// sendiri.
pub fn outermost(repo: &Path) -> PathBuf {
    let mut project = repo.to_owned();
    while let Ok(output) = git::read(&project, ["rev-parse", "--show-superproject-working-tree"]) {
        let parent = output.strip_suffix(b"\n").unwrap_or(&output);
        if parent.is_empty() {
            break;
        }
        project = path_from_bytes(parent);
    }
    project
}

/// A pull request belongs to the base repository, including when its
/// contributor uses a fork. Only the configured base remote is contacted.
#[derive(Clone, Debug)]
pub struct PullWorktree {
    root: PathBuf,
    repo: PathBuf,
    remote: crate::RemoteEntry,
    number: u64,
    oid: String,
    path: PathBuf,
    branch: String,
}

impl PullWorktree {
    pub fn review(
        root: &Path,
        repo: &Path,
        remote: &crate::RemoteEntry,
        number: u64,
        oid: &str,
    ) -> Result<Self, GitError> {
        if number == 0
            || !matches!(oid.len(), 40 | 64)
            || !oid.bytes().all(|c| c.is_ascii_hexdigit())
        {
            return Err(GitError::Failed("Invalid pull request revision.".into()));
        }
        if crate::repository_root(repo)? != repo {
            return Err(GitError::Failed(
                "Refresh the repository before continuing.".into(),
            ));
        }
        crate::remote::verify_remote(repo, remote)?;
        let branch = format!("review/pr-{number}-{}", &oid[..12]);
        let path = worktrees(root, repo)?.path_for(&branch);
        if path.symlink_metadata().is_ok() {
            return Err(GitError::Failed(format!(
                "Folder already exists. Check Worktrees before continuing. {}",
                path.display()
            )));
        }
        Ok(Self {
            root: root.to_owned(),
            repo: repo.to_owned(),
            remote: remote.clone(),
            number,
            oid: oid.to_owned(),
            path,
            branch,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn branch(&self) -> &str {
        &self.branch
    }

    pub fn create(&self, repo: &Path, cancel: &crate::Cancel) -> Result<(), GitError> {
        if self.repo != repo
            || Self::review(&self.root, repo, &self.remote, self.number, &self.oid)?.path
                != self.path
        {
            return Err(GitError::Failed(
                "The worktree destination changed. Review it again.".into(),
            ));
        }
        let source = format!("refs/pull/{}/head", self.number);
        // An explicit refmap keeps a fetch from updating tracking branches.
        // Compare the fetched ref, even if the old commit is already local.
        let target = format!("refs/gitok/pulls/{}/{}", self.remote.name, self.number);
        git::write_until(
            repo,
            [
                "fetch",
                "--no-prune",
                "--no-tags",
                "--no-recurse-submodules",
                "--no-write-fetch-head",
                "--refmap=",
                "--",
                &self.remote.name,
                &format!("+{source}:{target}"),
            ],
            vec![],
            cancel,
            "Pull request fetch cancelled.",
        )?;
        let actual = git::read(
            repo,
            ["rev-parse", "--verify", &format!("{target}^{{commit}}")],
        )?;
        if actual.trim_ascii() != self.oid.as_bytes() {
            return Err(GitError::Failed(
                "The pull request changed. Refresh and review the new revision.".into(),
            ));
        }
        let local = format!("refs/heads/{}", self.branch);
        let existing = git::read(
            repo,
            ["for-each-ref", "--format=%(refname) %(objectname)", &local],
        )?;
        let mut args: Vec<&std::ffi::OsStr> =
            vec!["worktree".as_ref(), "add".as_ref(), "--quiet".as_ref()];
        if existing.is_empty() {
            args.extend([
                "--no-track".as_ref(),
                "-b".as_ref(),
                self.branch.as_ref(),
                "--".as_ref(),
                self.path.as_os_str(),
                self.oid.as_ref(),
            ]);
        } else if existing.trim_ascii() == format!("{local} {}", self.oid).as_bytes() {
            args.extend(["--".as_ref(), self.path.as_os_str(), self.branch.as_ref()]);
        } else {
            return Err(GitError::Failed(
                "The review branch has changed. Keep its commits and choose a different revision."
                    .into(),
            ));
        }
        git::write(repo, args, vec![])?;
        let head = git::read(&self.path, ["rev-parse", "--verify", "HEAD"])?;
        if head.trim_ascii() != self.oid.as_bytes() {
            return Err(GitError::Failed(
                "Worktree HEAD changed during checkout. Review it in Worktrees before opening."
                    .into(),
            ));
        }
        Ok(())
    }
}
