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

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum RebaseAction {
    #[default]
    Pick,
    Fixup,
    Squash,
    Reword(String),
    Edit,
}
impl RebaseAction {
    fn verb(&self) -> &'static str {
        match self {
            Self::Pick => "pick",
            Self::Fixup => "fixup",
            Self::Squash => "squash",
            Self::Reword(_) => "reword",
            Self::Edit => "edit",
        }
    }
    pub fn folds(&self) -> bool {
        matches!(self, Self::Squash | Self::Fixup)
    }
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
    messages: Vec<String>,
    published: bool,
    context: Vec<Option<Vec<u8>>>,
    previous_range: Option<[String; 3]>,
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
        let mut messages = Vec::new();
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
                    let raw = git::read(
                        repo,
                        [
                            "log",
                            "--first-parent",
                            "--no-notes",
                            "--no-show-signature",
                            "--no-color",
                            "-z",
                            "--format=%B",
                            &format!("--max-count={}", recent.len()),
                            &recent[0].oid,
                            "--",
                        ],
                    )?;
                    messages = raw
                        .split_inclusive(|byte| *byte == 0)
                        .map(|v| {
                            String::from_utf8_lossy(v.strip_suffix(&[0]).unwrap_or(v))
                                .trim_end()
                                .to_owned()
                        })
                        .collect();
                    if messages.len() != recent.len() {
                        return Err(error("Could not load all commit messages."));
                    }
                    messages.reverse();
                    recent.reverse();
                    commits = recent;
                } else {
                    commits.push(commit);
                }
            }
        }
        let previous_range = match operation {
            Operation::Rebase => commits
                .first()
                .and_then(|c| c.parents.first())
                .zip(state.branch.oid.as_ref())
                .map(|(base, tip)| [base.clone(), tip.clone(), base.clone()]),
            Operation::Continue if state.ongoing == Some(Ongoing::Rebase) => {
                let dir = git::directory(repo).join("rebase-merge");
                let oid = |key: &str| {
                    let text = fs::read_to_string(dir.join(key)).ok()?;
                    crate::file_history::check_oid(text.trim()).ok()?;
                    Some(text.trim().to_owned())
                };
                oid("orig-head")
                    .zip(oid("onto"))
                    .map(|(tip, base)| [base.clone(), tip, base])
            }
            _ => None,
        };
        Ok(Self {
            previous_range,
            operation,
            state,
            target: target.map(str::to_owned),
            commits,
            messages,
            published,
            context,
        })
    }

    /// Capture only a completed rebase, while the queue still owns this worktree.
    /// A paused edit, failed inspection, or root rewrite offers manual selection.
    pub fn completed_range(&self, repo: &Path) -> Option<[String; 4]> {
        let [before, tip, after] = self.previous_range.clone()?;
        let now = RepoStatus::read_at_root(repo).ok()?;
        if now.ongoing.is_some() || now.branch.is_detached() {
            return None;
        }
        Some([before, tip, after, now.branch.oid?])
    }

    pub fn operation(&self) -> Operation {
        self.operation
    }
    pub fn commits(&self) -> &[Commit] {
        &self.commits
    }
    pub fn messages(&self) -> &[String] {
        &self.messages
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
        self.run_actions(repo, order, &vec![RebaseAction::Pick; self.commits.len()])
    }

    /// Only pair unique earlier subjects or hash prefixes. Ambiguous targets
    /// remain picks so the user can place them explicitly.
    pub fn autosquash(&self) -> (Vec<usize>, Vec<RebaseAction>) {
        let mut order = Vec::<usize>::new();
        let mut actions = vec![RebaseAction::Pick; self.commits.len()];
        for (ix, commit) in self.commits.iter().enumerate() {
            let mut pos = order.len();
            if let Some((prefix, target)) = commit.subject.split_once("! ")
                && matches!(prefix, "fixup" | "squash")
                && !target.is_empty()
            {
                let mut matches = (0..ix).filter(|&i| {
                    self.commits[i].subject == target
                        || (target.len() >= 4 && self.commits[i].oid.starts_with(target))
                });
                if let Some(parent) = matches.next()
                    && matches.next().is_none()
                    && let Some(found) = order.iter().position(|&i| i == parent)
                {
                    pos = found + 1;
                    while pos < order.len() && actions[order[pos]].folds() {
                        pos += 1
                    }
                    actions[ix] = if prefix == "fixup" {
                        RebaseAction::Fixup
                    } else {
                        RebaseAction::Squash
                    };
                }
            }
            order.insert(pos, ix);
        }
        (order, actions)
    }

    pub fn run_actions(
        &self,
        repo: &Path,
        order: &[usize],
        actions: &[RebaseAction],
    ) -> Result<(), GitError> {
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
                if actions.len() != self.commits.len()
                    || order
                        .first()
                        .and_then(|ix| actions.get(*ix))
                        .is_some_and(RebaseAction::folds)
                {
                    return Err(error("Squash and Fixup require a preceding commit."));
                }
                if order.is_empty()
                    || (order.iter().copied().eq(0..self.commits.len())
                        && actions.iter().all(|a| *a == RebaseAction::Pick))
                {
                    return Err(error(
                        "Keep at least one commit and change the order or drop a commit.",
                    ));
                }
                let mut sequence = String::new();
                let mut messages = Vec::new();
                let mut seen = vec![false; self.commits.len()];
                for &ix in order {
                    if ix >= seen.len() || seen[ix] {
                        return Err(error("Invalid commit order."));
                    }
                    seen[ix] = true;
                    let oid = &self.commits[ix].oid;
                    if let RebaseAction::Reword(message) = &actions[ix] {
                        if message.trim().is_empty() || message.contains('\0') {
                            return Err(error("Enter a non-empty commit message."));
                        }
                        messages.push((oid.as_str(), message.as_str()));
                    }
                    sequence.push_str(&format!("{} {oid}\n", actions[ix].verb()));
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
                    Some((&sequence, &messages)),
                )
            }
        }
    }
}
