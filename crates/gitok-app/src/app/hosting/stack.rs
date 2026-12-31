use super::*;
use crate::{app::queue::Action, i18n::stack as text};

impl Panel {
    pub(super) fn review_stack(&mut self, cx: &mut Context<Self>) {
        if self.stale || self.tab != Tab::Changes || self.task.is_some() {
            return;
        }
        let Some((number, _, _)) = self.detail.as_ref() else {
            return;
        };
        let number = *number;
        if self.next.is_some() {
            self.stack = Some(Err(text::MORE.into()));
            cx.notify();
            return;
        }
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let Some(repo) = owner.read(cx).navigation.repo().cloned() else {
            return;
        };
        let slug = self.repository.path().to_owned();
        let rows = self
            .rows
            .iter()
            .filter_map(|item| match item {
                Item::Change(p) => Some(p.clone()),
                _ => None,
            })
            .collect::<Vec<_>>();
        let generation = self.generation;
        self.task = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    gitok_core::BranchStack::review(&repo, &slug, &rows, number)
                })
                .await;
            let _ = this.update(cx, |v, cx| {
                if !v.stale && v.generation == generation {
                    v.task = None;
                    v.stack = Some(result.map(Arc::new).map_err(|e| e.to_string()));
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    fn run_layer(&mut self, push: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.stale || self.task.is_some() {
            return;
        }
        let Some(Ok(plan)) = self.stack.clone() else {
            return;
        };
        let _ = self.owner.update(cx, |app, cx| {
            let Some(repo) = app.navigation.repo().cloned() else {
                return;
            };
            if !current(
                app,
                &repo,
                &(self.remote.name.clone(), self.repository.key()),
            ) {
                return;
            }
            if push {
                if plan.next_layer().is_some()
                    || !app
                        .selected_repo()
                        .and_then(|r| r.status())
                        .is_some_and(|s| {
                            plan.layers()
                                .iter()
                                .any(|row| row.branch == s.branch.label())
                        })
                {
                    return;
                }
                w.close_dialog(cx);
                app.push_to(repo, self.remote.clone(), w, cx);
            } else if plan.next_layer().is_some() {
                let action = Action::RebaseLayer(plan);
                if let Some(reason) = app.refusal_of(&repo, &action) {
                    self.stack = Some(Err(reason.into()));
                    cx.notify();
                    return;
                }
                w.close_dialog(cx);
                app.act(repo, action, w, cx);
            }
        });
    }

    pub(super) fn stack_preview(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body =
            v_flex()
                .gap_2()
                .child(
                    button("stack-back", controls::BACK, true, cx).on_click(cx.listener(
                        |v, _, _, cx| {
                            v.stack = None;
                            cx.notify()
                        },
                    )),
                );
        let plan = match &self.stack {
            Some(Ok(p)) => p,
            Some(Err(e)) => return body.child(e.clone()),
            None => return body,
        };
        let mut list = v_flex()
            .gap_1()
            .id("stack-layers")
            .max_h(px(270.))
            .overflow_y_scroll();
        for row in plan.layers() {
            list = list.child(text::layer(row));
            if row.affected {
                for commit in &row.commits {
                    list = list.child(format!("  {}  {}", commit.short_oid(), commit.subject));
                }
            }
        }
        body = body.child(text::HINT).child(list);
        if let Some(next) = plan.next_layer() {
            body = body.child(
                button("confirm-stack", text::confirm(next), true, cx)
                    .on_click(cx.listener(|v, _, w, cx| v.run_layer(false, w, cx))),
            );
        } else if self
            .owner
            .upgrade()
            .and_then(|app| {
                app.read(cx)
                    .selected_repo()?
                    .status()
                    .map(|s| s.branch.label())
            })
            .is_some_and(|name| plan.layers().iter().any(|l| l.branch == name))
        {
            body = body.child(
                button("stack-push", text::PUSH, true, cx)
                    .on_click(cx.listener(|v, _, w, cx| v.run_layer(true, w, cx))),
            );
        }
        body
    }
}

#[cfg(not(feature = "production"))]
impl Panel {
    pub(in crate::app) fn test_stack(
        &mut self,
        first: String,
        last: String,
        cx: &mut Context<Self>,
    ) {
        let Some(Item::Change(example)) = self.rows.first() else {
            return;
        };
        let mut lower = example.clone();
        lower.number = 1;
        lower.source = "lower".into();
        lower.head_repository = Some(self.repository.path().to_owned());
        lower.head_oid = Some(first);
        let mut upper = lower.clone();
        upper.number = 2;
        upper.source = "upper".into();
        upper.target = "lower".into();
        upper.head_oid = Some(last);
        self.rows = vec![Item::Change(lower), Item::Change(upper)];
        self.detail = Some((2, "Upper".into(), false));
        self.review_stack(cx);
    }
    pub(in crate::app) fn test_layer(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let reviewed = self.stack.as_ref().is_some_and(|result| {
            result.as_ref().is_ok_and(|p| {
                p.layers().len() == 2 && p.next_layer().is_some_and(|step| step.branch == "lower")
            })
        });
        if reviewed {
            self.run_layer(false, w, cx);
        }
        reviewed
    }
}
