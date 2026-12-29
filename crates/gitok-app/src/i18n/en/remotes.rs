//! Pemanggil menyaring alamat sebelum memasukkannya ke teks.
pub(crate) const ACTIVE_SOURCE: &str = "✓ Issues & PRs";

pub(crate) fn push_address(address: &str) -> String {
    format!("Push → {address}")
}

pub(crate) fn change_title(name: &str) -> String {
    format!("Change the address of {name}?")
}

pub(crate) fn change_description(current: &str, new: &str) -> String {
    format!(
        "Current address\n{current}\n\nNew address\n{new}\n\nBranches will keep tracking this remote. Separate push addresses stay unchanged."
    )
}

pub(crate) fn remove_description(addresses: &str) -> String {
    format!(
        "{addresses}\n\nGit will remove its remote-tracking branches and unset their upstream links. Local branches, files and the server repository stay intact."
    )
}

pub(crate) fn editing(name: &str) -> String {
    format!("Editing {name}")
}

pub(crate) fn github_source(slug: &str) -> String {
    format!("GitHub source for Issues and PRs: {slug}")
}
