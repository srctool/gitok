//! Konfirmasi amend dan undo. Pesan di sini terpisah dari draf commit baru.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use gitok_core::Revision;
use gpui_kit::{
    App, AppContext as _, Context, Div, Entity, Focusable as _, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Task,
    WeakEntity, Window,
    component::{
        ActiveTheme as _, WindowExt as _,
        dialog::DialogId,
        h_flex,
        input::{Textarea, TextareaState},
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

use super::{
    Gitok,
    changes::describe,
    queue::{Action, Kind},
    repositories::short_path,
};
use crate::{
    components::{self, ListPlace, ROW, button, hint, primary_button},
    theme,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Edit {
    Amend,
    Undo,
}

impl Edit {
    pub(super) const ALL: [Self; 2] = [Self::Amend, Self::Undo];

    pub(super) fn title(self) -> &'static str {
        match self {
            Self::Amend => "Amend last commit",
            Self::Undo => "Undo last commit",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Amend => "Amend",
            Self::Undo => "Undo last commit",
        }
    }
}

pub(super) struct Review {
    owner: WeakEntity<Gitok>,
    dialog: Option<DialogId>,
    repo: PathBuf,
    branch: String,
    edit: Edit,
    pub(super) revision: Option<Arc<Revision>>,
    pub(super) message: Entity<TextareaState>,
    problem: Option<String>,
    submitted: bool,
    files: ListPlace,
    _load: Task<()>,
}

impl Gitok {
    pub(super) fn reviewing(&self, repo: &Path, oid: &str) -> bool {
        self.navigation
            .repo()
            .is_some_and(|selected| selected == repo)
            && self
                .navigation
                .tab()
                .commit
                .as_ref()
                .is_some_and(|opened| opened.stash.is_none() && opened.commit.oid == oid)
    }

    pub(super) fn revision_buttons(&self, oid: &str, cx: &Context<Self>) -> Option<Div> {
        let repo = self.selected_repo()?;
        if repo.status()?.branch.oid.as_deref() != Some(oid) {
            return None;
        }
        let blocked = self.refusal(&repo.path, Kind::Rewrite);
        Some(h_flex().gap_1().children(Edit::ALL.map(|edit| {
            let oid = oid.to_owned();
            let item = button(edit.title(), edit.label(), blocked.is_none(), cx).when(
                blocked.is_none(),
                |item| {
                    item.on_click(cx.listener(move |this, _, window, cx| {
                        if this
                            .navigation
                            .repo()
                            .is_some_and(|repo| this.reviewing(repo, &oid))
                        {
                            this.review(edit, window, cx);
                        }
                    }))
                },
            );
            hint(item, blocked.unwrap_or(edit.title()))
        })))
    }

    pub(super) fn review(&mut self, edit: Edit, window: &mut Window, cx: &mut Context<Self>) {
        self.review_commit(edit, false, window, cx);
    }

    pub(super) fn review_local_undo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.review_commit(Edit::Undo, true, window, cx);
    }

    fn review_commit(
        &mut self,
        edit: Edit,
        local_only: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(selected) = self.selected_repo() else {
            return;
        };
        let repo = selected.path.clone();
        let Some(status) = selected.status() else {
            return;
        };
        if self.is_covered()
            || self.refusal(&repo, Kind::Rewrite).is_some()
            || self.review.as_ref().and_then(WeakEntity::upgrade).is_some()
        {
            return;
        }
        let branch = status.branch.clone();
        let label = branch.label();
        let owner = cx.entity();
        let view = cx.new(|cx: &mut Context<Review>| {
            cx.observe(&owner, |_, _, cx| cx.notify()).detach();
            let message = cx.new(|cx| TextareaState::new(window, cx).auto_grow(2, 5));
            cx.observe(&message, |_, _, cx| cx.notify()).detach();
            let path = repo.clone();
            let load = cx.spawn_in(window, async move |view, cx| {
                let result = cx
                    .background_spawn(async move { Revision::read(&path, &branch) })
                    .await;
                let _ = view.update_in(cx, |view, window, cx| {
                    match result {
                        Ok(revision) if local_only && revision.published() => {
                            view.problem = Some(
                                "This commit is already published. Activity cannot undo it.".into(),
                            );
                        }
                        Ok(revision) => {
                            if edit == Edit::Amend {
                                view.message.update(cx, |input, cx| {
                                    input.set_value(revision.message().to_owned(), window, cx)
                                });
                                window.focus(&view.message.focus_handle(cx), cx);
                            }
                            view.revision = Some(Arc::new(revision));
                        }
                        Err(error) => view.problem = Some(error.to_string()),
                    }
                    cx.notify();
                });
            });
            Review {
                owner: owner.downgrade(),
                repo,
                branch: label,
                edit,
                message,
                revision: None,
                dialog: None,
                submitted: false,
                problem: None,
                files: ListPlace::default(),
                _load: load,
            }
        });
        self.review = Some(view.downgrade());
        let content = view.clone();
        let id = window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .width(px(560.))
                .centered()
                .overlay_closable(false)
                .title(edit.title())
                .child(content.clone())
        });
        view.update(cx, |view, _| view.dialog = Some(id));
    }

    /// Jika hook menolak pesan, biarkan koreksinya tetap di editor.
    pub(super) fn finish_review(
        &mut self,
        action: &Action,
        error: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let revision = match action {
            Action::Amend(revision, _) | Action::UndoCommit(revision) => revision,
            _ => return,
        };
        if let Some(view) = self.review.as_ref().and_then(WeakEntity::upgrade) {
            view.update(cx, |view, cx| {
                if !view
                    .revision
                    .as_ref()
                    .is_some_and(|shown| Arc::ptr_eq(shown, revision))
                {
                    return;
                }
                if error.is_some() {
                    view.problem = error;
                    view.submitted = false;
                    cx.notify();
                } else {
                    view.close(window, cx);
                }
            });
        }
    }
}

impl Review {
    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.dialog.take() {
            window.close_dialog_by_id(id, cx);
        }
    }

    fn blocked(&self, revision: &Revision, cx: &App) -> Option<&'static str> {
        if self.submitted {
            return Some("Updating the last commit…");
        }
        if self.edit == Edit::Undo && !revision.can_undo() {
            return Some("Switch to a branch before undoing an initial commit.");
        }
        if self.edit == Edit::Amend && self.message.read(cx).value().trim().is_empty() {
            return Some("Write a commit message first.");
        }
        self.owner
            .read_with(cx, |app, _| {
                let selected = app.selected_repo().filter(|repo| repo.path == self.repo);
                let current = selected
                    .and_then(|repo| repo.status())
                    .and_then(|status| status.branch.oid.as_deref());
                if current != Some(revision.oid()) || app.is_covered() {
                    return Some("The selection changed. Open the last commit again.");
                }
                app.refusal(&self.repo, Kind::Rewrite)
            })
            .unwrap_or(Some("Repository unavailable"))
    }

    pub(super) fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(revision) = self.revision.clone() else {
            return;
        };
        if self.dialog.is_none() || self.blocked(&revision, cx).is_some() {
            return;
        }
        let action = match self.edit {
            Edit::Amend => Action::Amend(revision, self.message.read(cx).value().to_string()),
            Edit::Undo => Action::UndoCommit(revision),
        };
        let _ = self
            .owner
            .update(cx, |app, cx| app.act(self.repo.clone(), action, window, cx));
        self.problem = None;
        self.submitted = true;
        cx.notify();
    }

    fn explanation(&self, revision: &Revision) -> String {
        if self.edit == Edit::Amend {
            return "Replace this commit with the message below and all staged changes. Unstaged edits stay out.".into();
        }
        let target = match revision.parents() {
            [] => "This branch will have no commits.".to_owned(),
            [parent] => format!("Move back to {}.", &parent[..7]),
            [parent, ..] => format!(
                "Undo this merge back to its first parent {}. A new commit will not recreate the merge.",
                &parent[..7]
            ),
        };
        format!(
            "{target} Keep the index and working files intact. The combined changes below will be staged. Unstaged edits stay unstaged."
        )
    }

    fn files(&self, revision: Arc<Revision>, cx: &App) -> Div {
        let staged = if self.edit == Edit::Amend {
            revision.staged().len()
        } else {
            0
        };
        let total = revision.changes().len();
        let label = match self.edit {
            Edit::Amend => "Amended commit",
            Edit::Undo => "Staged after undo",
        };
        let offset = if staged == 0 { 0 } else { staged + 1 };
        let count = offset + 1 + total;
        let list = components::list(
            "revision-files",
            count,
            &self.files.scroll,
            move |ix, cx| {
                let line = h_flex().h(px(ROW)).text_size(theme::MEDIUM);
                if ix == offset {
                    return line.child(format!("{label} · {total}")).into_any_element();
                }
                if ix == 0 {
                    return line
                        .child(format!("Staged edits to include · {staged}"))
                        .into_any_element();
                }
                let file = if ix < offset {
                    &revision.staged()[ix - 1]
                } else {
                    &revision.changes()[ix - offset - 1]
                };
                let text = describe(file);
                let item = div()
                    .id(("revision-path", ix))
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(cx.theme().muted_foreground)
                    .child(text.clone());
                line.child(hint(item, text)).into_any_element()
            },
        );
        div()
            .h(px(ROW * count.min(5) as f32))
            .border_1()
            .border_color(cx.theme().border)
            .rounded_md()
            .child(list)
    }
}

impl Render for Review {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = v_flex().gap_2().text_sm();
        let mut enabled = false;
        if let Some(revision) = &self.revision {
            let blocked = self.blocked(revision, cx);
            enabled = blocked.is_none();
            let subject = revision.message().lines().next().unwrap_or_default();
            let title = format!("{} · {} · {subject}", &revision.oid()[..7], self.branch);
            let path = short_path(&self.repo);
            let remote = if revision.published() {
                "Published commit. A remote branch contains it. Rewriting local history can disrupt collaborators. The remote will stay unchanged."
            } else {
                "Remote branches are checked locally. Fetch first if their status may be out of date."
            };
            body = body
                .child(hint(
                    div().id("revision-title").truncate().child(title.clone()),
                    title,
                ))
                .child(hint(
                    div()
                        .id("revision-repo")
                        .truncate()
                        .text_size(theme::SMALL)
                        .text_color(cx.theme().muted_foreground)
                        .child(path.clone()),
                    path,
                ))
                .child(self.explanation(revision))
                .when(self.edit == Edit::Amend, |body| {
                    body.child(
                        Textarea::new(&self.message)
                            .aria_label("Amended commit message")
                            .text_sm()
                            .disabled(self.submitted),
                    )
                })
                .child(self.files(revision.clone(), cx))
                .child(
                    div()
                        .text_size(theme::MEDIUM)
                        .text_color(if revision.published() {
                            cx.theme().warning
                        } else {
                            cx.theme().muted_foreground
                        })
                        .child(remote),
                )
                .children(blocked.map(|reason| div().text_size(theme::MEDIUM).child(reason)));
        } else if self.problem.is_none() {
            body = body.child("Reading the last commit…");
        }
        body.children(self.problem.as_ref().map(|error| {
            div()
                .id("review-error")
                .max_h(px(72.))
                .overflow_y_scroll()
                .text_color(cx.theme().danger)
                .child(error.clone())
        }))
        .child(
            h_flex()
                .gap_2()
                .justify_end()
                .child(
                    button(
                        "cancel-review",
                        if self.submitted { "Close" } else { "Cancel" },
                        true,
                        cx,
                    )
                    .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
                )
                .child(
                    primary_button("submit-review", self.edit.label(), enabled, cx).when(
                        enabled,
                        |item| {
                            item.on_click(
                                cx.listener(|this, _, window, cx| this.submit(window, cx)),
                            )
                        },
                    ),
                ),
        )
    }
}
