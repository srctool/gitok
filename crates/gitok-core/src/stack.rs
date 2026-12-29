//! Local, one-layer-at-a-time rebases. A child still contains the published
//! parent after that parent has been rebased. Use its old tip as the cut point,
//! otherwise the parent's commits would be replayed a second time.
use crate::{
    BranchIntent, BranchPlan, Commit, GitError, RepoStatus, branch_tip, cleanup, git, history,
    hosting::ChangeRequest,
};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Eq)]
struct Layer {
    number: u64,
    branch: String,
    base: String,
    published: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StackLayer {
    pub number: u64,
    pub branch: String,
    pub base: String,
    pub commits: Vec<Commit>,
    pub affected: bool,
    tip: String,
    onto: String,
    cut: String,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BranchStack {
    repo: PathBuf,
    chain: Vec<Layer>,
    layers: Vec<StackLayer>,
    status: RepoStatus,
}
fn error(message: impl Into<String>) -> GitError {
    GitError::Failed(message.into())
}

fn common(repo: &Path, a: &str, b: &str) -> Result<String, GitError> {
    let raw = git::read(repo, ["merge-base", "--all", a, b])?;
    let oid = String::from_utf8_lossy(&raw).trim().to_owned();
    crate::file_history::check_oid(&oid)?;
    Ok(oid)
}

impl BranchStack {
    /// Start at the chosen PR and follow its base up to a root branch.
    pub fn review(
        repo: &Path,
        slug: &str,
        changes: &[ChangeRequest],
        number: u64,
    ) -> Result<Self, GitError> {
        let mut current = changes
            .iter()
            .find(|p| p.number == number)
            .ok_or_else(|| error("Refresh pull requests."))?;
        let matches_repo = |pr: &ChangeRequest| {
            pr.head_repository
                .as_deref()
                .is_some_and(|s| s.eq_ignore_ascii_case(slug))
        };
        let mut seen = HashSet::new();
        let mut chain = Vec::new();
        loop {
            if !matches_repo(current) {
                return Err(error(
                    "Only stacks within the selected repository can be rebased.",
                ));
            }
            if !seen.insert(&current.source) {
                return Err(error("These pull requests form a cycle."));
            }
            let published = current
                .head_oid
                .clone()
                .ok_or_else(|| error("Missing pull request revision."))?;
            crate::file_history::check_oid(&published)?;
            if current.source.starts_with('-') || current.source == "HEAD" {
                return Err(error("Invalid source branch."));
            }
            chain.push(Layer {
                number: current.number,
                branch: current.source.clone(),
                base: current.target.clone(),
                published,
            });
            let mut parents = changes
                .iter()
                .filter(|p| p.source == current.target && matches_repo(p));
            let Some(parent) = parents.next() else { break };
            if parents.next().is_some() {
                return Err(error("Multiple pull requests use the same parent branch."));
            }
            current = parent;
        }
        chain.reverse();
        Self::read(repo, chain)
    }

    fn read(repo: &Path, chain: Vec<Layer>) -> Result<Self, GitError> {
        if crate::repository_root(repo)? != repo {
            return Err(error("Repository changed."));
        }
        let status = RepoStatus::read_at_root(repo)?;
        if !status.is_clean() || status.lock.is_some() || status.branch.is_detached() {
            return Err(error(
                "Start from a clean local branch. Finish or abort any ongoing operation first.",
            ));
        }
        let patterns = cleanup::protected_patterns(repo)?;
        let mut layers = Vec::new();
        let mut affected = false;
        for (i, layer) in chain.iter().enumerate() {
            let tip = branch_tip(repo, &layer.branch)?.oid;
            let onto = branch_tip(repo, &layer.base)?.oid;
            let mut cut = common(repo, &tip, &onto)?;
            affected |= cut != onto;
            if affected {
                if cleanup::protected(&layer.branch, &patterns) {
                    return Err(error(format!("{} is protected.", layer.branch)));
                }
                if layer.published != tip {
                    return Err(error(format!(
                        "{} differs from its published PR revision. Refresh before rebasing.",
                        layer.branch
                    )));
                }
                if i > 0 {
                    let previous = &chain[i - 1].published;
                    if common(repo, previous, &tip)? != *previous {
                        return Err(error(
                            "A child does not contain the published parent. Review the stack manually.",
                        ));
                    }
                    cut = previous.clone();
                }
            }
            let commits = history::commits(
                repo,
                &["--reverse", "--max-count=201", &format!("{cut}..{tip}")],
            )?;
            if affected
                && (commits.is_empty()
                    || commits.len() > 200
                    || commits.iter().any(Commit::is_merge))
            {
                return Err(error(
                    "Rebase requires 1–200 linear commits per affected branch.",
                ));
            }
            layers.push(StackLayer {
                number: layer.number,
                branch: layer.branch.clone(),
                base: layer.base.clone(),
                commits,
                affected,
                tip,
                onto,
                cut,
            });
        }
        Ok(Self {
            repo: repo.to_owned(),
            chain,
            layers,
            status,
        })
    }
    pub fn layers(&self) -> &[StackLayer] {
        &self.layers
    }
    pub fn next_layer(&self) -> Option<&StackLayer> {
        self.layers.iter().find(|l| l.affected)
    }
    pub fn rebase_next(&self, repo: &Path) -> Result<(), GitError> {
        if self.repo != repo || Self::read(repo, self.chain.clone())? != *self {
            return Err(error("The stack changed. Review it again."));
        }
        let step = self
            .next_layer()
            .ok_or_else(|| error("All branches are current."))?;
        BranchPlan::review(repo, &step.branch, BranchIntent::Switch)?.run()?;
        let fresh = RepoStatus::read_at_root(repo)?;
        if fresh.branch.label() != step.branch
            || fresh.branch.oid.as_ref() != Some(&step.tip)
            || !fresh.is_clean()
            || branch_tip(repo, &step.base)?.oid != step.onto
        {
            return Err(error(
                "The branch changed after checkout. Review the stack again.",
            ));
        }
        git::check_tree_change(repo, &step.onto, &step.base)?;
        git::replay(
            repo,
            &[
                "rebase",
                "--no-update-refs",
                "--no-autostash",
                "--no-fork-point",
                "--no-rebase-merges",
                "--reapply-cherry-picks",
                "--empty=keep",
                "--onto",
                &step.onto,
                &step.cut,
            ],
            None,
        )
    }
}
