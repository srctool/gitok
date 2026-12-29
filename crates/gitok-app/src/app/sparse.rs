use super::{Gitok, queue::Action};
use crate::{
    components::{button, choice_with_id, primary_button},
    i18n::{controls, sparse as text},
};
use gitok_core::{SparseFolders, SparsePlan};
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, StatefulInteractiveElement as _, Styled as _, WeakEntity, Window,
    component::{
        WindowExt as _, h_flex,
        input::{Input, InputState},
        v_flex,
    },
    px,
};
use std::{collections::BTreeSet, path::PathBuf, sync::Arc};

const PAGE: usize = 60;

pub(super) struct Sparse {
    owner: WeakEntity<Gitok>,
    repo: PathBuf,
    folders: Option<SparseFolders>,
    selected: BTreeSet<String>,
    query: Entity<InputState>,
    plan: Option<Arc<SparsePlan>>,
    loading: bool,
    problem: Option<String>,
    offset: usize,
}

impl Gitok {
    pub(super) fn sparse(&self, w: &mut Window, cx: &mut Context<Self>) -> Option<Entity<Sparse>> {
        if w.has_active_dialog(cx) {
            return None;
        }
        let repo = self.navigation.repo()?.clone();
        let owner = cx.entity().downgrade();
        let query = cx.new(|cx| InputState::new(w, cx).placeholder(text::SEARCH));
        let view = cx.new(|cx: &mut Context<Sparse>| {
            cx.subscribe(&query, |v, _, event, cx| {
                if matches!(event, gpui_kit::component::input::InputEvent::Change) {
                    v.offset = 0;
                    cx.notify();
                }
            })
            .detach();
            Sparse {
                owner,
                repo: repo.clone(),
                folders: None,
                selected: Default::default(),
                query,
                plan: None,
                loading: true,
                problem: None,
                offset: 0,
            }
        });
        let content = view.clone();
        w.open_dialog(cx, move |d, _, _| {
            d.title(text::TITLE)
                .centered()
                .width(px(660.))
                .child(content.clone())
        });
        view.update(cx, |_, cx| {
            cx.spawn(async move |this, cx| {
                let result = cx
                    .background_spawn(async move { SparseFolders::read(&repo) })
                    .await;
                let _ = this.update(cx, |v, cx| {
                    v.loading = false;
                    match result {
                        Ok(data) => {
                            v.selected =
                                data.selected.intersection(&data.folders).cloned().collect();
                            v.folders = Some(data);
                        }
                        Err(e) => v.problem = Some(e.to_string()),
                    }
                    cx.notify();
                });
            })
            .detach();
        });
        Some(view)
    }
}
impl Sparse {
    pub(super) fn review(&mut self, full: bool, cx: &mut Context<Self>) {
        if self.loading
            || self.folders.is_none()
            || self.plan.is_some()
            || (!full && self.selected.is_empty())
        {
            return;
        }
        self.loading = true;
        self.problem = None;
        let repo = self.repo.clone();
        let selected = (!full).then(|| self.selected.clone());
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { SparsePlan::review(&repo, selected) })
                .await;
            let _ = this.update(cx, |v, cx| {
                v.loading = false;
                match result {
                    Ok(plan) => {
                        v.plan = Some(Arc::new(plan));
                        v.offset = 0;
                    }
                    Err(e) => v.problem = Some(e.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    pub(super) fn submit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(plan) = self.plan.clone() else {
            return;
        };
        let action = Action::Sparse(plan);
        let _ = self.owner.update(cx, |app, cx| {
            if app.navigation.repo() != Some(&self.repo) {
                self.problem = Some(text::STALE.into());
            } else if let Some(reason) = app.refusal_of(&self.repo, &action) {
                self.problem = Some(reason.into());
            } else {
                self.plan = None;
                w.close_dialog(cx);
                app.act(self.repo.clone(), action, w, cx);
            }
        });
        cx.notify();
    }
    fn toggle(&mut self, path: &str, cx: &mut Context<Self>) {
        if !self.selected.remove(path) {
            self.selected.insert(path.to_owned());
        }
        cx.notify();
    }
}

impl Render for Sparse {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = v_flex()
            .text_sm()
            .gap_2()
            .child(self.repo.display().to_string())
            .children(self.problem.clone());
        if self.loading {
            return body.child(controls::LOADING);
        }
        let Some(data) = &self.folders else {
            return body;
        };
        let mut list = v_flex()
            .gap_1()
            .id(("sparse-list", self.offset))
            .max_h(w.viewport_size().height * 0.47)
            .overflow_y_scroll();
        let mut buttons = h_flex().flex_wrap().gap_2();
        let total;
        if let Some(plan) = &self.plan {
            body = body.child(text::summary(plan));
            total = plan.added().len() + plan.removed().len();
            list = list.children(
                plan.added()
                    .iter()
                    .map(|p| ("+", p))
                    .chain(plan.removed().iter().map(|p| ("−", p)))
                    .skip(self.offset)
                    .take(PAGE)
                    .map(|(sign, path)| format!("{sign}  {path}")),
            );
            buttons = buttons
                .child(
                    button("sparse-back", controls::BACK, true, cx).on_click(cx.listener(
                        |v, _, _, cx| {
                            v.offset = 0;
                            v.plan = None;
                            v.problem = None;
                            cx.notify()
                        },
                    )),
                )
                .child(
                    primary_button("apply-checkout", text::APPLY, true, cx)
                        .on_click(cx.listener(|v, _, w, cx| v.submit(w, cx))),
                );
        } else {
            let filter = self.query.read(cx).value().to_lowercase();
            let matches = data
                .folders
                .iter()
                .filter(|p| filter.is_empty() || p.to_lowercase().contains(&filter))
                .collect::<Vec<_>>();
            total = matches.len();
            body = body
                .child(text::EXPLAIN)
                .child(Input::new(&self.query))
                .child(text::count(self.selected.len(), total));
            for (i, path) in matches.into_iter().enumerate().skip(self.offset).take(PAGE) {
                let target = path.clone();
                list = list.child(
                    h_flex().child(
                        choice_with_id(
                            ("sparse-folder", i),
                            path.clone(),
                            self.selected.contains(path),
                            cx,
                        )
                        .on_click(cx.listener(move |v, _, _, cx| v.toggle(&target, cx))),
                    ),
                );
            }
            if data.enabled {
                buttons = buttons.child(
                    button("full", text::FULL, true, cx)
                        .on_click(cx.listener(|v, _, _, cx| v.review(true, cx))),
                );
            }
            buttons = buttons.child(
                primary_button("scope", text::REVIEW, !self.selected.is_empty(), cx)
                    .on_click(cx.listener(|v, _, _, cx| v.review(false, cx))),
            );
        }
        if self.offset > 0 {
            buttons = buttons.child(button("previous", controls::PREVIOUS, true, cx).on_click(
                cx.listener(|v, _, _, cx| {
                    v.offset = v.offset.saturating_sub(PAGE);
                    cx.notify()
                }),
            ));
        }
        if self.offset + PAGE < total {
            buttons = buttons.child(button("next", controls::NEXT, true, cx).on_click(
                cx.listener(|v, _, _, cx| {
                    v.offset += PAGE;
                    cx.notify()
                }),
            ));
        }
        body.child(list).child(buttons)
    }
}

#[cfg(not(feature = "production"))]
impl Sparse {
    pub(super) fn loaded(&self) -> bool {
        !self.loading
    }
    pub(super) fn test_review(&mut self, full: bool, cx: &mut Context<Self>) {
        if !full {
            self.toggle("web", cx);
        }
        self.review(full, cx);
    }
    pub(super) fn preview_matches(&self, full: bool) -> bool {
        self.plan.as_ref().is_some_and(|plan| {
            plan.full() == full && if full { plan.added() } else { plan.removed() } == ["api/file"]
        })
    }
}
