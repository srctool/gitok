//! Membuang perubahan yang belum di-stage, setelah disetujui.

use crate::i18n::review as review_text;
use gitok_core::{Area, Change, ChangeKind, Hunk};
use gpui_kit::{Context, Window};

use super::{Gitok, dialog::Question, queue::Action};
use crate::platform::trash;

impl Gitok {
    /// Buang perubahan satu file.
    pub(super) fn discard_file(
        &mut self,
        change: &Change,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(repo) = self.navigation.repo().cloned() else {
            return;
        };
        let action = Action::Discard(vec![change.clone()]);
        // File yang dihapus tidak punya isi yang bisa hilang.
        if change.kind == ChangeKind::Deleted {
            self.act(repo, action, window, cx);
            return;
        }
        let question = question(std::slice::from_ref(change), self.staged());
        self.confirm(question, repo, action, window, cx);
    }

    /// Buang semua yang belum di-stage di repo ini, seperti yang terlihat saat
    /// tombolnya ditekan.
    pub(super) fn discard_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let changes = self
            .selected_repo()
            .and_then(|repo| repo.status())
            .map(|status| discardable(&status.unstaged))
            .unwrap_or_default();
        let (Some(repo), false) = (self.navigation.repo().cloned(), changes.is_empty()) else {
            return;
        };
        let question = question(&changes, self.staged());
        self.confirm(question, repo, Action::Discard(changes), window, cx);
    }

    pub(super) fn discard_part(
        &mut self,
        change: &Change,
        hunk: Hunk,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(repo) = self.navigation.repo().cloned() else {
            return;
        };
        let count = |sign| {
            let lines = hunk.text.lines().filter(|line| line.starts_with(sign));
            lines.count()
        };
        let lines = part_size(count('+'), count('-'));
        let question = Question {
            title: review_text::CONFIRM_DISCARD_PART.into(),
            description: format!(
                "This part of {} ({lines}) will be undone and cannot be brought back.",
                change.path.display()
            ),
            button: review_text::DISCARD,
        };
        let action = Action::DiscardHunk(change.clone(), hunk);
        self.confirm(question, repo, action, window, cx);
    }

    fn staged(&self) -> &[Change] {
        self.selected_repo()
            .and_then(|repo| repo.status())
            .map_or(&[], |status| status.changes(Area::Staged))
    }
}

pub(super) fn discardable(changes: &[Change]) -> Vec<Change> {
    let found = changes.iter().filter(|change| change.can_discard());
    found.cloned().collect()
}

/// Misalnya "2 lines added, 1 removed".
fn part_size(added: usize, removed: usize) -> String {
    let lines = |count: usize| match count {
        1 => "1 line".to_owned(),
        _ => format!("{count} lines"),
    };
    match (added, removed) {
        (0, _) => format!("{} removed", lines(removed)),
        (_, 0) => format!("{} added", lines(added)),
        _ => format!("{} added, {removed} removed", lines(added)),
    }
}

/// Jelaskan persis apa yang hilang dan apa yang masih bisa diambil lagi.
fn question(changes: &[Change], staged: &[Change]) -> Question {
    let files = |count: usize| match count {
        1 => "1 file".to_owned(),
        _ => format!("{count} files"),
    };
    if let [change] = changes {
        let path = change.path.display();
        if change.is_created() {
            return Question {
                title: format!("Move this file to the {}?", trash::NAME),
                description: format!(
                    "{path} is new, so Git has no earlier version of it. You can still get it \
                     back from the {}.",
                    trash::NAME
                ),
                button: trash::MOVE,
            };
        }
        let version = if staged.iter().any(|other| other.path == change.path) {
            "the staged version"
        } else {
            "the last commit"
        };
        return Question {
            title: review_text::CONFIRM_DISCARD_FILE.into(),
            description: format!(
                "{path} goes back to {version}. What you changed since then cannot be brought \
                 back."
            ),
            button: review_text::DISCARD,
        };
    }
    let created = changes.iter().filter(|change| change.is_created()).count();
    let existing = changes.len() - created;
    let mut parts = Vec::new();
    if existing > 0 {
        parts.push(format!(
            "{} back to the staged version, or to the last commit if nothing is staged. What you \
             changed since then cannot be brought back.",
            match existing {
                1 => "1 file goes".to_owned(),
                _ => format!("{existing} files go"),
            }
        ));
    }
    if created > 0 {
        parts.push(format!(
            "{} to the {}.",
            match created {
                1 => "1 new file moves".to_owned(),
                _ => format!("{created} new files move"),
            },
            trash::NAME
        ));
    }
    if !staged.is_empty() {
        parts.push(review_text::STAGED_KEPT.into());
    }
    Question {
        title: format!("Discard changes to {}?", files(changes.len())),
        description: parts.join(" "),
        button: crate::i18n::navigation::DISCARD_ALL,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(path: &str, kind: ChangeKind) -> Change {
        Change {
            path: path.into(),
            kind,
            original: None,
            is_submodule: false,
            snapshot: Default::default(),
        }
    }

    #[test]
    fn the_size_of_a_part_is_readable() {
        assert_eq!(part_size(1, 0), "1 line added");
        assert_eq!(part_size(0, 2), "2 lines removed");
        assert_eq!(part_size(2, 1), "2 lines added, 1 removed");
    }

    #[test]
    fn the_question_says_what_cannot_be_brought_back() {
        let edited = change("a.txt", ChangeKind::Modified);
        let created = change("b.txt", ChangeKind::Untracked);
        let ask = |changes: &[Change], staged: &[Change]| question(changes, staged).description;

        let text = ask(std::slice::from_ref(&edited), &[]);
        assert!(text.contains("the last commit") && text.contains("cannot be brought back"));
        let text = ask(std::slice::from_ref(&edited), std::slice::from_ref(&edited));
        assert!(text.contains("the staged version"), "{text}");
        let text = ask(std::slice::from_ref(&created), &[]);
        assert!(
            text.contains(&format!("from the {}", trash::NAME)) && !text.contains("cannot"),
            "{text}"
        );
        let text = ask(&[created.clone(), created.clone()], &[]);
        assert_eq!(text, format!("2 new files move to the {}.", trash::NAME));
        let text = ask(&[edited.clone(), created], &[edited]);
        assert!(text.contains("1 file goes back"), "{text}");
        let moves = format!("1 new file moves to the {}.", trash::NAME);
        assert!(text.contains(&moves), "{text}");
        assert!(text.ends_with("What you staged is kept."), "{text}");
    }
}
