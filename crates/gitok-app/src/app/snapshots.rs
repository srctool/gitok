use super::{Gitok, operations::typed};
use crate::{
    components::{button, primary_button},
    i18n::{controls, snapshots as text},
    platform::folders,
};
use gitok_core::snapshots::{self, Preview, Snapshot};
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, StatefulInteractiveElement as _, Styled as _, Task, WeakEntity, Window,
    component::{
        WindowExt as _, h_flex,
        input::{Input, InputState},
        v_flex,
    },
    div,
};
use std::{collections::BTreeSet, path::PathBuf, sync::Arc};

pub(super) struct Panel {
    owner: WeakEntity<Gitok>,
    session: Arc<()>,
    roots: Vec<PathBuf>,
    name: Entity<InputState>,
    excluded: BTreeSet<PathBuf>,
    items: Vec<(Arc<Snapshot>, String)>,
    preview: Option<(Arc<Preview>, String)>,
    loading: Option<Task<()>>,
    note: Option<String>,
}

impl Gitok {
    pub(super) fn snapshots(
        &self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Panel>> {
        if w.has_active_dialog(cx) || self.operations.is_closing() {
            return None;
        }
        let roots = self
            .project
            .workspace()?
            .repos
            .iter()
            .filter(|r| r.depth == 0)
            .map(|r| r.path.clone())
            .collect();
        let owner = cx.weak_entity();
        let name = cx.new(|cx| InputState::new(w, cx).placeholder(text::NAME));
        let panel = cx.new(|cx| {
            cx.observe(&name, |_, _, cx| cx.notify()).detach();
            Panel {
                owner,
                session: self.project.session.clone(),
                roots,
                name,
                excluded: BTreeSet::new(),
                items: vec![],
                preview: None,
                loading: None,
                note: None,
            }
        });
        let content = panel.clone();
        w.open_dialog(cx, move |d, w, _| {
            d.title(text::TITLE)
                .width(w.viewport_size().width * 0.85)
                .centered()
                .child(content.clone())
        });
        panel.update(cx, |v, cx| v.load(false, cx));
        Some(panel)
    }
}

impl Panel {
    #[cfg(not(feature = "production"))]
    pub(super) fn state(&self) -> Option<(usize, bool)> {
        self.loading
            .is_none()
            .then_some((self.items.len(), self.preview.is_some()))
    }
    #[cfg(not(feature = "production"))]
    pub(super) fn sample(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.name
            .update(cx, |n, cx| n.set_value("Before refactor", w, cx));
        self.review(cx);
    }

    fn current(&self, cx: &Context<Self>) -> bool {
        self.owner
            .upgrade()
            .is_some_and(|app| Arc::ptr_eq(&self.session, &app.read(cx).project.session))
    }

    pub(super) fn load(&mut self, save: bool, cx: &mut Context<Self>) {
        if self.loading.is_some() {
            return;
        }
        if save && !self.current(cx) {
            self.note = Some(text::MOVED.into());
            cx.notify();
            return;
        }
        let plan = if save {
            self.preview.as_ref().map(|(plan, _)| plan.clone())
        } else {
            None
        };
        let roots = self.roots.clone();
        self.note = None;
        self.loading = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    let folder = folders::settings().ok_or(text::NO_FOLDER)?;
                    if let Some(plan) = plan {
                        plan.save(&folder).map_err(|e| e.to_string())?;
                    }
                    let items = snapshots::list(&folder, &roots)
                        .map_err(|e| e.to_string())?
                        .into_iter()
                        .map(|s| {
                            let label = text::label(&s, s.bytes());
                            (Arc::new(s), label)
                        })
                        .collect();
                    Ok::<_, String>(items)
                })
                .await;
            let _ = this.update(cx, |p, cx| {
                p.loading = None;
                p.preview = None;
                match result {
                    Ok(items) => {
                        p.items = items;
                        if save {
                            p.note = Some(text::SAVED.into());
                            p.excluded.clear();
                        }
                    }
                    Err(e) => p.note = Some(e),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn review(&mut self, cx: &mut Context<Self>) {
        if self.loading.is_some() {
            return;
        }
        if !self.current(cx) {
            self.note = Some(text::MOVED.into());
            cx.notify();
            return;
        }
        let (roots, name, excluded) = (
            self.roots.clone(),
            typed(&self.name, cx),
            self.excluded.clone(),
        );
        self.note = None;
        self.preview = None;
        self.loading = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    Preview::review(&roots, &name, excluded).map(|p| {
                        let label = text::label(p.snapshot(), p.snapshot().bytes());
                        (Arc::new(p), label)
                    })
                })
                .await;
            let _ = this.update(cx, |p, cx| {
                p.loading = None;
                match result {
                    Ok(plan) => p.preview = Some(plan),
                    Err(e) => p.note = Some(e.to_string()),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
}

impl Render for Panel {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = v_flex().gap_2().text_sm().children(self.note.clone());
        if self.loading.is_some() {
            return body.child(controls::LOADING);
        }
        let mut list = v_flex()
            .id("snapshots")
            .gap_2()
            .max_h(w.viewport_size().height * 0.45)
            .overflow_y_scroll();
        if let Some((plan, label)) = &self.preview {
            let mut index = 0usize;
            for repo in plan.snapshot().repos() {
                list = list
                    .child(text::repo(repo))
                    .children(repo.skipped.clone())
                    .children(repo.pointers.iter().map(text::pointer));
                for (path, staged, deleted) in repo.entries() {
                    let file = repo.path.join(path);
                    list = list.child(
                        h_flex()
                            .gap_2()
                            .child(div().flex_1().child(text::entry(path, staged, deleted)))
                            .child(
                                button(("exclude", index), text::EXCLUDE, true, cx).on_click(
                                    cx.listener(move |p, _, _, cx| {
                                        p.excluded.insert(file.clone());
                                        p.review(cx);
                                    }),
                                ),
                            ),
                    );
                    index += 1;
                }
            }
            let mut controls =
                h_flex()
                    .gap_2()
                    .child(button("back", text::BACK, true, cx).on_click(cx.listener(
                        |p, _, _, cx| {
                            p.preview = None;
                            p.excluded.clear();
                            cx.notify();
                        },
                    )));
            if !self.excluded.is_empty() {
                controls = controls.child(button("reset", text::RESET, true, cx).on_click(
                    cx.listener(|p, _, _, cx| {
                        p.excluded.clear();
                        p.review(cx);
                    }),
                ));
            }
            body = body.child(label.clone()).child(list).child(
                controls.child(
                    primary_button("save", text::SAVE, true, cx)
                        .on_click(cx.listener(|p, _, _, cx| p.load(true, cx))),
                ),
            );
        } else {
            body = body.child(text::NOTE).child(
                h_flex()
                    .gap_2()
                    .child(div().flex_1().child(Input::new(&self.name)))
                    .child(
                        primary_button(
                            "review",
                            text::PREVIEW,
                            !typed(&self.name, cx).is_empty(),
                            cx,
                        )
                        .on_click(cx.listener(|p, _, _, cx| p.review(cx))),
                    ),
            );
            if self.items.is_empty() {
                list = list.child(text::EMPTY);
            }
            for (_, label) in &self.items {
                list = list.child(label.clone());
            }
            body = body.child(list);
        }
        body
    }
}
