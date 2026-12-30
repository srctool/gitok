pub(crate) const CHANGED: &str = "Changed";
pub(crate) const UNPUSHED: &str = "Unpushed";
pub(crate) const BEHIND: &str = "Behind";
pub(crate) const CLEAR_REPOSITORY_FILTERS: &str = "Clear repository filters";
pub(crate) const FIND_AND_FILTER_REPOSITORIES: &str = "Find and filter repositories";
pub(crate) const PUSHING: &str = "Pushing";
pub(crate) const STOP_PUSH_HINT: &str =
    "Stop pushing. What has already been sent stays on the remote";
pub(crate) const FETCHING: &str = "Fetching";
pub(crate) const STOP_FETCH_HINT: &str = "Stop fetching. What has already been fetched stays local";
pub(crate) const FILLING_THE_MESSAGE_OF: &str = "Filling the message of";
pub(crate) const STOP_FILL_HINT: &str = "Stop filling. Messages already filled stay";
pub(crate) const THIS_IS_THE_LAST_ONE: &str = "This is the last one";
pub(crate) const STOPPING: &str = "Stopping...";
pub(crate) const REVIEW_PUSH_TARGETS: &str = "Review push targets (submodules first)";
pub(crate) const REVIEW_FETCH_TARGETS: &str = "Review fetch targets";
pub(crate) const COMPOSE_ALL_HINT: &str = "Auto Commit all. Fill the message of each repository. Nothing is committed until you choose Commit";
pub(crate) const REFRESHING: &str = "Refreshing...";
pub(crate) const VERSION: &str = concat!("Version ", env!("CARGO_PKG_VERSION"));
pub(crate) const GIT_WITH_SUBMODULES: &str = "Git with submodules";
pub(crate) const LOCAL_BUILD: &str = "Local build";
pub(crate) const EXPAND_REPOSITORY_GROUP: &str = "Expand repository group";
pub(crate) const COLLAPSE_REPOSITORY_GROUP: &str = "Collapse repository group";
pub(crate) const UNAVAILABLE_REPOSITORY: &str = "The repository is unavailable.";
pub(crate) const USE_OURS: &str = "Use ours";
pub(crate) const USE_THEIRS: &str = "Use theirs";
pub(crate) const COMPARE_WITH_OURS: &str = "Compare with ours";
pub(crate) const COMPARE_WITH_THEIRS: &str = "Compare with theirs";
pub(crate) const THEIRS_RESULT: &str = "Theirs → Result";
pub(crate) const OURS_RESULT: &str = "Ours → Result";
pub(crate) const NO_TEXT_DIFFERENCES: &str = "No text differences.";
pub(crate) const SAVING: &str = "Saving…";
pub(crate) const SAVE_AND_MARK_RESOLVED: &str = "Save and mark resolved";
pub(crate) const AMEND_LAST_COMMIT: &str = "Amend last commit";
pub(crate) const UNDO_LAST_COMMIT: &str = "Undo last commit";
pub(crate) const AMEND: &str = "Amend";
pub(crate) const PUBLISHED_COMMIT: &str =
    "This commit is already published. Activity cannot undo it.";
pub(crate) const UPDATING_THE_LAST_COMMIT: &str = "Updating the last commit…";
pub(crate) const UNDO_INITIAL_DETACHED: &str =
    "Switch to a branch before undoing an initial commit.";
pub(crate) const MESSAGE_REQUIRED: &str = "Write a commit message first.";
pub(crate) const REVISION_CHANGED: &str = "The selection changed. Open the last commit again.";
pub(crate) const AMEND_DESCRIPTION: &str =
    "Replace this commit with the message below and all staged changes. Unstaged edits stay out.";
pub(crate) const EMPTY_BRANCH_WARNING: &str = "This branch will have no commits.";
pub(crate) const AMENDED_COMMIT: &str = "Amended commit";
pub(crate) const STAGED_AFTER_UNDO: &str = "Staged after undo";
pub(crate) const PUBLISHED_WARNING: &str = "Published commit. A remote branch contains it. Rewriting local history can disrupt collaborators. The remote will stay unchanged.";
pub(crate) const REMOTE_CHECK_HINT: &str =
    "Remote branches are checked locally. Fetch first if their status may be out of date.";
pub(crate) const SESSION_CHANGED: &str = "Session changed in another window. Reopen Sessions.";
pub(crate) const ENTER_A_SESSION_NAME: &str = "Enter a session name.";
pub(crate) const SESSION_EXISTS: &str =
    "Name already used. Choose Update to replace the saved session.";
pub(crate) const OPEN_A_PROJECT_FIRST: &str = "Open a project first.";
pub(crate) const SELECT_A_REPOSITORY_FIRST: &str = "Select a repository first.";
pub(crate) const SESSION_BUSY: &str =
    "Git was busy when saved. Check its current status. No operation was replayed.";
pub(crate) const CONFIRM_SESSION_CHANGE: &str =
    "Click again to confirm changing the saved session.";
pub(crate) const SESSION_UNAVAILABLE: &str = "Session unavailable.";
pub(crate) const PROJECT_CLOSED: &str = "Project closed.";
pub(crate) const SESSIONS_SAVED_LOCALLY: &str = "Sessions saved locally.";
pub(crate) const OPEN_KEEP_DRAFTS: &str = "Open, keep drafts";
pub(crate) const OPEN_REPLACE_DRAFTS: &str = "Open, replace drafts";
pub(crate) const CONFIRM_UPDATE: &str = "Confirm update";
pub(crate) const UPDATE: &str = "Update";
pub(crate) const CONFIRM_DELETE: &str = "Confirm delete";
pub(crate) const DELETE: &str = "Delete";
pub(crate) const CLONE: &str = "Clone";
pub(crate) const SUBFOLDER_HINT: &str = "Enter a single subfolder name";
pub(crate) const CHOOSE_A_FOLDER_FIRST: &str = "Choose a folder first";
pub(crate) const CHOOSE: &str = "Choose";
pub(crate) const URL_REQUIRED: &str = "Enter a repository URL first";
pub(crate) const WINDOW_CLOSED: &str = "Window closed";
pub(crate) const CHECK_GIT_FIRST: &str = "Check Git before continuing.";
pub(crate) const NO_FOLDER_SELECTED: &str = "No folder selected";
pub(crate) const EMPTY_FOLDER_HINT: &str =
    "Choose an empty folder or name a new subfolder inside it.";
pub(crate) const CREATE_REPOSITORY_HINT: &str = "Create a Git repository in the selected folder. Existing files stay in place. Nothing will be staged or committed.";
pub(crate) const OPEN_THE_REPOSITORY_WHEN_READY: &str = "Open the repository when ready";
pub(crate) const CONFIRM_DELETE_STASH: &str = "Delete this stash?";
pub(crate) const EMPTY_STASHES: &str = "No stashes. Stashing sets your changes aside, so you can work on something else \
                 and bring them back later.";
pub(crate) const MESSAGE_FOR_THE_NEW_STASH: &str = "Message for the new stash";
pub(crate) const STASH_HINT: &str = "Set every change aside, including new files, and go back to the last \
                             commit";
pub(crate) const POP: &str = "Pop";
pub(crate) const POP_HINT: &str = "Bring these changes back and remove the stash";
pub(crate) const APPLY: &str = "Apply";
pub(crate) const APPLY_HINT: &str = "Bring these changes back and keep the stash";
pub(crate) const DELETE_THIS_STASH: &str = "Delete this stash";
pub(crate) const SUBMODULE: &str = "Submodule";
pub(crate) const PROJECT_CHANGED: &str =
    "The project changed. Refresh and reopen the sync preview.";
pub(crate) const DONE: &str = "Done";
pub(crate) const STOPPED: &str = "Stopped";
pub(crate) const PENDING: &str = "Pending";
pub(crate) const FETCH_FIRST: &str = "Fetch first to update incoming counts. Select parents to record new submodule pointers. Only checked staging areas will be committed.";
pub(crate) const STAGED_INCLUDED: &str = "Include staged ✓";
pub(crate) const INCLUDE_STAGED: &str = "Include staged";
pub(crate) const PLAN_SCOPE: &str =
    "Only the steps below will run. Review the next phase after Gitok rechecks the repositories.";
pub(crate) const NO_PENDING_STEPS: &str =
    "No pending pointer updates or pushes. Commit file changes separately.";
pub(crate) const REVIEW_SYNC_HINT: &str = "Review each branch, push address and change. Only submodule pointers will be committed. Other staged files and local edits stay in place.";
pub(crate) const STOP_AFTER_COMMIT: &str = "Stop after commit";
pub(crate) const STOP_AFTER_PULL: &str = "Stop after pull";
pub(crate) const REVIEW_NEXT_PHASE: &str = "Review next phase";
pub(crate) const READ_AGAIN: &str = "Read again";
pub(crate) const REVIEW_REMAINING_STEPS: &str = "Review remaining steps";
pub(crate) const PULL_REVIEWED_COMMITS: &str = "Pull reviewed commits";
pub(crate) const COMMIT_STAGED_FILES: &str = "Commit staged files";
pub(crate) const COMMIT_POINTERS_AND_PUSH: &str = "Commit pointers and push";
pub(crate) const PUSH_COMMITS: &str = "Push commits";
pub(crate) const TARGETS_CHANGED: &str = "Targets changed. Close this window and review again.";
pub(crate) const BATCH_ACTION_REQUIRED: &str = "Choose Fetch or Push.";
pub(crate) const BATCH_BUSY: &str = "Another batch is running.";
pub(crate) const REVIEW_PUSH: &str = "Review Push";
pub(crate) const REVIEW_FETCH: &str = "Review Fetch";
pub(crate) const OPEN_THE_RELEASE_PAGE: &str = "Open the release page";
pub(crate) const READ_EVERY_REPOSITORY_AGAIN: &str = "Read every repository again";
pub(crate) const ADD_REPOSITORY: &str = "Add Repository";
pub(crate) const EDIT_WORKSPACE: &str = "Edit workspace";
pub(crate) const NEW_WORKSPACE: &str = "New workspace";
pub(crate) const SCAN: &str = "Scan";
pub(crate) const NO_NEW_REPOSITORIES_FOUND: &str = "No new repositories found.";
pub(crate) const ALREADY_LISTED: &str = "Already listed. Selected for this workspace.";
pub(crate) const KEEP_EXISTING: &str =
    "Keep the current repositories selected when adding a repository.";
pub(crate) const ADD_REPOSITORIES: &str = "Add repositories…";
pub(crate) const SCAN_FOLDER: &str = "Scan folder…";
pub(crate) const LOOKING_FOR_REPOSITORIES: &str = "Looking for repositories…";
pub(crate) const WORKSPACE_SELECTION_HINT: &str =
    "Select repositories to include. Deselecting one keeps its files.";
pub(crate) const EXCLUDE: &str = "Exclude";
pub(crate) const INCLUDE: &str = "Include";
pub(crate) const CONFIRM_REMOVE_WORKTREE: &str = "Remove this worktree?";
pub(crate) const WORKTREE_HINT: &str =
    "A worktree is another folder of this repository, with its own branch and files.";
pub(crate) const BRANCH_FOR_THE_NEW_WORKTREE: &str = "Branch for the new worktree";
pub(crate) const WORKTREE_BRANCH_HINT: &str = "Uses the branch if it exists, or creates it here";
pub(crate) const REMOVE_THIS_WORKTREE: &str = "Remove this worktree";

pub(crate) const WAITING: &str = "Waiting";
pub(crate) const SKIPPED: &str = "Skipped";
pub(crate) const NOT_SELECTED: &str = "Not selected";

pub(crate) fn stopped(error: &str) -> String {
    format!("Stopped · {error}")
}

pub(crate) fn review_steps(count: usize) -> String {
    if count == 1 {
        "1 step to review".into()
    } else {
        format!("{} steps to review", super::number(count))
    }
}

pub(crate) fn completed_steps(count: usize) -> String {
    if count == 1 {
        "1 step completed".into()
    } else {
        format!("All {} steps completed", super::number(count))
    }
}

pub(crate) fn step(current: usize, total: usize) -> String {
    format!(
        "Step {} of {}",
        super::number(current),
        super::number(total)
    )
}

pub(crate) fn remaining_steps(completed: usize, remaining: usize) -> String {
    format!(
        "{} completed · {} remaining",
        super::number(completed),
        super::number(remaining)
    )
}

pub(crate) fn destinations(pull: &str, push: &str, staged: usize) -> String {
    let staged = super::number(staged);
    format!("Pull {pull} · Push {push} · {staged} staged")
}

pub(crate) fn pull_detail(upstream: &str, tip: &str) -> String {
    format!("{upstream} · {tip} · Fast-forward only")
}

pub(crate) fn pull_step(name: &str, branch: &str) -> String {
    format!("Pull · {name} · {branch}")
}

pub(crate) fn fetch_confirmed(path: impl std::fmt::Display, remote: &str, branch: &str) -> String {
    format!("Push confirmed in {path}. Fetch {remote}/{branch} before recording the pointer.")
}

pub(crate) fn push_target(message: &str, remote: &str, branch: &str) -> String {
    format!("{message} · Push target {remote}/{branch}")
}

pub(crate) fn staged_step(name: &str, branch: &str) -> String {
    format!("Commit staged · {name} · {branch}")
}

pub(crate) fn compose_row(detail: &str, label: &str) -> String {
    format!("{detail} · {label}")
}

pub(crate) fn member_action(action: &str, path: &std::path::Path) -> String {
    format!("{action} {}", path.display())
}

pub(crate) fn sync_member(role: &str, branch: &str, path: &str) -> String {
    format!("{role} · {branch} · {path}")
}

pub(crate) fn pointer_change(
    path: &std::path::Path,
    branch: &str,
    recorded: &str,
    target: &str,
) -> String {
    format!("{} ({branch})   {recorded} → {target}", path.display())
}

pub(crate) fn push_detail(tip: &str, address: &str) -> String {
    format!("{tip} → {address}")
}

pub(crate) fn step_number(index: usize) -> String {
    format!("{}.", super::number(index))
}

pub(crate) fn compare_pointer(path: impl std::fmt::Display) -> String {
    format!("Compare {path}")
}

pub(crate) fn pointer_step(name: &str, branch: &str) -> String {
    format!("Commit pointers · {name} · {branch}")
}

pub(crate) fn push_step(name: &str, branch: &str, remote: &str, target: &str) -> String {
    format!("Push · {name} · {branch} → {remote}/{target}")
}

pub(crate) fn sync_selection(count: usize) -> String {
    let count = super::number(count);
    format!("{count} selected · Pull → staged commits → pointer updates and pushes")
}

pub(crate) fn skipped_submodules(count: usize) -> String {
    let count = super::number(count);
    format!(" Uninitialized submodules skipped: {count}.")
}

pub(crate) const NEW_POINTER: &str = "new pointer commit";
pub(crate) fn earlier_commits(count: usize) -> String {
    if count == 1 {
        "… and 1 earlier commit".into()
    } else {
        format!("… and {} earlier commits", super::number(count))
    }
}

pub(crate) fn next_repositories(names: &[String]) -> String {
    format!("Next: {}", names.join(", then "))
}

pub(crate) fn pushing_repo(name: &str, rest: &str) -> String {
    format!("Pushing {name}. {rest}")
}

pub(crate) fn fetching_repo(name: &str, rest: &str) -> String {
    format!("Fetching {name}. {rest}")
}

pub(crate) fn composing_repo(name: &str, rest: &str) -> String {
    format!("Filling the message of {name}. {rest}")
}

pub(crate) fn sync_hint(path: &str) -> String {
    format!("Smart Submodule Sync. Review pointer commits and pushes for {path}")
}

pub(crate) fn failed_operation(name: &str) -> String {
    format!("Show failed operation in {name}")
}

pub(crate) fn failed_operations(count: usize, name: &str) -> String {
    let count = super::number(count);
    format!("Show next of {count} failed operations in {name}")
}

pub(crate) fn workspace_summary(name: &str, count: &str) -> String {
    format!("Workspace {name} · {count}")
}

pub(crate) fn open_project(path: &str) -> String {
    format!("Projects, {path} is open")
}

pub(crate) fn choose_project(path: &str) -> String {
    format!("{path}. Choose another project")
}

pub(crate) fn detached_at(branch: &str) -> String {
    format!("detached at {branch}")
}

pub(crate) fn select_new(group: Option<&str>) -> String {
    format!(
        "Select new repositories to add to {}.",
        group.unwrap_or("this workspace")
    )
}

pub(crate) fn selected(count: usize) -> String {
    format!("{} selected", super::number(count))
}

pub(crate) fn skipped_folders(count: usize) -> String {
    match count {
        1 => "Skipped 1 folder".into(),
        _ => format!("Skipped {} folders", super::number(count)),
    }
}

pub(crate) fn selection_result(added: usize, scan: bool, skipped: usize) -> String {
    let message = match (added, scan) {
        (0, true) => NO_NEW_REPOSITORIES_FOUND.to_owned(),
        (0, false) => ALREADY_LISTED.to_owned(),
        (_, true) => format!(
            "Found {}. Select the repositories to include.",
            super::Count::Repository.label(added)
        ),
        (_, false) => format!("Added {} to the selection.", super::number(added)),
    };
    if skipped == 0 {
        message
    } else {
        format!("{message} {}.", skipped_folders(skipped))
    }
}

pub(crate) fn review_new(count: usize) -> String {
    format!("Review {} new", super::number(count))
}

pub(crate) fn watching(folder: &str, problem: Option<&str>) -> String {
    let tip = format!("Watching {folder} every 30 seconds until you switch projects.");
    match problem {
        Some(problem) => format!("{tip} {problem}"),
        None => tip,
    }
}

pub(crate) fn setup_title(action: &str) -> String {
    format!("{action} repository")
}

pub(crate) fn clone_into(path: &std::path::Path) -> String {
    format!("Clone into {}", path.display())
}

pub(crate) fn create_worktree(folder: &str) -> String {
    format!("Creates {folder}")
}

pub(crate) fn remove_worktree(folder: &str, missing: bool) -> String {
    if missing {
        format!(
            "{folder} cannot be found. Git will forget this worktree. If the folder is on a disk that is not connected, keep it instead."
        )
    } else {
        format!(
            "{folder} will be deleted and cannot be brought back, including files that Git ignores, such as .env and build output. Its branch and commits are kept."
        )
    }
}

pub(crate) const FOLDER_NOT_FOUND: &str = "folder not found";
pub(crate) const LOCKED: &str = "locked";
pub(crate) const MAIN_FOLDER: &str = "main folder";
pub(crate) const OPEN_NOW: &str = "open now";

pub(crate) fn on_branch(branch: &str) -> String {
    format!("on {branch}")
}

pub(crate) fn refresh_warning(problem: &str) -> String {
    format!(
        "{problem} Changes from other programs may only show after you refresh, or return to this window."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_labels_keep_paths_and_group_only_counts() {
        let path = std::path::Path::new("東京 1234");
        assert_eq!(member_action(INCLUDE, path), "Include 東京 1234");
        assert_eq!(member_action(EXCLUDE, path), "Exclude 東京 1234");
        assert_eq!(compose_row("Staged", "東京 1234"), "Staged · 東京 1234");
        assert_eq!(selected(1234), "1,234 selected");
        assert_eq!(step_number(1234), "1,234.");
    }

    #[test]
    fn sync_preview_points_from_recorded_commit_to_target() {
        let path = std::path::Path::new("lib/東京");
        assert_eq!(
            pointer_change(path, "fix/1234", "abc1234", "def5678"),
            "lib/東京 (fix/1234)   abc1234 → def5678"
        );
        assert_eq!(
            pointer_change(path, "main", "abc1234", NEW_POINTER),
            "lib/東京 (main)   abc1234 → new pointer commit"
        );
        assert_eq!(push_detail("def5678", "origin"), "def5678 → origin");
    }

    #[test]
    fn refresh_warning_preserves_the_watcher_error() {
        assert_eq!(
            refresh_warning("東京: access denied."),
            "東京: access denied. Changes from other programs may only show after you refresh, or return to this window."
        );
    }

    #[test]
    fn worktree_removal_distinguishes_missing_and_existing_folders() {
        let folder = "café 東京";
        let missing = remove_worktree(folder, true);
        assert!(missing.starts_with("café 東京 cannot be found. Git will forget this worktree."));
        assert!(missing.contains("disk that is not connected, keep it instead."));
        assert!(!missing.contains("will be deleted"));
        let deletion = remove_worktree(folder, false);
        assert!(deletion.starts_with("café 東京 will be deleted and cannot be brought back"));
        assert!(deletion.contains("files that Git ignores, such as .env and build output"));
        assert!(deletion.ends_with("Its branch and commits are kept."));
    }

    #[test]
    fn setup_preserves_unicode_paths_and_branch_names() {
        assert_eq!(
            clone_into(std::path::Path::new("café 東京")),
            "Clone into café 東京"
        );
        assert_eq!(on_branch("fix/東京"), "on fix/東京");
        assert_eq!(detached_at("1234567"), "detached at 1234567");
    }

    #[test]
    fn selection_reports_skipped_folders_only_when_present() {
        assert_eq!(selection_result(0, true, 0), NO_NEW_REPOSITORIES_FOUND);
        assert_eq!(
            selection_result(1, true, 1),
            "Found 1 repository. Select the repositories to include. Skipped 1 folder."
        );
        assert_eq!(
            selection_result(1234, false, 2000),
            "Added 1,234 to the selection. Skipped 2,000 folders."
        );
        assert_eq!(selected(1000), "1,000 selected");
        assert_eq!(review_new(1234), "Review 1,234 new");
    }

    #[test]
    fn sync_preserves_direction_and_commit_counts() {
        assert_eq!(
            push_step("café", "main", "origin", "release"),
            "Push · café · main → origin/release"
        );
        assert_eq!(earlier_commits(1), "… and 1 earlier commit");
        assert_eq!(earlier_commits(1234), "… and 1,234 earlier commits");
    }
}
