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
