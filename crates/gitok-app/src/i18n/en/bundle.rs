pub const TITLE: &str = "Transfer history offline";
pub const HELP: &str = "Choose one local branch or tag. The bundle includes its reachable history, which may contain private files. Review before sharing.";
pub const SAVE: &str = "Save bundle…";
pub const SAVED: &str = "Bundle saved.";
pub const LOAD: &str = "Open bundle…";
pub const IMPORT: &str = "Import selected reference";
pub const CHOOSE: &str = "Select";
pub const SELECTED: &str = "Selected";
pub const VERIFY: &str = "Prerequisites satisfied. Git will unpack the bundle and create only the selected local reference. Your current checkout stays in place.";
pub const BLOCKED: &str = "Bundle verification failed. Import is blocked.";
pub const PROGRESS: &str = "Importing bundle…";
pub const EMPTY: &str = "No local branches or tags to export.";
pub const MOVED: &str = "The repository changed. Open the transfer again.";
pub fn done(bundle: &gitok_core::bundle::Bundle, index: usize) -> String {
    bundle
        .references()
        .get(index)
        .and_then(|r| r.destination())
        .map(|s| format!("Created {s}"))
        .unwrap_or_else(|| "Bundle imported.".into())
}
