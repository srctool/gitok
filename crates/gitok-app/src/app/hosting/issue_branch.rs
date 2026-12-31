use super::*;
use crate::app::queue::Action;
use crate::components::choice_with_id;
use gitok_core::BranchEntry;
use std::path::PathBuf;

pub(super) struct Plan {
    destinations: Vec<PathBuf>,
    target: PathBuf,
    bases: Vec<BranchEntry>,
    selected: Option<usize>,
    name: Entity<InputState>,
    loading: Option<Task<()>>,
    issue: u64,
}

fn suggestion(n: u64, title: &str) -> String {
    let slug = title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .take(10)
        .collect::<Vec<_>>()
        .join("-")
        .to_lowercase();
    let slug = slug.chars().take(60).collect::<String>();
    let slug = slug.trim_end_matches('-');
    if slug.is_empty() {
        format!("feat/{n}")
    } else {
        format!("feat/{n}-{slug}")
    }
}

impl Panel {
    pub(in crate::app) fn begin_branch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((issue, title, false)) = &self.detail else {
            return;
        };
        if self.stale || self.tab != Tab::Issues || self.thread.is_none() {
            return;
        }
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let app = owner.read(cx);
        let Some(workspace) = app.project.workspace() else {
            return;
        };
        let Some(target) = app.navigation.repo().cloned() else {
            return;
        };
        let destinations = workspace.folders();
        let name = cx.new(|cx| InputState::new(window, cx).placeholder(messages::BRANCH_NAME));
        name.update(cx, |input, cx| {
            input.set_value(suggestion(*issue, title), window, cx)
        });
        cx.observe(&name, |_, _, cx| cx.notify()).detach();
        self.plan = Some(Plan {
            destinations,
            target: target.clone(),
            bases: vec![],
            selected: None,
            name,
            loading: None,
            issue: *issue,
        });
        self.choose_repository(target, cx);
    }
    fn choose_repository(&mut self, target: PathBuf, cx: &mut Context<Self>) {
        let Some(plan) = &mut self.plan else { return };
        if !plan.destinations.contains(&target) {
            return;
        }
        plan.target = target.clone();
        plan.selected = None;
        plan.bases.clear();
        let request = cx.background_spawn(async move { gitok_core::branches(&target) });
        plan.loading = Some(cx.spawn(async move |view, cx| {
            let rows = request.await.unwrap_or_default();
            let _ = view.update(cx, |panel, cx| {
                if let Some(plan) = &mut panel.plan {
                    plan.loading = None;
                    plan.selected = rows.iter().position(|b| b.is_current);
                    plan.bases = rows;
                    cx.notify();
                }
            });
        }));
        cx.notify()
    }
    fn branch_action(&self, cx: &Context<Self>) -> Option<(PathBuf, Action)> {
        let plan = self.plan.as_ref()?;
        let base = plan.bases.get(plan.selected?)?.clone();
        let name = plan.name.read(cx).value().trim().to_owned();
        Some((
            plan.target.clone(),
            Action::IssueBranch {
                name,
                base: Box::new(base),
                slug: self.repository.key(),
                number: plan.issue,
            },
        ))
    }
    #[cfg(not(feature = "production"))]
    pub(in crate::app) fn bases_ready(&self) -> bool {
        self.plan
            .as_ref()
            .is_some_and(|p| p.loading.is_none() && !p.bases.is_empty())
    }

    #[cfg(not(feature = "production"))]
    pub(in crate::app) fn edit_issue_branch(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let plan = self.plan.as_mut().unwrap();
        plan.selected = plan.bases.iter().position(|b| b.name == "start");
        plan.name
            .update(cx, |input, cx| input.set_value("feat/1-edited", window, cx));
    }
    pub(in crate::app) fn submit_branch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((repo, action)) = self.branch_action(cx) else {
            return;
        };
        if self.stale {
            return;
        }
        let _ = self.owner.update(cx, |app, cx| {
            if app.refusal_of(&repo, &action).is_some() {
                return;
            }
            window.close_dialog(cx);
            app.act(repo, action, window, cx);
        });
    }
    pub(super) fn branch_form(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let plan = self.plan.as_ref().unwrap();
        let mut body = v_flex()
            .gap_1()
            .child(messages::TARGET_REPO)
            .child(
                v_flex()
                    .id("issue-destinations")
                    .max_h(px(78.))
                    .overflow_y_scroll()
                    .children(plan.destinations.iter().enumerate().map(|(i, path)| {
                        let target = path.clone();
                        choice_with_id(
                            ("issue-repo", i),
                            path.display().to_string(),
                            path == &plan.target,
                            cx,
                        )
                        .on_click(cx.listener(move |view, _, _, cx| {
                            view.choose_repository(target.clone(), cx)
                        }))
                    })),
            )
            .child(messages::BASE_BRANCH);
        if plan.loading.is_some() {
            body = body.child(controls::LOADING)
        } else if plan.bases.is_empty() {
            body = body.child(messages::BASE_UNAVAILABLE)
        } else {
            body = body.child(
                v_flex()
                    .id("issue-bases")
                    .max_h(px(112.))
                    .overflow_y_scroll()
                    .children(plan.bases.iter().enumerate().map(|(i, base)| {
                        choice_with_id(
                            ("issue-base", i),
                            base.name.clone(),
                            plan.selected == Some(i),
                            cx,
                        )
                        .on_click(cx.listener(move |view, _, _, cx| {
                            if let Some(plan) = &mut view.plan {
                                plan.selected = Some(i);
                                cx.notify()
                            }
                        }))
                    })),
            )
        }
        let action = self.branch_action(cx);
        let refused = action
            .as_ref()
            .and_then(|(repo, a)| self.owner.upgrade()?.read(cx).refusal_of(repo, a));
        body.child(messages::BRANCH_NAME)
            .child(Input::new(&plan.name))
            .child(messages::branch_link(&self.repository.key(), plan.issue))
            .children(refused)
            .child(
                h_flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        button("cancel-issue", crate::i18n::navigation::CANCEL, true, cx).on_click(
                            cx.listener(|panel, _, _, cx| {
                                panel.plan = None;
                                cx.notify()
                            }),
                        ),
                    )
                    .child(
                        button(
                            "submit-issue",
                            messages::CREATE_LOCAL,
                            action.is_some() && refused.is_none(),
                            cx,
                        )
                        .on_click(
                            cx.listener(|panel, _, window, cx| panel.submit_branch(window, cx)),
                        ),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn suggests_a_short_editable_branch() {
        assert_eq!(suggestion(123, "Google / login?!"), "feat/123-google-login");
        assert_eq!(suggestion(42, ".. / ?"), "feat/42");
        assert_eq!(suggestion(1, "修正 UI"), "feat/1-修正-ui");
    }
}
