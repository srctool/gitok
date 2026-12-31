use super::Gitok;
use crate::{
    components::{button, choice_with_id, primary_button},
    i18n::{controls, git_tools as text},
};
use gitok_core::git_tools::{self, Installed, Tool};
use gpui_kit::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Task, WeakEntity, Window,
    component::{WindowExt as _, h_flex, v_flex},
};
use std::{path::PathBuf, sync::Arc};

pub(super) struct Tools {
    owner: WeakEntity<Gitok>,
    session: Arc<()>,
    repo: PathBuf,
    tool: Tool,
    team: Option<Result<Vec<String>, String>>,
    checked: Option<Result<Option<Installed>, String>>,
    task: Option<Task<()>>,
    confirm: bool,
    problem: Option<String>,
}

impl Gitok {
    pub(super) fn git_tools(
        &self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Tools>> {
        if w.has_active_dialog(cx) || self.operations.is_closing() {
            return None;
        }
        let repo = self.navigation.repo()?.clone();
        let session = self.project.session.clone();
        let owner = cx.weak_entity();
        let panel = cx.new(|_| Tools {
            repo,
            tool: Tool::Actionlint,
            session,
            owner,
            team: None,
            checked: None,
            task: None,
            confirm: false,
            problem: None,
        });
        let content = panel.clone();
        w.open_dialog(cx, move |d, w, _| {
            d.title(text::TITLE)
                .width(w.viewport_size().width * 0.78)
                .centered()
                .child(content.clone())
        });
        panel.update(cx, |p, cx| p.refresh(false, false, cx));
        Some(panel)
    }
}

impl Tools {
    fn active(&self, cx: &Context<Self>) -> Option<Entity<Gitok>> {
        let owner = self.owner.upgrade()?;
        let app = owner.read(cx);
        (Arc::ptr_eq(&app.project.session, &self.session)
            && app.navigation.repo() == Some(&self.repo))
        .then_some(owner)
    }

    pub(super) fn refresh(&mut self, probe: bool, install: bool, cx: &mut Context<Self>) {
        if self.task.is_some()
            || (probe && self.active(cx).is_none())
            || (install && (!self.confirm || !probe))
        {
            return;
        }
        self.confirm = false;
        self.problem = None;
        let tool = self.tool;
        let repo = self.repo.clone();
        self.task = Some(cx.spawn(async move |this, cx| {
            let (team, checked) = cx
                .background_spawn(async move {
                    let team = git_tools::recommendations(&repo);
                    let checked = probe.then(|| {
                        if install {
                            tool.install(&repo)
                        } else {
                            tool.check(&repo)
                        }
                    });
                    (team, checked)
                })
                .await;
            let _ = this.update(cx, |p, cx| {
                p.task = None;
                p.team = Some(team);
                p.checked = checked;
                cx.notify();
            });
        }));
        cx.notify();
    }

    #[cfg(not(feature = "production"))]
    pub(super) fn ready(&self) -> bool {
        self.task.is_none()
    }
    pub(super) fn confirm_install(&mut self, value: bool, cx: &mut Context<Self>) {
        self.confirm = value;
        cx.notify();
    }
    pub(super) fn select(&mut self, tool: Tool, cx: &mut Context<Self>) {
        if self.task.is_none() && self.tool != tool {
            self.tool = tool;
            self.refresh(true, false, cx);
        }
    }
    fn installed(&self) -> Option<&Installed> {
        self.checked.as_ref()?.as_ref().ok()?.as_ref()
    }
    pub(super) fn toggle(&mut self, enable: bool, cx: &mut Context<Self>) {
        if self.task.is_some() || self.confirm {
            return;
        }
        let Some(owner) = self.active(cx) else {
            return;
        };
        let path = if enable {
            let Some(tool) = self.installed() else {
                return;
            };
            Some(tool.path.as_path())
        } else {
            None
        };
        self.problem = owner.update(cx, |app, cx| {
            let result = app.settings.set_tool(&self.repo, self.tool.name(), path);
            if result.is_ok() && self.tool == Tool::Ftp {
                app.project.deploy_logins.clear_repo(&self.repo);
            }
            cx.notify();
            result.err()
        });
        cx.notify();
    }
}

impl Render for Tools {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = v_flex()
            .gap_2()
            .text_sm()
            .child(self.repo.display().to_string());
        let Some(owner) = self.active(cx) else {
            return body.child(text::INVALID);
        };
        let enabled = owner.read(cx).settings.tool(&self.repo, self.tool.name());
        let mut body = body
            .child(match &self.team {
                None => controls::LOADING.to_owned(),
                Some(Err(e)) => e.clone(),
                Some(Ok(tools)) if tools.is_empty() => text::NONE.into(),
                Some(Ok(tools)) => format!("{} · {}", text::TEAM, tools.join(", ")),
            })
            .child({
                let mut tabs = h_flex().flex_wrap().gap_2();
                for tool in [
                    Tool::Actionlint,
                    Tool::Lfs,
                    Tool::Sizer,
                    Tool::Cliff,
                    Tool::Difftastic,
                    Tool::Mergiraf,
                    Tool::Betterleaks,
                    Tool::Absorb,
                    Tool::Ftp,
                ] {
                    tabs = tabs.child(
                        choice_with_id(tool.name(), tool.name(), tool == self.tool, cx)
                            .on_click(cx.listener(move |v, _, _, cx| v.select(tool, cx))),
                    );
                }
                tabs
            })
            .child(match self.tool {
                Tool::Actionlint => text::ACTIONLINT,
                Tool::Lfs => text::LFS,
                Tool::Sizer => text::SIZER,
                Tool::Cliff => text::CLIFF,
                Tool::Difftastic => text::DIFFTASTIC,
                Tool::Mergiraf => text::MERGIRAF,
                Tool::Betterleaks => text::BETTERLEAKS,
                Tool::Absorb => text::ABSORB,
                Tool::Ftp => text::FTP,
            })
            .child(match enabled {
                Some(path) => format!("{} · {}", text::ENABLED, path.display()),
                None => text::OFF.into(),
            })
            .children(self.problem.clone());
        if self.task.is_some() {
            return body.child(controls::LOADING);
        }
        if self.confirm {
            return body
                .child(text::INSTALL_HELP)
                .child(self.tool.installer())
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            button("cancel", text::CANCEL, true, cx).on_click(cx.listener(
                                |v, _, _, cx| {
                                    v.confirm_install(false, cx);
                                },
                            )),
                        )
                        .child(
                            primary_button("confirm", text::CONFIRM, true, cx)
                                .on_click(cx.listener(|v, _, _, cx| v.refresh(true, true, cx))),
                        ),
                );
        }
        let mut row = h_flex().gap_2().flex_wrap().child(
            button(
                "check",
                if self.checked.is_some() {
                    text::AGAIN
                } else {
                    text::CHECK
                },
                true,
                cx,
            )
            .on_click(cx.listener(|v, _, _, cx| v.refresh(true, false, cx))),
        );
        match &self.checked {
            None => body = body.child(text::UNKNOWN),
            Some(Ok(Some(tool))) => {
                body = body.child(format!("{} · {}", tool.version, tool.path.display()));
                if enabled.is_none() {
                    row = row.child(
                        primary_button("enable", text::ENABLE, true, cx)
                            .on_click(cx.listener(|v, _, _, cx| v.toggle(true, cx))),
                    );
                } else if enabled != Some(tool.path.as_path()) {
                    body = body.child(text::DIFFERENT);
                }
            }
            Some(Ok(None)) => {
                body = body.child(text::MISSING);
                if !self.tool.installer().is_empty() {
                    row = row.child(button("install", text::INSTALL, true, cx).on_click(
                        cx.listener(|v, _, _, cx| {
                            v.confirm_install(true, cx);
                        }),
                    ));
                }
            }
            Some(Err(e)) => body = body.child(e.clone()),
        }
        if enabled.is_some() {
            row = row.child(
                button("disable", text::DISABLE, true, cx)
                    .on_click(cx.listener(|v, _, _, cx| v.toggle(false, cx))),
            );
        }
        body.child(
            row.child(
                button("manual", text::MANUAL, true, cx)
                    .on_click(cx.listener(|v, _, _, cx| cx.open_url(v.tool.manual()))),
            ),
        )
    }
}
