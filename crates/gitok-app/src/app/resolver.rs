//! Kedua sisi dibaca dari index. Hasil baru disimpan setelah pratinjau
//! yang sesuai dengan isi editor disetujui.
use super::{Gitok, diff::Source, queue::Action};
use crate::i18n::controls;
use crate::i18n::review as review_text;
use crate::i18n::workspace as workspace_text;
use crate::{
    components::{button, primary_button},
    theme,
};
use gitok_core::{Area, Cancel, Conflict, Suggestion, git_tools::MERGIRAF};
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

pub(super) struct Resolver {
    owner: WeakEntity<Gitok>,
    repo: PathBuf,
    dialog: Option<DialogId>,
    pub(super) conflict: Option<Arc<Conflict>>,
    pub(super) editor: Entity<TextareaState>,
    pub(super) preview: Option<(String, String, bool)>,
    recorded: Option<gitok_core::RecordedResolution>,
    pub(super) suggestion: Option<Suggestion>,
    suggesting: Option<Cancel>,
    task: Option<Task<()>>,
    problem: Option<String>,
    saving: bool,
}

impl Gitok {
    pub(super) fn resolve_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.has_active_dialog(cx) || self.operations.is_closing() {
            return;
        }
        let Some(repo) = self.navigation.repo().cloned() else {
            return;
        };
        let Some(file) = self.navigation.tab().file.as_ref() else {
            return;
        };
        if file.source != Source::Area(Area::Conflicts) || file.change.is_submodule {
            return;
        }
        let path = file.change.path.clone();
        let title = crate::i18n::changes::resolve(&path);
        let owner = cx.entity().downgrade();
        let view = cx.new(|cx: &mut Context<Resolver>| {
            let folder = repo.clone();
            let editor = cx.new(|cx| TextareaState::new(window, cx).auto_grow(4, 9));
            cx.observe(&editor, |_, _, cx| cx.notify()).detach();
            let load = cx.spawn_in(window, async move |view, cx| {
                let loaded = cx
                    .background_spawn(async move {
                        Conflict::read(&folder, &path).map(|conflict| {
                            let memory = conflict.recorded_resolution(&folder);
                            (conflict, memory)
                        })
                    })
                    .await;
                let _ = view.update_in(cx, |view, window, cx| {
                    view.task = None;
                    match loaded {
                        Ok((conflict, memory)) => {
                            match memory {
                                Ok(result) => view.recorded = result,
                                Err(_) => view.problem = Some(controls::MEMORY_UNAVAILABLE.into()),
                            }
                            view.editor.update(cx, |input, cx| {
                                input.set_value(conflict.working().to_owned(), window, cx)
                            });
                            view.conflict = Some(Arc::new(conflict));
                        }
                        Err(error) => view.problem = Some(error.to_string()),
                    }
                    cx.notify();
                });
            });
            Resolver {
                owner,
                repo,
                editor,
                task: Some(load),
                dialog: None,
                conflict: None,
                recorded: None,
                suggestion: None,
                suggesting: None,
                preview: None,
                problem: None,
                saving: false,
            }
        });
        self.resolver = Some(view.downgrade());
        let content = view.clone();
        let id = window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .centered()
                .width(px(740.))
                .title(title.clone())
                .overlay_closable(false)
                .child(content.clone())
        });
        view.update(cx, |view, _| view.dialog = Some(id));
    }

    pub(super) fn finish_resolution(
        &mut self,
        conflict: &Arc<Conflict>,
        error: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(view) = self.resolver.as_ref().and_then(WeakEntity::upgrade) {
            view.update(cx, |view, cx| {
                if !view
                    .conflict
                    .as_ref()
                    .is_some_and(|item| Arc::ptr_eq(item, conflict))
                {
                    return;
                }
                view.saving = false;
                if error.is_some() {
                    view.problem = error;
                    cx.notify();
                } else {
                    view.close(window, cx);
                }
            });
        }
    }
}

impl Drop for Resolver {
    fn drop(&mut self) {
        if let Some(stop) = &self.suggesting {
            stop.request();
        }
    }
}

impl Resolver {
    fn active(&self) -> bool {
        !self.saving && self.task.is_none() && self.suggestion.is_none() && self.dialog.is_some()
    }

    fn program(&self, cx: &Context<Self>) -> Option<PathBuf> {
        let owner = self.owner.upgrade()?;
        let app = owner.read(cx);
        if app.navigation.repo() != Some(&self.repo) || !self.conflict.as_ref()?.can_suggest() {
            return None;
        }
        app.settings.tool(&self.repo, MERGIRAF).map(PathBuf::from)
    }

    pub(super) fn suggest(&mut self, cx: &mut Context<Self>) {
        if !self.active() {
            return;
        }
        let (Some(item), Some(program)) = (self.conflict.clone(), self.program(cx)) else {
            return;
        };
        let stop = Cancel::default();
        self.suggesting = Some(stop.clone());
        self.problem = None;
        self.preview = None;
        let repo = self.repo.clone();
        let draft = self.editor.read(cx).value().to_string();
        self.task = Some(cx.spawn(async move |view, cx| {
            let approved = program.clone();
            let (result, draft) = cx
                .background_spawn(
                    async move { (item.suggest(&repo, &approved, &draft, &stop), draft) },
                )
                .await;
            let _ = view.update(cx, |view, cx| {
                view.task = None;
                view.suggesting = None;
                if view.dialog.is_some()
                    && view.program(cx) == Some(program)
                    && view.editor.read(cx).value().as_ref() == draft.as_str()
                {
                    match result {
                        Ok(value) => view.suggestion = Some(value),
                        Err(error) => view.problem = Some(error.to_string()),
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn review_suggestion(
        &mut self,
        accept: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(suggestion) = self.suggestion.take() else {
            return;
        };
        if accept && self.active() && self.program(cx).is_some() {
            self.editor.update(cx, |input, cx| {
                input.set_value(suggestion.result, window, cx)
            });
        }
        cx.notify();
    }

    pub(super) fn use_recorded(
        &mut self,
        accept: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.active() {
            return;
        }
        let (Some(item), Some(memory)) = (&self.conflict, &self.recorded) else {
            return;
        };
        let value = if accept {
            &memory.resolved
        } else if item.working() == memory.resolved {
            &memory.markers
        } else {
            item.working()
        };
        self.editor.update(cx, |input, cx| {
            input.set_value(value.to_owned(), window, cx)
        });
        self.preview = None;
        self.problem = None;
        if accept {
            self.compare(false, cx);
        }
        cx.notify();
    }

    pub(super) fn compare(&mut self, theirs: bool, cx: &mut Context<Self>) {
        if !self.active() {
            return;
        }
        let Some(item) = self.conflict.clone() else {
            return;
        };
        let edited = self.editor.read(cx).value().to_string();
        let text = edited.clone();
        self.problem = None;
        self.preview = None;
        self.task = Some(cx.spawn(async move |view, cx| {
            let patch = cx
                .background_spawn(async move { item.preview(&text, theirs) })
                .await;
            let _ = view.update(cx, |view, cx| {
                view.task = None;
                if view.editor.read(cx).value().as_ref() == edited.as_str() {
                    match patch {
                        Ok(patch) => view.preview = Some((edited, patch, theirs)),
                        Err(error) => view.problem = Some(error.to_string()),
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.dialog.take() {
            window.close_dialog_by_id(id, cx);
        }
    }

    pub(super) fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = self.conflict.clone() else {
            return;
        };
        let Some((edited, _, _)) = &self.preview else {
            return;
        };
        if !self.active() || self.editor.read(cx).value().as_ref() != edited.as_str() {
            return;
        }
        let action = Action::Resolve(item, edited.clone());
        let repo = self.repo.clone();
        let result = self.owner.update(cx, |app, cx| {
            if app.navigation.repo() != Some(&repo) {
                return Some(review_text::SELECTED_REPOSITORY_CHANGED);
            }
            if let Some(reason) = app.refusal_of(&repo, &action) {
                return Some(reason);
            }
            app.act(repo, action, window, cx);
            None
        });
        self.problem = result
            .unwrap_or(Some(workspace_text::UNAVAILABLE_REPOSITORY))
            .map(str::to_owned);
        self.saving = self.problem.is_none();
        cx.notify();
    }
}

impl Render for Resolver {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = v_flex()
            .id("resolution-body")
            .max_h(px(440.))
            .overflow_y_scroll()
            .gap_2();
        let mut ready = false;
        let active = self.active();
        if let Some(item) = &self.conflict {
            let side = |id: &'static str, label: &'static str, text: Option<&str>, theirs: bool| {
                let enabled = active && text.is_some();
                v_flex()
                    .gap_1()
                    .flex_1()
                    .min_w_0()
                    .child(button(id, label, enabled, cx).when(enabled, |b| {
                        b.on_click(cx.listener(move |this, _, window, cx| {
                            let Some(conflict) = &this.conflict else {
                                return;
                            };
                            let source = if theirs {
                                conflict.theirs()
                            } else {
                                conflict.ours()
                            };
                            if let Some(source) = source {
                                this.editor.update(cx, |input, cx| {
                                    input.set_value(source.to_owned(), window, cx)
                                });
                                this.problem = None;
                                cx.notify();
                            }
                        }))
                    }))
                    .child(
                        div()
                            .id((id, 0usize))
                            .h(px(112.))
                            .p_2()
                            .bg(cx.theme().muted)
                            .overflow_y_scroll()
                            .text_size(theme::SMALL)
                            .font_family(cx.theme().mono_font_family.clone())
                            .child(text.unwrap_or(review_text::DELETED).to_owned()),
                    )
            };
            if let Some(suggestion) = &self.suggestion {
                body = body
                    .child(controls::suggestion_summary(suggestion.remaining))
                    .child(
                        div()
                            .id("suggestion-patch")
                            .max_h(px(180.))
                            .overflow_y_scroll()
                            .font_family(cx.theme().mono_font_family.clone())
                            .text_size(theme::SMALL)
                            .child(if suggestion.patch.is_empty() {
                                workspace_text::NO_TEXT_DIFFERENCES.to_owned()
                            } else {
                                suggestion.patch.clone()
                            }),
                    )
                    .child(
                        h_flex().gap_2().children(
                            [
                                (controls::SUGGEST_EDIT, true),
                                (controls::SUGGEST_REJECT, false),
                            ]
                            .map(|(label, accept)| {
                                button(label, label, true, cx).on_click(cx.listener(
                                    move |v, _, w, cx| v.review_suggestion(accept, w, cx),
                                ))
                            }),
                        ),
                    );
            } else if self.suggesting.is_some() {
                body = body.child(controls::SUGGEST_BUSY);
            } else if self.program(cx).is_some() {
                body = body.child(
                    button("suggest", controls::SUGGEST, active, cx).when(active, |b| {
                        b.on_click(cx.listener(|v, _, _, cx| v.suggest(cx)))
                    }),
                );
            }
            if let Some(memory) = &self.recorded {
                let enabled = active;
                body = body
                    .child(if memory.resolved == item.working() {
                        controls::MEMORY_MATCH
                    } else {
                        controls::MEMORY_AVAILABLE
                    })
                    .child(
                        h_flex().gap_2().children(
                            [
                                (controls::MEMORY_REVIEW, true),
                                (controls::MEMORY_REJECT, false),
                            ]
                            .map(|(label, accept)| {
                                button(label, label, enabled, cx).when(enabled, |b| {
                                    b.on_click(
                                        cx.listener(move |v, _, w, cx| {
                                            v.use_recorded(accept, w, cx)
                                        }),
                                    )
                                })
                            }),
                        ),
                    );
            }
            body = body
                .child(
                    h_flex()
                        .gap_2()
                        .child(side("ours", workspace_text::USE_OURS, item.ours(), false))
                        .child(side(
                            "theirs",
                            workspace_text::USE_THEIRS,
                            item.theirs(),
                            true,
                        )),
                )
                .child(controls::RESOLUTION_HINT)
                .child(
                    Textarea::new(&self.editor)
                        .text_sm()
                        .aria_label(controls::RESOLUTION_RESULT)
                        .disabled(
                            self.saving || self.suggesting.is_some() || self.suggestion.is_some(),
                        ),
                )
                .child(
                    h_flex().gap_2().children(
                        [
                            (workspace_text::COMPARE_WITH_OURS, false),
                            (workspace_text::COMPARE_WITH_THEIRS, true),
                        ]
                        .map(|(label, theirs)| {
                            button(label, label, active, cx).when(active, |b| {
                                b.on_click(
                                    cx.listener(move |this, _, _, cx| this.compare(theirs, cx)),
                                )
                            })
                        }),
                    ),
                );
            if let Some((edited, patch, theirs)) = &self.preview
                && self.editor.read(cx).value().as_ref() == edited.as_str()
            {
                ready = active;
                body = body
                    .child(if *theirs {
                        workspace_text::THEIRS_RESULT
                    } else {
                        workspace_text::OURS_RESULT
                    })
                    .child(
                        div()
                            .id("result-patch")
                            .max_h(px(170.))
                            .overflow_y_scroll()
                            .font_family(cx.theme().mono_font_family.clone())
                            .text_size(theme::SMALL)
                            .child(if patch.is_empty() {
                                workspace_text::NO_TEXT_DIFFERENCES.into()
                            } else {
                                patch.clone()
                            }),
                    );
            }
        }
        if self.task.is_some() && self.suggesting.is_none() {
            body = body.child(controls::READING_CHANGES);
        }
        v_flex()
            .text_sm()
            .gap_2()
            .child(body)
            .children(
                self.problem
                    .clone()
                    .map(|error| div().text_color(cx.theme().danger).child(error)),
            )
            .child(
                h_flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        button(
                            "close-resolver",
                            crate::i18n::navigation::CANCEL,
                            !self.saving,
                            cx,
                        )
                        .when(!self.saving, |b| {
                            b.on_click(cx.listener(|this, _, window, cx| this.close(window, cx)))
                        }),
                    )
                    .child(
                        primary_button(
                            "resolve",
                            if self.saving {
                                workspace_text::SAVING
                            } else {
                                workspace_text::SAVE_AND_MARK_RESOLVED
                            },
                            ready,
                            cx,
                        )
                        .when(ready, |b| {
                            b.on_click(cx.listener(|this, _, window, cx| this.submit(window, cx)))
                        }),
                    ),
            )
    }
}
