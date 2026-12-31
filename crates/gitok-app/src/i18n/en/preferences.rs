pub(crate) const INVALID_PATH: &str = "Choose a path with valid Unicode.";
pub(crate) const GIT_BUSY: &str = "Wait for Git to finish and try again.";
pub(crate) const CHOOSE_GIT_PROGRAM: &str = "Choose the git program";
pub(crate) const CLOSE: &str = "Close";
pub(crate) const BACK_TO_THE_REPOSITORY: &str = "Back to the repository";
pub(crate) const GIT: &str = "Git";
pub(crate) const GENERAL: &str = "General";
pub(crate) const APPEARANCE: &str = "Appearance";
pub(crate) const OPEN_REPOSITORIES_IN: &str = "Open repositories in";
pub(crate) const AGENT_SECTION: &str = "Auto Commit and code review";
pub(crate) const MESSAGE_PREFERENCES: &str = "Commit message preferences…";
pub(crate) const NO_AI: &str = "No AI";
pub(crate) const NOT_INSTALLED: &str = "Not found on this computer";
pub(crate) const LOCAL_ONLY: &str = "Gitok lists the files that changed. Nothing is sent anywhere, and no other \
                     program is started.";
pub(crate) const NO_EXECUTABLE: &str = "No executable found on PATH.";
pub(crate) const CHOOSE_PROGRAM: &str = "Choose program…";
pub(crate) const AGENT: &str = "Agent";
pub(crate) const AGENT_HELP: &str = "Writes commit messages and reviews changes on request.";
pub(crate) const LAST_PROJECT: &str = "Last project";
pub(crate) const PROJECT_LIST: &str = "Project list";
pub(crate) const START_LAST_DESCRIPTION: &str =
    "Gitok restores your open repositories or the last workspace you used.";
pub(crate) const START_LIST_DESCRIPTION: &str =
    "Gitok shows your workspaces, favorites and recent projects.";
pub(crate) const START_WITH: &str = "Start with";
pub(crate) const START_HELP: &str = "What you see when Gitok starts.";
pub(crate) const TERMINAL: &str = "Terminal";
pub(crate) const TERMINAL_HELP: &str = "For commands that Gitok does not have.";
pub(crate) const EDITOR: &str = "Editor";
pub(crate) const EDITOR_HELP: &str = "For changing the files.";
pub(crate) const NO_PROGRAM: &str =
    "None of the programs that Gitok knows was found on this computer.";
pub(crate) const CHOOSE_DIFF_PROGRAM: &str = "Choose a diff executable";
pub(crate) const OFF: &str = "Off";
pub(crate) const CHOOSE_EXECUTABLE: &str = "Choose executable…";
pub(crate) const DIFF_ENABLED: &str =
    "Use External Diff in Full Screen to open temporary copies, before then after.";
pub(crate) const DIFF_DISABLED: &str =
    "Select a tool to compare temporary copies from Full Screen.";
pub(crate) const EXTERNAL_DIFF_TOOL: &str = "External Diff Tool";
pub(crate) const DIFF_HELP: &str = "Edits in the tool do not change your project.";
pub(crate) const FETCH_DISABLED: &str = "Remotes are only contacted when you ask for it.";
pub(crate) const FETCH_ENABLED: &str = "Gitok contacts the remote of every repository in the open project. Your branches \
                 and files stay as they are. It never asks for a password: a remote that needs one \
                 is skipped.";
pub(crate) const AUTO_FETCH: &str = "Auto Fetch";
pub(crate) const FETCH_HELP: &str = "Checks for new commits while Gitok is open.";
pub(crate) const SYSTEM: &str = "System";
pub(crate) const LIGHT: &str = "Light";
pub(crate) const DARK: &str = "Dark";
pub(crate) const PAPER: &str = "Paper";
pub(crate) const MIDNIGHT: &str = "Midnight";
pub(crate) const REPOSITORY_TOOLS: &str =
    "Manage integrations for this repository. Tools are off by default.";
pub(crate) const THEME: &str = "Theme";
pub(crate) const THEME_HELP: &str = "Choose the colors for Gitok.";
pub(crate) const SYSTEM_THEME_HELP: &str = "System follows changes to your computer’s appearance.";
pub(crate) const SMALL: &str = "Small";
pub(crate) const DEFAULT: &str = "Default";
pub(crate) const LARGE: &str = "Large";
pub(crate) const FONT_SIZE: &str = "Font size";
pub(crate) const FONT_HELP: &str = "Adjust the text throughout Gitok.";
pub(crate) const FONT_EFFECT: &str = "The new size also applies to code in diffs.";
pub(crate) const CHOOSE: &str = "Choose…";
pub(crate) const CHECKING_GIT: &str = "Checking the selected program…";
pub(crate) const WAIT_FOR_GIT: &str = "Wait for Git to finish before changing the program.";
pub(crate) const NO_GIT_SELECTED: &str = "Choose Git or check PATH again.";
pub(crate) const GIT_PROGRAM: &str = "Git program";
pub(crate) const GIT_HELP: &str =
    "Choose a trusted Git executable for all repositories. Gitok runs it with --version.";
pub(crate) const FOLLOW_GIT: &str = "Follow git";
pub(crate) const MERGE: &str = "Merge";
pub(crate) const REBASE: &str = "Rebase";
pub(crate) const FAST_FORWARD_ONLY: &str = "Fast-forward only";
pub(crate) const PULL_DEFAULT: &str =
    "Follow Git settings. If no strategy is configured, use merge.";
pub(crate) const PULL_MERGE: &str = "Fast-forward when possible and merge when histories diverge.";
pub(crate) const PULL_REBASE: &str = "Your local commits are placed on top of the new ones.";
pub(crate) const PULL_FF_ONLY: &str = "Stops when both sides have new commits.";
pub(crate) const WHEN_PULLING: &str = "When pulling";
pub(crate) const PULL_HELP: &str = "How Pull and Sync integrate commits from the remote.";
pub(crate) const FOLLOW_SYSTEM: &str = "Follow system";
pub(crate) const REDUCED: &str = "Reduced";
pub(crate) const MOTION_REDUCED: &str = "Every change shows at once. Spinners stand still; the text next to them still says \
             what is running.";
pub(crate) const MOTION_SYSTEM: &str =
    "Your system asks for less motion, so every change shows at once.";
pub(crate) const MOTION_ANIMATED: &str =
    "Changes fade in briefly. Gitok uses less motion when your system asks for it.";
pub(crate) const MOTION: &str = "Motion";
pub(crate) const MOTION_HELP: &str = "How changes appear on the screen.";

pub(crate) fn choose_agent_program(name: &str) -> String {
    format!("Choose the {name} program")
}

pub(crate) fn agent_disclosure(name: &str) -> String {
    format!(
        "Auto Commit and code review send file names and diffs to {name} when requested, \
             with the account and model you set up there. {name} only answers with text: it runs in \
             an empty folder, without tools. Large diffs are shortened."
    )
}

pub(crate) fn checking_agent(name: &str) -> String {
    format!("Checking {name}…")
}

pub(crate) fn agent_recovery(name: &str, command: &str, error: &str) -> String {
    format!(
        "Could not use {name}. {error} Install the CLI from its official source and add its folder to PATH. \
             Run `{command} --help` in a terminal, then check again. You can also choose the program directly or select No AI."
    )
}

pub(crate) fn opens_program(name: &str) -> String {
    format!("The button next to the name opens {name}.")
}

pub(crate) fn custom_diff(path: &std::path::Path) -> String {
    format!(
        "{} receives two temporary files, before then after.",
        path.display()
    )
}

pub(crate) fn minutes(value: u64) -> String {
    format!("{value} min")
}

pub(crate) fn fetch_failed(names: &str, reason: &str) -> String {
    format!("Not reached last time: {names}. {reason}")
}

pub(crate) fn agent_executable(name: &str) -> String {
    format!("{name} executable · leave blank to use PATH")
}

pub(crate) fn git_program(version: &str, path: &std::path::Path) -> String {
    format!("{version} · {}", path.display())
}

#[test]
fn git_version_and_path_keep_their_original_digits() {
    assert_eq!(
        git_program("2.1234.0.windows.1", std::path::Path::new("東京 1234/git")),
        "2.1234.0.windows.1 · 東京 1234/git"
    );
}

pub(crate) fn unavailable_agent(name: &str) -> String {
    format!("{name} · {NOT_INSTALLED}")
}
