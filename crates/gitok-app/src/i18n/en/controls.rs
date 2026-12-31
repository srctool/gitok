pub(crate) const AGENT_WORKTREE: &str = "Agent worktree";
pub(crate) const AGENT_SETTINGS: &str = "Agent settings";
pub(crate) const AGENT_WORKTREE_REVIEW: &str = "Review the unstaged diff in Changes and commit the edits you want. Then open the destination branch and merge this branch from Branches.";
pub(crate) const REVIEW_CHANGES: &str = "Review changes";
pub(crate) const TRACKED_PATH_HINT: &str = "Tracked file relative to this clean worktree";
pub(crate) const FILE_PATH: &str = "File path";
pub(crate) const TASK: &str = "Task";
pub(crate) const AGENT_FILE_DISCLOSURE: &str = "The agent and its provider may receive the task, path and full file (UTF-8, up to 64 KiB). Check for secrets. Gitok writes the reply to this file only, without staging or committing.";
pub(crate) const SEND_FILE_AND_RUN: &str = "Send file and run";
pub(crate) const GROUP_BY: &str = "Group by";
pub(crate) const ALL_PROJECTS: &str = "All projects";
pub(crate) const EMPTY_SELECTION: &str = "No changes in this selection";
pub(crate) const CHANGELISTS: &str = "Changelists…";
pub(crate) const GROUP_STAGED: &str = "Group staged…";
pub(crate) const CHANGE: &str = "Change";
pub(crate) const NEW_NAME: &str = "New name";
pub(crate) const RENAME_BRANCH: &str = "Rename branch";
pub(crate) const SWITCH: &str = "Switch";
pub(crate) const BACK: &str = "Back";
pub(crate) const LOADING: &str = "Loading…";
pub(crate) const EMPTY_FOLDER: &str = "Empty folder.";
pub(crate) const NEW_LIST_NAME: &str = "New list name";
pub(crate) const EMPTY_CHANGELIST: &str = "Add changes below or move them here from another list.";
pub(crate) const OTHER_CHANGES: &str = "Other changes";
pub(crate) const CHANGELIST_STALE: &str = "The repository or branch changed. Reopen Changelists.";
pub(crate) const CREATE: &str = "Create";
pub(crate) const GROUP_UNASSIGNED: &str = "Group unassigned";
pub(crate) const CHANGELIST_STAGING_HINT: &str =
    "Only staged content is committed. Stage list skips partially staged files.";
pub(crate) const DELETE_LIST: &str = "Delete list";
pub(crate) const COMPARE_FILES: &str = "Compare Files";
pub(crate) const SESSIONS: &str = "Sessions…";
pub(crate) const NEW_WORKSPACE: &str = "New workspace…";
pub(crate) const OPEN_REPOSITORY_HELP: &str =
    "Open a Git repository, clone one, or start tracking a local folder.";
pub(crate) const EDIT_MENU: &str = "Edit…";
pub(crate) const LOCATE: &str = "Locate";
pub(crate) const STILL_WORKING: &str = "Gitok is still working";
pub(crate) const WAIT_AND_QUIT: &str = "Wait and quit";
pub(crate) const KEEP_GITOK_OPEN: &str = "Keep Gitok open";
pub(crate) const REVIEWING_CHANGES: &str = "Reviewing changes…";
pub(crate) const REVIEW_DISCLOSURE: &str = "Review sends file paths and up to 64 KiB of diff to the selected agent. Its provider may receive this data. Check for secrets first. Files, staging and the commit message stay unchanged.";
pub(crate) const REVIEW_TRUNCATED: &str = "Partial review. Some changes were skipped or truncated.";
pub(crate) const NO_FINDINGS: &str = "No findings in the reviewed changes.";
pub(crate) const COMPARE_REVISIONS: &str = "Compare revisions";
pub(crate) const COMPARE_REVISIONS_HELP: &str =
    "Enter commit IDs, branches or tags. Only local Git objects are read.";
pub(crate) const SWAP: &str = "Swap";
pub(crate) const RELOAD: &str = "Reload";
pub(crate) const FILL_MESSAGES_HELP: &str =
    "Choose the repositories to fill. Nothing is committed until you choose Commit.";
pub(crate) const FILL_MESSAGES: &str = "Fill messages";
pub(crate) const STANDUP_MARKDOWN: &str = "Standup Markdown";
pub(crate) const DAILY_DRAFT_HELP: &str =
    "Local draft. Choose an agent in Settings to enable optional rewriting.";
pub(crate) const COPY_MARKDOWN: &str = "Copy Markdown";
pub(crate) const DAILY_SUMMARY_SCOPE: &str = "Read today's commits on the current branch matching your Git author email, plus counts of local changes. No file contents, diffs or agent calls.";
pub(crate) const CREATE_LOCAL_DRAFT: &str = "Create local draft";
pub(crate) const FIND_IN_DIFF: &str = "Find in diff";
pub(crate) const PREVIOUS: &str = "Previous";
pub(crate) const NEXT: &str = "Next";
pub(crate) const OPEN_IN_EDITOR: &str = "Open in Editor";
pub(crate) const SUBMODULE_ADDED: &str = "Submodule added";
pub(crate) const SUBMODULE_DELETED: &str = "Submodule deleted";
pub(crate) const INITIALIZE_FOR_HISTORY: &str = "Initialize the submodule to read its history.";
pub(crate) const MISSING_SUBMODULE_COMMITS: &str = "Missing submodule commits";
pub(crate) const FETCH_SUBMODULE: &str = "Fetch submodule";
pub(crate) const COMPARE_SUBMODULE: &str = "Compare submodule";
pub(crate) const OPEN_SUBMODULE_HINT: &str =
    "Open this submodule in the current project to continue.";
pub(crate) const IGNORE_WHITESPACE: &str = "Ignore Whitespace";
pub(crate) const FIND: &str = "Find";
pub(crate) const WHITESPACE_HIDDEN: &str = "Whitespace hidden";
pub(crate) const RESTORE_ORIGINAL_DIFF: &str = "Restore original diff";
pub(crate) const READ_ONLY_DIFF: &str =
    "Read only. Restore the original diff to stage or discard changes.";
pub(crate) const RESOLVE: &str = "Resolve…";
pub(crate) const EXTERNAL_DIFF: &str = "External Diff";
pub(crate) const WORD_WRAP: &str = "Word Wrap";
pub(crate) const SYNTAX: &str = "Syntax";
pub(crate) const DIFF_THEME: &str = "Diff Theme ▾";
pub(crate) const STOP: &str = "Stop";
pub(crate) const FILE_HISTORY_AND_BLAME: &str = "File history and blame";
pub(crate) const BLAME: &str = "Blame";
pub(crate) const NO_FILE_COMMITS: &str = "No commits for this file at this revision.";
pub(crate) const EMPTY_FILE: &str = "This file is empty.";
pub(crate) const MOVE_TO_PREVIOUS_GROUP: &str = "Move to previous group";
pub(crate) const MOVE_TO_NEXT_GROUP: &str = "Move to next group";
pub(crate) const KEEP_STAGED: &str = "Keep staged";
pub(crate) const GROUPING_HELP: &str = "Review the local suggestions. Use the arrows to move files between groups. Skipped files stay staged. Unstaged edits stay out.";
pub(crate) const SHOW_ALL: &str = "Show All";
pub(crate) const EMPTY_HISTORY: &str =
    "No commits yet. Open Changes to stage files and create the first commit.";
pub(crate) const COMPARE: &str = "Compare…";
pub(crate) const FILE_HISTORY_MENU: &str = "File history…";
pub(crate) const ACTIVITY: &str = "Activity…";
pub(crate) const SHOW_PREVIOUS_GRAPH_LANES: &str = "Show previous graph lanes";
pub(crate) const SHOW_NEXT_GRAPH_LANES: &str = "Show next graph lanes";
pub(crate) const CHECK_OUT: &str = "Check out…";
pub(crate) const BROWSE_FILES: &str = "Browse files…";
pub(crate) const EDIT_HISTORY: &str = "Edit history…";
pub(crate) const RECOVER: &str = "Recover…";
pub(crate) const REVISIONS_AND_FILTERS: &str = "Revisions and filters…";
pub(crate) const COPY_FULL_COMMIT_HASH: &str = "Copy full commit hash";
pub(crate) const SHOW_OLDER_COMMITS: &str = "Show older commits";
pub(crate) const CHOOSE_GH: &str = "Choose gh…";
pub(crate) const COPY_SIGN_IN_COMMAND: &str = "Copy sign-in command";
pub(crate) const SEARCH_TITLE_OR_NUMBER: &str = "Search loaded titles or #number";
pub(crate) const TARGET_BRANCH_HINT: &str = "Target branch (default if empty)";
pub(crate) const SHOW_BRANCH: &str = "Show branch";
pub(crate) const LOAD_MORE: &str = "Load more";
pub(crate) const MERGE_PREVIEW: &str = "Merge preview";
pub(crate) const MERGE_PREVIEW_SCOPE: &str =
    "Prediction uses committed versions only. Local edits may still prevent the merge.";
pub(crate) const MERGE_CONFLICTS: &str =
    "Conflicts predicted. Use Resolve… in Changes after merging.";
pub(crate) const MERGE_CLEAN: &str = "No conflicts predicted.";
pub(crate) const CHECKING_BOTH_BRANCHES: &str = "Checking both branches…";
pub(crate) const MESSAGE_OPTIONS_TITLE: &str = "Commit message preferences";
pub(crate) const LANGUAGE: &str = "Language";
pub(crate) const FORMAT: &str = "Format";
pub(crate) const INSTRUCTIONS_HINT: &str = "Additional instructions sent to the Auto Commit agent";
pub(crate) const AGENT_INSTRUCTIONS: &str = "Agent instructions";
pub(crate) const AGENT_EXECUTABLE: &str = "Agent executable";
pub(crate) const CHOOSE_AGENT_HINT: &str =
    "Select an agent in Settings to customize its executable.";
pub(crate) const SAVE: &str = "Save";
pub(crate) const MINIMIZE: &str = "Minimize";
pub(crate) const COPY_DETAILS: &str = "Copy details";
pub(crate) const CHECK_REMOTE: &str = "Check remote";
pub(crate) const COMPARE_LAST_FETCH: &str = "Compare last fetch";
pub(crate) const CHOOSE_ANOTHER_REMOTE: &str = "Choose another remote";
pub(crate) const CREATE_FORK_ON_GITHUB: &str = "Create fork on GitHub…";
pub(crate) const FETCH_ALL_AGAIN: &str = "Fetch all again";
pub(crate) const PUSH_ALL_AGAIN: &str = "Push all again";
pub(crate) const FILL_MESSAGES_AGAIN: &str = "Fill messages again";
pub(crate) const TRY_AGAIN: &str = "Try again";
pub(crate) const MESSAGE_WITHOUT_AI: &str = "Use a message without AI";
pub(crate) const DROP_FOLDER_HINT: &str = "Drop a folder to open it";
pub(crate) const DESTINATION_BRANCH: &str = "Destination branch";
pub(crate) const PUSH_TO: &str = "Push to…";
pub(crate) const PUSH_DESTINATION_HELP: &str = "Push once leaves your settings unchanged. Remember saves this destination for future Gitok pushes from this branch in local Git config. It sends nothing and leaves Pull and terminal defaults unchanged.";
pub(crate) const RESTORE_GIT_DEFAULT: &str = "Restore Git default";
pub(crate) const CHECKING_DESTINATION: &str = "Checking destination…";
pub(crate) const CHECK_REMOTE_BRANCH: &str = "Check remote branch";
pub(crate) const REMEMBER_FOR_THIS_BRANCH: &str = "Remember for this branch";
pub(crate) const PUSH_ONCE: &str = "Push once";
pub(crate) const REVIEW_PUSH: &str = "Review push";
pub(crate) const REMOTE_NAME: &str = "Remote name";
pub(crate) const EMPTY_REMOTES: &str = "No remotes yet. Add one to publish, pull, or push.";
pub(crate) const GITHUB_ISSUES_PRS: &str = "GitHub · Issues & PRs…";
pub(crate) const REMOTE_ADDRESS: &str = "Remote address";
pub(crate) const EDIT: &str = "Edit";
pub(crate) const I_UNDERSTAND_THE_RISK: &str = "I understand the risk";
pub(crate) const DASHBOARD_STALE: &str = "Project changed. Reopen the dashboard.";
pub(crate) const REPOSITORY_LABEL: &str = "Repository Label";
pub(crate) const REMOVE_LABEL: &str = "Remove label";
pub(crate) const GROUP_NAME: &str = "Group name";
pub(crate) const NEW_GROUP: &str = "New Group";
pub(crate) const SAVE_GROUP: &str = "Save group";
pub(crate) const BRANCH_HINT: &str = "Find a branch, or name a new one";
pub(crate) const STASH_MESSAGE_HINT: &str = "What are these changes? (optional)";
pub(crate) const REMOTE_NAME_HINT: &str = "Name, for example origin";
pub(crate) const CLONE_URL_HINT: &str = "https://host/owner/repo.git";
pub(crate) const REMOTE_URL_HINT: &str = "Address, for example https://…";
pub(crate) const FIND_REPOSITORY: &str = "Find repository";
pub(crate) const CLOSE_REPOSITORY: &str = "Close Repository";
pub(crate) const ADD_REPOSITORY: &str = "Add Repository…";
pub(crate) const NEW_GROUP_MENU: &str = "New Group…";
pub(crate) const NO_MATCHING_REPOSITORIES: &str = "No matching repositories";
pub(crate) const SUGGEST: &str = "Suggest Resolution";
pub(crate) const SUGGEST_EDIT: &str = "Edit suggestion";
pub(crate) const SUGGEST_REJECT: &str = "Keep my edits";
pub(crate) const SUGGEST_BUSY: &str = "Preparing a Mergiraf suggestion…";
pub(crate) fn suggestion_summary(remaining: usize) -> String {
    let count = match remaining {
        0 => "No conflicts remain".to_owned(),
        1 => "1 conflict remains".to_owned(),
        n => format!("{n} conflicts remain"),
    };
    format!(
        "Mergiraf compared with your draft. {count}. Editing the suggestion replaces your draft only."
    )
}
pub(crate) const MEMORY_MATCH: &str = "Git rerere found a recorded resolution matching this file. Review the diff before staging or restore the conflict markers in the editor.";
pub(crate) const MEMORY_AVAILABLE: &str = "Git rerere found a resolution for a similar conflict. Review it in the editor or keep the original working file.";
pub(crate) const MEMORY_REVIEW: &str = "Preview recorded resolution";
pub(crate) const MEMORY_REJECT: &str = "Reject suggestion";
pub(crate) const MEMORY_UNAVAILABLE: &str =
    "Could not check recorded resolutions. You can still resolve this file manually.";
pub(crate) const RESOLUTION_HINT: &str = "Result · edit the text, then compare it before saving.";
pub(crate) const RESOLUTION_RESULT: &str = "Resolution result";
pub(crate) const READING_CHANGES: &str = "Reading changes…";
pub(crate) const AMENDED_COMMIT_MESSAGE: &str = "Amended commit message";
pub(crate) const READING_THE_LAST_COMMIT: &str = "Reading the last commit…";
pub(crate) const SESSION_NAME: &str = "Session name";
pub(crate) const SESSION_PRIVACY: &str =
    "Saved locally, including commit drafts in plain text. Restoring never switches branches.";
pub(crate) const SAVE_SESSION: &str = "Save session";
pub(crate) const NO_SAVED_SESSIONS: &str = "No saved sessions.";
pub(crate) const OPTIONAL_SUBFOLDER: &str = "New subfolder name (optional)";
pub(crate) const CHOOSE_FOLDER: &str = "Choose folder…";
pub(crate) const REPOSITORY_URL: &str = "Repository URL";
pub(crate) const USE_REPO_NAME: &str = "Use repo name";
pub(crate) const NEW_SUBFOLDER_NAME: &str = "New subfolder name";
pub(crate) const CANCEL_CLONE: &str = "Cancel clone";
pub(crate) const PREVIEW_PLAN: &str = "Preview plan";
pub(crate) const READING_PUSH_TARGETS: &str = "Reading repositories and push destinations…";
pub(crate) const SELECTION: &str = "Selection";
pub(crate) const BATCH_STOP_HINT: &str =
    "Select repositories. The batch stops on the first failure.";
pub(crate) const ALL: &str = "All";
pub(crate) const NONE: &str = "None";
pub(crate) const UPDATE_INSTALLATION_CHANGED: &str = "The installation folder has changed.";
pub(crate) const UPDATE_RECONFIRM: &str =
    "The release changed. Review the new package and select Update again.";
pub(crate) const UPDATE_WITHDRAWN: &str =
    "This update is no longer available. Gitok will check again later.";
pub(crate) const DOWNLOAD_UPDATE: &str = "Download, verify and restart Gitok";
pub(crate) const DOWNLOADING_UPDATE: &str = "Downloading and verifying…";
pub(crate) const INSTALLING_UPDATE: &str = "Installing update and restarting Gitok…";
pub(crate) const UPDATE_BUSY: &str =
    "Finish active work, close dialogs and save or clear commit drafts before updating.";
pub(crate) const UPDATE_CONFIRM: &str = "Gitok will download the package from GitHub, verify it and restart. Save your work before continuing.";
pub(crate) const UPDATE_AVAILABLE: &str = "Update available";
pub(crate) const WORKSPACE_NAME: &str = "Workspace name";
pub(crate) const SAVE_AND_OPEN: &str = "Save and open";
pub(crate) const NEW_WINDOW: &str = "New Window";
pub(crate) const OPEN: &str = "Open";
pub(crate) const AGENT_TASK: &str = "Agent task…";

pub(crate) fn open_in(program: &str) -> String {
    format!("Open in {program}")
}

pub(crate) fn version_tag(version: impl std::fmt::Display) -> String {
    format!("v{version}")
}

pub(crate) fn update_label(tag: &str) -> String {
    format!("{UPDATE_AVAILABLE}: {tag}")
}

#[test]
fn update_and_program_labels_preserve_identifiers() {
    let tag = version_tag("1.2345.6");
    assert_eq!(update_label(&tag), "Update available: v1.2345.6");
    assert_eq!(open_in("東京 Editor 1234"), "Open in 東京 Editor 1234");
}
