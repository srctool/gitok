//! Alasan sebuah tindakan belum bisa dilakukan, menurut keadaan reponya dan isi
//! tindakan itu sendiri. Tombol, pintasan keyboard, dan penerimaan tindakan
//! memakai aturan yang sama lewat `Gitok::refusal_of`.
//!
//! Aturan tentang tindakan lain yang belum selesai ada di [`super::queue`].

use crate::i18n::rules as rules_text;
use gitok_core::{Ongoing, RepoStatus, Scope, Worktree};

use super::{
    listing::Listing,
    queue::{Action, Kind},
};

const HAS_CONFLICTS: &str = rules_text::RESOLVE_FIRST;
const NOTHING_STAGED: &str = rules_text::STAGE_FIRST;
const NO_MESSAGE: &str = rules_text::WRITE_MESSAGE;
const NOTHING_TO_PUSH: &str = rules_text::ALL_PUSHED;
const NO_BRANCH_NAME: &str = rules_text::NEW_BRANCH_NAME_REQUIRED;
const BRANCH_EXISTS: &str = rules_text::BRANCH_EXISTS;
const NO_NEW_NAME: &str = rules_text::RENAME_REQUIRED;
const SAME_BRANCH_NAME: &str = rules_text::SAME_NAME;
const REMOTE_BRANCH: &str = rules_text::REMOTE_ONLY;
const CURRENT_BRANCH: &str = rules_text::CURRENT_BRANCH;
const WORKTREE_HAS_IT: &str = rules_text::BRANCH_OCCUPIED;
const NO_WORKTREE_BRANCH: &str = rules_text::BRANCH_REQUIRED;
const WORKTREE_NEEDS_COMMIT: &str = rules_text::COMMIT_BEFORE_WORKTREE;
const STASH_NEEDS_COMMIT: &str = rules_text::COMMIT_BEFORE_STASH;
const NOTHING_TO_STASH: &str = rules_text::NOTHING_TO_STASH;
const NO_REMOTE_NAME: &str = rules_text::REMOTE_NAME_REQUIRED;
const NO_REMOTE_URL: &str = rules_text::REMOTE_ADDRESS_REQUIRED;
const REMOTE_NAME_TAKEN: &str = rules_text::REMOTE_EXISTS;
const REMOTE_UNCHANGED: &str = rules_text::SAME_ADDRESS;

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
        return Some(rules_text::WAIT_INDEX);
    }
    if matches!(kind, Kind::Rewrite | Kind::SmartSync) && status.branch.oid.is_none() {
        return Some(crate::i18n::navigation::NO_COMMITS_YET);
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
        Ongoing::Merge => rules_text::FINISH_MERGE,
        Ongoing::Rebase => rules_text::FINISH_REBASE,
        Ongoing::Patches => rules_text::FINISH_PATCHES,
        Ongoing::CherryPick { is_paused: false } => rules_text::FINISH_CHERRY_PICK,
        Ongoing::CherryPick { is_paused: true } => rules_text::TERMINAL_CHERRY_PICK,
        Ongoing::Revert { is_paused: false } => rules_text::FINISH_REVERT,
        Ongoing::Revert { is_paused: true } => rules_text::TERMINAL_REVERT,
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
            Some(rules_text::REVIEW_LAST_COMMIT)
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
            (status.lock.is_some(), rules_text::WAIT_LOCK),
            (
                status.branch.head != from.head || status.branch.oid != from.oid,
                rules_text::HEAD_CHANGED,
            ),
            (
                from.is_detached() && from.oid.as_ref() == Some(oid),
                rules_text::ALREADY_DETACHED,
            ),
        ]),
        Action::Pull {
            then_push: Some(plan),
            ..
        } if plan.problem().is_some() => Some(rules_text::REVIEW_BEFORE_SYNC),
        Action::Push(target) => first([
            (
                target.push_config.problem().is_some(),
                rules_text::REVIEW_DESTINATION,
            ),
            (
                !target.push_config.is_manual() && status.branch.outgoing == Some(0),
                NOTHING_TO_PUSH,
            ),
        ]),
        Action::RecoverBranch { name, .. }
        | Action::CreateBranch(name)
        | Action::IssueBranch { name, .. } => {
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
            (status.branch.is_detached(), rules_text::SWITCH_BEFORE_MERGE),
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
        Action::Stash(_) | Action::StashSelection(..) => first([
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
            Some(rules_text::REMOTE_CHANGED)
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
        Some(rules_text::MAIN_WORKTREE)
    } else if worktree.is_current {
        Some(rules_text::THIS_WORKTREE_IS_OPEN_NOW)
    } else if worktree.is_locked {
        Some(rules_text::THIS_WORKTREE_IS_LOCKED)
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
