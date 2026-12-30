use super::{Gitok, operations::typed};
use crate::{
    components::{button, primary_button},
    i18n::{archive as text, controls},
};
use gitok_core::archive::Archive;
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, StatefulInteractiveElement as _, Styled as _, Task, WeakEntity, Window,
    component::{
        WindowExt as _, h_flex,
        input::{Input, InputState},
        v_flex,
    },
};
use std::{path::PathBuf, sync::Arc};

pub(super) struct Panel {
    repo: PathBuf,
    owner: WeakEntity<Gitok>,
    session: Arc<()>,
    input: Entity<InputState>,
    task: Option<Task<()>>,
    plan: Option<Arc<Archive>>,
    message: Option<String>,
}

impl Gitok {
    pub(super) fn archive(
        &self,
        oid: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Panel>> {
        let repo = self.navigation.repo()?.clone();
        if !self.reviewing(&repo, oid) || w.has_active_dialog(cx) || self.operations.is_closing() {
            return None;
        }
        let owner = cx.weak_entity();
        let panel = cx.new(|cx| {
            let input = cx.new(|cx| InputState::new(w, cx));
            input.update(cx, |i, cx| i.set_value(oid.to_string(), w, cx));
            Panel {
                repo,
                owner,
                session: self.project.session.clone(),
                input,
                plan: None,
                task: None,
                message: None,
            }
        });
        let content = panel.clone();
        w.open_dialog(cx, move |d, w, _| {
            d.title(text::TITLE)
                .width(w.viewport_size().width * 0.72)
                .centered()
                .child(content.clone())
        });
        panel.update(cx, |p, cx| p.review(cx));
        Some(panel)
    }
}
impl Panel {
    fn review(&mut self, cx: &mut Context<Self>) {
        if self.task.is_some() {
            return;
        }
        let repo = self.repo.clone();
        let revision = typed(&self.input, cx);
        self.message = None;
        self.task = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { Archive::review(&repo, &revision) })
                .await;
            let _ = this.update(cx, |p, cx| {
                p.task = None;
                match result {
                    Ok(plan) => p.plan = Some(Arc::new(plan)),
                    Err(e) => p.message = Some(e.to_string()),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
    fn current(&self, cx: &Context<Self>) -> bool {
        self.owner.upgrade().is_some_and(|owner| {
            let app = owner.read(cx);
            Arc::ptr_eq(&self.session, &app.project.session)
                && app.navigation.repo() == Some(&self.repo)
        })
    }
    fn choose(&mut self, cx: &mut Context<Self>) {
        let Some(plan) = &self.plan else {
            return;
        };
        let name = format!("source-{}.zip", &plan.commit().oid[..10]);
        let home = std::env::home_dir().unwrap_or_else(std::env::temp_dir);
        let picker = cx.prompt_for_new_path(&home, Some(&name));
        self.task = Some(cx.spawn(async move |this, cx| {
            let result = picker.await;
            let _ = this.update(cx, |p, cx| {
                p.task = None;
                match result {
                    Ok(Ok(Some(path))) => p.save(path, cx),
                    Ok(Err(e)) => p.message = Some(e.to_string()),
                    _ => {}
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
    pub(super) fn save(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let Some(plan) = self.plan.clone() else {
            return;
        };
        if self.task.is_some() {
            return;
        }
        if !self.current(cx) {
            self.message = Some(text::CHANGED.into());
            cx.notify();
            return;
        }
        self.message = None;
        self.task = Some(cx.spawn(async move |this, cx| {
            let result = cx.background_spawn(async move { plan.save(&path) }).await;
            let _ = this.update(cx, |p, cx| {
                p.task = None;
                p.message = Some(match result {
                    Ok(()) => text::SAVED.into(),
                    Err(e) => e.to_string(),
                });
                cx.notify();
            });
        }));
        cx.notify();
    }
    #[cfg(not(feature = "production"))]
    pub(super) fn ready(&self) -> Option<bool> {
        self.task.is_none().then(|| {
            self.plan.is_some() && self.message.as_deref().is_none_or(|s| s == text::SAVED)
        })
    }
}
impl Render for Panel {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = v_flex()
            .text_sm()
            .gap_2()
            .child(self.repo.display().to_string())
            .child(text::HELP)
            .children(self.message.clone());
        if self.task.is_some() {
            return body.child(controls::LOADING);
        }
        let Some(plan) = &self.plan else {
            return body
                .child(text::REVISION)
                .child(Input::new(&self.input).aria_label(text::REVISION))
                .child(
                    primary_button("review", text::REVIEW, true, cx)
                        .on_click(cx.listener(|p, _, _, cx| p.review(cx))),
                );
        };
        body = body
            .child(plan.commit().oid.clone())
            .child(plan.commit().subject.clone());
        if plan.submodules().is_empty() {
            body = body.child(text::NONE);
        } else {
            let mut rows = v_flex()
                .gap_1()
                .id("excluded-submodules")
                .max_h(w.viewport_size().height * 0.26)
                .overflow_y_scroll();
            for (path, oid) in plan.submodules() {
                rows = rows.child(format!("{} · {}", path.display(), &oid[..10]));
            }
            body = body.child(text::EXCLUDED).child(rows);
        }
        body.child(
            h_flex()
                .gap_2()
                .child(
                    button("revision", text::REVISION, true, cx).on_click(cx.listener(
                        |p, _, _, cx| {
                            p.plan = None;
                            p.message = None;
                            cx.notify();
                        },
                    )),
                )
                .child(
                    primary_button("save", text::SAVE, true, cx)
                        .on_click(cx.listener(|p, _, _, cx| p.choose(cx))),
                ),
        )
    }
}
