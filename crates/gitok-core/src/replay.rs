//! Operasi dari History. Pratinjau diikat ke HEAD, branch, dan urutan commit
//! yang dipilih. Urutan baru hanya boleh memakai commit dari daftar itu.
use crate::{Commit, GitError, Ongoing, RepoStatus, commit_by_oid, git, history};
use std::{fs, path::Path};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    CherryPick,
    Revert,
    Rebase,
    Continue,
    Abort,
}

impl Operation {
    pub fn label(self) -> &'static str {
        match self {
            Self::CherryPick => "Cherry-pick",
            Self::Revert => "Revert",
            Self::Rebase => "Interactive rebase",
            Self::Continue => "Continue",
            Self::Abort => "Abort",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replay {
    state: RepoStatus,
    operation: Operation,
    target: Option<String>,
    commits: Vec<Commit>,
    published: bool,
    context: Vec<Option<Vec<u8>>>,
}

fn error(text: &str) -> GitError {
    GitError::Failed(text.to_owned())
}

fn command(ongoing: Option<Ongoing>) -> Result<&'static str, GitError> {
    match ongoing {
        Some(Ongoing::CherryPick { .. }) => Ok("cherry-pick"),
        Some(Ongoing::Revert { .. }) => Ok("revert"),
        Some(Ongoing::Rebase) => Ok("rebase"),
        _ => Err(error("This operation is no longer in progress.")),
    }
}

impl Replay {
    pub fn read(repo: &Path, operation: Operation, target: Option<&str>) -> Result<Self, GitError> {
        let state = RepoStatus::read(repo)?;
        if state.lock.is_some() {
            return Err(error("Wait for the index lock to be released."));
        }
        let mut commits = Vec::new();
        let mut published = false;
        let mut context = Vec::new();
        match operation {
            Operation::Continue | Operation::Abort => {
                command(state.ongoing)?;
                if operation == Operation::Continue && !state.conflicts.is_empty() {
                    return Err(error("Resolve the conflicts and stage the result first."));
                }
                if operation == Operation::Abort
                    && state
                        .unstaged
                        .iter()
                        .any(|c| c.kind == crate::ChangeKind::Untracked)
                {
                    return Err(error("Move untracked files to safety before aborting."));
                }
                if state
                    .unstaged
                    .iter()
                    .any(|c| c.kind != crate::ChangeKind::Untracked)
                {
                    return Err(error("Review and stage your unstaged edits first."));
                }
                let dir = git::directory(repo);
                for path in [
                    "CHERRY_PICK_HEAD",
                    "REVERT_HEAD",
                    "REBASE_HEAD",
                    "rebase-merge/head-name",
                    "rebase-merge/orig-head",
                    "rebase-merge/onto",
                    "rebase-merge/git-rebase-todo",
                    "rebase-merge/done",
                    "rebase-apply/next",
                    "sequencer/todo",
                    "sequencer/head",
                ] {
                    let entry = match fs::read(dir.join(path)) {
                        Ok(bytes) => Some(bytes),
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                        Err(e) => return Err(GitError::Failed(e.to_string())),
                    };
                    context.push(entry);
                }
                context.push(Some(git::read(repo, ["ls-files", "--stage", "-z"])?));
                for conflict in &state.conflicts {
                    let bytes = match crate::versions::worktree(repo, &conflict.path) {
                        crate::FileContent::Bytes(bytes) => Some(bytes),
                        crate::FileContent::Missing => None,
                        _ => {
                            return Err(error(
                                "Review this conflict in a terminal before continuing.",
                            ));
                        }
                    };
                    context.push(bytes);
                }
            }
            _ => {
                if !state.is_clean() {
                    return Err(error(
                        "Commit or stash your changes and finish any ongoing operation first.",
                    ));
                }
                let oid = target.ok_or_else(|| error("Select a commit first."))?;
                let commit = commit_by_oid(repo, oid)?;
                if commit.is_merge() {
                    return Err(error(
                        "Choose a non-merge commit. Merge commits require a mainline parent.",
                    ));
                }
                if operation == Operation::Rebase {
                    if state.branch.is_detached() {
                        return Err(error("Switch to a branch before rebasing."));
                    }
                    let mut recent =
                        history::commits(repo, &["--first-parent", "--max-count=100", "HEAD"])?;
                    let message =
                        "Select one of the latest 100 first-parent commits on the current branch.";
                    let pos = recent
                        .iter()
                        .position(|c| c.oid == oid)
                        .ok_or_else(|| error(message))?;
                    recent.truncate(pos + 1);
                    if recent.iter().any(Commit::is_merge) {
                        return Err(error(
                            "Choose a range after the last merge to preserve merge history.",
                        ));
                    }
                    published = !git::read(
                        repo,
                        [
                            "for-each-ref",
                            "--count=1",
                            "--format=%(refname)",
                            "--contains",
                            oid,
                            "refs/remotes/",
                        ],
                    )?
                    .is_empty();
                    recent.reverse();
                    commits = recent;
                } else {
                    commits.push(commit);
                }
            }
        }
        Ok(Self {
            operation,
            state,
            target: target.map(str::to_owned),
            commits,
            published,
            context,
        })
    }

    pub fn operation(&self) -> Operation {
        self.operation
    }
    pub fn commits(&self) -> &[Commit] {
        &self.commits
    }
    pub fn published(&self) -> bool {
        self.published
    }
    pub fn status(&self) -> &RepoStatus {
        &self.state
    }

    /// Urutan indeks mulai nol. Commit yang dikeluarkan ditulis sebagai
    /// drop eksplisit agar Git tetap memeriksa kelengkapan daftar.
    pub fn run(&self, repo: &Path, order: &[usize]) -> Result<(), GitError> {
        let current = Self::read(repo, self.operation, self.target.as_deref())?;
        if &current != self {
            return Err(error("The repository changed. Review the operation again."));
        }
        match self.operation {
            Operation::CherryPick => git::replay(
                repo,
                &["cherry-pick", "--no-edit", &self.commits[0].oid],
                None,
            ),
            Operation::Revert => {
                git::replay(repo, &["revert", "--no-edit", &self.commits[0].oid], None)
            }
            Operation::Continue | Operation::Abort => {
                let flag = if self.operation == Operation::Continue {
                    "--continue"
                } else {
                    "--abort"
                };
                git::replay(repo, &[command(self.state.ongoing)?, flag], None)
            }
            Operation::Rebase => {
                if order.is_empty() || order.iter().copied().eq(0..self.commits.len()) {
                    return Err(error(
                        "Keep at least one commit and change the order or drop a commit.",
                    ));
                }
                let mut sequence = String::new();
                let mut seen = vec![false; self.commits.len()];
                for &ix in order {
                    if ix >= seen.len() || seen[ix] {
                        return Err(error("Invalid commit order."));
                    }
                    seen[ix] = true;
                    sequence.push_str(&format!("pick {}\n", self.commits[ix].oid));
                }
                for (ix, commit) in self.commits.iter().enumerate() {
                    if !seen[ix] {
                        sequence.push_str(&format!("drop {}\n", commit.oid));
                    }
                }
                let base = self.commits[0]
                    .parents
                    .first()
                    .map_or("--root", String::as_str);
                git::replay(
                    repo,
                    &[
                        "-c",
                        "rebase.updateRefs=false",
                        "-c",
                        "rebase.rebaseMerges=false",
                        "rebase",
                        "--interactive",
                        "--no-autosquash",
                        "--no-autostash",
                        "--no-fork-point",
                        base,
                    ],
                    Some(&sequence),
                )
            }
        }
    }
}
