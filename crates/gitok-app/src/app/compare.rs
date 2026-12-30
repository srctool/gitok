//! Pilih kedua ujung perbandingan. Mengubah filter tetap memakai hash
//! semula kecuali pengguna juga mengubah pilihan revisi.
use super::Gitok;
use crate::components::{button, choice, primary_button};
use crate::i18n::controls;
use crate::i18n::review as review_text;
use gitok_core::{ChangeFilter, ChangeKind, CommitDetails, Comparison, GitError};
use gpui_kit::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Task, WeakEntity, Window,
    component::{
        ActiveTheme as _, WindowExt as _,
        dialog::DialogId,
        h_flex,
        input::{Input, InputState},
        v_flex,
    },
    div, px,
};
use std::{path::PathBuf, sync::Arc};

#[derive(Clone, PartialEq)]
pub(super) struct Range {
    pub(super) pair: Arc<Comparison>,
    pub(super) filter: ChangeFilter,
}

impl Range {
    pub(super) fn details(&self, repo: &std::path::Path) -> Result<CommitDetails, GitError> {
        let mut changes = self.pair.changes(repo)?;
        let total = changes.len();
        changes.retain(|file| self.filter.matches(file));
        let count = |kind| changes.iter().filter(|c| c.kind == kind).count();
        let body = crate::i18n::changes::comparison_summary(
            changes.len(),
            total,
            count(ChangeKind::Added),
            count(ChangeKind::Modified),
            count(ChangeKind::Deleted),
            count(ChangeKind::Renamed),
            count(ChangeKind::TypeChanged),
        );
        Ok(CommitDetails { body, changes })
    }
}

pub(super) struct Picker {
    owner: WeakEntity<Gitok>,
    push: Option<gitok_core::PushTarget>,
    repo: PathBuf,
    dialog: Option<DialogId>,
    pub(super) fields: [Entity<InputState>; 4],
    pub(super) kind: Option<ChangeKind>,
    problem: Option<String>,
    task: Option<Task<()>>,
}

impl Gitok {
    pub(super) fn compare_revisions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.compare_with(None, window, cx);
    }

    pub(super) fn compare_with(
        &mut self,
        destination: Option<gitok_core::PushTarget>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if window.has_active_dialog(cx) || self.operations.is_closing() {
            return;
        }
        let Some(repo) = self.navigation.repo().cloned() else {
            return;
        };
        let owner = cx.entity().downgrade();
        let previous = self
            .navigation
            .tab()
            .commit
            .as_ref()
            .and_then(|v| v.comparison.clone());
        let from_push = destination.is_some();
        let (values, kind) = if let Some(target) = &destination {
            let Some(before) = target.push_config.tracking_ref() else {
                return;
            };
            (
                [
                    before.to_owned(),
                    target.commit.clone(),
                    String::new(),
                    String::new(),
                ],
                None,
            )
        } else {
            match previous {
                Some(range) => (
                    [
                        range.pair.before().oid.clone(),
                        range.pair.after().oid.clone(),
                        range.filter.path,
                        range.filter.extension,
                    ],
                    range.filter.kind,
                ),
                None => (
                    ["HEAD^".into(), "HEAD".into(), String::new(), String::new()],
                    None,
                ),
            }
        };
        let picker = cx.new(|cx: &mut Context<Picker>| {
            let fields = values.map(|value| {
                let field = cx.new(|cx| InputState::new(window, cx));
                field.update(cx, |field, cx| field.set_value(value, window, cx));
                field
            });
            Picker {
                push: destination,
                owner,
                repo,
                dialog: None,
                fields,
                kind,
                task: None,
                problem: None,
            }
        });
        self.comparison_dialog = Some(picker.downgrade());
        let content = picker.clone();
        let id = window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .width(px(570.))
                .centered()
                .title(controls::COMPARE_REVISIONS)
                .child(content.clone())
        });
        picker.update(cx, |view, cx| {
            view.dialog = Some(id);
            // Kedua revisi dari pemberitahuan Push sudah ditentukan. Jika ref
            // belum tersedia, dialog tetap terbuka dan menjelaskan penyebabnya.
            if from_push {
                view.submit(window, cx);
            }
        });
    }
}

impl Picker {
    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.task = None;
        if let Some(id) = self.dialog.take() {
            window.close_dialog_by_id(id, cx);
        }
    }

    pub(super) fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_none() || self.task.is_some() {
            return;
        }
        let [before, after, path, extension] = self
            .fields
            .each_ref()
            .map(|f| f.read(cx).value().trim().to_string());
        let filter = ChangeFilter {
            path,
            extension,
            kind: self.kind,
        };
        let push = self
            .push
            .as_ref()
            .filter(|target| {
                target.push_config.tracking_ref() == Some(before.as_str()) && target.commit == after
            })
            .cloned();
        let repo = self.repo.clone();
        self.problem = None;
        self.task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    match push {
                        Some(target) => target.compare_last_fetch(&repo),
                        None => Comparison::read(&repo, &before, &after),
                    }
                })
                .await;
            let _ = this.update_in(cx, |view, window, cx| {
                view.task = None;
                match result {
                    Ok(pair) => {
                        if !view
                            .owner
                            .read_with(cx, |app, _| app.navigation.repo() == Some(&view.repo))
                            .unwrap_or(false)
                        {
                            view.problem = Some(review_text::SELECTED_REPOSITORY_CHANGED.into());
                        } else {
                            view.close(window, cx);
                            let _ = view.owner.update(cx, |app, cx| {
                                app.open_comparison(
                                    Range {
                                        pair: Arc::new(pair),
                                        filter,
                                    },
                                    cx,
                                )
                            });
                        }
                    }
                    Err(e) => view.problem = Some(e.to_string()),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
}

impl Render for Picker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let busy = self.task.is_some();
        let mut body = v_flex()
            .gap_2()
            .text_sm()
            .child(controls::COMPARE_REVISIONS_HELP);
        for (field, label) in self.fields.iter().zip([
            review_text::FROM,
            review_text::TO,
            review_text::PATH_CONTAINS_OPTIONAL,
            review_text::EXTENSION_OPTIONAL,
        ]) {
            body = body
                .child(label)
                .child(Input::new(field).aria_label(label).disabled(busy));
        }
        let mut kinds = h_flex().gap_1().flex_wrap();
        for (label, kind) in [
            (crate::i18n::controls::ALL, None),
            (review_text::ADDED, Some(ChangeKind::Added)),
            (review_text::MODIFIED, Some(ChangeKind::Modified)),
            (review_text::DELETED, Some(ChangeKind::Deleted)),
            (review_text::RENAMED, Some(ChangeKind::Renamed)),
            (review_text::TYPE, Some(ChangeKind::TypeChanged)),
        ] {
            kinds = kinds.child(choice(label, self.kind == kind, cx).on_click(cx.listener(
                move |v, _, _, cx| {
                    if v.task.is_none() {
                        v.kind = kind;
                        cx.notify();
                    }
                },
            )));
        }
        body.child(kinds)
            .children(
                self.problem
                    .clone()
                    .map(|message| div().text_color(cx.theme().danger).child(message)),
            )
            .child(
                h_flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        button("range-diff", crate::i18n::range_diff::TITLE, !busy, cx).on_click(
                            cx.listener(|v, _, w, cx| {
                                if v.task.is_some() {
                                    return;
                                }
                                let tips =
                                    [0, 1].map(|i| v.fields[i].read(cx).value().trim().to_owned());
                                v.close(w, cx);
                                let _ = v.owner.update(cx, |app, cx| {
                                    if app.navigation.repo() == Some(&v.repo) {
                                        app.compare_series(Some(tips), w, cx);
                                    }
                                });
                            }),
                        ),
                    )
                    .child(
                        button("cancel-compare", crate::i18n::navigation::CANCEL, true, cx)
                            .on_click(cx.listener(|v, _, window, cx| v.close(window, cx))),
                    )
                    .child(
                        primary_button(
                            "compare",
                            if busy {
                                review_text::CHECKING
                            } else {
                                review_text::COMPARE
                            },
                            !busy,
                            cx,
                        )
                        .on_click(cx.listener(|v, _, window, cx| v.submit(window, cx))),
                    ),
            )
    }
}
