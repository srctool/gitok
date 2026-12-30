pub const TITLE: &str = "Create or apply a patch";
pub const PROGRESS: &str = "Applying patch…";
pub const DONE: &str = "Patch applied to the working tree. Review the unstaged changes.";
pub const EXPORT: &str = "Preview export";
pub const SAVE: &str = "Save patch…";
pub const SAVED: &str = "Patch saved.";
pub const IMPORT: &str = "Open patch…";
pub const APPLY: &str = "Apply to working tree";
pub const CLEAN: &str = "Git found no conflicts. Applying changes files in this working tree and leaves the index untouched.";
pub const BLOCKED: &str = "Git could not apply this patch. No files were changed.";
pub const MOVED: &str = "The active repository changed. Reopen the patch there.";
pub const EMPTY: &str = "No files in this group. You can still open a patch.";
pub const STAGED: &str = "Staged";
pub const UNSTAGED: &str = "Unstaged";
pub const INCLUDE: &str = "Include";
pub const INCLUDED: &str = "Included";
pub const SHORT: &str = "Only the beginning is shown. The action uses the entire patch.";
pub fn size(n: usize) -> String {
    format!("Patch · {n} bytes")
}
