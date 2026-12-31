pub(crate) const CHANGES: &str = "Changes";
pub(crate) const HISTORY: &str = "History";
pub(crate) const BRANCHES: &str = "Branches";
pub(crate) const STASHES: &str = "Stashes";
pub(crate) const WORKTREES: &str = "Worktrees";
pub(crate) const REMOTES: &str = "Remotes";
pub(crate) const FETCH: &str = "Fetch";
pub(crate) const PULL: &str = "Pull";
pub(crate) const PULL_HINT: &str = "Integrate remote commits using the pull strategy in Settings";
pub(crate) const PUSH: &str = "Push";
pub(crate) const SYNC: &str = "Sync";
pub(crate) const PULL_THEN_PUSH: &str = "Pull, then push";
pub(crate) const PUBLISH_AND_TRACK: &str = "Publish & track";
pub(crate) const PUBLISH: &str = "Publish";
pub(crate) const SUBMODULE_MISSING_URL: &str =
    "Submodule not initialized. Set its URL in .gitmodules before choosing Initialize.";
pub(crate) const ALL_CHANGES: &str = "All Changes";
pub(crate) const NO_REMOTE: &str = "no remote";
pub(crate) const NO_UPSTREAM: &str = "no upstream configured";
pub(crate) const LOCAL_REF_MISSING: &str = "local tracking ref missing · fetch or check remote";
pub(crate) const REMOTE_PRESENT: &str = "upstream found · fetch to compare";
pub(crate) const REMOTE_ABSENT: &str = "upstream branch missing on last check";
pub(crate) const REMOTE_UNKNOWN: &str = "could not verify upstream · retry";
pub(crate) const REVIEW_PUSH_TARGET: &str = "Review push target";
pub(crate) const REPOSITORY_PAGES: &str = "Repository pages";
pub(crate) const PREVIEW_INCOMING: &str = "Preview incoming commits";
pub(crate) const PREVIEW_OUTGOING: &str = "Preview outgoing commits";
pub(crate) const OPEN_PR: &str = "Open pull request…";
pub(crate) const OPEN_PR_CONFIRM: &str = "Compose pull request";
pub(crate) const OPEN_ON_GITHUB: &str = "Open on GitHub";
pub(crate) const REFRESH: &str = "Refresh";
pub(crate) const MORE_REPO_ACTIONS: &str = "More repository actions";
pub(crate) const MORE: &str = "…";
pub(crate) const NOT_INITIALIZED: &str = "Not initialized";
pub(crate) const COULD_NOT_BE_READ: &str = "Could not be read";
pub(crate) const CANCEL: &str = "Cancel";
pub(crate) const OPEN_FOLDER: &str = "Open folder";
pub(crate) const CHOOSE_ANOTHER_PROJECT: &str = "Choose another project";
pub(crate) const COMMIT: &str = "Commit";
pub(crate) const COMMIT_TOOLS: &str = "Commit tools";
pub(crate) const HIDE_COMMIT_TOOLS: &str = "Hide tools";
pub(crate) const COMMIT_HINT: &str = "Commit what is staged";
pub(crate) const INITIALIZE: &str = "Initialize";
pub(crate) const DETACHED_HEAD: &str = "HEAD is detached. New commits won’t belong to a branch. Open Branches to \
                        create a branch here or switch back to an existing one.";
pub(crate) const MERGE_READY_TO_COMMIT: &str = "Merge ready to commit";
pub(crate) const NOTHING_TO_COMMIT: &str = "Nothing to commit";
pub(crate) const FINISH_OPERATION: &str =
    "No file changes. Follow the instructions above to finish the operation.";
pub(crate) const FIRST_COMMIT_HELP: &str =
    "No commits yet. Add a file to this folder, then stage it to create your first commit.";
pub(crate) const CLEAN_WORKTREE: &str =
    "Working tree clean. Open History to review commits or edit a file to start a change.";
pub(crate) const CHECK_AGAIN: &str = "Check again";
pub(crate) const COMMIT_MESSAGE: &str = "Commit message";
pub(crate) const DROP_TO_STAGE: &str = "Drop to stage";
pub(crate) const DROP_TO_UNSTAGE: &str = "Drop to unstage";
pub(crate) const CONFLICTS: &str = "Conflicts";
pub(crate) const STAGED: &str = "Staged";
pub(crate) const UNSTAGE_ALL: &str = "Unstage all";
pub(crate) const STAGE_ALL: &str = "Stage all";
pub(crate) const UPDATE_SUBMODULES: &str = "Update submodules";
pub(crate) const UPDATE_SUBMODULES_HINT: &str =
    "Move submodules that are behind to the commits recorded here";
pub(crate) const DISCARD_ALL: &str = "Discard all";
pub(crate) const UPDATE_HINT: &str = "Move to the commit recorded here";
pub(crate) const RESTORE_FILE: &str = "Bring this file back";
pub(crate) const DISCARD_CHANGES: &str = "Discard changes";
pub(crate) const MARK_AS_RESOLVED: &str = "Mark as resolved";
pub(crate) const UNSTAGE: &str = "Unstage";
pub(crate) const STAGE: &str = "Stage";
pub(crate) const ADDED: &str = "added";
pub(crate) const MODIFIED: &str = "modified";
pub(crate) const DELETED: &str = "deleted";
pub(crate) const RENAMED: &str = "renamed";
pub(crate) const COPIED: &str = "copied";
pub(crate) const FILE_TYPE_CHANGED: &str = "file type changed";
pub(crate) const UNTRACKED: &str = "untracked";
pub(crate) const IN_CONFLICT: &str = "in conflict";
pub(crate) const FIND_FILES: &str = "Find files";
pub(crate) const FILE_HISTORY: &str = "File history";
pub(crate) const NO_COMMITS_YET: &str = "No commits yet";
pub(crate) const FIND_COMMITS: &str = "Find commits";
pub(crate) const NAVIGATE_BACK: &str = "Navigate back";
pub(crate) const NO_EARLIER_LOCATION: &str = "No earlier location";
pub(crate) const NAVIGATE_FORWARD: &str = "Navigate forward";
pub(crate) const NO_LATER_LOCATION: &str = "No later location";
pub(crate) const PROJECTS: &str = "Projects";
pub(crate) const WORKSPACE_SESSIONS: &str = "Workspace Sessions";
pub(crate) const REPOSITORY_DASHBOARD: &str = "Repository Dashboard";
pub(crate) const DAILY_SUMMARY: &str = "Daily Summary";
pub(crate) const ACTIVITY_AND_RECOVERY: &str = "Activity and Recovery";
pub(crate) const SETTINGS: &str = "Settings";
pub(crate) const SMART_WORKSPACE_SYNC: &str = "Smart Workspace Sync";
pub(crate) const SMART_SUBMODULE_SYNC: &str = "Smart Submodule Sync";
pub(crate) const PUSH_ALL: &str = "Push all";
pub(crate) const NO_ELIGIBLE_REPOSITORIES: &str = "No eligible repositories";
pub(crate) const FETCH_ALL: &str = "Fetch all";
pub(crate) const AUTO_COMMIT_ALL: &str = "Auto Commit all";
pub(crate) const INITIALIZE_SUBMODULE: &str = "Initialize submodule";
pub(crate) const WITHOUT_AI: &str = "Without AI";
pub(crate) const AUTO_COMMIT: &str = "Auto Commit";
pub(crate) const NO_CHANGES_TO_STAGE: &str = "No changes to stage";
pub(crate) const NOTHING_IS_STAGED: &str = "Nothing is staged";
pub(crate) const CREATE_BRANCH: &str = "Create branch";
pub(crate) const STASH_CHANGES: &str = "Stash changes";
pub(crate) const CREATE_WORKTREE: &str = "Create worktree";
pub(crate) const COMMAND_PALETTE: &str = "Command Palette";
pub(crate) const FIND_A_COMMAND: &str = "Find a command…";
pub(crate) const NO_COMMANDS: &str =
    "No matching commands. Try a shorter name or press Esc to clear the search.";
pub(crate) const SEARCH_COMMITTED_FILES: &str = "Search committed files…";
pub(crate) const NO_COMMITTED_FILES: &str =
    "No matching committed files. Try another path or clear the search.";
pub(crate) const FILES: &str = "Files";
pub(crate) const SEARCH_PATH: &str = "Search by file name or path…";
pub(crate) const NO_FILES: &str = "No matching files. Try part of a path or clear the search.";
pub(crate) const COMMITS: &str = "Commits";
pub(crate) const SEARCH_COMMIT: &str =
    "Message, hash, author:, since:, until:, branch:, path:, -Stext or -Gpattern…";
pub(crate) const NO_COMMITS: &str =
    "No matching commits. Try a message or at least four characters of a commit ID.";
pub(crate) const SEARCHING: &str = "Searching…";
pub(crate) const EMPTY_FOLDER: &str = "No files yet. Add a file in the repository folder.";
pub(crate) const EMPTY_COMMIT: &str = "No files at this commit. Select another commit in History.";
pub(crate) const KEYBOARD_HELP: &str = "↑ ↓  Select     Enter  Open     Esc  Clear or close";
pub(crate) const GIT_NOT_FOUND: &str = "Git not found. Install Git or choose its location.";
pub(crate) const GIT_LOST: &str = "Git became unavailable. Check the repository after reconnecting. Gitok will not repeat the operation.";
pub(crate) const GIT_SETTINGS: &str = "Git settings";
pub(crate) const CHOOSE_GIT: &str = "Choose Git…";
pub(crate) const USE_PATH: &str = "Use PATH";
pub(crate) const INSTALLATION_GUIDE: &str = "Installation guide";

pub(crate) fn show_page(title: &str) -> String {
    format!("Show {title}")
}

pub(crate) fn send_diff(agent: &str) -> String {
    format!("Send diff to {agent}")
}

pub(crate) fn limited_results(heading: &str, limit: usize) -> String {
    format!("{heading}  ·  First {} results", super::number(limit))
}

pub(crate) fn publish_hint(target: &str) -> String {
    format!(
        "{target} · Set this destination as the Pull upstream. For a one-time push, use Remotes → Push to…"
    )
}

pub(crate) fn initialize_hint(url: &str) -> String {
    format!("Submodule not initialized. Choose Initialize to get its files from {url}.")
}

pub(crate) fn unreadable(error: impl std::fmt::Display) -> String {
    format!("This repository could not be read. {error}")
}

pub(crate) fn compared_to_parent(drift: &str) -> String {
    format!("{drift} compared to the parent")
}

pub(crate) fn stale_data(problem: &str) -> String {
    format!("{problem} Displayed data may be out of date.")
}

pub(crate) fn push_label(label: &str, destination: Option<&str>) -> String {
    match destination {
        Some(name) if name.chars().count() > 24 => format!("{label} · {name:.21}…"),
        Some(name) => format!("{label} · {name}"),
        None => format!("{label} · Review target"),
    }
}

pub(crate) fn preview_label(title: &str, count: Option<u32>) -> String {
    match count {
        Some(n) => format!("{title}, {}", super::number(n as usize)),
        None => format!("{title}, count unknown"),
    }
}

pub(crate) fn preview_count(incoming: bool, count: Option<u32>) -> String {
    let arrow = if incoming { '↓' } else { '↑' };
    match count {
        Some(n) => format!("{arrow}{}", super::number(n as usize)),
        None => format!("{arrow}?"),
    }
}

pub(crate) fn commit_detail(hash: &str, author: &str) -> String {
    format!("{hash} · {author}")
}

pub(crate) fn palette_heading(title: &str, repo: Option<&str>) -> String {
    match repo {
        Some(name) => format!("{title}  ·  {name}"),
        None => title.to_owned(),
    }
}

pub(crate) fn pull_request(source: &str, destination: &str) -> String {
    format!("From {source}\nInto {destination}")
}

pub(crate) fn waiting(progress: &str, waiting: usize) -> String {
    let waiting = super::number(waiting);
    format!("{progress}  ·  {waiting} waiting")
}

pub(crate) fn cancel_waiting(waiting: usize) -> String {
    let waiting = super::number(waiting);
    format!("Cancel {waiting} waiting")
}

pub(crate) fn commit_placeholder(key: Option<&str>) -> String {
    match key {
        Some(key) => format!("{COMMIT_MESSAGE} ({key} to commit)"),
        None => COMMIT_MESSAGE.into(),
    }
}

pub(crate) fn active_jobs(repo: &str, names: &[&str]) -> String {
    format!("{repo}: {}", names.join(", "))
}

pub(crate) fn more_waiting(count: usize) -> String {
    format!("{} more waiting", super::number(count))
}

const QUIT_WHEN_DONE: &str = "Gitok will quit when this is done.";

pub(crate) fn quit_dialog(lines: &[String]) -> String {
    format!("{}\n{QUIT_WHEN_DONE}", lines.join("\n"))
}

pub(crate) fn quit_banner(lines: &[String]) -> String {
    format!("{QUIT_WHEN_DONE} {}", lines.join(". "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_labels_handle_missing_and_long_unicode_targets() {
        assert_eq!(push_label("Push", None), "Push · Review target");
        let name = "東".repeat(24);
        assert_eq!(push_label("Push", Some(&name)), format!("Push · {name}"));
        assert_eq!(
            push_label("Push", Some(&format!("{name}京"))),
            format!("Push · {}…", "東".repeat(21))
        );
    }

    #[test]
    fn preview_counts_keep_direction_and_distinguish_unknown_from_zero() {
        assert_eq!(preview_count(true, Some(1234)), "↓1,234");
        assert_eq!(preview_count(false, None), "↑?");
        assert_eq!(preview_count(false, Some(0)), "↑0");
        assert_eq!(
            preview_label(PREVIEW_INCOMING, Some(1234)),
            "Preview incoming commits, 1,234"
        );
        assert_eq!(
            preview_label(PREVIEW_OUTGOING, None),
            "Preview outgoing commits, count unknown"
        );
    }

    #[test]
    fn palette_keeps_commit_and_repository_identifiers_intact() {
        assert_eq!(commit_detail("1234567", "Zoë"), "1234567 · Zoë");
        assert_eq!(palette_heading("Commands", None), "Commands");
        assert_eq!(
            palette_heading("Commands", Some("東京 1234")),
            "Commands  ·  東京 1234"
        );
    }

    #[test]
    fn commit_placeholder_uses_the_configured_shortcut() {
        assert_eq!(commit_placeholder(None), "Commit message");
        assert_eq!(
            commit_placeholder(Some("⌘↵")),
            "Commit message (⌘↵ to commit)"
        );
    }

    #[test]
    fn quit_dialog_and_banner_list_the_same_jobs() {
        let lines = [active_jobs("東京", &["Fetch", "Push"]), more_waiting(1200)];
        assert_eq!(
            quit_dialog(&lines),
            "東京: Fetch, Push\n1,200 more waiting\nGitok will quit when this is done."
        );
        assert_eq!(
            quit_banner(&lines),
            "Gitok will quit when this is done. 東京: Fetch, Push. 1,200 more waiting"
        );
    }

    #[test]
    fn long_unicode_titles_keep_user_text_verbatim() {
        let title = "Review changes · cafe\u{301}/東京/🧑🏽‍💻/{branch} · ".repeat(40);
        assert_eq!(show_page(&title), format!("Show {title}"));
        assert_eq!(
            limited_results(&title, 1200),
            format!("{title}  ·  First 1,200 results")
        );
    }
}
