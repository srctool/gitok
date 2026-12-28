//! Penanda terikat pada repo, path dan pasangan revisi, terpisah dari staging.
use super::*;
use crate::settings::{Review, ReviewState};

impl Gitok {
    fn review_key(&self, source: &Source, change: &Change) -> Option<Review> {
        let repo = self.navigation.repo()?;
        if change.is_submodule || matches!(source, Source::Area(Area::Conflicts)) {
            return None;
        }
        let (kind, base, target) = match source {
            Source::Compare(pair) => (
                "compare",
                pair.before().oid.clone(),
                pair.after().oid.clone(),
            ),
            Source::Commit(commit) => (
                "commit",
                commit.parents.first().cloned().unwrap_or_default(),
                commit.oid.clone(),
            ),
            Source::Area(area) => {
                let head = self
                    .selected_repo()?
                    .status()?
                    .branch
                    .oid
                    .clone()
                    .unwrap_or_default();
                (
                    if *area == Area::Staged {
                        "staged"
                    } else {
                        "changes"
                    },
                    head,
                    String::new(),
                )
            }
        };
        Some(Review {
            repo: repo.clone(),
            path: change.path.clone(),
            source: kind.into(),
            base,
            target,
            stamp: change.snapshot.review_stamp(),
            line: 1,
            original: false,
        })
    }

    pub(in crate::app) fn review_label(
        &self,
        source: &Source,
        change: &Change,
    ) -> Option<&'static str> {
        let key = self.review_key(source, change)?;
        match self.settings.review(&key) {
            ReviewState::Reviewed(_) => Some("Reviewed"),
            ReviewState::Changed => Some("Changed since review"),
            ReviewState::DifferentScope => Some("Review scope changed"),
            ReviewState::New => None,
        }
    }

    pub(super) fn review_line(&self, source: &Source, change: &Change) -> Option<DiffLinePosition> {
        let key = self.review_key(source, change)?;
        let ReviewState::Reviewed(mark) = self.settings.review(&key) else {
            return None;
        };
        let side = if mark.original {
            DiffSide::Original
        } else {
            DiffSide::Modified
        };
        Some(DiffLinePosition::new(
            change.path.to_str()?.to_owned(),
            side,
            mark.line,
        ))
    }

    pub(in crate::app) fn toggle_review(&mut self, cx: &mut Context<Self>) {
        let Some(file) = self.navigation.tab().file.as_ref() else {
            return;
        };
        if file.display != DiffOptions::default()
            || file.restoring_patch
            || file.note.is_some()
            || file.shown.is_none()
        {
            return;
        }
        let Some(mut key) = self.review_key(&file.source, &file.change) else {
            return;
        };
        let view = file.view.read(cx);
        if let Some(top) = view
            .top_visible_line(DiffSide::Modified)
            .or_else(|| view.top_visible_line(DiffSide::Original))
        {
            key.line = top.line();
            key.original = top.side() == DiffSide::Original;
        }
        if let Err(error) = self.settings.toggle_review(key) {
            self.notice = Some(error.into());
        }
        cx.notify();
    }

    fn open_review_line(&mut self, cx: &mut Context<Self>) {
        let Some(program) = self.chosen_program(crate::platform::programs::Kind::Editor) else {
            self.notice = Some(
                "No supported editor was found. Check Settings."
                    .to_string()
                    .into(),
            );
            cx.notify();
            return;
        };
        let Some(repo) = self.navigation.repo().cloned() else {
            return;
        };
        let Some(file) = self.navigation.tab().file.as_ref() else {
            return;
        };
        let state = file.view.read(cx);
        let Some(document) = state.files().first() else {
            return;
        };
        let top = state.top_visible_line(DiffSide::Modified);
        let candidate = document
            .source_lines()
            .find(|(pos, _)| {
                pos.side() == DiffSide::Modified && top.as_ref().is_none_or(|p| p == pos)
            })
            .map(|(position, line)| (position, line.clone()));
        let Some((position, text)) = candidate else {
            self.notice = Some(
                "No modified line is visible in the working tree."
                    .to_string()
                    .into(),
            );
            cx.notify();
            return;
        };
        let path = file.change.path.clone();
        let opening = cx.background_spawn(async move {
            let line = gitok_core::reviewed_line(&repo, &path, position.line(), &text)
                .ok_or("The reviewed line is missing or ambiguous in the working tree.")?;
            program.open_line(&repo.join(path), line)
        });
        self.report_opening(opening, cx);
    }

    pub(super) fn review_controls(
        &self,
        file: &OpenedFile,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement> {
        let key = self.review_key(&file.source, &file.change)?;
        if file.note.is_some() || file.shown.is_none() || file.display != DiffOptions::default() {
            return None;
        }
        let label = match self.settings.review(&key) {
            ReviewState::Reviewed(_) => "Unmark Reviewed",
            _ => "Mark as Reviewed",
        };
        Some(
            h_flex()
                .gap_1()
                .child(
                    components::button("mark-review", label, true, cx)
                        .on_click(cx.listener(|app, _, _, cx| app.toggle_review(cx))),
                )
                .when(
                    file.full_screen && !file.view.read(cx).files().is_empty(),
                    |bar| {
                        bar.child(
                            components::button("review-editor", "Open in Editor", true, cx)
                                .on_click(cx.listener(|app, _, _, cx| app.open_review_line(cx))),
                        )
                    },
                ),
        )
    }
}
