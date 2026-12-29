use gitok_core::Scope;
use std::{fmt::Display, path::Path};

pub(crate) fn unavailable(agent: &str, error: impl Display) -> String {
    format!("{agent} is unavailable. {error}")
}

pub(crate) fn writer(agent: Option<&str>) -> String {
    match agent {
        None => super::review::LOCAL_MESSAGE.into(),
        Some(name) => format!(
            "{name} receives file names, diff excerpts and your instructions. Its provider may receive them too"
        ),
    }
}

pub(crate) fn compose_detail(coverage: &str, writer: &str) -> String {
    format!("{coverage}. {writer}")
}

pub(crate) fn compose_hint(coverage: &str, writer: &str) -> String {
    let detail = compose_detail(coverage, writer);
    format!(
        "{detail}. It replaces what is in the message box. Nothing is committed until you choose Commit."
    )
}

pub(crate) fn compose_note(coverage: &str, writer: &str) -> String {
    format!("{coverage}  ·  {writer}")
}

pub(crate) fn disabled(reason: &str) -> String {
    format!("Auto Commit is off. {reason}")
}

pub(crate) fn ready(next: &str) -> String {
    format!("The message is ready. {next}")
}

pub(crate) fn assignment(agent: &str, status: &str, branch: &str, tip: &str) -> String {
    format!("{agent} · {status} · {branch} ({tip})")
}

pub(crate) fn file(path: &str) -> String {
    format!("File: {path}")
}

pub(crate) fn rewrite_warning(agent: &str) -> String {
    format!(
        "Send only the text above to {agent} for rewriting. Remove sensitive names and subjects first. The agent may use a network service and will replace this draft."
    )
}

pub(crate) fn send_to(agent: &str) -> String {
    format!("Send to {agent}")
}

pub(crate) fn review_title(repo: &str) -> String {
    format!("Code review · {repo}")
}

pub(crate) fn review_scope(agent: &str, scope: Scope) -> String {
    let scope = match scope {
        Scope::Staged => "staged changes only",
        Scope::Tracked => "tracked changes only, excluding new files and submodules",
    };
    format!("{agent} · {scope}")
}

pub(crate) fn finding(path: &Path, line: usize, removed: bool) -> String {
    let side = if removed { "removed" } else { "added" };
    format!("{}:{line} · {side}", path.display())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_agent_names_keep_the_recipient_and_disclosures_visible_in_text() {
        let name = "Zoë/東京 {agent} ".repeat(30);
        assert_eq!(send_to(&name), format!("Send to {name}"));
        let warning = rewrite_warning(&name);
        assert!(warning.starts_with(&format!(
            "Send only the text above to {name} for rewriting."
        )));
        assert!(warning.contains("Remove sensitive names and subjects first."));
        assert!(
            warning.ends_with("The agent may use a network service and will replace this draft.")
        );
        let hint = compose_hint("Staged", &writer(Some(&name)));
        assert!(hint.contains(&format!(
            "{name} receives file names, diff excerpts and your instructions."
        )));
        assert!(hint.ends_with(
            "It replaces what is in the message box. Nothing is committed until you choose Commit."
        ));
    }

    #[test]
    fn local_composition_does_not_claim_to_send_a_diff() {
        assert_eq!(writer(None), "The message is written without AI");
    }

    #[test]
    fn review_scope_identifies_the_agent_and_excluded_changes() {
        assert_eq!(
            review_scope("Zoë · 東京", Scope::Staged),
            "Zoë · 東京 · staged changes only"
        );
        assert_eq!(
            review_scope("Zoë · 東京", Scope::Tracked),
            "Zoë · 東京 · tracked changes only, excluding new files and submodules"
        );
    }

    #[test]
    fn review_locations_keep_copyable_line_numbers_and_side() {
        let path = Path::new("東京.rs");
        assert_eq!(finding(path, 1234, false), "東京.rs:1234 · added");
        assert_eq!(finding(path, 1234, true), "東京.rs:1234 · removed");
    }
}
