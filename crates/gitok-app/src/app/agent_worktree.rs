//! Izin hanya berlaku untuk tugas dan file yang ditampilkan di dialog ini.
use super::Gitok;
use crate::components::{button, primary_button};
use crate::i18n::controls;
use crate::i18n::review as review_text;
use gitok_core::{Agent, Cancel, Worktree};
use gpui_kit::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Task, WeakEntity, Window,
    component::{
        ActiveTheme as _, WindowExt as _,
        dialog::DialogId,
        h_flex,
        input::{Textarea, TextareaState},
        v_flex,
    },
    div, px,
};
use std::path::PathBuf;

pub(super) struct Assignment {
    owner: WeakEntity<Gitok>,
    repo: PathBuf,
    target: Worktree,
    agent: Agent,
    program: Option<PathBuf>,
    pub(super) file: Entity<TextareaState>,
    pub(super) instructions: Entity<TextareaState>,
    dialog: Option<DialogId>,
    cancel: Cancel,
    task: Option<Task<()>>,
    pub(super) result: Option<Result<(), String>>,
}

impl Drop for Assignment {
    fn drop(&mut self) {
        self.cancel.request();
    }
}

impl Gitok {
    pub(super) fn assign(&mut self, target: Worktree, window: &mut Window, cx: &mut Context<Self>) {
        if window.has_active_dialog(cx) || self.operations.is_closing() {
            return;
        }
        let Some(agent) = self.settings.agent() else {
            self.open_settings(cx);
            return;
        };
        let Some(repo) = self.navigation.repo().cloned() else {
            return;
        };
        let owner = cx.entity().downgrade();
        let view = cx.new(|cx: &mut Context<Assignment>| Assignment {
            owner,
            repo,
            target,
            agent,
            program: self.settings.messages().program(agent),
            file: cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, 2)),
            instructions: cx.new(|cx| TextareaState::new(window, cx).auto_grow(2, 4)),
            dialog: None,
            cancel: Cancel::default(),
            task: None,
            result: None,
        });
        self.assignment = Some(view.downgrade());
        let content = view.clone();
        let id = window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .width(px(560.))
                .centered()
                .title(controls::AGENT_WORKTREE)
                .child(content.clone())
        });
        view.update(cx, |v, _| v.dialog = Some(id));
    }
}

impl Assignment {
    pub(super) fn start(&mut self, cx: &mut Context<Self>) {
        if self.dialog.is_none() || self.task.is_some() || matches!(self.result, Some(Ok(()))) {
            return;
        }
        let file = PathBuf::from(self.file.read(cx).value().trim());
        let instructions = self.instructions.read(cx).value().trim().to_string();
        let (repo, target, agent, program, cancel) = (
            self.repo.clone(),
            self.target.clone(),
            self.agent,
            self.program.clone(),
            self.cancel.clone(),
        );
        self.result = None;
        self.task = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    let program = agent
                        .check_program(program.as_deref(), &cancel)
                        .map_err(|error| format!("{} is unavailable. {error}", agent.name()))?;
                    gitok_core::edit_worktree_file(
                        &repo,
                        &target,
                        &file,
                        &instructions,
                        agent,
                        &program,
                        &cancel,
                    )
                })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.task = None;
                view.result = Some(result);
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel.request();
        if let Some(id) = self.dialog.take() {
            window.close_dialog_by_id(id, cx);
        }
    }

    pub(super) fn review(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(self.result, Some(Ok(()))) {
            return;
        }
        self.close(window, cx);
        let _ = self.owner.update(cx, |app, cx| {
            app.open_worktree(self.target.path.clone(), window, cx)
        });
    }
}

impl Render for Assignment {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let busy = self.task.is_some();
        let done = matches!(self.result, Some(Ok(())));
        let status = match &self.result {
            Some(Ok(())) => review_text::READY_FOR_REVIEW,
            Some(Err(_)) => review_text::FAILED,
            None if busy => review_text::RUNNING,
            None => review_text::AWAITING_APPROVAL,
        };
        let branch = self.target.branch.as_deref().unwrap_or_default();
        let tip = self.target.oid.get(..7).unwrap_or_default();
        let mut body = v_flex()
            .gap_2()
            .text_sm()
            .child(format!(
                "{} · {status} · {branch} ({tip})",
                self.agent.name()
            ))
            .child(self.target.path.display().to_string());
        let mut actions = h_flex().justify_end().gap_2().child(
            button(
                "close-assignment",
                if busy {
                    crate::i18n::controls::STOP
                } else {
                    crate::i18n::preferences::CLOSE
                },
                true,
                cx,
            )
            .on_click(cx.listener(|v, _, window, cx| v.close(window, cx))),
        );
        if !busy && matches!(self.result, Some(Err(_))) {
            actions = actions.child(
                button("agent-settings", controls::AGENT_SETTINGS, true, cx).on_click(cx.listener(
                    |view, _, window, cx| {
                        view.close(window, cx);
                        let _ = view.owner.update(cx, |app, cx| app.agent_settings(cx));
                    },
                )),
            );
        }
        if done || busy {
            body = body.child(format!("File: {}", self.file.read(cx).value().trim()));
        }
        if done {
            body = body.child(controls::AGENT_WORKTREE_REVIEW);
            actions = actions.child(
                primary_button("review-assignment", controls::REVIEW_CHANGES, true, cx)
                    .on_click(cx.listener(|v, _, window, cx| v.review(window, cx))),
            );
        } else if !busy {
            body = body
                .child(controls::TRACKED_PATH_HINT)
                .child(
                    Textarea::new(&self.file)
                        .aria_label(controls::FILE_PATH)
                        .text_sm(),
                )
                .child(controls::TASK)
                .child(
                    Textarea::new(&self.instructions)
                        .aria_label(controls::TASK)
                        .text_sm(),
                )
                .child(controls::AGENT_FILE_DISCLOSURE);
            if let Some(Err(problem)) = &self.result {
                body = body.child(div().text_color(cx.theme().danger).child(problem.clone()));
            }
            actions = actions.child(
                primary_button("send-assignment", controls::SEND_FILE_AND_RUN, true, cx)
                    .on_click(cx.listener(|v, _, _, cx| v.start(cx))),
            );
        }
        body.child(actions)
    }
}
