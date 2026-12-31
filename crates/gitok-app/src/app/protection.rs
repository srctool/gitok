//! Warnings only. No rule is inferred from a branch name or from an unrelated
//! push failure. Reuse the reviewed job, including its original worktree guard.
use super::{
    Gitok, notice,
    operations::typed,
    queue::{Action, Job},
};
use crate::{
    components::{button, primary_button},
    i18n::{protection as text, review},
};
use gitok_core::{Head, PushTarget, RepoStatus, health::AccessProblem};
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, StatefulInteractiveElement as _, Styled as _, WeakEntity, Window,
    component::{
        WindowExt as _,
        dialog::DialogId,
        h_flex,
        input::{Input, InputState},
        v_flex,
    },
    px,
};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

pub(super) struct Dialog {
    owner: WeakEntity<Gitok>,
    id: Option<DialogId>,
    repo: PathBuf,
    session: Arc<()>,
    status: RepoStatus,
    pub(super) input: Entity<InputState>,
    job: Option<Job>,
    warning: Option<String>,
}

impl Gitok {
    pub(super) fn push_warning(&self, repo: &Path, target: &PushTarget) -> Option<String> {
        let config = &target.push_config;
        let mut warnings = Vec::new();
        if config.protects(&target.branch) {
            warnings.push(text::rule(&target.branch));
        }
        if let Some(branch) = config.remote_branch()
            && branch != target.branch
            && config.protects(branch)
        {
            warnings.push(text::rule(branch));
        }
        if let Some(label) = config.label() {
            for notice in self.project.problems.for_repo(repo) {
                let notice::Kind::Operation {
                    diagnosis: Some(diagnosis),
                    push: Some(check),
                    ..
                } = &notice.kind
                else {
                    continue;
                };
                if diagnosis.access != Some(AccessProblem::BranchRule) {
                    continue;
                }
                let Some(previous) = check.target() else {
                    continue;
                };
                if previous.push_config == *config && previous.branch == target.branch {
                    warnings.push(if config.github().is_some() {
                        text::github(&label)
                    } else {
                        text::server(&label)
                    });
                    break;
                }
            }
        }
        (!warnings.is_empty()).then(|| warnings.join(" "))
    }

    pub(super) fn commit_warning(&self, repo: &Path) -> Option<String> {
        let branch = &self.project.workspace()?.find(repo)?.status()?.branch;
        let Head::Branch(name) = &branch.head else {
            return None;
        };
        if branch.push_config.remote_branch() == Some(name)
            && let Some(target) = branch.push_target()
        {
            return self.push_warning(repo, &target);
        }
        branch.push_config.protects(name).then(|| text::rule(name))
    }

    pub(super) fn protection_warning(&self, repo: &Path, action: &Action) -> Option<String> {
        match action {
            Action::Push(target) => self.push_warning(repo, target),
            Action::Pull {
                then_push: Some(config),
                ..
            } => {
                let mut target = self
                    .project
                    .workspace()?
                    .find(repo)?
                    .status()?
                    .branch
                    .push_target()?;
                target.push_config = config.clone();
                self.push_warning(repo, &target)
            }
            Action::Commit { .. } | Action::Grouped(..) | Action::Fixups(_) | Action::Amend(..) => {
                self.commit_warning(repo)
            }
            _ => None,
        }
    }

    pub(super) fn manage_protection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(repo) = self.navigation.repo().cloned() {
            self.protection_dialog(repo, None, window, cx);
        }
    }

    pub(super) fn review_protection(
        &mut self,
        job: Job,
        warning: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.protection_dialog(job.repo.clone(), Some((job, warning)), window, cx);
    }

    fn protection_dialog(
        &mut self,
        repo: PathBuf,
        review: Option<(Job, String)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .protection
            .as_ref()
            .and_then(WeakEntity::upgrade)
            .is_some()
            && window.has_active_dialog(cx)
        {
            return;
        }
        let Some(status) = self
            .project
            .workspace()
            .and_then(|w| w.find(&repo))
            .and_then(|r| r.status())
            .cloned()
        else {
            return;
        };
        let owner = cx.entity().downgrade();
        let (job, warning) = review.unzip();
        let (title, placeholder) = if job.is_some() {
            (text::WARNING, review::BRANCH_NAME)
        } else {
            (text::TITLE, text::PATTERN)
        };
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let view = cx.new(|cx| {
            cx.observe(&input, |_, _, cx| cx.notify()).detach();
            Dialog {
                owner,
                id: None,
                repo,
                session: self.project.session.clone(),
                status,
                input,
                job,
                warning,
            }
        });
        let content = view.clone();
        let id = window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .width(px(520.))
                .centered()
                .title(title)
                .child(content.clone())
        });
        view.update(cx, |dialog, _| dialog.id = Some(id));
        self.protection = Some(view.downgrade());
    }
}

impl Dialog {
    pub(super) fn submit(
        &mut self,
        alternative: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.id.take() else { return };
        window.close_dialog_by_id(id, cx);
        let _ = self.owner.update(cx, |app, cx| {
            app.protection = None;
            let repo = &self.repo;
            let latest = app
                .project
                .workspace()
                .and_then(|w| w.find(repo))
                .and_then(|r| r.status());
            if !Arc::ptr_eq(&self.session, &app.project.session)
                || latest.is_none_or(|s| s.branch != self.status.branch)
            {
                app.report(repo, text::STALE.into());
                cx.notify();
                return;
            }
            let Some(mut job) = self.job.take() else {
                let action = match alternative {
                    Some(rule) => Action::Protection(rule, false),
                    None => Action::Protection(typed(&self.input, cx), true),
                };
                app.act(repo.clone(), action, window, cx);
                return;
            };
            if let Some(name) = alternative {
                job.action = Action::CreateBranch(name);
                job.reviewed_identity = None;
                job.review_changes(&self.status);
            } else if app.protection_warning(repo, &job.action) != self.warning {
                app.report(repo, text::STALE.into());
                cx.notify();
                return;
            }
            if let Some(reason) = app.refusal_of(repo, &job.action) {
                app.report(repo, reason.into());
                cx.notify();
                return;
            }
            app.start_reviewed(job, window, cx);
        });
    }
}

impl Render for Dialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let name = typed(&self.input, cx);
        let mut body = v_flex()
            .gap_2()
            .text_sm()
            .child(self.repo.display().to_string());
        if let Some(job) = &self.job {
            let mut label = crate::i18n::jobs::label(job.action.name()).to_string();
            if let Action::Push(target) = &job.action {
                label.push_str(&format!(" · {}", target.push_config.summary()));
            }
            body = body
                .child(label)
                .children(self.warning.clone())
                .child(
                    button("continue-protected", text::CONTINUE, true, cx)
                        .on_click(cx.listener(|v, _, w, cx| v.submit(None, w, cx))),
                )
                .child(text::ALTERNATIVE)
                .child(Input::new(&self.input))
                .child(
                    primary_button("create-instead", text::CREATE, !name.is_empty(), cx).on_click(
                        cx.listener(|v, _, w, cx| v.submit(Some(typed(&v.input, cx)), w, cx)),
                    ),
                );
        } else {
            let mut rules = v_flex()
                .id("protection-rules")
                .max_h(window.viewport_size().height * 0.35)
                .overflow_y_scroll();
            for (i, pattern) in self
                .status
                .branch
                .push_config
                .protection_rules()
                .iter()
                .enumerate()
            {
                let remove = pattern.clone();
                rules = rules.child(h_flex().justify_between().child(pattern.clone()).child(
                    button(("remove-protection", i), text::REMOVE, true, cx).on_click(
                        cx.listener(move |v, _, w, cx| v.submit(Some(remove.clone()), w, cx)),
                    ),
                ));
            }
            body = body
                .child(text::HELP)
                .child(text::LOCAL)
                .child(rules)
                .child(Input::new(&self.input))
                .child(
                    primary_button("add-protection", text::ADD, !name.is_empty(), cx)
                        .on_click(cx.listener(|v, _, w, cx| v.submit(None, w, cx))),
                );
        }
        body
    }
}
