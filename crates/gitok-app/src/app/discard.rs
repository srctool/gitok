//! Membuang perubahan yang belum di-stage, setelah disetujui.

use crate::i18n::{discard as discard_text, review as review_text};
use gitok_core::{Area, Change, ChangeKind, Hunk};
use gpui_kit::{Context, Window};

use super::{Gitok, dialog::Question, queue::Action};
use crate::platform::trash;

impl Gitok {
    pub(super) fn confirm_stash(
        &mut self,
        change: &Change,
        hunk: Option<Hunk>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(repo) = self.navigation.repo().cloned() else {
            return;
        };
        if !self
            .selected_repo()
            .and_then(|r| r.status())
            .is_some_and(|s| s.unstaged.contains(change))
        {
            return;
        }
        use crate::i18n::changes as text;
        let question = Question {
            title: text::STASH_SELECTION.into(),
            description: text::stash_summary(
                &change.path,
                hunk.as_ref().map(Hunk::selected_count),
                change.is_created(),
            ),
            button: text::STASH_SELECTION,
        };
        self.confirm(
            question,
            repo,
            Action::StashSelection(change.clone(), hunk),
            window,
            cx,
        );
    }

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
        let question = Question {
            title: review_text::CONFIRM_DISCARD_PART.into(),
            description: discard_text::part(&change.path, count('+'), count('-')),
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

/// Jelaskan persis apa yang hilang dan apa yang masih bisa diambil lagi.
fn question(changes: &[Change], staged: &[Change]) -> Question {
    if let [change] = changes {
        if change.is_created() {
            return Question {
                title: discard_text::move_title(trash::NAME),
                description: discard_text::move_file(&change.path, trash::NAME),
                button: trash::MOVE,
            };
        }
        let has_staged = staged.iter().any(|other| other.path == change.path);
        return Question {
            title: review_text::CONFIRM_DISCARD_FILE.into(),
            description: discard_text::restore_file(&change.path, has_staged),
            button: review_text::DISCARD,
        };
    }
    let created = changes.iter().filter(|change| change.is_created()).count();
    let existing = changes.len() - created;
    Question {
        title: discard_text::title(changes.len()),
        description: discard_text::summary(existing, created, !staged.is_empty(), trash::NAME),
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
