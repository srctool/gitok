//! Alasan sebuah tindakan belum bisa dilakukan, menurut keadaan reponya dan isi
//! tindakan itu sendiri. Tombol, pintasan keyboard, dan penerimaan tindakan
//! memakai aturan yang sama lewat `Gitok::refusal_of`.
//!
//! Aturan tentang tindakan lain yang belum selesai ada di [`super::queue`].

use gitok_core::{Ongoing, RepoStatus, Scope, Worktree};

use super::{
    listing::Listing,
    queue::{Action, Kind},
};

const HAS_CONFLICTS: &str = "Resolve the conflicts first";
const NOTHING_STAGED: &str = "Stage a change first";
const NO_MESSAGE: &str = "Write a commit message first";
const NOTHING_TO_PUSH: &str = "Every commit is already on the remote";
const NO_BRANCH_NAME: &str = "Type a name for the new branch first";
const BRANCH_EXISTS: &str = "This branch already exists. Switch to it instead";
const NO_NEW_NAME: &str = "Type a new name for the branch first";
const SAME_BRANCH_NAME: &str = "This is already its name";
const REMOTE_BRANCH: &str = "This branch only exists on the remote";
const CURRENT_BRANCH: &str = "This is the branch you are on";
const WORKTREE_HAS_IT: &str = "Another worktree has this branch checked out";
const NO_WORKTREE_BRANCH: &str = "Type a branch name first";
const WORKTREE_NEEDS_COMMIT: &str = "Make a first commit before adding worktrees";
const STASH_NEEDS_COMMIT: &str = "Make a first commit before stashing";
const NOTHING_TO_STASH: &str = "There is nothing to stash";
const NO_REMOTE_NAME: &str = "Type a name for the remote first";
const NO_REMOTE_URL: &str = "Type the address of the remote first";
const REMOTE_NAME_TAKEN: &str = "There is already a remote with this name";
const REMOTE_UNCHANGED: &str = "This is already its address";

/// Alasan yang berlaku untuk semua tindakan golongan `kind` di repo ini.
pub(super) fn blocked(status: &RepoStatus, kind: Kind) -> Option<&'static str> {
    if status.lock.is_some()
        && matches!(
            kind,
            Kind::Edit
                | Kind::Commit
                | Kind::Rewrite
                | Kind::SmartSync
                | Kind::Checkout
                | Kind::Replay
                | Kind::Pull
                | Kind::Stash
        )
    {
        return Some("Wait for the Git index lock to be released");
    }
    if matches!(kind, Kind::Rewrite | Kind::SmartSync) && status.branch.oid.is_none() {
        return Some("No commits yet");
    }
    if !matches!(
        kind,
        Kind::Compose
            | Kind::Commit
            | Kind::Rewrite
            | Kind::SmartSync
            | Kind::Checkout
            | Kind::Pull
            | Kind::Stash
    ) {
        return None;
    }
    if !status.conflicts.is_empty() {
        return Some(HAS_CONFLICTS);
    }
    let ongoing = status
        .ongoing
        .filter(|ongoing| kind != Kind::Commit || !ongoing.allows_commit())?;
    Some(match ongoing {
        Ongoing::Merge => "Commit to finish the merge first",
        Ongoing::Rebase => "Finish the rebase in a terminal first",
        Ongoing::Patches => "Finish applying the patches in a terminal first",
        Ongoing::CherryPick { is_paused: false } => "Commit to finish the cherry-pick first",
        Ongoing::CherryPick { is_paused: true } => "Finish the cherry-pick in a terminal first",
        Ongoing::Revert { is_paused: false } => "Commit to finish the revert first",
        Ongoing::Revert { is_paused: true } => "Finish the revert in a terminal first",
    })
}

/// Alasan `action` sendiri belum lengkap atau tidak ada gunanya. `listing`
/// adalah isi tab yang terbuka, bila milik repo ini.
pub(super) fn incomplete(
    status: &RepoStatus,
    listing: Option<&Listing>,
    action: &Action,
) -> Option<&'static str> {
    let has_commits = status.branch.oid.is_some();
    match action {
        Action::Amend(revision, _) | Action::UndoCommit(revision)
            if status.branch.oid.as_deref() != Some(revision.oid()) =>
        {
            Some("Review the new last commit first")
        }
        Action::Amend(_, message) if message.trim().is_empty() => Some(NO_MESSAGE),
        Action::Commit { message, .. } => first([
            (
                status.staged.is_empty() && !is_ready_without_changes(status),
                NOTHING_STAGED,
            ),
            (message.trim().is_empty(), NO_MESSAGE),
        ]),
        Action::Compose { .. } => Scope::of(status).err(),
        Action::CheckoutCommit { from, oid } => first([
            (
                status.lock.is_some(),
                "Wait for the Git lock to be released",
            ),
            (
                status.branch.head != from.head || status.branch.oid != from.oid,
                "HEAD changed. Review the current branch and commit first",
            ),
            (
                from.is_detached() && from.oid.as_ref() == Some(oid),
                "HEAD is already detached at this commit",
            ),
        ]),
        Action::Pull {
            then_push: Some(plan),
            ..
        } if plan.problem().is_some() => Some("Review the push destination before syncing"),
        Action::Push(target) => first([
            (
                target.push_config.problem().is_some(),
                "Review the push destination first",
            ),
            (
                !target.push_config.is_manual() && status.branch.outgoing == Some(0),
                NOTHING_TO_PUSH,
            ),
        ]),
        Action::RecoverBranch { name, .. } | Action::CreateBranch(name) => {
            let exists = match listing {
                Some(Listing::Branches(all)) => all.iter().any(|other| other.local_name() == name),
                _ => false,
            };
            first([(name.is_empty(), NO_BRANCH_NAME), (exists, BRANCH_EXISTS)])
        }
        Action::RenameBranch { branch, to } => {
            let taken = match listing {
                Some(Listing::Branches(all)) => all.iter().any(|other| other.local_name() == to),
                _ => false,
            };
            first([
                (branch.is_remote, REMOTE_BRANCH),
                (to.is_empty(), NO_NEW_NAME),
                (to == &branch.name, SAME_BRANCH_NAME),
                (taken, BRANCH_EXISTS),
                (branch.worktree.is_some(), WORKTREE_HAS_IT),
            ])
        }
        Action::DeleteBranch(branch) => first([
            (branch.is_remote, REMOTE_BRANCH),
            (branch.is_current, CURRENT_BRANCH),
            (branch.worktree.is_some(), WORKTREE_HAS_IT),
        ]),
        Action::Merge { source, .. } => first([
            (
                status.branch.is_detached(),
                "Switch to a branch before merging",
            ),
            (source.is_current, CURRENT_BRANCH),
        ]),
        Action::AddWorktree { branch, .. } => first([
            (!has_commits, WORKTREE_NEEDS_COMMIT),
            (branch.is_empty(), NO_WORKTREE_BRANCH),
        ]),
        Action::RemoveWorktree(path) => {
            let found = match listing {
                Some(Listing::Worktrees(all)) => all.entries.iter().find(|one| one.path == *path),
                _ => None,
            };
            found.and_then(kept)
        }
        Action::Stash(_) => first([
            (!has_commits, STASH_NEEDS_COMMIT),
            (stashable(status) == 0, NOTHING_TO_STASH),
        ]),
        Action::AddRemote { name, url } => {
            let taken = match listing {
                Some(Listing::Remotes(all)) => all.iter().any(|remote| remote.name == *name),
                _ => false,
            };
            first([
                (name.is_empty(), NO_REMOTE_NAME),
                (url.is_empty(), NO_REMOTE_URL),
                (taken, REMOTE_NAME_TAKEN),
            ])
        }
        Action::SetRemoteUrl { remote, .. } | Action::RemoveRemote(remote) if matches!(listing, Some(Listing::Remotes(all)) if !all.contains(remote)) => {
            Some("The remote changed. Select it again")
        }
        Action::SetRemoteUrl { remote, url } => first([
            (url.is_empty(), NO_REMOTE_URL),
            (remote.fetch == *url, REMOTE_UNCHANGED),
        ]),
        _ => None,
    }
}

/// Alasan pertama yang berlaku.
fn first<const N: usize>(reasons: [(bool, &'static str); N]) -> Option<&'static str> {
    let (_, reason) = reasons.into_iter().find(|(applies, _)| *applies)?;
    Some(reason)
}

/// Alasan `worktree` tidak bisa dihapus.
pub(super) fn kept(worktree: &Worktree) -> Option<&'static str> {
    if worktree.is_main {
        Some("The main folder of a repository cannot be removed")
    } else if worktree.is_current {
        Some("This worktree is open now")
    } else if worktree.is_locked {
        Some("This worktree is locked")
    } else {
        None
    }
}

/// Merge tetap perlu di-commit walau hasilnya tidak mengubah apa pun.
pub(super) fn is_ready_without_changes(status: &RepoStatus) -> bool {
    status.conflicts.is_empty() && status.ongoing == Some(Ongoing::Merge)
}

/// Jumlah perubahan yang akan disisihkan. Pointer submodule yang belum
/// di-stage tidak ikut.
pub(super) fn stashable(status: &RepoStatus) -> usize {
    let unstaged = status.unstaged.iter();
    // File yang sebagian di-stage muncul di kedua daftar.
    status.staged.len()
        + unstaged
            .filter(|change| !change.is_submodule)
            .filter(|change| status.staged.iter().all(|other| other.path != change.path))
            .count()
}

#[cfg(test)]
mod tests;
