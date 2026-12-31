use std::{fmt::Display, path::Path};

pub(crate) const UNKNOWN_FOLDER: &str = "The settings folder is unknown.";
pub(crate) const AGENT_PATH: &str =
    "Enter the absolute path to the agent executable or leave it empty for PATH.";
pub(crate) const CHOOSE_HOSTING_SOURCE: &str = "Choose a GitHub or GitLab repository.";
pub(crate) const GIT_PATH: &str = "Choose an absolute UTF-8 path to Git.";
pub(crate) const BACKUP_LINK: &str = "The settings backup must not be a symbolic link.";
pub(crate) const WORKSPACE_NAME: &str = "Enter a workspace name on one line.";
pub(crate) const CHOOSE_REPOSITORY: &str = "Choose at least one repository.";
pub(crate) const REOPEN_WORKSPACE: &str =
    "This workspace changed in another window. Open it again before editing.";
pub(crate) const DUPLICATE_WORKSPACE: &str = "A workspace with this name already exists.";
pub(crate) const REOPEN_PROJECTS: &str =
    "This workspace changed in another window. Reopen Projects.";

pub(crate) fn save_choice(error: impl Display) -> String {
    format!("Your choice could not be saved. {error}")
}

pub(crate) fn newer_version(file: &str, version: u64) -> String {
    format!("{file} uses settings version {version}. Open it with a newer Gitok.")
}

pub(crate) fn use_backup(file: &str, backup: &str) -> String {
    format!("{file} could not be read. Using {backup}. Save a preference to restore settings.")
}

pub(crate) fn check_files(file: &str, backup: &str) -> String {
    format!("Check both {file} and {backup}.")
}

pub(crate) fn use_defaults(problem: &str) -> String {
    format!("Your settings could not be read, so the defaults are used. {problem}")
}

pub(crate) fn repair(file: &str) -> String {
    format!("Repair or move {file} before saving. No usable backup was found.")
}

pub(crate) fn read_projects(error: impl Display, path: &Path) -> String {
    format!(
        "Your projects could not be read. {error}\n{}",
        path.display()
    )
}

pub(crate) fn save_projects(error: impl Display) -> String {
    format!("Your projects could not be saved. {error}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovery_keeps_file_roles_and_schema_version() {
        assert_eq!(
            newer_version("settings.json", 1234),
            "settings.json uses settings version 1234. Open it with a newer Gitok."
        );
        assert_eq!(
            use_backup("settings.json", "settings.json.bak"),
            "settings.json could not be read. Using settings.json.bak. Save a preference to restore settings."
        );
        assert!(
            use_defaults(&check_files("primary", "backup"))
                .ends_with("Check both primary and backup.")
        );
    }

    #[test]
    fn project_errors_keep_the_reason_and_unicode_path() {
        assert_eq!(
            read_projects("Access denied", Path::new("東京 1234/projects.json")),
            "Your projects could not be read. Access denied\n東京 1234/projects.json"
        );
        assert_eq!(
            save_projects(UNKNOWN_FOLDER),
            "Your projects could not be saved. The settings folder is unknown."
        );
    }
}
