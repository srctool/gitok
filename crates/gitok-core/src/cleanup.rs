//! Read-only local cleanup review. No fetch, pruning, force deletion or remote writes.
use crate::{BranchEntry, Commit, GitError, branches, git, history};
use std::{
    collections::HashSet,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Debug)]
pub struct CleanupCandidate {
    pub branch: BranchEntry,
    pub base: String,
    pub merged: bool,
    pub gone: bool,
    pub inactive: bool,
    pub pending: Vec<Commit>,
    tip: String,
    base_tip: String,
}

pub struct Cleanup {
    pub base: String,
    pub fetched: Option<SystemTime>,
    pub candidates: Vec<CleanupCandidate>,
}

pub(crate) fn protected(name: &str, patterns: &[String]) -> bool {
    matches!(name, "main" | "master" | "develop" | "production")
        || matches_protection(name, patterns)
}

pub(crate) fn matches_protection(name: &str, patterns: &[String]) -> bool {
    patterns.iter().any(|p| {
        p.strip_suffix('*')
            .map_or(name == p, |prefix| name.starts_with(prefix))
    })
}

pub(crate) fn protected_patterns(repo: &Path) -> Result<Vec<String>, GitError> {
    let config = git::read(repo, ["config", "--null", "--list"])?;
    Ok(patterns(&config))
}

pub(crate) fn patterns(config: &[u8]) -> Vec<String> {
    config
        .split(|b| *b == 0)
        .filter_map(|b| b.strip_prefix(b"gitok.protectedbranch\n"))
        .map(|b| String::from_utf8_lossy(b).into_owned())
        .collect()
}

/// Only edit exact values in the repository. Never interpret user input as a regex.
pub fn set_branch_protection(repo: &Path, pattern: &str, enabled: bool) -> Result<(), GitError> {
    const KEY: &str = "gitok.protectedBranch";
    if enabled {
        let sample = pattern
            .strip_suffix('*')
            .map_or_else(|| pattern.to_owned(), |prefix| format!("{prefix}x"));
        if sample.starts_with('-')
            || sample == "HEAD"
            || sample.contains('*')
            || sample.contains('\0')
            || sample.is_empty()
        {
            return Err(GitError::Failed(
                "Enter a branch name or a prefix ending in *.".into(),
            ));
        }
        git::read(repo, ["check-ref-format", &format!("refs/heads/{sample}")])?;
        if !protected_patterns(repo)?.iter().any(|p| p == pattern) {
            git::write(repo, ["config", "--local", "--add", KEY, pattern], vec![])?;
        }
    } else {
        let config = git::read(repo, ["config", "--local", "--null", "--list"])?;
        if !patterns(&config).iter().any(|p| p == pattern) {
            return Err(GitError::Failed(
                "This rule is not in the local repository config. Check inherited Git settings."
                    .into(),
            ));
        }
        git::write(
            repo,
            [
                "config",
                "--local",
                "--fixed-value",
                "--unset-all",
                KEY,
                pattern,
            ],
            vec![],
        )?;
    }
    Ok(())
}

fn guard() -> GitError {
    GitError::Failed("The branch or cleanup base changed. Review local branches again.".into())
}

impl Cleanup {
    pub fn read(repo: &Path) -> Result<Self, GitError> {
        let all = branches(repo)?;
        let base = all
            .iter()
            .find(|b| b.is_current)
            .ok_or_else(|| {
                GitError::Failed("Switch to a local branch before reviewing cleanup.".into())
            })?
            .name
            .clone();
        let base_tip = crate::branch_tip(repo, &base)?.oid;
        let merged = git::read(
            repo,
            [
                "for-each-ref",
                &format!("--merged={base_tip}"),
                "--format=%(refname)",
                "refs/heads",
            ],
        )?;
        let merged = String::from_utf8_lossy(&merged)
            .lines()
            .map(str::to_owned)
            .collect::<HashSet<_>>();
        let raw = git::read(
            repo,
            [
                "for-each-ref",
                "--format=%(refname)%09%(objectname)%09%(committerdate:unix)%09%(upstream)",
                "refs/heads",
                "refs/remotes",
            ],
        )?;
        let text = String::from_utf8_lossy(&raw);
        let refs = text
            .lines()
            .map(|l| l.split('\t').collect::<Vec<_>>())
            .filter(|v| v.len() == 4)
            .map(|v| (v[0], (v[1], v[2], v[3])))
            .collect::<std::collections::HashMap<_, _>>();
        let patterns = protected_patterns(repo)?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let mut candidates = vec![];
        for branch in all.into_iter().filter(|b| {
            !b.is_remote && !b.is_current && b.worktree.is_none() && !protected(&b.name, &patterns)
        }) {
            let name = format!("refs/heads/{}", branch.name);
            let Some(&(tip, date, upstream)) = refs.get(name.as_str()) else {
                continue;
            };
            let merged = merged.contains(&name);
            let gone = !upstream.is_empty() && !refs.contains_key(upstream);
            let inactive = date
                .parse::<u64>()
                .is_ok_and(|t| now.saturating_sub(t) >= 90 * 86400);
            if !(merged || gone || inactive) {
                continue;
            }
            let pending = if merged {
                vec![]
            } else {
                history::commits(repo, &["--max-count=6", &format!("{base_tip}..{tip}")])?
            };
            candidates.push(CleanupCandidate {
                branch,
                base: base.clone(),
                base_tip: base_tip.clone(),
                tip: tip.to_owned(),
                merged,
                gone,
                inactive,
                pending,
            });
        }
        candidates.sort_by_key(|b| (!b.merged, !b.gone));
        let fetched = git::directory(repo)
            .join("FETCH_HEAD")
            .symlink_metadata()
            .ok()
            .filter(|m| m.is_file())
            .and_then(|m| m.modified().ok());
        Ok(Self {
            base,
            fetched,
            candidates,
        })
    }
}

impl CleanupCandidate {
    pub fn delete(&self, repo: &Path) -> Result<(), GitError> {
        let fresh = Cleanup::read(repo)?;
        if fresh.base != self.base {
            return Err(guard());
        }
        let row = fresh
            .candidates
            .iter()
            .find(|b| {
                b.merged
                    && b.branch.name == self.branch.name
                    && b.tip == self.tip
                    && b.base_tip == self.base_tip
            })
            .ok_or_else(guard)?;
        crate::delete_branch(repo, &row.branch)
    }
}
