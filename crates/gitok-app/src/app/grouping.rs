//! Pratinjau commit terpisah. Nomor file selalu mengacu ke snapshot semula.
use super::{
    Gitok,
    changes::describe,
    queue::{Action, Kind},
};
use crate::components::{button, hint, primary_button};
use crate::i18n::controls;
use crate::i18n::review as review_text;
use gitok_core::{CommitGroup, CommitPlan};
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, StatefulInteractiveElement as _, Styled as _, Task, WeakEntity, Window,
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
use std::{path::PathBuf, sync::Arc};

struct Draft {
    suggestion: String,
    files: Vec<usize>,
    message: Entity<TextareaState>,
}

pub(super) struct Groups {
    style: crate::settings::MessageStyle,
    owner: WeakEntity<Gitok>,
    repo: PathBuf,
    dialog: Option<DialogId>,
    plan: Option<Arc<CommitPlan>>,
    groups: Vec<Draft>,
    skipped: Vec<usize>,
    problem: Option<String>,
    _load: Task<()>,
}

impl Gitok {
    pub(super) fn group_staged(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.review_groups(None, window, cx);
    }

    pub(super) fn review_groups(
        &mut self,
        list: Option<super::changelists::Selection>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if window.has_active_dialog(cx) || self.operations.is_closing() {
            return;
        }
        let Some(repo) = self.selected_repo() else {
            return;
        };
        let title = match &list {
            Some(list) => format!("Review {} · {}", list.name, repo.name()),
            None => format!("Group staged changes · {}", repo.name()),
        };
        let repo = repo.path.clone();
        let owner = cx.entity();
        let view = cx.new(|cx: &mut Context<Groups>| {
            let path = repo.clone();
            cx.observe(&owner, |_, _, cx| cx.notify()).detach();
            let load = cx.spawn_in(window, async move |view, cx| {
                let result = cx
                    .background_spawn(async move {
                        let plan = CommitPlan::new(&path)?;
                        let groups = match list {
                            Some(list) => vec![plan.group_for(&list.branch, &list.paths)?],
                            None => plan.groups(),
                        };
                        Ok::<_, gitok_core::GitError>((plan, groups))
                    })
                    .await;
                let _ = view.update_in(cx, |view, window, cx| {
                    match result {
                        Ok((plan, groups)) => {
                            for mut group in groups {
                                group.message = view.suggestion(&plan, &group.files, group.message);
                                view.add(group, window, cx);
                            }
                            view.plan = Some(Arc::new(plan));
                        }
                        Err(error) => view.problem = Some(error.to_string()),
                    }
                    cx.notify();
                });
            });
            Groups {
                style: self.settings.messages().clone(),
                owner: owner.downgrade(),
                repo,
                dialog: None,
                plan: None,
                groups: vec![],
                skipped: vec![],
                problem: None,
                _load: load,
            }
        });
        self.group_dialog = Some(view.downgrade());
        let content = view.clone();
        let id = window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .title(title.clone())
                .width(px(600.))
                .centered()
                .overlay_closable(false)
                .child(content.clone())
        });
        view.update(cx, |view, _| view.dialog = Some(id));
    }
}

impl Groups {
    #[cfg(not(feature = "production"))]
    pub(super) fn edit_message(
        &self,
        ix: usize,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.groups[ix]
            .message
            .update(cx, |state, cx| state.set_value(text.to_owned(), window, cx));
    }

    fn suggestion(&self, plan: &CommitPlan, files: &[usize], message: String) -> String {
        let changes = files
            .iter()
            .map(|&ix| plan.changes()[ix].clone())
            .collect::<Vec<_>>();
        self.style.local(&changes, message)
    }

    fn add(&mut self, group: CommitGroup, window: &mut Window, cx: &mut Context<Self>) {
        let message = cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, 4));
        message.update(cx, |state, cx| {
            state.set_value(group.message.clone(), window, cx)
        });
        cx.observe(&message, |_, _, cx| cx.notify()).detach();
        self.groups.push(Draft {
            suggestion: group.message,
            files: group.files,
            message,
        });
    }

    pub(super) fn move_file(
        &mut self,
        file: usize,
        to: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if to.is_some_and(|ix| ix >= self.groups.len()) {
            return;
        }
        let from = self.groups.iter().position(|g| g.files.contains(&file));
        for group in &mut self.groups {
            group.files.retain(|&ix| ix != file);
        }
        self.skipped.retain(|&ix| ix != file);
        match to {
            None => self.skipped.push(file),
            Some(ix) => self.groups[ix].files.push(file),
        }
        if let Some(plan) = &self.plan {
            for ix in from.into_iter().chain(to) {
                let group = &self.groups[ix];
                if group.files.is_empty()
                    || group.message.read(cx).value().as_ref() != group.suggestion.as_str()
                {
                    continue;
                }
                let text = self.suggestion(plan, &group.files, plan.suggestion(&group.files));
                group
                    .message
                    .update(cx, |state, cx| state.set_value(text.clone(), window, cx));
                self.groups[ix].suggestion = text;
            }
        }
        cx.notify();
    }

    pub(super) fn selected(&self, cx: &gpui_kit::App) -> Vec<CommitGroup> {
        self.groups
            .iter()
            .filter(|g| !g.files.is_empty())
            .map(|g| CommitGroup {
                files: g.files.clone(),
                message: g.message.read(cx).value().trim().to_string(),
            })
            .collect()
    }

    fn blocked(&self, cx: &Context<Self>) -> Option<&'static str> {
        self.owner
            .read_with(cx, |app, _| {
                if app.navigation.repo() != Some(&self.repo) {
                    return Some(review_text::REOPEN_REPOSITORY);
                }
                app.refusal(&self.repo, Kind::Commit)
            })
            .unwrap_or(Some(review_text::REPOSITORY_UNAVAILABLE))
    }

    pub(super) fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(plan) = self.plan.clone() else {
            return;
        };
        let groups = self.selected(cx);
        if groups.is_empty()
            || groups.iter().any(|g| g.message.is_empty())
            || self.blocked(cx).is_some()
        {
            return;
        }
        let Some(id) = self.dialog.take() else { return };
        window.close_dialog_by_id(id, cx);
        let _ = self.owner.update(cx, |app, cx| {
            app.act(self.repo.clone(), Action::Grouped(plan, groups), window, cx)
        });
    }

    fn row(
        &self,
        plan: &CommitPlan,
        file: usize,
        group: Option<usize>,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let label = describe(&plan.changes()[file]);
        let move_to = |id: &'static str, label, to| {
            button((id, file), label, true, cx).on_click(
                cx.listener(move |this, _, window, cx| this.move_file(file, to, window, cx)),
            )
        };
        h_flex()
            .gap_1()
            .child(hint(
                div()
                    .id(("group-file", file))
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(label.clone()),
                label,
            ))
            .when_some(group, |row, ix| {
                row.when(ix > 0, |row| {
                    row.child(
                        move_to("earlier", "↑", ix.checked_sub(1))
                            .aria_label(controls::MOVE_TO_PREVIOUS_GROUP),
                    )
                })
                .when(ix + 1 < self.groups.len(), |row| {
                    row.child(
                        move_to("later", "↓", Some(ix + 1))
                            .aria_label(controls::MOVE_TO_NEXT_GROUP),
                    )
                })
                .child(move_to("skip", review_text::SKIP, None))
                .child(
                    button(("split", file), review_text::SPLIT, true, cx).on_click(cx.listener(
                        move |this, _, window, cx| {
                            let Some(plan) = this.plan.as_ref() else {
                                return;
                            };
                            let message = plan.suggestion(&[file]);
                            this.add(
                                CommitGroup {
                                    files: vec![],
                                    message,
                                },
                                window,
                                cx,
                            );
                            this.move_file(file, Some(this.groups.len() - 1), window, cx);
                        },
                    )),
                )
            })
            .when(group.is_none(), |row| {
                row.child(move_to(
                    "include",
                    review_text::INCLUDE_IN_FIRST_GROUP,
                    Some(0),
                ))
            })
    }
}

impl Render for Groups {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = v_flex()
            .id("group-list")
            .gap_2()
            .max_h(px(340.))
            .overflow_y_scroll();
        if let Some(plan) = &self.plan {
            for (ix, g) in self.groups.iter().enumerate() {
                body = body.child(
                    v_flex()
                        .gap_1()
                        .p_2()
                        .rounded_md()
                        .border_1()
                        .border_color(cx.theme().border)
                        .child(crate::i18n::group_title(ix + 1, g.files.len()))
                        .when(!g.files.is_empty(), |item| {
                            item.child(
                                Textarea::new(&g.message)
                                    .text_sm()
                                    .aria_label(format!("Group {} message", ix + 1)),
                            )
                        })
                        .children(g.files.iter().map(|&f| self.row(plan, f, Some(ix), cx))),
                );
            }
            if !self.skipped.is_empty() {
                body = body
                    .child(controls::KEEP_STAGED)
                    .children(self.skipped.iter().map(|&f| self.row(plan, f, None, cx)));
            }
        } else {
            body = body.child(
                self.problem
                    .clone()
                    .unwrap_or_else(|| review_text::READING_STAGED_CHANGES.into()),
            );
        }
        let groups = self.selected(cx);
        let reason = self.blocked(cx);
        let enabled =
            !groups.is_empty() && groups.iter().all(|g| !g.message.is_empty()) && reason.is_none();
        let label = crate::i18n::commit_groups(groups.len());
        v_flex()
            .text_sm()
            .gap_2()
            .child(controls::GROUPING_HELP)
            .child(body)
            .children(reason)
            .child(
                h_flex()
                    .gap_2()
                    .justify_end()
                    .child(
                        button("cancel-groups", crate::i18n::navigation::CANCEL, true, cx)
                            .on_click(cx.listener(|this, _, window, cx| {
                                if let Some(id) = this.dialog.take() {
                                    window.close_dialog_by_id(id, cx);
                                }
                            })),
                    )
                    .child(
                        primary_button("commit-groups", label, enabled, cx).when(enabled, |b| {
                            b.on_click(cx.listener(|this, _, window, cx| this.submit(window, cx)))
                        }),
                    ),
            )
    }
}
