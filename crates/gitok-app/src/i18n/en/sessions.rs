use std::{fmt::Display, path::Path};

pub(crate) fn read_error(error: impl Display) -> String {
    format!("Could not read sessions. {error}")
}

pub(crate) fn save_error(error: impl Display) -> String {
    format!("Could not save sessions. {error}")
}

pub(crate) fn unavailable(path: &Path) -> String {
    format!("Unavailable repository · {}", path.display())
}

pub(crate) fn changed_branch(path: &Path, current: &str, saved: &str) -> String {
    format!("{} now uses {current} (saved on {saved}).", path.display())
}

pub(crate) fn kept_draft(path: &Path) -> String {
    format!("Kept the current draft in {}.", path.display())
}

pub(crate) fn recovery_save_error(error: impl Display) -> String {
    format!("Could not save recovery data. {error}")
}

pub(crate) fn recovery_read_error(error: impl Display) -> String {
    format!("Could not read recovery data. {error}")
}

pub(crate) fn interrupted(jobs: &[String], changed: &[String]) -> String {
    let mut text = format!(
        "Gitok closed during {}. Check the current Git status. No operation was replayed.",
        jobs.join(", ")
    );
    if !changed.is_empty() {
        text.push_str(&format!("\nHEAD changed in {}.", changed.join(", ")));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restored_session_distinguishes_saved_and_current_branches() {
        assert_eq!(
            changed_branch(Path::new("café"), "fix/東京", "main"),
            "café now uses fix/東京 (saved on main)."
        );
        let jobs = ["commit · café".to_owned()];
        assert!(!interrupted(&jobs, &[]).contains("HEAD changed"));
        assert!(
            interrupted(&jobs, &["café".into(), "東京".into()])
                .ends_with("\nHEAD changed in café, 東京.")
        );
    }
}
