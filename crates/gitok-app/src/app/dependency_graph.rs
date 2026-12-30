//! The workspace scan is depth-first. Draw each parent once and keep both
//! endpoints of every comparison pinned to the scan the user reviewed.
use super::Gitok;
use crate::{
    components::button,
    i18n::{controls, dependency_graph as text},
};
use gitok_core::{Comparison, Drift, RepoKind, RepoState, Workspace};
use gpui_kit::{
    AppContext as _, Context, Entity, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Task, WeakEntity,
    Window,
    component::{ActiveTheme as _, WindowExt as _, dialog::DialogId, h_flex, v_flex},
    div, px,
};
use std::{path::PathBuf, sync::Arc};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum State {
    Same,
    Different,
    Missing,
    Failed,
    Unborn,
}
impl State {
    fn label(self) -> &'static str {
        match self {
            Self::Same => text::SAME,
            Self::Different => text::DIFFERENT,
            Self::Missing => text::MISSING,
            Self::Failed => text::FAILED,
            Self::Unborn => text::UNBORN,
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Row {
    pub(super) path: PathBuf,
    pub(super) depth: usize,
    label: String,
    pub(super) recorded: Option<String>,
    pub(super) head: Option<String>,
    drift: Option<Drift>,
    pub(super) state: State,
    error: Option<String>,
}

impl Row {
    fn rows(workspace: &Workspace) -> Vec<Self> {
        workspace
            .repos
            .iter()
            .map(|node| {
                let (label, recorded) = match &node.kind {
                    RepoKind::Root => (node.path.display().to_string(), None),
                    RepoKind::Submodule { path, recorded, .. } => {
                        (path.display().to_string(), Some(recorded.clone()))
                    }
                };
                let head = node.status().and_then(|s| s.branch.oid.clone());
                let (state, error) = match &node.state {
                    RepoState::Uninitialized => (State::Missing, None),
                    RepoState::Failed(e) => (State::Failed, Some(e.to_string())),
                    RepoState::Ready(_) if head.is_none() => (State::Unborn, None),
                    RepoState::Ready(_) if recorded.is_some() && recorded != head => {
                        (State::Different, None)
                    }
                    RepoState::Ready(_) => (State::Same, None),
                };
                Self {
                    path: node.path.clone(),
                    depth: node.depth,
                    label,
                    recorded,
                    head,
                    drift: node.drift,
                    state,
                    error,
                }
            })
            .collect()
    }
}

pub(super) struct Panel {
    owner: WeakEntity<Gitok>,
    session: Arc<()>,
    pub(super) rows: Vec<Row>,
    id: Option<DialogId>,
    load: Option<Task<()>>,
    note: Option<String>,
}

impl Gitok {
    pub(super) fn dependency_graph(
        &self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Panel>> {
        if w.has_active_dialog(cx) || self.operations.is_closing() {
            return None;
        }
        let rows = Row::rows(self.project.workspace()?);
        let owner = cx.entity();
        let panel = cx.new(|cx: &mut Context<Panel>| {
            cx.observe(&owner, |_, _, cx| cx.notify()).detach();
            Panel {
                owner: owner.downgrade(),
                session: self.project.session.clone(),
                rows,
                id: None,
                load: None,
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
        panel.update(cx, |p, _| p.id = Some(id));
        Some(panel)
    }
}

impl Panel {
    fn current(&self, cx: &Context<Self>) -> bool {
        self.owner.upgrade().is_some_and(|owner| {
            let app = owner.read(cx);
            Arc::ptr_eq(&self.session, &app.project.session)
                && app
                    .project
                    .workspace()
                    .is_some_and(|w| Row::rows(w) == self.rows)
        })
    }

    pub(super) fn preview(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        if self.load.is_some() || !self.current(cx) {
            return;
        }
        let Some(row) = self.rows.get(i).filter(|r| r.depth == 0) else {
            return;
        };
        if !self.rows.get(i + 1).is_some_and(|r| r.depth == 1) {
            return;
        }
        let Some(id) = self.id.take() else { return };
        w.close_dialog_by_id(id, cx);
        let _ = self.owner.update(cx, |app, cx| {
            app.select(row.path.clone(), w, cx);
            app.review_sync(&row.path, w, cx);
        });
    }

    pub(super) fn compare(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        if self.load.is_some() || !self.current(cx) {
            return;
        }
        let Some(row) = self.rows.get(i) else { return };
        let (Some(before), Some(after)) = (row.recorded.clone(), row.head.clone()) else {
            return;
        };
        if before == after {
            return;
        }
        let repo = row.path.clone();
        self.note = None;
        self.load = Some(cx.spawn_in(w, async move |this, cx| {
            let path = repo.clone();
            let pair = cx
                .background_spawn(async move {
                    if gitok_core::repository_root(&path)? != path {
                        return Err(gitok_core::GitError::NotARepository(path));
                    }
                    Comparison::read(&path, &before, &after)
                })
                .await;
            let _ = this.update_in(cx, |p, w, cx| {
                p.load = None;
                if !p.current(cx) {
                    cx.notify();
                    return;
                }
                match pair {
                    Ok(pair) => {
                        let Some(id) = p.id.take() else { return };
                        w.close_dialog_by_id(id, cx);
                        let _ = p
                            .owner
                            .update(cx, |app, cx| app.compare_child(repo, Arc::new(pair), w, cx));
                    }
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
        let mut body = v_flex()
            .text_sm()
            .gap_2()
            .child(text::HELP)
            .children(self.note.clone());
        if !self.current(cx) {
            return body.child(text::MOVED);
        }
        let ready = self.load.is_none();
        if !ready {
            body = body.child(controls::LOADING);
        }
        let mut graph = v_flex()
            .id("dependency-graph")
            .gap_2()
            .max_h(w.viewport_size().height * 0.60)
            .overflow_y_scroll();
        for (i, r) in self.rows.iter().enumerate() {
            let mut line = h_flex().gap_2();
            if let Some(recorded) = &r.recorded {
                let tone = match r.state {
                    State::Different => cx.theme().warning,
                    State::Same => cx.theme().success,
                    _ => cx.theme().danger,
                };
                line = line
                    .ml(px(18. * (r.depth - 1) as f32))
                    .border_l_1()
                    .border_color(cx.theme().border)
                    .pl_2()
                    .child(div().text_color(tone).child("↳"))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(div().font_weight(FontWeight::BOLD).child(r.label.clone()))
                            .child(text::pointers(recorded, r.head.as_deref()))
                            .children(r.error.clone()),
                    )
                    .child(
                        v_flex()
                            .child(div().text_color(tone).child(r.state.label()))
                            .children(r.drift.map(|d| text::distance(d.ahead, d.behind))),
                    );
                if r.state == State::Different {
                    line = line.child(
                        button(("compare", i), text::COMPARE, ready, cx)
                            .on_click(cx.listener(move |p, _, w, cx| p.compare(i, w, cx))),
                    );
                }
            } else {
                line = line.child(
                    div()
                        .flex_1()
                        .font_weight(FontWeight::BOLD)
                        .child(r.label.clone()),
                );
                if self.rows.get(i + 1).is_some_and(|next| next.depth == 1) {
                    line = line.child(
                        button(("sync", i), text::SYNC, ready, cx)
                            .on_click(cx.listener(move |p, _, w, cx| p.preview(i, w, cx))),
                    );
                } else {
                    line = line.child(r.error.clone().unwrap_or_else(|| text::EMPTY.into()));
                }
            }
            graph = graph.child(line);
        }
        body.child(graph)
    }
}
