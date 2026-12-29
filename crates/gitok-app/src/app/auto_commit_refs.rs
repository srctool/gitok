//! Keep the explicit reference decisions from the draft when regenerating it.
use regex::Regex;
use std::{borrow::Cow, sync::LazyLock};

static CLOSE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:close[sd]?|fix(?:es|ed)?|resolve[sd]?):?\s+(?:[\w.-]+/[\w.-]+)?#\d+")
        .unwrap()
});

fn reference(line: &str) -> bool {
    let Some((key, value)) = line.split_once(':') else {
        return false;
    };
    !value.trim().is_empty()
        && ["Refs", "Fixes", "Closes", "Resolves"]
            .iter()
            .any(|known| key.eq_ignore_ascii_case(known))
}

pub(super) fn regenerate<'a>(original: &str, generated: &'a str) -> Option<Cow<'a, str>> {
    let Some((_, footer)) = original.trim_end().rsplit_once("\n\n") else {
        return Some(Cow::Borrowed(generated));
    };
    if !footer.lines().any(reference) {
        return Some(Cow::Borrowed(generated));
    }
    // A generated closing instruction outside the trailer block needs manual review.
    let (base, extra) = match generated.trim_end().rsplit_once("\n\n") {
        Some((base, last)) if last.lines().any(reference) => (base, last),
        _ => (generated.trim_end(), ""),
    };
    if base.is_empty() || CLOSE.is_match(base) {
        return None;
    }
    let mut lines = footer.lines().collect::<Vec<_>>();
    for line in extra.lines().filter(|line| !reference(line)) {
        if CLOSE.is_match(line) {
            return None;
        }
        if !lines.contains(&line) {
            lines.push(line)
        }
    }
    Some(Cow::Owned(format!("{base}\n\n{}", lines.join("\n"))))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repeated_generation_keeps_decisions_and_other_trailers_once() {
        let draft =
            "feat: draft\n\nBREAKING CHANGE: old API\nRefs: #12, other/repo#1, PROJ-1\nFixes: #3";
        let generated = "fix: refresh\n\nBody\n\nFixes: #12\nRefs: #3\nSigned-off-by: Test";
        let expected = "fix: refresh\n\nBody\n\nBREAKING CHANGE: old API\nRefs: #12, other/repo#1, PROJ-1\nFixes: #3\nSigned-off-by: Test";
        assert_eq!(regenerate(draft, generated).unwrap(), expected);
        assert_eq!(regenerate(expected, generated).unwrap(), expected);
    }
    #[test]
    fn refuses_to_promote_references_in_generated_prose() {
        for text in [
            "Fixes #2",
            "docs: update\n\nCLOSES other/repo#2",
            "fix: handle issue\n\nResolved: #2",
        ] {
            assert!(regenerate("old\n\nRefs: #2", text).is_none());
        }
        assert_eq!(regenerate("draft", "fix: replace").unwrap(), "fix: replace");
    }
}
