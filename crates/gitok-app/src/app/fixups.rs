//! Suggestions are read-only. Confirmation uses the same queue and protection as Commit.
use super::{
    Gitok,
    queue::{Action, Kind},
};
use crate::{
    components::{button, link, primary_button},
    i18n::{git_tools as text, navigation, review},
};
use gitok_core::{
    Cancel, Operation, RepoStatus,
    git_tools::{ABSORB, absorb::Plan},
};
use gpui_kit::{
    AnyElement, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Task, WeakEntity,
    Window,
    component::{ActiveTheme as _, WindowExt as _, dialog::DialogId, h_flex, v_flex},
    div,
    prelude::FluentBuilder as _,
    px,
};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

pub(super) struct Preview {
    owner: WeakEntity<Gitok>,
    repo: PathBuf,
    tool: PathBuf,
    dialog: Option<DialogId>,
    pub(super) result: Option<Result<Arc<Plan>, String>>,
    cancel: Cancel,
    _load: Task<()>,
}

impl Drop for Preview {
    fn drop(&mut self) {
        self.cancel.request();
    }
}

impl Gitok {
    pub(super) fn fixup_action(
        &self,
        path: &Path,
        status: &RepoStatus,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if status.ongoing.is_some()
            || status.lock.is_some()
            || status.branch.is_detached()
            || !status.conflicts.is_empty()
            || self.settings.tool(path, ABSORB).is_none()
        {
            return None;
        }
        let repo = path.to_owned();
        let action = if !status.staged.is_empty() && status.branch.oid.is_some() {
            link("suggest-fixups", text::SUGGEST_FIXUPS, cx)
                .on_click(cx.listener(move |app, _, window, cx| {
                    if app.navigation.repo() == Some(&repo) {
                        app.suggest_fixups(window, cx);
                    }
                }))
                .into_any_element()
        } else if status.is_clean()
            && let Some((tip, target)) = self.fixup_reviews.get(path)
            && status.branch.oid.as_ref() == Some(tip)
        {
            let target = target.clone();
            link("review-autosquash", text::AUTO_REVIEW, cx)
                .on_click(cx.listener(move |app, _, window, cx| {
                    if app.navigation.repo() == Some(&repo) {
                        app.open_history_preview(
                            Operation::Rebase,
                            Some(target.clone()),
                            window,
                            cx,
                        );
                    }
                }))
                .into_any_element()
        } else {
            return None;
        };
        Some(
            h_flex()
                .px_3()
                .py_1()
                .justify_end()
                .child(action)
                .into_any_element(),
        )
    }

    pub(super) fn suggest_fixups(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Preview>> {
        if window.has_active_dialog(cx) || self.operations.is_closing() {
            return None;
        }
        let repo = self.selected_repo()?.path.clone();
        let tool = self.settings.tool(&repo, ABSORB)?.to_owned();
        let owner = cx.entity();
        let view = cx.new(|cx: &mut Context<Preview>| {
            cx.observe(&owner, |_, _, cx| cx.notify()).detach();
            let path = repo.clone();
            let program = tool.clone();
            let cancel = Cancel::default();
            let stop = cancel.clone();
            let load = cx.spawn(async move |view, cx| {
                let result = cx
                    .background_spawn(async move {
                        Plan::preview(&path, &program, &stop)
                            .map(Arc::new)
                            .map_err(|error| error.to_string())
                    })
                    .await;
                let _ = view.update(cx, |view, cx| {
                    view.result = Some(result);
                    cx.notify();
                });
            });
            Preview {
                owner: owner.downgrade(),
                repo,
                tool,
                dialog: None,
                result: None,
                cancel,
                _load: load,
            }
        });
        let content = view.clone();
        let id = window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .width(px(600.))
                .title(text::SUGGEST_FIXUPS)
                .centered()
                .child(content.clone())
        });
        view.update(cx, |view, _| view.dialog = Some(id));
        Some(view)
    }
}

impl Preview {
    fn blocked(&self, cx: &Context<Self>) -> Option<&'static str> {
        self.owner
            .read_with(cx, |app, _| {
                if app.navigation.repo() != Some(&self.repo) {
                    return Some(review::REOPEN_REPOSITORY);
                }
                if app.settings.tool(&self.repo, ABSORB) != Some(self.tool.as_path()) {
                    return Some(text::FIXUP_DISABLED);
                }
                app.refusal(&self.repo, Kind::Commit)
            })
            .unwrap_or(Some(review::REPOSITORY_UNAVAILABLE))
    }

    pub(super) fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel.request();
        if let Some(id) = self.dialog.take() {
            window.close_dialog_by_id(id, cx);
        }
    }

    pub(super) fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Ok(plan)) = &self.result else { return };
        if self.dialog.is_none() || plan.suggestions().is_empty() || self.blocked(cx).is_some() {
            return;
        }
        let plan = plan.clone();
        self.close(window, cx);
        let _ = self.owner.update(cx, |app, cx| {
            app.act(self.repo.clone(), Action::Fixups(plan), window, cx)
        });
    }
}

impl Render for Preview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = v_flex()
            .id("fixup-targets")
            .gap_2()
            .max_h(px(320.))
            .overflow_y_scroll();
        let reason = self.blocked(cx);
        let mut count = 0;
        match &self.result {
            None => body = body.child(text::PREPARING_FIXUPS),
            Some(Err(error)) => {
                body = body.child(div().text_color(cx.theme().danger).child(error.clone()))
            }
            Some(Ok(plan)) => {
                count = plan.suggestions().len();
                if count == 0 {
                    body = body.child(text::NO_FIXUPS)
                }
                for item in plan.suggestions() {
                    body = body.child(
                        v_flex()
                            .gap_1()
                            .p_2()
                            .rounded_md()
                            .bg(cx.theme().muted)
                            .child(format!("{}  {}", &item.target[..7], item.subject))
                            .children(item.edits.iter().map(|edit| {
                                div().text_color(cx.theme().muted_foreground).child(
                                    text::fixup_edit(
                                        &edit.path,
                                        edit.start,
                                        edit.removed,
                                        edit.added,
                                    ),
                                )
                            })),
                    );
                }
                body = body.child(text::remaining_staged(plan.remaining()));
            }
        }
        let enabled = count != 0 && reason.is_none();
        v_flex()
            .gap_2()
            .text_sm()
            .child(self.repo.display().to_string())
            .child(text::FIXUP_HELP)
            .child(body)
            .children(reason)
            .child(
                h_flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        button("cancel-fixups", navigation::CANCEL, true, cx)
                            .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
                    )
                    .child(
                        primary_button("create-fixups", text::create_fixups(count), enabled, cx)
                            .when(enabled, |button| {
                                button.on_click(
                                    cx.listener(|this, _, window, cx| this.submit(window, cx)),
                                )
                            }),
                    ),
            )
    }
}
