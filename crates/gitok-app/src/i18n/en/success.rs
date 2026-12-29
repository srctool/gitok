pub(crate) fn committed(amended: bool, hash: Option<&str>) -> String {
    let label = if amended { "Amended" } else { "Committed" };
    match hash {
        Some(hash) => format!("{label} {hash}"),
        None => label.to_owned(),
    }
}

pub(crate) fn replay_finished(operation: &str) -> String {
    format!("{operation} finished")
}

pub(crate) fn undo(hash: &str) -> String {
    format!("Undid {hash} · Files kept")
}

pub(crate) fn recovered(name: &str) -> String {
    format!("Created {name}. Your current branch is unchanged.")
}

pub(crate) fn created_branch(branch: &str) -> String {
    format!("Created branch {branch}")
}

pub(crate) fn switched(branch: &str) -> String {
    format!("Switched to {branch}")
}

pub(crate) fn detached(hash: &str) -> String {
    format!("HEAD detached at {hash}")
}

pub(crate) fn renamed(branch: &str, to: &str) -> String {
    format!("Renamed {branch} to {to}")
}

pub(crate) fn deleted_branch(branch: &str) -> String {
    format!("Deleted branch {branch}")
}

pub(crate) fn merged(source: &str, into: &str) -> String {
    format!("Merged {source} into {into}")
}

pub(crate) fn fast_forward(source: &str, into: &str) -> String {
    format!("Fast-forwarded {into} to {source}")
}

pub(crate) fn already_merged(source: &str) -> String {
    format!("{source} is already part of this branch")
}

pub(crate) fn created_worktree(branch: &str) -> String {
    format!("Created worktree for {branch}")
}

pub(crate) fn added_remote(name: &str) -> String {
    format!("Added remote {name}")
}

pub(crate) fn changed_remote(name: &str) -> String {
    format!("Changed remote {name}")
}

pub(crate) fn removed_remote(name: &str) -> String {
    format!("Removed remote {name}")
}

pub(crate) fn pulled(branch: &str) -> String {
    format!("Pulled {branch} from the remote")
}

pub(crate) fn synced(branch: &str) -> String {
    format!("Synced {branch} with the remote")
}

pub(crate) fn pushed(branch: &str) -> String {
    format!("Pushed {branch} to the remote")
}

pub(crate) const STASHED_CHANGES: &str = "Stashed changes";
pub(crate) const APPLIED_STASH: &str = "Applied stash";
pub(crate) const DELETED_STASH: &str = "Deleted stash";
pub(crate) const INITIALIZED_SUBMODULE: &str = "Initialized submodule";
pub(crate) const REMOVED_WORKTREE: &str = "Removed worktree";
pub(crate) const SAVED_PUSH_DESTINATION: &str = "Saved push destination";
pub(crate) const RESTORED_GIT_PUSH_DEFAULTS: &str = "Restored Git push defaults";
pub(crate) const FETCHED_FROM_THE_REMOTE: &str = "Fetched from the remote";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commit_hash_is_optional_and_branch_names_keep_their_roles() {
        assert_eq!(committed(false, None), "Committed");
        assert_eq!(committed(true, Some("abcdef0")), "Amended abcdef0");
        assert_eq!(merged("fix/東京", "main"), "Merged fix/東京 into main");
        assert_eq!(
            fast_forward("fix/東京", "main"),
            "Fast-forwarded main to fix/東京"
        );
        assert_eq!(renamed("café", "🦀"), "Renamed café to 🦀");
    }
}
