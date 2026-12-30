use super::{Gitok, operations::typed, queue::Action};
use crate::{
    components::{button, primary_button},
    i18n::{controls, lfs as text},
};
use gitok_core::{
    git_tools::LFS,
    lfs::{Operation, Status},
};
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, StatefulInteractiveElement as _, Styled as _, Task, WeakEntity, Window,
    component::{
        WindowExt as _,
        dialog::DialogId,
        h_flex,
        input::{Input, InputState},
        v_flex,
    },
    div,
};
use std::{path::PathBuf, sync::Arc};

pub(super) struct Panel {
    owner: WeakEntity<Gitok>,
    repo: PathBuf,
    session: Arc<()>,
    program: PathBuf,
    id: Option<DialogId>,
    pattern: Entity<InputState>,
    task: Option<Task<()>>,
    status: Option<Arc<Status>>,
    choice: Option<Operation>,
    message: Option<String>,
}

impl Gitok {
    pub(super) fn lfs(&self, w: &mut Window, cx: &mut Context<Self>) -> Option<Entity<Panel>> {
        if w.has_active_dialog(cx) || self.operations.is_closing() {
            return None;
        }
        let repo = self.navigation.repo()?.clone();
        let program = self.settings.tool(&repo, LFS)?.to_owned();
        let owner = cx.weak_entity();
        let panel = cx.new(|cx: &mut Context<Panel>| {
            let pattern = cx.new(|cx| InputState::new(w, cx).placeholder(text::PATTERN));
            let path = repo.clone();
            let tool = program.clone();
            let task = cx.spawn(async move |this, cx| {
                let result = cx
                    .background_spawn(async move { Status::read(&path, &tool) })
                    .await;
                let _ = this.update(cx, |p, cx| {
                    p.task = None;
                    match result {
                        Ok(status) => p.status = Some(Arc::new(status)),
                        Err(e) => p.message = Some(e.to_string()),
                    }
                    cx.notify();
                });
            });
            Panel {
                owner,
                session: self.project.session.clone(),
                repo,
                program,
                id: None,
                pattern,
                task: Some(task),
                status: None,
                choice: None,
                message: None,
            }
        });
        let content = panel.clone();
        let id = w.open_dialog(cx, move |d, w, _| {
            d.title(text::TITLE)
                .width(w.viewport_size().width * 0.80)
                .centered()
                .child(content.clone())
        });
        panel.update(cx, |p, _| p.id = Some(id));
        Some(panel)
    }
}

impl Panel {
    fn current(&self, cx: &Context<Self>) -> Option<Entity<Gitok>> {
        let owner = self.owner.upgrade()?;
        let app = owner.read(cx);
        (Arc::ptr_eq(&app.project.session, &self.session)
            && app.navigation.repo() == Some(&self.repo)
            && app.settings.tool(&self.repo, LFS) == Some(self.program.as_path()))
        .then_some(owner)
    }
    fn track(&mut self, cx: &mut Context<Self>) {
        self.message = None;
        match Status::pattern(&typed(&self.pattern, cx)) {
            Ok(operation) => self.choice = Some(operation),
            Err(e) => self.message = Some(e.to_string()),
        }
        cx.notify();
    }
    pub(super) fn submit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(owner) = self.current(cx) else {
            return;
        };
        let (Some(plan), Some(choice)) = (self.status.clone(), self.choice.clone()) else {
            return;
        };
        let Some(id) = self.id.take() else {
            return;
        };
        w.close_dialog_by_id(id, cx);
        owner.update(cx, |app, cx| {
            app.act(self.repo.clone(), Action::Lfs(plan, choice), w, cx)
        });
    }
    #[cfg(not(feature = "production"))]
    pub(super) fn sample(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.task.is_some() {
            return false;
        }
        if self.status.is_none() {
            crate::check::fail(self.message.as_deref().unwrap_or(text::SETUP));
        }
        self.pattern.update(cx, |f, cx| f.set_value("*.dat", w, cx));
        self.track(cx);
        true
    }
}

impl Render for Panel {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = v_flex()
            .text_sm()
            .gap_2()
            .child(self.repo.display().to_string())
            .children(self.message.clone());
        if self.current(cx).is_none() {
            return body.child(text::MOVED);
        }
        if self.task.is_some() {
            return body.child(controls::LOADING);
        }
        let Some(status) = &self.status else {
            return body.child(text::SETUP);
        };
        if let Some(choice) = &self.choice {
            let label = match choice {
                Operation::Track(pattern) => {
                    body = body.child(text::HELP).child(pattern.clone());
                    text::CONFIRM
                }
                Operation::Fetch(index) => {
                    let Some(remote) = status.destinations().nth(*index) else {
                        return body.child(text::MOVED);
                    };
                    body = body
                        .child(text::DOWNLOAD)
                        .child(remote.to_owned())
                        .children(status.head.clone())
                        .child(
                            v_flex()
                                .id("locations")
                                .max_h(w.viewport_size().height * 0.22)
                                .overflow_y_scroll()
                                .children(status.locations()),
                        );
                    text::GET
                }
            };
            return body.child(
                h_flex()
                    .gap_2()
                    .child(
                        button("back", controls::BACK, true, cx).on_click(cx.listener(
                            |p, _, _, cx| {
                                p.choice = None;
                                cx.notify();
                            },
                        )),
                    )
                    .child(
                        primary_button("confirm", label, true, cx)
                            .on_click(cx.listener(|p, _, w, cx| p.submit(w, cx))),
                    ),
            );
        }
        let mut rows = v_flex()
            .id("lfs-status")
            .gap_2()
            .max_h(w.viewport_size().height * 0.38)
            .overflow_y_scroll();
        if status.head.is_some() {
            for (i, destination) in status.destinations().enumerate() {
                rows =
                    rows.child(
                        h_flex()
                            .gap_2()
                            .child(div().flex_1().child(destination.to_owned()))
                            .child(button(("fetch", i), text::FETCH, true, cx).on_click(
                                cx.listener(move |p, _, _, cx| {
                                    p.choice = Some(Operation::Fetch(i));
                                    p.message = None;
                                    cx.notify();
                                }),
                            )),
                    );
            }
        }
        rows = rows.child(status.patterns.clone());
        if status.files.is_empty() {
            rows = rows.child(text::EMPTY);
        }
        for item in &status.files {
            rows = rows.child(text::file(item));
        }
        body.child(rows)
            .child(Input::new(&self.pattern).aria_label(text::PATTERN))
            .child(
                button("track", text::TRACK, true, cx)
                    .on_click(cx.listener(|p, _, _, cx| p.track(cx))),
            )
    }
}
