use super::{Gitok, operations::typed, queue::Action};
use crate::{
    components::{button, combobox, primary_button},
    i18n::{controls, snapshots as text},
    platform::folders,
};
use gitok_core::snapshots::{self, Limits, Preview, Restore, Snapshot};
use gpui_kit::component::{
    dialog::DialogId,
    diff::{Diff, DiffMode, DiffState},
};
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

struct Comparison {
    name: String,
    rows: Vec<(PathBuf, Result<Arc<Restore>, String>)>,
    diff: Option<(String, Entity<DiffState>)>,
}

enum Update {
    List,
    Save(Arc<Preview>),
    Delete(Arc<Snapshot>),
    Settings(Limits, Limits),
}

pub(super) struct Panel {
    pub(super) limits: Limits,
    pub(super) editing: Option<Limits>,
    bytes: usize,
    delete: Option<usize>,
    id: Option<DialogId>,
    comparison: Option<Comparison>,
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
                id: None,
                limits: Limits::default(),
                editing: None,
                bytes: 0,
                delete: None,
                comparison: None,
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
        let id = w.open_dialog(cx, move |d, w, _| {
            d.title(text::TITLE)
                .width(w.viewport_size().width * 0.85)
                .centered()
                .child(content.clone())
        });
        panel.update(cx, |v, cx| {
            v.id = Some(id);
            v.load(false, cx);
        });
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
    pub(super) fn ready_row(&self, path: &std::path::Path) -> Option<usize> {
        self.comparison.as_ref()?.rows.iter().position(|(r, plan)| {
            r == path && plan.as_ref().is_ok_and(|p| !p.differences().is_empty())
        })
    }
    #[cfg(not(feature = "production"))]
    pub(super) fn sample(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.name
            .update(cx, |n, cx| n.set_value("Before refactor", w, cx));
        self.review(cx);
    }

    pub(super) fn compare(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.loading.is_some() || !self.current(cx) {
            return;
        }
        let Some((snapshot, _)) = self.items.get(index) else {
            return;
        };
        self.delete = None;
        let snapshot = snapshot.clone();
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let Some(workspace) = owner.read(cx).project.workspace() else {
            return;
        };
        let paths = workspace
            .repos
            .iter()
            .map(|r| r.path.clone())
            .collect::<BTreeSet<_>>();
        self.note = None;
        self.loading = Some(cx.spawn(async move |this, cx| {
            let comparison = cx
                .background_spawn(async move {
                    let folder = folders::settings();
                    let rows = snapshot
                        .repos()
                        .iter()
                        .enumerate()
                        .map(|(i, repo)| {
                            let plan = if !paths.contains(&repo.path) {
                                Err(text::MOVED.to_string())
                            } else if let Some(folder) = &folder {
                                Restore::review(folder, snapshot.clone(), i)
                                    .map(Arc::new)
                                    .map_err(|e| e.to_string())
                            } else {
                                Err(text::NO_FOLDER.into())
                            };
                            (repo.path.clone(), plan)
                        })
                        .collect();
                    Comparison {
                        name: snapshot.name().into(),
                        rows,
                        diff: None,
                    }
                })
                .await;
            let _ = this.update(cx, |p, cx| {
                p.comparison = Some(comparison);
                p.loading = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn inspect(&mut self, row: usize, i: usize, staged: bool, cx: &mut Context<Self>) {
        let Some((_, Ok(plan))) = self.comparison.as_ref().and_then(|c| c.rows.get(row)) else {
            return;
        };
        let plan = plan.clone();
        self.note = None;
        self.loading = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    let path = &plan.differences()[i].path;
                    let (a, b) = plan.contents(i, staged).ok_or(text::MOVED)?;
                    let title = format!(
                        "{} · {}",
                        path.display(),
                        if staged { text::INDEX } else { text::WORKING }
                    );
                    let files = if a == b {
                        vec![]
                    } else {
                        super::compare_files::compare_text(a, b, path, path)?
                    };
                    Ok::<_, String>((title, files))
                })
                .await;
            let _ = this.update(cx, |p, cx| {
                p.loading = None;
                match result {
                    Ok((title, files)) if !files.is_empty() => {
                        if let Some(comparison) = &mut p.comparison {
                            comparison.diff = Some((
                                title,
                                cx.new(|cx| DiffState::new(files, cx).with_mode(DiffMode::Split)),
                            ));
                        }
                    }
                    Ok(_) => p.note = Some(text::MODE.into()),
                    Err(e) => p.note = Some(e),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn restore(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        if self.loading.is_some() || !self.current(cx) {
            return;
        }
        let Some((repo, Ok(plan))) = self.comparison.as_ref().and_then(|c| c.rows.get(i)) else {
            return;
        };
        if plan.differences().is_empty() {
            return;
        }
        let Some(id) = self.id.take() else { return };
        w.close_dialog_by_id(id, cx);
        let _ = self.owner.update(cx, |app, cx| {
            if app.project.contains(repo) {
                app.act(repo.clone(), Action::RestoreSnapshot(plan.clone()), w, cx);
            }
        });
    }

    fn current(&self, cx: &Context<Self>) -> bool {
        self.owner
            .upgrade()
            .is_some_and(|app| Arc::ptr_eq(&self.session, &app.read(cx).project.session))
    }

    pub(super) fn load(&mut self, save: bool, cx: &mut Context<Self>) {
        let request = if save {
            let Some((plan, _)) = &self.preview else {
                return;
            };
            Update::Save(plan.clone())
        } else {
            Update::List
        };
        self.refresh(request, cx);
    }

    pub(super) fn remove(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some((item, _)) = self.items.get(i) else {
            return;
        };
        if self.delete == Some(i) {
            self.refresh(Update::Delete(item.clone()), cx);
        } else {
            self.delete = Some(i);
            cx.notify();
        }
    }

    pub(super) fn apply(&mut self, cx: &mut Context<Self>) {
        if let Some(next) = self.editing {
            self.refresh(Update::Settings(self.limits, next), cx);
        }
    }

    fn refresh(&mut self, request: Update, cx: &mut Context<Self>) {
        if self.loading.is_some() {
            return;
        }
        if !matches!(request, Update::List) && !self.current(cx) {
            self.note = Some(text::MOVED.into());
            cx.notify();
            return;
        }
        self.editing = None;
        self.delete = None;
        let save = matches!(request, Update::Save(_));
        let roots = self.roots.clone();
        self.note = None;
        self.loading = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    let folder = folders::settings().ok_or(text::NO_FOLDER)?;
                    match request {
                        Update::List => Ok(()),
                        Update::Save(plan) => plan.save(&folder),
                        Update::Delete(item) => snapshots::remove(&folder, &item),
                        Update::Settings(old, new) => {
                            snapshots::set_limits(&folder, &roots, old, new)
                        }
                    }
                    .map_err(|e| e.to_string())?;
                    let storage = snapshots::storage(&folder, &roots).map_err(|e| e.to_string())?;
                    let items = storage
                        .items
                        .into_iter()
                        .map(|s| {
                            let label = text::label(&s, s.bytes());
                            (Arc::new(s), label)
                        })
                        .collect();
                    Ok::<_, String>((items, storage.limits, storage.bytes))
                })
                .await;
            let _ = this.update(cx, |p, cx| {
                p.loading = None;
                p.preview = None;
                match result {
                    Ok((items, limits, bytes)) => {
                        p.limits = limits;
                        p.bytes = bytes;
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
        self.delete = None;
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
        if let Some(selected) = self.editing {
            return body
                .child(text::EXPIRE)
                .child(
                    h_flex()
                        .gap_2()
                        .child(text::DAYS)
                        .child(combobox(
                            text::DAYS,
                            snapshots::DAYS.map(|n| (n, text::days(n).into(), n == selected.days)),
                            text::DAYS,
                            cx,
                            |p, n, _, cx| {
                                if let Some(l) = &mut p.editing {
                                    l.days = n;
                                }
                                cx.notify();
                            },
                        ))
                        .child(text::SPACE)
                        .child(combobox(
                            text::SPACE,
                            snapshots::MIB.map(|n| (n, text::space(n).into(), n == selected.mib)),
                            text::SPACE,
                            cx,
                            |p, n, _, cx| {
                                if let Some(l) = &mut p.editing {
                                    l.mib = n;
                                }
                                cx.notify();
                            },
                        )),
                )
                .child(
                    h_flex()
                        .gap_2()
                        .child(button("back", text::BACK, true, cx).on_click(cx.listener(
                            |p, _, _, cx| {
                                p.editing = None;
                                cx.notify();
                            },
                        )))
                        .child(
                            primary_button("apply", text::APPLY, selected != self.limits, cx)
                                .on_click(cx.listener(|p, _, _, cx| p.apply(cx))),
                        ),
                );
        }
        let mut list = v_flex()
            .id("snapshots")
            .gap_2()
            .max_h(w.viewport_size().height * 0.45)
            .overflow_y_scroll();
        if let Some(comparison) = &self.comparison {
            let back = button("back", text::BACK, true, cx).on_click(cx.listener(|p, _, _, cx| {
                p.note = None;
                if !p
                    .comparison
                    .as_mut()
                    .is_some_and(|c| c.diff.take().is_some())
                {
                    p.comparison = None;
                }
                cx.notify();
            }));
            body = body
                .child(
                    h_flex()
                        .gap_2()
                        .child(back)
                        .child(text::REVIEW_RESTORE)
                        .child(comparison.name.clone()),
                )
                .child(text::HELP);
            if let Some((label, view)) = &comparison.diff {
                return body.child(label.clone()).child(
                    div().w_full().h(w.viewport_size().height * 0.55).child(
                        Diff::new(view)
                            .header_visible(false)
                            .soft_wrap(true)
                            .size_full(),
                    ),
                );
            }
            for (row, (repo, review)) in comparison.rows.iter().enumerate() {
                list = list.child(repo.display().to_string());
                match review {
                    Err(e) => list = list.child(e.clone()),
                    Ok(plan) if plan.differences().is_empty() => list = list.child(text::CURRENT),
                    Ok(plan) => {
                        for (i, d) in plan.differences().iter().enumerate() {
                            let mut actions = h_flex()
                                .gap_2()
                                .child(div().flex_1().child(d.path.display().to_string()));
                            let key = row * 10000 + i;
                            if d.staged {
                                actions = actions.child(
                                    button(
                                        ("inspect-index", key),
                                        if d.pointer { text::LINK } else { text::INDEX },
                                        true,
                                        cx,
                                    )
                                    .on_click(
                                        cx.listener(move |p, _, _, cx| p.inspect(row, i, true, cx)),
                                    ),
                                );
                            }
                            if d.working {
                                actions = actions.child(
                                    button(
                                        ("inspect-file", key),
                                        if d.deleted {
                                            text::DELETE
                                        } else {
                                            text::WORKING
                                        },
                                        true,
                                        cx,
                                    )
                                    .on_click(
                                        cx.listener(move |p, _, _, cx| {
                                            p.inspect(row, i, false, cx)
                                        }),
                                    ),
                                );
                            }
                            list = list.child(actions);
                        }
                        list =
                            list.child(h_flex().child(
                                primary_button(("restore", row), text::RESTORE, true, cx).on_click(
                                    cx.listener(move |p, _, w, cx| p.restore(row, w, cx)),
                                ),
                            ));
                    }
                }
            }
            return body.child(list);
        }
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
            for (i, (_, label)) in self.items.iter().enumerate() {
                list = list.child(
                    h_flex()
                        .gap_2()
                        .child(div().flex_1().child(label.clone()))
                        .child(
                            button(("compare", i), text::COMPARE, true, cx)
                                .on_click(cx.listener(move |p, _, _, cx| p.compare(i, cx))),
                        )
                        .child(
                            button(
                                ("delete", i),
                                if self.delete == Some(i) {
                                    text::CONFIRM
                                } else {
                                    text::REMOVE
                                },
                                true,
                                cx,
                            )
                            .on_click(cx.listener(move |p, _, _, cx| p.remove(i, cx))),
                        ),
                );
            }
            body = body.child(list).child(
                h_flex()
                    .gap_2()
                    .child(div().flex_1().child(text::usage(self.bytes, self.limits)))
                    .child(
                        button("limits", text::LIMITS, true, cx).on_click(cx.listener(
                            |p, _, _, cx| {
                                p.delete = None;
                                p.editing = Some(p.limits);
                                cx.notify();
                            },
                        )),
                    ),
            );
        }
        body
    }
}
