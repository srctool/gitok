use super::{Gitok, operations::typed, queue::Action};
use crate::{
    components::{button, primary_button},
    i18n::{controls, release as text},
};
use gitok_core::release::Release;
use gpui_kit::{
    AppContext as _, ClipboardItem, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Task, WeakEntity,
    Window,
    component::{
        WindowExt as _,
        dialog::DialogId,
        h_flex,
        input::{Input, InputState, Textarea, TextareaState},
        v_flex,
    },
    div,
};
use std::{path::PathBuf, sync::Arc};

pub(super) struct Panel {
    repo: PathBuf,
    oid: String,
    session: Arc<()>,
    owner: WeakEntity<Gitok>,
    id: Option<DialogId>,
    name: Entity<InputState>,
    base: Entity<InputState>,
    notes: Entity<TextareaState>,
    plan: Option<Arc<Release>>,
    remote: Option<usize>,
    load: Option<Task<()>>,
    message: Option<String>,
}

impl Gitok {
    pub(super) fn release(
        &self,
        oid: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Panel>> {
        let repo = self.navigation.repo()?.clone();
        if w.has_active_dialog(cx) || !self.reviewing(&repo, oid) || self.operations.is_closing() {
            return None;
        }
        let owner = cx.weak_entity();
        let panel = cx.new(|cx| {
            let [name, base] = [text::NAME, text::BASE]
                .map(|hint| cx.new(|cx| InputState::new(w, cx).placeholder(hint)));
            cx.observe(&name, |_, _, cx| cx.notify()).detach();
            let notes = cx.new(|cx| TextareaState::new(w, cx).auto_grow(3, 7));
            Panel {
                owner,
                id: None,
                repo,
                oid: oid.to_owned(),
                session: self.project.session.clone(),
                name,
                base,
                notes,
                plan: None,
                remote: None,
                load: None,
                message: None,
            }
        });
        let content = panel.clone();
        let id = w.open_dialog(cx, move |d, w, _| {
            d.title(text::TITLE)
                .width(w.viewport_size().width * 0.78)
                .centered()
                .child(content.clone())
        });
        panel.update(cx, |p, _| p.id = Some(id));
        Some(panel)
    }
}

impl Panel {
    fn current(&self, app: &Gitok) -> bool {
        Arc::ptr_eq(&self.session, &app.project.session)
            && app.reviewing(&self.repo, &self.oid)
            && app.project.contains(&self.repo)
    }
    pub(super) fn review(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.load.is_some() || self.plan.is_some() {
            return;
        }
        let repo = self.repo.clone();
        let oid = self.oid.clone();
        let name = typed(&self.name, cx);
        let base = typed(&self.base, cx);
        self.message = None;
        self.load = Some(cx.spawn_in(w, async move |this, cx| {
            let result = cx
                .background_spawn(async move { Release::review(&repo, &oid, &name, &base) })
                .await;
            let _ = this.update_in(cx, |p, w, cx| {
                p.load = None;
                match result {
                    Ok(plan) => {
                        p.notes.update(cx, |input, cx| {
                            input.set_value(plan.notes().to_owned(), w, cx)
                        });
                        p.plan = Some(Arc::new(plan));
                    }
                    Err(e) => p.message = Some(e.to_string()),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
    pub(super) fn choose(&mut self, i: usize, cx: &mut Context<Self>) {
        if self
            .plan
            .as_ref()
            .is_some_and(|plan| plan.destinations().nth(i).is_some())
        {
            self.remote = Some(i);
            self.message = None;
            cx.notify();
        }
    }
    pub(super) fn submit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        if !self.current(owner.read(cx)) {
            self.message = Some(text::MOVED.into());
            cx.notify();
            return;
        }
        let Some(plan) = self.plan.clone() else {
            return;
        };
        let action = match (plan.exists(), self.remote) {
            (true, Some(i)) => Action::PublishTag(plan, i),
            (false, None) => Action::CreateTag(plan),
            _ => return,
        };
        let Some(id) = self.id.take() else { return };
        w.close_dialog_by_id(id, cx);
        owner.update(cx, |app, cx| app.act(self.repo.clone(), action, w, cx));
    }
    #[cfg(not(feature = "production"))]
    pub(super) fn sample(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.name.update(cx, |f, cx| f.set_value("v2", w, cx));
        self.base.update(cx, |f, cx| f.set_value("v1", w, cx));
        self.review(w, cx);
    }
    #[cfg(not(feature = "production"))]
    pub(super) fn ready(&self, cx: &gpui_kit::App) -> Option<bool> {
        self.load
            .is_none()
            .then(|| self.plan.is_some() && self.notes.read(cx).value().contains("Edit feature"))
    }
}

impl Render for Panel {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = v_flex()
            .text_sm()
            .gap_2()
            .child(self.repo.display().to_string())
            .child(self.oid.clone())
            .children(self.message.clone());
        if self.load.is_some() {
            return body.child(controls::LOADING);
        }
        let Some(plan) = &self.plan else {
            return body
                .child(text::HELP)
                .child(Input::new(&self.name))
                .child(Input::new(&self.base))
                .child(
                    primary_button(
                        "review",
                        text::REVIEW,
                        !typed(&self.name, cx).is_empty(),
                        cx,
                    )
                    .on_click(cx.listener(|p, _, w, cx| p.review(w, cx))),
                );
        };
        body = body
            .child(text::range(plan))
            .child(text::NOTE)
            .child(Textarea::new(&self.notes).aria_label(text::NOTE));
        let mut buttons = h_flex()
            .gap_2()
            .child(
                button("back", text::BACK, true, cx).on_click(cx.listener(|p, _, _, cx| {
                    if p.remote.take().is_none() {
                        p.plan = None;
                    }
                    p.message = None;
                    cx.notify();
                })),
            )
            .child(
                button("copy", text::COPY, true, cx).on_click(cx.listener(|p, _, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(
                        p.notes.read(cx).value().to_string(),
                    ));
                    p.message = Some(text::COPIED.into());
                    cx.notify();
                })),
            );
        if let Some(remote) = self.remote.and_then(|i| plan.destinations().nth(i)) {
            body = body.child(text::WARNING).child(remote);
            buttons = buttons.child(
                primary_button("publish", text::PUBLISH, true, cx)
                    .on_click(cx.listener(|p, _, w, cx| p.submit(w, cx))),
            );
        } else if plan.exists() {
            let mut list = v_flex()
                .gap_1()
                .id("tag-remotes")
                .max_h(w.viewport_size().height * 0.16)
                .overflow_y_scroll();
            if plan.destinations().next().is_none() {
                list = list.child(text::NONE);
            }
            for (i, remote) in plan.destinations().enumerate() {
                list = list.child(
                    h_flex().gap_2().child(div().flex_1().child(remote)).child(
                        button(("remote", i), text::CHOOSE, true, cx)
                            .on_click(cx.listener(move |p, _, _, cx| p.choose(i, cx))),
                    ),
                );
            }
            body = body.child(text::EXISTING).child(list);
        } else {
            buttons = buttons.child(
                primary_button("create", text::CREATE, true, cx)
                    .on_click(cx.listener(|p, _, w, cx| p.submit(w, cx))),
            );
        }
        body.child(buttons)
    }
}
