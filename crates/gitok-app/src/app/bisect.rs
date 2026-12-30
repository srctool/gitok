use super::{Gitok, operations::typed};
use crate::{
    components::{button, primary_button},
    i18n::{bisect as text, controls},
};
use gitok_core::bisect::Bisect;
use gpui_kit::{
    AppContext as _, ClipboardItem, Context, Entity, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Task, Window,
    component::{
        WindowExt as _, h_flex,
        input::{Input, InputState},
        v_flex,
    },
};
use std::path::PathBuf;

pub(super) struct Panel {
    repo: PathBuf,
    bad: String,
    good: Entity<InputState>,
    step: Option<Bisect>,
    load: Option<Task<()>>,
    error: Option<String>,
}

impl Gitok {
    pub(super) fn bisect(
        &self,
        bad: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Panel>> {
        let repo = self.navigation.repo()?.clone();
        if w.has_active_dialog(cx) || !self.reviewing(&repo, bad) || self.operations.is_closing() {
            return None;
        }
        let panel = cx.new(|cx| {
            let good = cx.new(|cx| InputState::new(w, cx).placeholder(text::GOOD_HASH));
            cx.observe(&good, |_, _, cx| cx.notify()).detach();
            Panel {
                repo,
                bad: bad.to_owned(),
                good,
                step: None,
                load: None,
                error: None,
            }
        });
        let content = panel.clone();
        w.open_dialog(cx, move |d, w, _| {
            d.title(text::TITLE)
                .width(w.viewport_size().width * 0.72)
                .centered()
                .child(content.clone())
        });
        Some(panel)
    }
}

impl Panel {
    #[cfg(not(feature = "production"))]
    pub(super) fn sample(&mut self, good: &str, w: &mut Window, cx: &mut Context<Self>) {
        self.good
            .update(cx, |f, cx| f.set_value(good.to_owned(), w, cx));
        self.advance(None, w, cx);
    }
    #[cfg(not(feature = "production"))]
    pub(super) fn ready(&self) -> Option<(String, bool)> {
        if self.load.is_some() {
            return None;
        }
        Some(
            self.step
                .as_ref()
                .map(|s| (s.candidate().oid.clone(), s.finished()))
                .unwrap_or_default(),
        )
    }
    pub(super) fn advance(
        &mut self,
        verdict: Option<bool>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.load.is_some() || verdict.is_some() != self.step.is_some() {
            return;
        }
        let repo = self.repo.clone();
        let good = typed(&self.good, cx);
        let bad = self.bad.clone();
        let step = self.step.clone();
        self.error = None;
        self.load = Some(cx.spawn_in(w, async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    if let Some((state, passed)) = step.zip(verdict) {
                        state.judge(passed)
                    } else {
                        Bisect::start(&repo, &good, &bad)
                    }
                })
                .await;
            let _ = this.update_in(cx, |p, _, cx| {
                p.load = None;
                match result {
                    Ok(next) => p.step = Some(next),
                    Err(error) => p.error = Some(error.to_string()),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
}
impl Render for Panel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = v_flex()
            .text_sm()
            .gap_2()
            .child(self.repo.display().to_string())
            .children(self.error.clone());
        if self.load.is_some() {
            return body.child(controls::LOADING);
        }
        let Some(step) = &self.step else {
            return body
                .child(text::HELP)
                .child(self.bad.clone())
                .child(Input::new(&self.good))
                .child(
                    primary_button("start", text::START, !typed(&self.good, cx).is_empty(), cx)
                        .on_click(cx.listener(|p, _, w, cx| p.advance(None, w, cx))),
                );
        };
        let commit = step.candidate();
        let hash = commit.oid.clone();
        let mut actions = h_flex()
            .gap_2()
            .child(button("copy", text::COPY, true, cx).on_click(cx.listener(
                move |_, _, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(hash.clone()));
                },
            )));
        if !step.finished() {
            for (key, label, passed) in [("good", text::GOOD, true), ("bad", text::BAD, false)] {
                actions = actions.child(
                    button(key, label, true, cx)
                        .on_click(cx.listener(move |p, _, w, cx| p.advance(Some(passed), w, cx))),
                );
            }
        }
        body.child(if step.finished() {
            text::RESULT
        } else {
            text::TEST
        })
        .child(commit.oid.clone())
        .child(commit.subject.clone())
        .child(actions)
    }
}
