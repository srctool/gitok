//! Hanya teks yang terlihat dan disetujui yang dikirim ke agent.
use super::{Gitok, repositories::short_path};
use crate::components::{button, primary_button};
use crate::i18n::controls;
use crate::i18n::review as review_text;
use gitok_core::{Agent, Cancel};
use gpui_kit::{
    AppContext as _, ClipboardItem, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Task, Window,
    component::{
        WindowExt as _,
        dialog::DialogId,
        h_flex,
        input::{Textarea, TextareaState},
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use std::path::PathBuf;

pub(super) struct Daily {
    repos: Vec<(PathBuf, bool)>,
    agent: Option<(Agent, Option<PathBuf>)>,
    id: Option<DialogId>,
    pub(super) draft: Entity<TextareaState>,
    pub(super) ready: bool,
    cancel: Cancel,
    pub(super) task: Option<Task<()>>,
    notice: Option<String>,
}

impl Drop for Daily {
    fn drop(&mut self) {
        self.cancel.request();
    }
}

impl Gitok {
    pub(super) fn daily(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Daily>> {
        if window.has_active_dialog(cx) || self.operations.is_closing() {
            return None;
        }
        let repos = self
            .project
            .workspace()?
            .repos
            .iter()
            .filter(|r| r.status().is_some())
            .map(|r| (r.path.clone(), self.navigation.repo() == Some(&r.path)))
            .collect();
        let agent = self
            .settings
            .agent()
            .map(|a| (a, self.settings.messages().program(a)));
        let draft = cx.new(|cx| TextareaState::new(window, cx).auto_grow(6, 13));
        let view = cx.new(|_| Daily {
            repos,
            agent,
            id: None,
            draft,
            ready: false,
            cancel: Cancel::default(),
            task: None,
            notice: None,
        });
        let content = view.clone();
        let id = window.open_dialog(cx, move |d, _, _| {
            d.title(crate::i18n::navigation::DAILY_SUMMARY)
                .width(px(620.))
                .centered()
                .overlay_closable(false)
                .child(content.clone())
        });
        view.update(cx, |d, _| d.id = Some(id));
        Some(view)
    }
}

impl Daily {
    pub(super) fn markdown(&self, cx: &gpui_kit::App) -> ClipboardItem {
        ClipboardItem::new_string(self.draft.read(cx).value().to_string())
    }

    pub(super) fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.task.is_some() || self.id.is_none() {
            return;
        }
        let paths = self
            .repos
            .iter()
            .filter(|(_, yes)| *yes)
            .map(|(p, _)| p.clone())
            .collect::<Vec<_>>();
        let text = self.draft.read(cx).value().to_string();
        let rewrite = self.ready;
        if rewrite && (text.trim().is_empty() || self.agent.is_none()) {
            return;
        }
        let agent = self.agent.clone();
        let cancel = self.cancel.clone();
        self.notice = Some(
            if rewrite {
                review_text::WAITING_FOR_AGENT
            } else {
                review_text::READING_LOCAL_HISTORY
            }
            .into(),
        );
        self.task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    if rewrite {
                        let (agent, program) = agent.unwrap();
                        gitok_core::rewrite_daily(agent, program.as_deref(), &text, &cancel)
                    } else {
                        gitok_core::daily_summary(&paths)
                    }
                })
                .await;
            let _ = this.update_in(cx, |d, window, cx| {
                d.task = None;
                match result {
                    Ok(markdown) => {
                        d.draft
                            .update(cx, |state, cx| state.set_value(markdown, window, cx));
                        d.ready = true;
                        d.notice = None;
                    }
                    Err(error) => d.notice = Some(error),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel.request();
        if let Some(id) = self.id.take() {
            window.close_dialog_by_id(id, cx);
        }
    }
}

impl Render for Daily {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let idle = self.task.is_none();
        let mut body = v_flex().gap_2().text_sm();
        let mut actions = h_flex().gap_2().justify_end().child(
            button(
                "close-daily",
                if idle {
                    crate::i18n::preferences::CLOSE
                } else {
                    crate::i18n::navigation::CANCEL
                },
                true,
                cx,
            )
            .on_click(cx.listener(|v, _, w, cx| v.close(w, cx))),
        );
        if self.ready {
            body = body.child(
                Textarea::new(&self.draft)
                    .aria_label(controls::STANDUP_MARKDOWN)
                    .disabled(!idle),
            );
            if let Some((agent, _)) = &self.agent {
                body=body.child(format!("Send only the text above to {} for rewriting. Remove sensitive names and subjects first. The agent may use a network service and will replace this draft.",agent.name()));
                actions = actions.child(
                    button("daily-agent", format!("Send to {}", agent.name()), idle, cx)
                        .when(idle, |b| {
                            b.on_click(cx.listener(|v, _, w, cx| v.start(w, cx)))
                        }),
                );
            } else {
                body = body.child(controls::DAILY_DRAFT_HELP);
            }
            actions = actions.child(
                primary_button("copy-daily", controls::COPY_MARKDOWN, idle, cx).when(idle, |b| {
                    b.on_click(cx.listener(|v, _, _, cx| {
                        cx.write_to_clipboard(v.markdown(cx));
                        v.notice = Some(review_text::MARKDOWN_COPIED.into());
                        cx.notify();
                    }))
                }),
            );
        } else {
            let rows = self.repos.iter().enumerate().map(|(ix, (path, selected))| {
                let label = if *selected {
                    review_text::SELECTED
                } else {
                    review_text::SELECT
                };
                h_flex()
                    .flex_none()
                    .gap_2()
                    .child(
                        button(("daily-repo", ix), label, idle, cx)
                            .aria_selected(*selected)
                            .when(idle, |b| {
                                b.on_click(cx.listener(move |v, _, _, cx| {
                                    v.repos[ix].1 = !v.repos[ix].1;
                                    cx.notify();
                                }))
                            }),
                    )
                    .child(div().flex_1().child(short_path(path)))
            });
            body = body.child(controls::DAILY_SUMMARY_SCOPE).child(
                v_flex()
                    .id("daily-repos")
                    .gap_2()
                    .max_h(px(280.))
                    .overflow_y_scroll()
                    .children(rows),
            );
            let enabled = idle && self.repos.iter().any(|(_, yes)| *yes);
            actions = actions.child(
                primary_button("daily-local", controls::CREATE_LOCAL_DRAFT, enabled, cx)
                    .when(enabled, |b| {
                        b.on_click(cx.listener(|v, _, w, cx| v.start(w, cx)))
                    }),
            );
        }
        body.children(self.notice.clone()).child(actions)
    }
}
