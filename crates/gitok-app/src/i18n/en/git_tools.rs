pub const FTP: &str =
    "git-ftp · Enable git-ftp for this repository. Commit, Push and Sync never deploy files.";
pub const ABSORB: &str =
    "git-absorb 0.9 · Suggest fixup commits for staged changes in this repository.";
pub const SCAN: &str = "Scan for Secrets";
pub const SCAN_SCOPE: &str = "Betterleaks scans the full staged text locally. No online validation. Check skipped files separately.";
pub const LIMITED: &str = "Showing the first 100 findings.";
pub fn scan_summary(files: usize, skipped: usize, findings: usize) -> String {
    format!("Text files scanned {files} · Skipped {skipped} · Potential secrets {findings}")
}
pub fn disabled_scans(count: usize) -> String {
    format!(
        "Repositories skipped {count}. Enable Betterleaks for each repository in Settings → Git Tools."
    )
}
pub fn scanning(done: usize, total: usize) -> String {
    format!("Scanning repositories… {done} of {total}")
}
pub const TITLE: &str = "Git Tools";
pub const MANAGE: &str = "Manage tools";
pub const SCOPE: &str =
    "Open a repository to manage optional integrations. Tools are off by default.";
pub const INVALID: &str = "Review the repository and tool path again.";
pub const ENABLE: &str = "Enable for this repository";
pub const DISABLE: &str = "Disable for this repository";
pub const OFF: &str = "Disabled in this repository";
pub const CHECK: &str = "Check installation";
pub const AGAIN: &str = "Check again";
pub const INSTALL: &str = "Install…";
pub const CONFIRM: &str = "Confirm install";
pub const MANUAL: &str = "Manual installation";
pub const CANCEL: &str = "Cancel";
pub const INSTALL_HELP: &str = "Run this command on this computer? After installation, enable the tool separately for this repository.";
pub const BETTERLEAKS: &str = "Betterleaks 2 · Scan staged text locally and block potential secrets before AI Auto Commit or Code Review. No online validation.";
pub const MERGIRAF: &str = "Mergiraf · Suggest a resolution in the conflict editor on request";
pub const DIFFTASTIC: &str =
    "Difftastic (difft) · Preview structural changes in a full-screen diff";
pub const CLIFF: &str = "git-cliff · Draft changelogs from reviewed commits in Tag & release and Workspace release manager";
pub const SIZER: &str = "git-sizer · Analyze reachable Git objects on request in Repository Health";
pub const ACTIONLINT: &str = "actionlint · Check outgoing GitHub Actions workflows locally";
pub const MISSING: &str = "The program was not found outside this repository.";
pub const UNKNOWN: &str = "Installation has not been checked.";
pub const NONE: &str = "No tools recommended by this repository.";
pub const TEAM: &str = "Recommended by this repository";
pub const ENABLED: &str = "Enabled in this repository";
pub const DIFFERENT: &str =
    "The installed path changed. Disable and enable again to approve the new location.";

pub const LFS: &str = "Git LFS · Review patterns, track files and fetch large objects. Git LFS can record its format version locally. Gitok leaves your hooks and filters in place.";

pub fn fixup_edit(path: &str, start: usize, removed: usize, added: usize) -> String {
    let line = if start == 0 {
        "start of file".to_string()
    } else if removed == 0 {
        format!("after line {start}")
    } else {
        format!("line {start}")
    };
    format!("{path} · {line} · −{removed} +{added}")
}
pub const SUGGEST_FIXUPS: &str = "Suggest Fixups";
pub const AUTO_REVIEW: &str = "Review Autosquash";
pub const PREPARING_FIXUPS: &str = "Matching staged changes to local commits…";
pub const NO_FIXUPS: &str =
    "No staged edits matched a local commit. New, deleted and renamed files stay staged.";
pub const FIXUP_HELP: &str = "Each target gets a separate fixup! commit. Unmatched changes stay staged. Review Autosquash separately after the working tree is clean.";
pub const FIXUP_DISABLED: &str =
    "git-absorb is no longer enabled at this path. Check Settings → Git Tools.";
pub fn create_fixups(count: usize) -> String {
    if count == 1 {
        "Create 1 Fixup".into()
    } else {
        format!("Create {count} Fixups")
    }
}
pub fn created_fixups(count: usize) -> String {
    if count == 1 {
        "Created 1 fixup commit.".into()
    } else {
        format!("Created {count} fixup commits.")
    }
}
pub fn remaining_staged(count: usize) -> String {
    format!("Files remaining in staging · {count}")
}

pub const PROFILES: &str = "Deployment profiles";
pub const STALE_PROFILES: &str = "Repository or profiles changed. Reopen Deployment profiles.";
pub const DUPLICATE_PROFILE: &str = "Choose a unique profile name.";
pub const LOCAL_ONLY: &str =
    "Saved locally for this repository. No credentials or network connection required.";
pub const PROFILE_FIELDS: [&str; 4] = [
    "Profile name",
    "Hostname or IP address",
    "Port (optional)",
    "Remote folder",
];
pub const INVALID_PORT: &str = "Enter a port between 1 and 65535 or leave it blank.";
pub const NEW_PROFILE: &str = "New profile";
pub const SAVE_PROFILE: &str = "Save profile";
pub const REMOVE_PROFILE: &str = "Remove profile";
pub const CONFIRM_REMOVE: &str = "Confirm removal";
pub const FTP_WARNING: &str = "Plain FTP sends credentials and files without encryption.";
pub const ACCEPT_FTP: &str = "Allow unencrypted FTP";
pub const FTP_ACCEPTED: &str = "Unencrypted FTP allowed";

pub const PREVIEW_DEPLOYMENT: &str = "Preview deployment";
pub const FIRST_UPLOAD: &str = "First upload";
pub const UPDATE_DEPLOYMENT: &str = "Update";
pub const DEPLOY_REF: &str = "Commit, branch or tag";
pub const PREVIOUS_DEPLOY: &str = "Last deployed SHA-1 from .git-ftp.log";
pub const PREVIEW_OFFLINE: &str =
    "Local dry run. Only committed files are included. No server connection or transfer.";
pub const RUN_PREVIEW: &str = "Preview files";
pub const LOADING_PREVIEW: &str = "Preparing deployment preview…";
pub const CHANGE_PREVIEW: &str = "Change selection";
pub const DEPLOY_STALE: &str =
    "The repository, tool or profiles changed. Reopen the deployment preview.";
pub const DEPLOY_CURRENT: &str = "This revision is already selected as the last deployment.";
pub fn deploy_commit(id: &str) -> String {
    format!("Commit  {id}")
}
pub fn deploy_base(id: &str) -> String {
    format!("Previous  {id}")
}
pub fn uploads(count: usize) -> String {
    format!("Uploads ({count})")
}
pub fn deletions(count: usize) -> String {
    format!("Deletions ({count})")
}

pub const REVIEW_SEND: &str = "Review deployment";
pub const SEND_FILES: &str = "Confirm deployment";
pub const CANCEL_SEND: &str = "Cancel";
pub const CONFIRM_SEND: &str = "Gitok will check the server revision, apply the reviewed changes and update .git-ftp.log. This can overwrite remote files.";
pub const FIRST_WARNING: &str = "First upload can overwrite existing files, including when the server hides an unreadable log. Check the remote folder first.";
pub const SEND_BUSY: &str = "Checking the server and deploying. Closing the dialog cancels the operation and may leave partial changes.";
pub const MISSING_NETRC: &str = "A .netrc file in your home folder is required.";
pub const SENT: &str = "Deployment confirmed";
pub const NOT_SENT: &str = "Deployment blocked";
pub const UNKNOWN_DEPLOYMENT: &str = "Deployment unconfirmed. Files may have changed. Check the server before preparing a new preview.";
pub fn last_deployment(status: &str, id: &str, time: &str) -> String {
    format!("{status} · {id} · {time}")
}

pub const LOGIN_ONCE: &str = "Use once";
pub const LOGIN_SESSION: &str = "Remember for this session";
pub const LOGIN_NETRC: &str = "Use .netrc";
pub const NETRC_HINT: &str = "Use the matching login from your home .netrc file.";
pub const LOGIN_USERNAME: &str = "Hosting username";
pub const LOGIN_PASSWORD: &str = "Hosting password";
pub const SESSION_HINT: &str = "After a successful deployment, keep this login in memory for this profile until the project closes.";
pub const SESSION_LOGIN: &str = "Using the login remembered for this profile.";
pub const FORGET_LOGIN: &str = "Forget login";
pub const ONCE_HINT: &str = "Use this login for this deployment only.";
