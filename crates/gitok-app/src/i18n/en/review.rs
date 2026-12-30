pub(crate) const STRUCTURAL: &str = "Structural Diff";
pub(crate) const STRUCTURAL_LOADING: &str = "Comparing syntax with Difftastic…";
pub(crate) const STRUCTURAL_SAME: &str =
    "No syntax changes detected. Restore the original diff to review formatting.";
pub(crate) const STRUCTURAL_LIMIT: &str =
    "This change exceeds the Structural Diff preview limit. Showing the Git diff.";
pub(crate) const STRUCTURAL_UNSUPPORTED: &str =
    "Difftastic could not compare syntax for this file. Showing the Git diff.";
pub(crate) const STRUCTURAL_INVALID: &str =
    "Could not verify the Difftastic result. Showing the Git diff.";
pub(crate) const STRUCTURAL_TIMEOUT: &str = "Difftastic timed out. Showing the Git diff.";
pub(crate) const STRUCTURAL_MISSING: &str =
    "Difftastic is missing or moved. Check its installation in Git Tools.";
pub(crate) const READY_FOR_REVIEW: &str = "Ready for review";
pub(crate) const FAILED: &str = "Failed";
pub(crate) const RUNNING: &str = "Running";
pub(crate) const AWAITING_APPROVAL: &str = "Awaiting approval";
pub(crate) const PROJECT: &str = "Project";
pub(crate) const REPOSITORY: &str = "Repository";
pub(crate) const CHANGE_TYPE: &str = "Change type";
pub(crate) const STALE_CHANGE: &str = "This change is out of date. Refresh and review it again.";
pub(crate) const UNSTAGED: &str = "Unstaged";
pub(crate) const CONFLICT: &str = "Conflict";
pub(crate) const REPOSITORY_CHANGED: &str = "This repository has changed since it was shown. Check the changes, then \
                       try again.";
pub(crate) const COMPOSE_CANCELLED: &str =
    "Auto Commit was cancelled. The message box is as it was.";
pub(crate) const DRAFT_CHANGED: &str = "The message box was changed in the meantime, so your text was kept. Choose \
                    Auto Commit again to replace it.";
pub(crate) const COMPOSE_STAGED: &str = "Auto Commit describes only what is staged";
pub(crate) const COMPOSE_ALL: &str = "Auto Commit describes tracked changes except submodules";
pub(crate) const REPOSITORY_NOT_READY: &str = "This repository is not ready";
pub(crate) const REVIEW_THEN_COMMIT: &str = "Check it, then commit";
pub(crate) const STAGE_THEN_COMMIT: &str = "Stage the changes, then commit";
pub(crate) const LOCAL_MESSAGE: &str = "The message is written without AI";
pub(crate) const CODE_REVIEW: &str = "Code review…";
pub(crate) const SET_UP_CODE_REVIEW: &str = "Set up code review…";
pub(crate) const LOCAL: &str = "Local";
pub(crate) const ONLY_ON_THE_REMOTE: &str = "Only on the remote";
pub(crate) const EMPTY_BRANCHES: &str = "No branches yet. The first commit creates one.";
pub(crate) const NO_BRANCH_MATCH: &str =
    "No matching branches. Clear the filter or enter a new branch name.";
pub(crate) const BRANCH_NAME: &str = "Branch name";
pub(crate) const NEW_BRANCH_HINT: &str = "Starts at the current commit and keeps your changes";
pub(crate) const TRACK_BRANCH_HINT: &str =
    "Create a local branch that follows this one, and switch to it";
pub(crate) const SWITCH_HINT: &str = "Change your files to this branch";
pub(crate) const RENAME_THIS_BRANCH: &str = "Rename this branch";
pub(crate) const DELETE_THIS_BRANCH: &str = "Delete this branch";
pub(crate) const DELETE_BRANCH: &str = "Delete branch";
pub(crate) const COPY_BRANCH_NAME: &str = "Copy branch name";
pub(crate) const REPOSITORY_UNAVAILABLE: &str = "Repository unavailable";
pub(crate) const RENAME_BRANCH_HINT: &str = "Keeps the commits, moves the name";
pub(crate) const NO_TRACKED_CHANGES: &str = "No tracked changes.";
pub(crate) const EMPTY_FILE: &str = "Empty file.";
pub(crate) const SHOW_FILE: &str = "Show file";
pub(crate) const DIFF_WITH_WORKING_TREE: &str = "Diff with working tree";
pub(crate) const LIST_NAME_REQUIRED: &str = "Enter a new, unique list name.";
pub(crate) const NO_UNASSIGNED_CHANGES: &str = "All changes already belong to a list.";
pub(crate) const FINISH_OPERATION_FIRST: &str =
    "Finish the current Git operation and resolve conflicts first.";
pub(crate) const INDEX_LOCKED: &str = "The Git index is locked.";
pub(crate) const UPDATING_CHANGES: &str = "Updating changes…";
pub(crate) const REMOVE: &str = "Remove";
pub(crate) const MOVE_HERE: &str = "Move here";
pub(crate) const ADD: &str = "Add";
pub(crate) const PARTIAL_STAGED_ONLY: &str = "Partial · staged only";
pub(crate) const UNASSIGNED: &str = "Unassigned";
pub(crate) const DIFF: &str = "Diff";
pub(crate) const FILE_CHANGED: &str = "File changed. Review its current version.";
pub(crate) const KEEP_FILES_AND_STAGING: &str = "Keep files and staging";
pub(crate) const STAGE_LIST: &str = "Stage list";
pub(crate) const REVIEW_COMMIT: &str = "Review commit…";
pub(crate) const FAVORITES: &str = "Favorites";
pub(crate) const RECENT: &str = "Recent";
pub(crate) const WORKSPACES: &str = "Workspaces";
pub(crate) const OPEN_A_PROJECT: &str = "Open a project";
pub(crate) const LOCATE_PROJECT: &str = "Choose where this project is now";
pub(crate) const REMOVE_FROM_FAVORITES: &str = "Remove from favorites";
pub(crate) const ADD_TO_FAVORITES: &str = "Add to favorites";
pub(crate) const REMOVE_PROJECT_HINT: &str = "Remove from this list. The folder is kept";
pub(crate) const REVIEW_AGAIN: &str = "Review again";
pub(crate) const REVIEW: &str = "Review";
pub(crate) const SELECTED_REPOSITORY_CHANGED: &str = "The selected repository changed.";
pub(crate) const FROM: &str = "From";
pub(crate) const TO: &str = "To";
pub(crate) const PATH_CONTAINS_OPTIONAL: &str = "Path contains (optional)";
pub(crate) const EXTENSION_OPTIONAL: &str = "Extension (optional)";
pub(crate) const ADDED: &str = "Added";
pub(crate) const MODIFIED: &str = "Modified";
pub(crate) const DELETED: &str = "Deleted";
pub(crate) const RENAMED: &str = "Renamed";
pub(crate) const TYPE: &str = "Type";
pub(crate) const CHECKING: &str = "Checking…";
pub(crate) const COMPARE: &str = "Compare";
pub(crate) const COMPARE_FILES_HINT: &str = "Choose a left and right text file to compare.";
pub(crate) const CHOOSE_LEFT_FILE: &str = "Choose left file";
pub(crate) const CHOOSE_RIGHT_FILE: &str = "Choose right file";
pub(crate) const COMPARING_FILES: &str = "Comparing files…";
pub(crate) const BOTH_FILES_ARE_EMPTY: &str = "Both files are empty.";
pub(crate) const THE_FILES_ARE_IDENTICAL: &str = "The files are identical.";
pub(crate) const CHOOSE_LEFT_MENU: &str = "Choose left file…";
pub(crate) const CHOOSE_RIGHT_MENU: &str = "Choose right file…";
pub(crate) const NO_FILE_SELECTED: &str = "No file selected";
pub(crate) const OPEN_IN_NEW_TAB: &str = "Open in New Tab";
pub(crate) const OPEN_IN_NEW_WINDOW: &str = "Open in New Window";
pub(crate) const ISSUES: &str = "Issues…";
pub(crate) const PULL_REQUESTS: &str = "Pull Requests…";
pub(crate) const WATCH_FOLDER: &str = "Watch Folder…";
pub(crate) const UNPIN: &str = "Unpin";
pub(crate) const PIN_TO_FAVORITES: &str = "Pin to Favorites";
pub(crate) const REPOSITORY_LABEL: &str = "Repository Label…";
pub(crate) const COPY_REPOSITORY_PATH: &str = "Copy repository path";
pub(crate) const MERGE_INTO_CURRENT_BRANCH: &str = "Merge into current branch";
pub(crate) const OPEN_COMMIT: &str = "Open commit";
pub(crate) const COPY_COMMIT_ID: &str = "Copy commit ID";
pub(crate) const OPEN_DIFF: &str = "Open diff";
pub(crate) const COPY_FILE_PATH: &str = "Copy file path";
pub(crate) const WAITING_FOR_AGENT: &str = "Waiting for agent…";
pub(crate) const READING_LOCAL_HISTORY: &str = "Reading local history…";
pub(crate) const MARKDOWN_COPIED: &str = "Markdown copied";
pub(crate) const SELECTED: &str = "Selected";
pub(crate) const SELECT: &str = "Select";
pub(crate) const CHOOSE_EXTERNAL_DIFF: &str = "Choose an External Diff Tool in Settings first.";
pub(crate) const NO_FILENAME: &str = "The file name is unavailable.";
pub(crate) const CLOSE_SEARCH: &str = "Close search";
pub(crate) const NO_FILE: &str = "No file";
pub(crate) const FILE_SIZE_LIMIT: &str = "File exceeds 16 MiB";
pub(crate) const FILE_UNAVAILABLE: &str = "File unavailable";
pub(crate) const NO_PREVIEW: &str = "No preview";
pub(crate) const UNSUPPORTED_FORMAT: &str = "Unsupported format";
pub(crate) const IMAGE_TOO_LARGE: &str = "Image too large";
pub(crate) const CANNOT_DECODE_IMAGE: &str = "Cannot decode image";
pub(crate) const IN_COMMIT: &str = "In commit";
pub(crate) const SELECT_CHANGES_HINT: &str = "Choose changes with a click or ↑/↓ and Enter. For a replacement, select both − and +. The file on disk stays unchanged.";
pub(crate) const REVIEWED: &str = "Reviewed";
pub(crate) const CHANGED_SINCE_REVIEW: &str = "Changed since review";
pub(crate) const REVIEW_SCOPE_CHANGED: &str = "Review scope changed";
pub(crate) const NO_EDITOR: &str = "No supported editor was found. Check Settings.";
pub(crate) const NO_MODIFIED_LINE: &str = "No modified line is visible in the working tree.";
pub(crate) const REVIEW_LINE_MISSING: &str =
    "The reviewed line is missing or ambiguous in the working tree.";
pub(crate) const UNMARK_REVIEWED: &str = "Unmark Reviewed";
pub(crate) const MARK_AS_REVIEWED: &str = "Mark as Reviewed";
pub(crate) const PREVIOUS_CHANGE: &str = "Previous Change";
pub(crate) const NEXT_CHANGE: &str = "Next Change";
pub(crate) const SAME_CONTENT: &str = "The content is the same.";
pub(crate) const DIFF_TOO_LARGE: &str = "This change is too large to display.";
pub(crate) const LOADING_CHANGES: &str = "Loading changes…";
pub(crate) const ONLY_WHITESPACE: &str = "No changes remain with whitespace hidden.";
pub(crate) const UNSTAGE_THIS_PART: &str = "Unstage this part";
pub(crate) const STAGE_THIS_PART: &str = "Stage this part";
pub(crate) const LINES: &str = "Lines…";
pub(crate) const DISCARD_THIS_PART: &str = "Discard this part";
pub(crate) const SELECT_LINES: &str = "Select lines…";
pub(crate) const COPY_CHANGES: &str = "Copy changes";
pub(crate) const UNCHANGED_POINTER: &str = "Unchanged pointer";
pub(crate) const ADVANCED: &str = "Advanced";
pub(crate) const REWOUND: &str = "Rewound";
pub(crate) const DIVERGED: &str = "Diverged";
pub(crate) const EXPAND_CONTEXT: &str = "Expand Context";
pub(crate) const SHOW_FULL_FILE: &str = "Show Full File";
pub(crate) const EXIT_FULL_SCREEN: &str = "Exit Full Screen";
pub(crate) const FULL_SCREEN: &str = "Full Screen";
pub(crate) const UNIFIED: &str = "Unified";
pub(crate) const SIDE_BY_SIDE: &str = "Side by side";
pub(crate) const FOLLOW_APP: &str = "Follow app";
pub(crate) const CONFIRM_DISCARD_PART: &str = "Discard this part?";
pub(crate) const DISCARD: &str = "Discard";
pub(crate) const CONFIRM_DISCARD_FILE: &str = "Discard changes to this file?";
pub(crate) const STAGED_KEPT: &str = "What you staged is kept.";
pub(crate) const WATCH_FOLDER_TITLE: &str = "Watch folder";
pub(crate) const SCAN_WARNING: &str = "Scan warning";
pub(crate) const WATCHING: &str = "Watching";
pub(crate) const LAST_FETCH_UNKNOWN: &str = "Last fetch unknown";
pub(crate) fn fetched_ago(seconds: u64) -> String {
    match seconds {
        0..60 => "Fetched less than a minute ago".into(),
        60..3600 => format!("Fetched {} min ago", seconds / 60),
        _ => format!("Fetched {} h ago", seconds / 3600),
    }
}

pub(crate) fn fetch_problem(problem: &str) -> String {
    format!("Auto Fetch could not reach this remote. {problem}")
}
pub(crate) const CHECK_REMOTE_HINT: &str =
    "Check the remote for new commits without changing your files";
pub(crate) const BACK_TO_COMMIT_GRAPH: &str = "Back to commit graph";
pub(crate) const READING_THE_COMMITTED_VERSION: &str = "Reading the committed version…";
pub(crate) const READING_OLDER_REVISIONS: &str = "Reading older revisions…";
pub(crate) const SHOW_OLDER_REVISIONS: &str = "Show older revisions";
pub(crate) const REOPEN_REPOSITORY: &str = "Open this repository again";
pub(crate) const SKIP: &str = "Skip";
pub(crate) const SPLIT: &str = "Split";
pub(crate) const INCLUDE_IN_FIRST_GROUP: &str = "Include in first group";
pub(crate) const READING_STAGED_CHANGES: &str = "Reading staged changes…";
pub(crate) const NO_INCOMING: &str = "No incoming commits in the last fetched history.";
pub(crate) const NO_OUTGOING: &str = "No outgoing commits against the local tracking branch.";
pub(crate) const NO_COMMITS_MATCH: &str = "No commits match this filter.";
pub(crate) const CURRENT_BRANCH: &str = "Current branch";
pub(crate) const ALL_BRANCHES: &str = "All branches";
pub(crate) const CHECKOUT_DESCRIPTION: &str = "Git will update your files to this commit without moving any branch. \
                HEAD will be detached, so new commits won’t belong to a branch. In Branches, \
                create a branch here to keep your work or switch back to an existing branch.";
pub(crate) const CHECK_OUT_COMMIT: &str = "Check out commit";
pub(crate) const DETACHED_CHECKOUT: &str = "Check out this commit with a detached HEAD";
pub(crate) const NO_DIFF_MATCH: &str =
    "No differences match. Check the revisions or clear the filters.";
pub(crate) const NO_CHANGED_FILES: &str = "No files were changed.";
pub(crate) const BACK_TO_THE_LIST: &str = "Back to the list";
pub(crate) const COPY_THE_FULL_HASH: &str = "Copy the full hash";
pub(crate) const SOLO: &str = "Solo";
pub(crate) const HIDE: &str = "Hide";
pub(crate) const INCOMING_FROM_PULL_SOURCE: &str = "Incoming from Pull source";
pub(crate) const OUTGOING_TO_PUSH_DESTINATION: &str = "Outgoing to Push destination";
pub(crate) const CHOOSE_GITHUB_CLI_EXECUTABLE: &str = "Choose GitHub CLI executable";

pub(crate) fn worktree_folder(folder: impl std::fmt::Display) -> String {
    format!("in {folder}")
}

pub(crate) fn worktree_in_use(path: impl std::fmt::Display) -> String {
    format!("Already in use by the worktree at {path}")
}

pub(crate) fn delete_branch_title(branch: &str) -> String {
    format!("Delete branch {branch}")
}

pub(crate) fn delete_branch_description(branch: &str) -> String {
    format!(
        "The local branch {branch} will be deleted. Git refuses while its \
                                     commits are not merged anywhere yet."
    )
}

pub(crate) fn rename_description(old: &str) -> String {
    format!("{old} gets a new name. Its commits and history stay the same.")
}

#[test]
fn fetch_age_changes_units_at_whole_minutes_and_hours() {
    for (seconds, expected) in [
        (59, "Fetched less than a minute ago"),
        (60, "Fetched 1 min ago"),
        (3599, "Fetched 59 min ago"),
        (3600, "Fetched 1 h ago"),
    ] {
        assert_eq!(fetched_ago(seconds), expected);
    }
}
