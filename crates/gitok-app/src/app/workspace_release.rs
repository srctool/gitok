use super::{
    Gitok,
    operations::typed,
    queue::{Action, Job, Outcome},
    release::Draft,
};
use crate::{
    components::{button, primary_button},
    i18n::{controls, release, workspace_release as text},
};
use gitok_core::{GitError, RemoteEntry, release::Release};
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
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

struct Receipt {
    path: PathBuf,
    name: String,
    oid: String,
    original: std::sync::Weak<Release>,
    remote: Option<RemoteEntry>,
    result: Result<(), String>,
}

#[derive(Default)]
pub(super) struct Book(Vec<Receipt>);
impl Book {
    pub(super) fn record(&mut self, job: &Job, result: &Result<Outcome, GitError>) -> bool {
        let (plan, remote) = match &job.action {
            Action::CreateTag(p) => (p, None),
            Action::PublishTag(p, i) => (p, p.destination(*i)),
            _ => return false,
        };
        self.0
            .retain(|r| r.path != job.repo || r.name != plan.name() || r.remote.as_ref() != remote);
        self.0.push(Receipt {
            path: job.repo.clone(),
            name: plan.name().into(),
            oid: plan.tag_object().unwrap_or(&plan.commit().oid).to_owned(),
            original: Arc::downgrade(plan),
            remote: remote.cloned(),
            result: result.as_ref().map(|_| ()).map_err(|e| {
                gitok_core::redact_diagnostic(&e.to_string())
                    .chars()
                    .take(512)
                    .collect()
            }),
        });
        true
    }
    fn find(
        &self,
        path: &Path,
        plan: &Release,
        remote: Option<&RemoteEntry>,
    ) -> Option<&Result<(), String>> {
        self.0
            .iter()
            .find(|r| {
                r.path == path
                    && r.name == plan.name()
                    && r.oid == plan.tag_object().unwrap_or(&plan.commit().oid)
                    && (remote.is_some()
                        || std::ptr::eq(r.original.as_ptr(), plan)
                        || r.result.is_err())
                    && r.remote.as_ref() == remote
            })
            .map(|r| &r.result)
    }
}

struct Row {
    path: PathBuf,
    version: Entity<InputState>,
    previous: Entity<InputState>,
    plan: Option<Result<Arc<Release>, String>>,
    draft: Option<Entity<Draft>>,
    remote: Option<usize>,
}
pub(super) struct Panel {
    owner: WeakEntity<Gitok>,
    session: Arc<()>,
    rows: Vec<Row>,
    reading: Option<Task<()>>,
    reviewed: bool,
    note: Option<String>,
}

impl Gitok {
    pub(super) fn workspace_release(
        &self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Panel>> {
        if w.has_active_dialog(cx) || self.operations.is_closing() {
            return None;
        }
        let owner = cx.entity();
        let repos = &self.project.workspace()?.repos;
        let panel = cx.new(|cx: &mut Context<Panel>| {
            cx.observe(&owner, |_, _, cx| cx.notify()).detach();
            let rows = repos
                .iter()
                .map(|node| {
                    let [version, previous] = [text::VERSION, text::BASE]
                        .map(|hint| cx.new(|cx| InputState::new(w, cx).placeholder(hint)));
                    Row {
                        path: node.path.clone(),
                        version,
                        previous,
                        plan: None,
                        draft: None,
                        remote: None,
                    }
                })
                .collect();
            Panel {
                owner: owner.downgrade(),
                session: self.project.session.clone(),
                rows,
                reading: None,
                reviewed: false,
                note: None,
            }
        });
        let content = panel.clone();
        w.open_dialog(cx, move |d, w, _| {
            d.title(text::TITLE)
                .width(w.viewport_size().width * 0.88)
                .centered()
                .child(content.clone())
        });
        Some(panel)
    }
}

impl Panel {
    pub(super) fn review(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.reading.is_some() {
            return;
        }
        let mut selected = vec![];
        for (i, r) in self.rows.iter_mut().enumerate() {
            r.plan = None;
            r.remote = None;
            let version = typed(&r.version, cx);
            if !version.is_empty() {
                selected.push((i, r.path.clone(), version, typed(&r.previous, cx)));
            }
        }
        self.note = None;
        if selected.is_empty() {
            self.note = Some(text::EMPTY.into());
            cx.notify();
            return;
        }
        self.reviewed = true;
        self.reading = Some(cx.spawn_in(w, async move |this, cx| {
            for (i, path, version, base) in selected {
                let plan = cx
                    .background_spawn(async move {
                        Release::workspace(&path, &version, &base)
                            .map(Arc::new)
                            .map_err(|e| e.to_string())
                    })
                    .await;
                if this
                    .update_in(cx, |p, w, cx| {
                        let row = &mut p.rows[i];
                        if let Ok(plan) = &plan {
                            Draft::bind(
                                &mut row.draft,
                                &p.owner,
                                &p.session,
                                &row.path,
                                plan.clone(),
                                w,
                                cx,
                            );
                        }
                        row.plan = Some(plan);
                        cx.notify();
                    })
                    .is_err()
                {
                    return;
                }
            }
            let _ = this.update(cx, |p, cx| {
                p.reading = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn choose(&mut self, i: usize, j: usize, cx: &mut Context<Self>) {
        if let Some(r) = self.rows.get_mut(i)
            && let Some(Ok(plan)) = &r.plan
            && plan.destination(j).is_some()
        {
            r.remote = Some(j);
            cx.notify();
        }
    }

    pub(super) fn submit(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        if !self.reviewed || self.reading.is_some() {
            return;
        }
        let Some(r) = self.rows.get(i) else { return };
        let Some(Ok(plan)) = &r.plan else { return };
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let app = owner.read(cx);
        if !Arc::ptr_eq(&self.session, &app.project.session) || !app.project.contains(&r.path) {
            self.note = Some(text::CHANGED.into());
            cx.notify();
            return;
        }
        let remote = r.remote.and_then(|j| plan.destination(j));
        if app
            .releases
            .find(&r.path, plan, remote)
            .is_some_and(Result::is_ok)
        {
            return;
        }
        let action = match (plan.exists(), r.remote) {
            (false, None) => Action::CreateTag(plan.clone()),
            (true, Some(j)) if remote.is_some() => Action::PublishTag(plan.clone(), j),
            _ => return,
        };
        if let Some(reason) = app.refusal_of(&r.path, &action) {
            self.note = Some(reason.to_owned());
            cx.notify();
            return;
        }
        self.note = None;
        owner.update(cx, |app, cx| app.act(r.path.clone(), action, w, cx));
        self.rows[i].remote = None;
        cx.notify();
    }

    #[cfg(not(feature = "production"))]
    pub(super) fn sample(&mut self, paths: &[&Path], w: &mut Window, cx: &mut Context<Self>) {
        for r in &self.rows {
            if paths.contains(&r.path.as_path()) {
                r.version
                    .update(cx, |field, cx| field.set_value("v2", w, cx));
            }
        }
        self.review(w, cx);
    }
    #[cfg(not(feature = "production"))]
    pub(super) fn state(&self, path: &Path) -> Option<(usize, bool, bool)> {
        if self.reading.is_some() {
            return None;
        }
        let i = self.rows.iter().position(|r| r.path == path)?;
        let item = self.rows[i].plan.as_ref()?;
        Some((i, item.is_ok(), item.as_ref().is_ok_and(|p| p.exists())))
    }
    #[cfg(not(feature = "production"))]
    pub(super) fn draft(&self, i: usize) -> Entity<Draft> {
        self.rows[i].draft.clone().unwrap()
    }
    #[cfg(not(feature = "production"))]
    pub(super) fn published(&self, i: usize, cx: &gpui_kit::App) -> bool {
        let row = &self.rows[i];
        let Some(Ok(plan)) = &row.plan else {
            return false;
        };
        self.owner.upgrade().is_some_and(|app| {
            app.read(cx)
                .releases
                .find(&row.path, plan, plan.destination(0))
                .is_some_and(Result::is_ok)
        })
    }
}

impl Render for Panel {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = v_flex()
            .gap_2()
            .text_sm()
            .child(text::HELP)
            .children(self.note.clone());
        let Some(owner) = self.owner.upgrade() else {
            return body;
        };
        let app = owner.read(cx);
        if !Arc::ptr_eq(&self.session, &app.project.session) {
            return body.child(text::CHANGED);
        }
        let ready = self.reading.is_none();
        let mut list = v_flex()
            .gap_3()
            .id("release-plan")
            .max_h(w.viewport_size().height * 0.55)
            .overflow_y_scroll();
        for (i, r) in self.rows.iter().enumerate() {
            let mut row = v_flex().gap_1().child(r.path.display().to_string());
            if !self.reviewed {
                list = list.child(
                    row.child(
                        h_flex()
                            .gap_2()
                            .child(div().flex_1().child(Input::new(&r.version)))
                            .child(div().flex_1().child(Input::new(&r.previous))),
                    ),
                );
                continue;
            }
            let plan = match &r.plan {
                None => continue,
                Some(Err(e)) => {
                    list = list.child(row.child(e.clone()));
                    continue;
                }
                Some(Ok(plan)) => plan,
            };
            row = row
                .child(release::range(plan))
                .child(text::target(
                    &plan.commit().oid,
                    plan.pointer_count().unwrap_or_default(),
                ))
                .children(r.draft.clone());
            let kind = if plan.exists() {
                super::queue::Kind::Push
            } else {
                super::queue::Kind::Config
            };
            if app.operations.is_doing(&r.path, kind) {
                list = list.child(row.child(text::RUNNING));
                continue;
            }
            if plan.exists() {
                row = row.child(text::EXISTS);
                if plan.destinations().next().is_none() {
                    row = row.child(release::NONE);
                }
                for (j, label) in plan.destinations().enumerate() {
                    let receipt = app.releases.find(&r.path, plan, plan.destination(j));
                    let mut line = h_flex().gap_2().child(div().flex_1().child(label));
                    if let Some(Err(e)) = receipt {
                        row = row.child(text::failure(e));
                    }
                    line = if receipt.is_some_and(Result::is_ok) {
                        line.child(text::PUBLISHED)
                    } else if r.remote == Some(j) {
                        row = row.child(release::WARNING);
                        line.child(
                            primary_button(("push", i), release::PUBLISH, ready, cx)
                                .on_click(cx.listener(move |p, _, w, cx| p.submit(i, w, cx))),
                        )
                    } else {
                        line.child(
                            button(
                                gpui_kit::SharedString::from(format!("select-{i}-{j}")),
                                release::CHOOSE,
                                ready,
                                cx,
                            )
                            .on_click(cx.listener(move |p, _, _, cx| p.choose(i, j, cx))),
                        )
                    };
                    row = row.child(line);
                }
            } else {
                let receipt = app.releases.find(&r.path, plan, None);
                if receipt.is_some_and(Result::is_ok) {
                    row = row.child(text::CREATED);
                } else {
                    row = row
                        .child(match receipt {
                            Some(Err(e)) => text::failure(e),
                            _ => text::NEW.into(),
                        })
                        .child(
                            primary_button(("create", i), release::CREATE, ready, cx)
                                .on_click(cx.listener(move |p, _, w, cx| p.submit(i, w, cx))),
                        );
                }
            }
            list = list.child(row);
        }
        if !ready {
            return body.child(list).child(controls::LOADING);
        }
        let mut buttons = h_flex().gap_2();
        if self.reviewed {
            buttons = buttons.child(button("edit", text::AGAIN, true, cx).on_click(cx.listener(
                |p, _, _, cx| {
                    p.reviewed = false;
                    p.note = None;
                    cx.notify();
                },
            )));
        }
        body.child(list).child(
            buttons.child(
                primary_button("review", text::REVIEW, true, cx)
                    .on_click(cx.listener(|p, _, w, cx| p.review(w, cx))),
            ),
        )
    }
}
