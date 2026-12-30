pub(crate) const DRAFT: &str = "Draft · ";
pub(crate) const NO_DECISION: &str = "No decision";
pub(crate) const NO_GITHUB_SOURCE: &str = "GitHub source unavailable. Select a source in Remotes.";
pub(crate) const NO_DESCRIPTION: &str = "No description.";
pub(crate) const ISSUES: &str = "Issues";
pub(crate) const MERGE_QUEUE: &str = "Merge Queue";
pub(crate) const CLOSED: &str = "Closed";
pub(crate) const ASSIGNED_TO_ME: &str = "Assigned to me";
pub(crate) const AWAITING_REVIEW: &str = "Awaiting review";
pub(crate) const REVIEW_REQUESTED_FROM_ME: &str = "Review requested from me";
pub(crate) const CHANGES_REQUESTED: &str = "Changes requested";
pub(crate) const CHECKS_PENDING: &str = "Checks pending";
pub(crate) const DETAILS: &str = "Details";
pub(crate) const QUEUE_BRANCH_HINT: &str = "Choose a branch and select Show branch.";
pub(crate) const EMPTY_MERGE_QUEUE: &str = "This merge queue is empty.";
pub(crate) const NO_LOADED_MATCHES: &str = "No matches in the loaded items.";
pub(crate) const GIT_IDENTITY_UNAVAILABLE: &str = "Git identity unavailable";
pub(crate) const CLEAR_EXPECTATION: &str = "Clear expectation";
pub(crate) const EXPECT_THIS_IDENTITY: &str = "Expect this identity";
pub(crate) const CLEAR_IDENTITY_HINT: &str =
    "Stop checking this workspace or project. Git settings stay unchanged.";
pub(crate) const SAVE_IDENTITY_HINT: &str =
    "Save this identity for this workspace or project in Gitok. Git settings stay unchanged.";
pub(crate) const MERGE_STALE: &str = "The merge changed. Review the new preview before merging.";
pub(crate) const ALREADY_MERGED: &str = "Already merged. No incoming commits.";
pub(crate) const MERGE_AND_RESOLVE: &str = "Merge and resolve";
pub(crate) const ENGLISH: &str = "English";
pub(crate) const INDONESIAN: &str = "Indonesian";
pub(crate) const PLAIN: &str = "Plain";
pub(crate) const CONVENTIONAL_COMMITS: &str = "Conventional Commits";
pub(crate) const REVIEW_CONFLICT: &str = "Review conflict";
pub(crate) const HIDE_DETAILS: &str = "Hide details";
pub(crate) const SHOW_DETAILS: &str = "Show details";
pub(crate) const PATH_GONE: &str = "This path is no longer listed in Changes. Check for ignored files and refresh before retrying.";
pub(crate) const PULL_CONFLICT: &str =
    "Pull stopped with conflicts. Resolve the files, then commit to finish the pull.";
pub(crate) const BOTH_CHANGED: &str =
    "Some files changed on both branches. Resolve the conflicts, then commit to finish the merge.";
pub(crate) const RESOLVE_CONFLICTS_HINT: &str =
    "Resolve the conflicting files in Changes. The stash is still available.";
pub(crate) const CHECK_GIT: &str = "Check Git before continuing";
pub(crate) const INITIALIZE_FIRST: &str = "Initialize this submodule first";
pub(crate) const REFRESH_FIRST: &str = "Refresh this repository before trying again";
pub(crate) const PUSH_CONFIRMED: &str = "Commit already confirmed on the remote";
pub(crate) const RESTORE_DIFF_FIRST: &str =
    "Restore the original diff before staging or discarding this file";
pub(crate) const CANCELLED_WHILE_WAITING: &str = "Not done, because it was waiting for this";
pub(crate) const NOT_PUSHED_YET: &str = "Not pushed yet";
pub(crate) const NOT_FETCHED_YET: &str = "Not fetched yet";
pub(crate) const NOT_FILLED_YET: &str = "Not filled yet";
pub(crate) const NO_MESSAGE: &str = "No message";
pub(crate) const ONE_MESSAGE_READY: &str = "The message is ready for 1 repository";
pub(crate) const FETCHED_ONE: &str = "Fetched 1 repo";
pub(crate) const PUSHED_ONE: &str = "Pushed 1 repo";
pub(crate) const SEARCH_FILE_CHANGED: &str =
    "This file has changed. Search again to see its current version.";
pub(crate) const ADD_REPOSITORY_HINT: &str = "Edit this workspace to add a repository.";
pub(crate) const CHECKING_REMOTE: &str = "Checking remote";
pub(crate) const PUSH_NOT_CONFIRMED: &str = "Push not confirmed";
pub(crate) const COMMIT_FOUND_ON_REMOTE: &str = "Commit found on remote";
pub(crate) const REMOTE_BRANCH_NOT_FOUND: &str = "Branch not found on the remote";
pub(crate) const COMMIT_NOT_FOUND: &str =
    "Commit not found. Compare the destination before pushing again";
pub(crate) const PUSH_TARGET_UNKNOWN: &str =
    "Push status unknown. Could not verify the original repository and destination.";
pub(crate) const PUSH_UNKNOWN: &str =
    "Push status unknown. Check the connection and try checking again";
pub(crate) const NEW_DESTINATION: &str = "New branch. Push once will create it.";
pub(crate) const REMOTE_CONTAINS_COMMIT: &str = "The remote branch already contains this commit.";
pub(crate) const REMOTE_DIVERGED: &str =
    "The remote branch exists and does not contain this commit.";
pub(crate) const UNVERIFIED_DESTINATION: &str =
    "Unable to verify the destination. Check access and fetch its history.";
pub(crate) const ALREADY_UP_TO_DATE: &str = "Already up to date";
pub(crate) const NO_RELIABLE_COUNT: &str =
    "No reliable local count. The branch may be created on the remote.";
pub(crate) const WAIT_CREATE: &str = "Wait for the repository to be created";
pub(crate) const WAIT_EDIT: &str = "Wait for your last change to finish";
pub(crate) const WAIT_COMPOSE: &str = "Wait for Auto Commit to finish";
pub(crate) const WAIT_SYNC: &str = "Wait for Smart Submodule Sync to finish";
pub(crate) const WAIT_REMOTE: &str = "Wait for the remote change to finish";
pub(crate) const WAIT_HISTORY: &str = "Wait for the history operation to finish";
pub(crate) const WAIT_REWRITE: &str = "Wait for the last commit to be updated";
pub(crate) const WAIT_COMMIT: &str = "Wait for the commit to finish";
pub(crate) const WAIT_CHECKOUT: &str = "Wait for the checkout to finish";
pub(crate) const WAIT_SUBMODULE: &str = "Wait for the submodule to finish initializing";
pub(crate) const WAIT_STASH: &str = "Wait for the other stash to finish";
pub(crate) const WAIT_PULL: &str = "Wait for the pull to finish";
pub(crate) const WAIT_FETCH: &str = "Wait for the fetch to finish";
pub(crate) const WAIT_PUSH: &str = "Wait for the push to finish";
pub(crate) const WAIT_WORKTREE: &str = "Wait for the other worktree to finish";
pub(crate) const QUITTING: &str = "Gitok is about to quit";
pub(crate) const WAIT_PUSH_ALL: &str = "Wait for Push all to finish";
pub(crate) const WAIT_FETCH_ALL: &str = "Wait for Fetch all to finish";
pub(crate) const READING_WHAT_HAS_CHANGED: &str = "Reading what has changed";
pub(crate) const PUSH_AFTER_PULL_FAILED: &str =
    "Pull finished, but the push destination changed. Review the remote before pushing.";
pub(crate) const ADDRESS_HIDDEN: &str = "Address hidden";
pub(crate) const CHANGE_ADDRESS: &str = "Change address";
pub(crate) const CONFIRM_REMOVE_REMOTE: &str = "Remove this remote?";
pub(crate) const CHANGE_ADDRESS_MENU: &str = "Change address…";
pub(crate) const ADD_REMOTE: &str = "Add remote";
pub(crate) const SAVE_REMOTE_HINT: &str = "Save this address in the local repository";
pub(crate) const USE_FOR_ISSUES_PRS: &str = "Use for Issues & PRs";
pub(crate) const REMOVE_THIS_REMOTE: &str = "Remove this remote";
pub(crate) const KEEP_ONE_COMMIT: &str = "Keep at least one commit.";
pub(crate) const ACKNOWLEDGE_HISTORY: &str = "Acknowledge the published history warning first.";
pub(crate) const REPOSITORY_MISSING: &str = "Repository unavailable.";
pub(crate) const DROP: &str = "Drop";
pub(crate) const RESTORE: &str = "Restore";
pub(crate) const PUBLISHED_HISTORY: &str = "A remote branch contains this history. Rewriting it changes commit IDs and may disrupt collaborators.";
pub(crate) const CHECKING_HISTORY: &str = "Checking history…";
pub(crate) const UNAVAILABLE: &str = "Unavailable";
pub(crate) const SETTINGS_FOLDER_UNAVAILABLE: &str = "Settings folder unavailable.";
pub(crate) const SIDEBAR_CHANGED: &str =
    "Sidebar changed in another window. Reopen Gitok to use its order.";

pub(crate) fn merge_error(error: impl std::fmt::Display) -> String {
    format!("Cannot preview this merge. {error}")
}

pub(crate) fn merge_title(source: &str, destination: &str) -> String {
    format!("Merge {source} into {destination}")
}

pub(crate) fn merge_tips(
    source: &str,
    source_hash: &str,
    destination: &str,
    destination_hash: &str,
) -> String {
    format!("{source} at {source_hash}  →  {destination} at {destination_hash}")
}

pub(crate) fn conflicting_paths(count: usize) -> String {
    let count = super::number(count);
    format!("Conflicting paths ({count})")
}

pub(crate) fn compared_changes(destination: &str, count: usize) -> String {
    let count = super::number(count);
    format!("Changes compared with {destination} ({count})")
}

pub(crate) fn merge_summary(incoming: u32, local: u32) -> String {
    match (incoming, local) {
        (0, _) => ALREADY_MERGED.to_owned(),
        (n, 0) => format!(
            "Fast-forward possible · {} incoming",
            super::number(n as usize)
        ),
        (n, m) => format!(
            "Diverged histories · {} incoming · {} local",
            super::number(n as usize),
            super::number(m as usize)
        ),
    }
}
pub(crate) fn turn(current: usize, total: usize) -> String {
    format!("{} of {}", super::number(current), super::number(total))
}

pub(crate) fn messages_ready(filled: usize, total: usize, failed: &str) -> String {
    let message = match (filled, total) {
        (1, 1) => ONE_MESSAGE_READY.to_owned(),
        (0, 1) => "No message is ready for this repository".into(),
        _ => format!(
            "The messages are ready for {} repositories",
            turn(filled, total)
        ),
    };
    if failed.is_empty() {
        message
    } else {
        format!("{message}.\nWithout a message: {failed}")
    }
}

pub(crate) fn fetched(total: usize) -> String {
    if total == 1 {
        FETCHED_ONE.into()
    } else {
        format!("Fetched {} repos", super::number(total))
    }
}

pub(crate) fn pushed(total: usize) -> String {
    if total == 1 {
        PUSHED_ONE.into()
    } else {
        format!("Pushed {} repos", super::number(total))
    }
}

pub(crate) fn fetch_failed(name: &str, turn: impl std::fmt::Display, left: &str) -> String {
    let message = format!("{name} could not be fetched ({turn}).");
    if left.is_empty() {
        message
    } else {
        format!("{message} {NOT_FETCHED_YET}: {left}")
    }
}

pub(crate) fn push_failed(name: &str, turn: impl std::fmt::Display, left: &str) -> String {
    let message = format!("{name} could not be pushed ({turn}).");
    if left.is_empty() {
        message
    } else {
        format!("{message} {NOT_PUSHED_YET}: {left}")
    }
}

pub(crate) fn unresolved(name: &str, count: usize, path: &std::path::Path) -> String {
    format!(
        "{name} · {} unresolved · {}",
        super::number(count),
        path.display()
    )
}

pub(crate) fn show_repo(name: &str) -> String {
    format!("Show {name}")
}

pub(crate) fn failure_details(name: &str, step: &str, text: &str) -> String {
    format!("{name} · {step} failed\n{text}")
}

pub(crate) fn failure_preview(
    name: &str,
    step: &str,
    first: &str,
    summary: Option<&str>,
) -> String {
    match summary {
        Some(summary) => format!("{name} · {summary}\n{first}"),
        None => format!("{name} · {step} failed — {first}"),
    }
}

pub(crate) fn push_from(branch: &str, commit: &str) -> String {
    format!("From {branch} · {commit:.10}")
}

pub(crate) fn push_to(remote: &str, owner: Option<&str>, address: &str) -> String {
    match owner {
        Some(slug) => format!("To {remote} · {slug} · {address}"),
        None => format!("To {remote} · {address}"),
    }
}

pub(crate) fn saved_destination(summary: &str) -> String {
    format!("Saved destination · {summary}")
}

pub(crate) fn outgoing(count: Option<u32>) -> String {
    match count {
        Some(0) => ALREADY_UP_TO_DATE.into(),
        Some(1) => "1 outgoing commit".into(),
        Some(n) => format!("{} outgoing commits", super::number(n as usize)),
        None => NO_RELIABLE_COUNT.into(),
    }
}

pub(crate) fn refused(path: &str, reason: &str) -> String {
    format!("{path} · {reason}")
}

pub(crate) fn target_choice(selected: bool, position: usize) -> String {
    let mark = if selected { "✓" } else { "○" };
    format!("{mark} {}", super::number(position))
}

pub(crate) fn target_details(branch: &str, commit: &str, summary: &str, upstream: bool) -> String {
    let mut details = format!("{branch} · {commit:.8} → {summary}");
    if upstream {
        details.push_str(" (also set Pull upstream)");
    }
    details
}

pub(crate) fn run_selected(action: &str, count: usize) -> String {
    format!("{action} selected ({})", super::number(count))
}

pub(crate) const IDENTITY_CHANGED: &str =
    "Git identity changed. Refresh and review the author and committer before continuing.";
#[cfg(not(test))]
pub(crate) const LOCK_FOLDER_MISSING: &str = "Cannot locate the Gitok lock folder.";

pub(crate) fn changed_since_review(repo: &std::path::Path) -> String {
    format!(
        "{} changed since review. Refresh and check the branch and files again.",
        repo.display()
    )
}

pub(crate) fn coordination_error(error: impl std::fmt::Display) -> String {
    format!("Cannot coordinate Gitok windows. {error}")
}

pub(crate) fn repo_in_use(repo: &std::path::Path) -> String {
    format!(
        "Another Gitok operation is using {}. Wait for it to finish, then refresh and retry.",
        repo.display()
    )
}

pub(crate) fn identity_mismatch(expected: &str, active: Option<&str>) -> String {
    let active = active.unwrap_or("unavailable");
    format!("Identity mismatch · expected {expected} · active {active}")
}

pub(crate) fn branch_identity(branch: &str, current: Option<&str>) -> String {
    format!("{branch} · {}", current.unwrap_or(GIT_IDENTITY_UNAVAILABLE))
}

pub(crate) fn refusal(reason: &str) -> String {
    format!("{reason}.")
}

pub(crate) fn addressed(name: &str, message: &str) -> String {
    format!("{name}: {message}")
}

pub(crate) fn project_message(project: &str, message: &str) -> String {
    format!("{project} · {message}")
}

pub(crate) fn with_details(summary: &str, details: impl std::fmt::Display) -> String {
    format!("{summary}\n{details}")
}

pub(crate) fn preview(text: &str) -> String {
    match text.split_once('\n') {
        Some((first, _)) => format!("{first}..."),
        None => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn notification_preview_keeps_details_out_of_the_first_line() {
        let title = addressed("東京", "Fetch failed");
        assert_eq!(preview(&title), "東京: Fetch failed");
        let full = with_details(&title, "Retry later");
        assert_eq!(preview(&full), "東京: Fetch failed...");
        assert_eq!(
            project_message("café", &full),
            "café · 東京: Fetch failed\nRetry later"
        );
    }

    #[test]
    fn identity_labels_keep_expected_and_active_values_distinct() {
        assert_eq!(
            identity_mismatch("Zoë", Some("東京")),
            "Identity mismatch · expected Zoë · active 東京"
        );
        assert_eq!(
            identity_mismatch("Zoë", None),
            "Identity mismatch · expected Zoë · active unavailable"
        );
        assert_eq!(
            branch_identity("fix/東京", None),
            "fix/東京 · Git identity unavailable"
        );
        assert_eq!(branch_identity("main", Some("Zoë")), "main · Zoë");
    }

    #[test]
    fn outgoing_distinguishes_unknown_from_zero_and_groups_counts() {
        assert_eq!(outgoing(None), NO_RELIABLE_COUNT);
        assert_eq!(outgoing(Some(0)), "Already up to date");
        assert_eq!(outgoing(Some(1)), "1 outgoing commit");
        assert_eq!(outgoing(Some(1234)), "1,234 outgoing commits");
    }

    #[test]
    fn push_preview_preserves_destination_and_upstream_choice() {
        assert_eq!(
            push_from("fix/東京", "abcdef123456"),
            "From fix/東京 · abcdef1234"
        );
        assert_eq!(
            push_to("origin", Some("org/repo"), "url"),
            "To origin · org/repo · url"
        );
        assert_eq!(push_to("origin", None, "url"), "To origin · url");
        let details = |upstream| target_details("café", "abcdef123456", "origin/main", upstream);
        assert_eq!(details(false), "café · abcdef12 → origin/main");
        assert_eq!(
            details(true),
            "café · abcdef12 → origin/main (also set Pull upstream)"
        );
        assert_eq!(target_choice(false, 1), "○ 1");
        assert_eq!(target_choice(true, 1234), "✓ 1,234");
        assert_eq!(run_selected("Push", 1234), "Push selected (1,234)");
    }

    #[test]
    fn batch_results_keep_names_and_group_large_counts() {
        assert_eq!(fetched(1), "Fetched 1 repo");
        assert_eq!(pushed(1), "Pushed 1 repo");
        assert_eq!(fetched(1000), "Fetched 1,000 repos");
        assert_eq!(pushed(1234), "Pushed 1,234 repos");
        assert_eq!(messages_ready(1, 1, ""), ONE_MESSAGE_READY);
        assert_eq!(
            messages_ready(1000, 1001, "東京"),
            "The messages are ready for 1,000 of 1,001 repositories.\nWithout a message: 東京"
        );
        assert_eq!(
            fetch_failed("café", turn(1, 2), "東京"),
            "café could not be fetched (1 of 2). Not fetched yet: 東京"
        );
        assert_eq!(
            push_failed("東京", turn(2, 2), ""),
            "東京 could not be pushed (2 of 2)."
        );
    }

    #[test]
    fn merge_direction_and_counts_are_unambiguous() {
        assert_eq!(
            merge_tips("fix/東京", "123", "main", "456"),
            "fix/東京 at 123  →  main at 456"
        );
        assert_eq!(merge_summary(0, 1), ALREADY_MERGED);
        assert_eq!(merge_summary(1, 0), "Fast-forward possible · 1 incoming");
        assert_eq!(
            merge_summary(1234, 2),
            "Diverged histories · 1,234 incoming · 2 local"
        );
    }
}
