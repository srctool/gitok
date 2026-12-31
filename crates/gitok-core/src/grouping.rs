//! Satu rencana untuk isi staging yang sudah ditinjau. Tiap commit memakai
//! index sementara. Index asli sudah berisi hasil akhir yang diinginkan,
//! termasuk perubahan yang sengaja dibiarkan di luar pilihan.

use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    path::{Path, PathBuf},
};

use crate::{
    Branch, Cancel, Change, GitError, Proposal, RepoStatus, Scope, git, history, index,
    proposal::Index,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitGroup {
    pub files: Vec<usize>,
    pub message: String,
}

#[derive(Debug, PartialEq, Eq)]
pub struct CommitPlan {
    branch: Branch,
    snapshot: Proposal,
}

fn failed(reason: &str) -> GitError {
    GitError::Failed(reason.into())
}

impl CommitPlan {
    pub fn new(repo: &Path) -> Result<Self, GitError> {
        let status = RepoStatus::read(repo)?;
        if status.staged.is_empty() {
            return Err(failed("Stage the changes to group first."));
        }
        let snapshot = Proposal::new(repo)?;
        if snapshot.scope() != Scope::Staged || status.branch != Branch::read(repo)? {
            return Err(failed(
                "The repository changed. Review the staged files again.",
            ));
        }
        Ok(Self {
            branch: status.branch,
            snapshot,
        })
    }

    pub fn changes(&self) -> &[Change] {
        self.snapshot.changes()
    }

    pub fn groups(&self) -> Vec<CommitGroup> {
        Self::suggest_groups(self.changes())
    }

    /// Saran yang sama bisa dipakai sebelum staging, untuk menyusun changelist.
    pub fn suggest_groups(changes: &[Change]) -> Vec<CommitGroup> {
        let mut buckets = BTreeMap::<(PathBuf, &str), Vec<usize>>::new();
        for (ix, change) in changes.iter().enumerate() {
            let path = &change.path;
            let folder = path.parent().unwrap_or(Path::new(""));
            let category = match path.extension().and_then(|e| e.to_str()) {
                Some("md" | "rst" | "adoc") => "docs",
                _ if folder.iter().any(|part| part == "tests" || part == "test") => "test",
                _ => "code",
            };
            buckets
                .entry((folder.to_owned(), category))
                .or_default()
                .push(ix);
        }
        buckets
            .into_values()
            .map(|files| {
                let message = Self::describe_group(changes, &files);
                CommitGroup { files, message }
            })
            .collect()
    }

    pub fn suggestion(&self, files: &[usize]) -> String {
        Self::describe_group(self.changes(), files)
    }

    /// Petakan pilihan ke snapshot index. Jangan diam-diam mengurangi daftar
    /// bila satu file hilang, berpindah atau belum di-stage.
    pub fn group_for(
        &self,
        branch: &Branch,
        paths: &BTreeSet<PathBuf>,
    ) -> Result<CommitGroup, GitError> {
        let files: Vec<_> = self
            .changes()
            .iter()
            .enumerate()
            .filter_map(|(ix, change)| paths.contains(&change.path).then_some(ix))
            .collect();
        if self.branch.head != branch.head
            || self.branch.oid != branch.oid
            || paths.is_empty()
            || files.len() != paths.len()
        {
            return Err(failed(
                "The branch or staged files changed. Review the changelist again.",
            ));
        }
        Ok(CommitGroup {
            message: self.suggestion(&files),
            files,
        })
    }

    fn describe_group(source: &[Change], files: &[usize]) -> String {
        let changes = files
            .iter()
            .filter_map(|&ix| source.get(ix))
            .cloned()
            .collect::<Vec<_>>();
        match changes.as_slice() {
            [] => String::new(),
            [change] => crate::proposal::describe(change),
            _ => {
                let mut summary = crate::proposal::summarize(&changes);
                if let Some(folder) = changes[0]
                    .path
                    .parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    && changes.iter().all(|c| c.path.parent() == Some(folder))
                {
                    summary.push_str(&format!(" in {}", folder.display()));
                }
                summary.replace(|c: char| c.is_control(), "?")
            }
        }
    }

    pub(crate) fn check(&self, repo: &Path, head: Option<&str>) -> Result<(), GitError> {
        let state = RepoStatus::read(repo)?;
        if state.branch.head != self.branch.head
            || state.branch.oid.as_deref() != head
            || state.lock.is_some()
            || state.ongoing.is_some()
            || !state.conflicts.is_empty()
            || Index::copy(repo)?.tree(repo)? != self.snapshot.tree
        {
            return Err(failed(
                "The branch or staging area changed. Review the remaining files again.",
            ));
        }
        Ok(())
    }

    fn prepare(
        &self,
        repo: &Path,
        groups: &[CommitGroup],
        cancel: &Cancel,
    ) -> Result<Vec<String>, GitError> {
        if groups.is_empty() {
            return Err(failed("Choose at least one group."));
        }
        let index = Index::copy(repo)?;
        index.run(repo, &["read-tree", &self.snapshot.base], vec![])?;
        let mut seen = HashSet::new();
        let mut trees = Vec::new();
        let mut previous = self.snapshot.base.clone();
        for group in groups {
            if cancel.is_requested() {
                return Err(failed("Stopped before the first commit."));
            }
            if group.files.is_empty()
                || group.message.trim().is_empty()
                || group.message.contains('\0')
            {
                return Err(failed("Each group needs files and a message."));
            }
            let mut selected = Vec::new();
            for &ix in &group.files {
                if !seen.insert(ix) {
                    return Err(failed("A file belongs to more than one group."));
                }
                selected.push(
                    self.changes()
                        .get(ix)
                        .ok_or_else(|| failed("Unknown staged file."))?,
                );
            }
            let paths = index::path_list(selected.iter().copied())?;
            let source = format!("--source={}", self.snapshot.tree);
            let args = index::on_paths(&["restore", "--staged", &source]);
            index.run(repo, &args, paths)?;
            let tree = index.tree(repo)?;
            let changes = history::changes(repo, &[&previous, &tree])?;
            if changes.len() != selected.len()
                || !changes.iter().all(|change| selected.contains(&change))
            {
                return Err(failed(
                    "These paths cannot be separated safely. Keep related files in the same group.",
                ));
            }
            previous.clone_from(&tree);
            trees.push(tree);
        }
        Ok(trees)
    }

    pub(crate) fn staged_tree(&self) -> &str {
        &self.snapshot.tree
    }

    pub(crate) fn commit_one(
        &self,
        repo: &Path,
        head: Option<&str>,
        tree: &str,
        message: &str,
        cancel: &Cancel,
    ) -> Result<String, GitError> {
        let index = Index::copy(repo)?;
        index.run(repo, &["read-tree", tree], vec![])?;
        self.check(repo, head)?;
        if cancel.is_requested() {
            return Err(failed("Stopped before the next commit."));
        }
        index.run(
            repo,
            &["commit", "--quiet", "--file=-"],
            message.as_bytes().to_vec(),
        )?;
        let current = git::read(
            repo,
            [
                "log",
                "-1",
                "--no-show-signature",
                "--no-notes",
                "--format=%H %T %P",
                "HEAD",
                "--",
            ],
        )?;
        let current = String::from_utf8_lossy(&current);
        let mut parts = current.split_whitespace();
        let oid = parts
            .next()
            .ok_or_else(|| failed("Cannot verify the new commit."))?;
        if parts.next() != Some(tree) || parts.next() != head || parts.next().is_some() {
            return Err(failed(&format!(
                "Unexpected commit {oid}. Check History and staging before continuing."
            )));
        }
        Ok(oid.to_owned())
    }

    pub fn commit(
        &self,
        repo: &Path,
        groups: &[CommitGroup],
        cancel: &Cancel,
    ) -> Result<Vec<String>, GitError> {
        let mut completed = Vec::new();
        let mut run = || -> Result<(), GitError> {
            let mut head = self.branch.oid.clone();
            self.check(repo, head.as_deref())?;
            let trees = self.prepare(repo, groups, cancel)?;
            for (group, tree) in groups.iter().zip(trees) {
                let oid = self.commit_one(repo, head.as_deref(), &tree, &group.message, cancel)?;
                completed.push(oid.clone());
                head = Some(oid);
            }
            Ok(())
        };
        if let Err(error) = run() {
            let made = completed
                .iter()
                .map(|oid| &oid[..7])
                .collect::<Vec<_>>()
                .join(", ");
            let left = groups
                .iter()
                .skip(completed.len())
                .flat_map(|g| &g.files)
                .filter_map(|&i| self.changes().get(i))
                .map(|c| c.path.display().to_string())
                .collect::<Vec<_>>()
                .join(", ");
            return Err(failed(&format!(
                "{error}\nVerified commits: {}\nUnconfirmed files: {left}",
                if made.is_empty() { "none" } else { &made }
            )));
        }
        Ok(completed)
    }
}
