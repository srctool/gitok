use super::*;
use crate::app::queue::Action;

impl Panel {
    pub(super) fn pull_revision(&self, number: u64) -> Option<(&str, &str, &str)> {
        self.rows.iter().find_map(|item| {
            let Item::Change(pr) = item else { return None };
            if pr.number != number {
                return None;
            }
            Some((
                pr.head_repository.as_deref()?,
                pr.source.as_str(),
                pr.head_oid.as_deref()?,
            ))
        })
    }

    pub(in crate::app) fn review_pull(&mut self, cx: &mut Context<Self>) {
        if self.stale || self.task.is_some() || self.tab != Tab::Changes {
            return;
        }
        let Some((n, _, _)) = &self.detail else {
            return;
        };
        let number = *n;
        let Some((_, _, oid)) = self.pull_revision(number) else {
            return;
        };
        let oid = oid.to_owned();
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let app = owner.read(cx);
        let Some(repo) = app.navigation.repo().cloned() else {
            return;
        };
        let Some(root) = app
            .project
            .workspace()
            .and_then(|w| w.root_for(&repo))
            .map(Path::to_owned)
        else {
            return;
        };
        let remote = self.remote.clone();
        let generation = self.generation;
        self.pull = None;
        self.task = Some(cx.spawn(async move |this, cx| {
            let plan = cx
                .background_spawn(async move {
                    gitok_core::PullWorktree::review(&root, &repo, &remote, number, &oid)
                })
                .await;
            let _ = this.update(cx, |panel, cx| {
                if panel.generation == generation {
                    panel.task = None;
                    panel.pull = Some(plan.map(Arc::new).map_err(|e| e.to_string()));
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    pub(in crate::app) fn submit_pull(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Ok(plan)) = &self.pull else { return };
        if self.stale || self.task.is_some() {
            return;
        }
        let action = Action::PullWorktree(plan.clone());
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
            if let Some(reason) = app.refusal_of(&repo, &action) {
                self.pull = Some(Err(reason.into()));
                cx.notify();
                return;
            }
            window.close_dialog(cx);
            app.act(repo, action, window, cx);
        });
    }

    pub(super) fn pull_form(&self, n: u64, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = v_flex().gap_1();
        let Some((source, branch, oid)) = self.pull_revision(n) else {
            return body.child(messages::NO_REVISION);
        };
        body = body.child(messages::worktree_source(source, branch, oid));
        match &self.pull {
            Some(Ok(plan)) => {
                return body
                    .child(messages::worktree_target(plan.branch(), plan.path()))
                    .child(
                        button(
                            "open-pull",
                            messages::OPEN_WORKTREE,
                            self.task.is_none(),
                            cx,
                        )
                        .on_click(cx.listener(|panel, _, w, cx| panel.submit_pull(w, cx))),
                    );
            }
            Some(Err(e)) => body = body.child(e.clone()),
            None => {}
        }
        body.child(
            button(
                "review-pull",
                messages::REVIEW_WORKTREE,
                self.task.is_none(),
                cx,
            )
            .on_click(cx.listener(|panel, _, _, cx| panel.review_pull(cx))),
        )
    }
}
