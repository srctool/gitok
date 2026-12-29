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

pub(crate) fn route(source: &str, destination: &str) -> String {
    format!("{source} → {destination}")
}

pub(crate) fn push_check(state: &str, commit: &str, destination: &str) -> String {
    format!("{state} · {commit:.8} → {destination}")
}

pub(crate) fn push_problem(repo: &str, branch: &str, reason: &str) -> String {
    format!("{repo} · {branch} · {reason}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_labels_preserve_direction_and_shorten_only_the_commit() {
        let destination = "origin/東京-1234";
        assert_eq!(
            route("fix/1234", destination),
            "fix/1234 → origin/東京-1234"
        );
        assert_eq!(
            push_check("Checking", "123456789abc", destination),
            "Checking · 12345678 → origin/東京-1234"
        );
        assert_eq!(
            push_problem("café", "main", "Missing remote"),
            "café · main · Missing remote"
        );
    }
}
