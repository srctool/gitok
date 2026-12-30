use gitok_core::lfs::{File, Operation};
pub const TITLE: &str = "Manage Git LFS";
pub const PROGRESS: &str = "Running Git LFS…";
pub const PATTERN: &str = "Relative pattern, e.g. *.psd";
pub const TRACK: &str = "Review tracking";
pub const CONFIRM: &str = "Track pattern";
pub const FETCH: &str = "Review fetch";
pub const GET: &str = "Fetch objects";
pub const HELP: &str = "Tracking updates .gitattributes and may refresh matching file timestamps. Review and stage changes separately. Your existing Git LFS filters and hooks are required for normal uploads.";
pub const DOWNLOAD: &str = "Download LFS objects for this commit from the selected remote. This does not replace pointer files or switch branches.";
pub const EMPTY: &str = "No Git LFS files detected.";
pub const MOVED: &str = "The active repository or Git LFS selection changed. Reopen Git LFS.";
pub const SETUP: &str = "Reopen Git Tools to check the installation.";
pub fn file(item: &File) -> String {
    let availability = if item.downloaded {
        "cached"
    } else {
        "not cached"
    };
    let state = if item.checkout { "content" } else { "pointer" };
    format!(
        "{} · {} bytes · {availability} · {state}",
        item.name, item.size
    )
}
pub fn done(operation: &Operation) -> &'static str {
    match operation {
        Operation::Track(_) => "Tracking pattern saved. Review .gitattributes before staging.",
        Operation::Fetch(_) => "Git LFS fetch completed. The checkout is unchanged.",
    }
}
