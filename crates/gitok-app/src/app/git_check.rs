//! Satu pemeriksaan per jendela. Saat Git kembali, hanya baca ulang
//! proyek yang masih aktif. Pekerjaan yang gagal tidak diantrekan lagi.
use super::{Gitok, queue::Action};
use crate::components::button;
use gitok_core::{GitError, GitProgram};
use gpui_kit::{
    AnyElement, AppContext as _, Context, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Task, Window,
    component::{ActiveTheme as _, h_flex, v_flex},
    div,
    prelude::FluentBuilder as _,
};

#[derive(Default)]
pub(super) struct GitCheck {
    pub(super) verified: Option<GitProgram>,
    pub(super) problem: Option<String>,
    pub(super) pending: Option<Task<()>>,
}

impl Gitok {
    pub(super) fn git_ready(&self) -> bool {
        self.git_check.verified.is_some()
    }

    pub(super) fn git_lost(
        &mut self,
        error: &GitError,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !matches!(error, GitError::NotInstalled | GitError::Unavailable(_)) {
            return;
        }
        self.git_check.verified = None;
        let reason = "Git became unavailable. Check the repository after reconnecting. Gitok will not repeat the operation.";
        self.git_check.problem = Some(reason.into());
        self.follow_auto_fetch(window, cx);
        cx.notify();
    }

    pub(super) fn probe_git(&mut self, retry: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.git_check.pending.is_some() || !self.can_change_git() {
            return;
        }
        let choice = self.settings.git_program();
        self.git_check.verified = None;
        self.follow_auto_fetch(window, cx);
        #[cfg(not(feature = "production"))]
        super::flows::PROBE_STARTED.get_or_init(std::time::Instant::now);
        self.git_check.pending = Some(cx.spawn_in(window, async move |owner, cx| {
            let result = cx
                .background_spawn(async move { gitok_core::probe_git(choice, retry) })
                .await;
            let _ = owner.update_in(cx, |app, window, cx| {
                app.git_check.pending = None;
                match result {
                    Ok(program) => app.git_verified(program, window, cx),
                    Err(error) => {
                        let reason = match error {
                            GitError::NotInstalled => {
                                "Git not found. Install Git or choose its location.".into()
                            }
                            _ => error.to_string(),
                        };
                        app.git_check.problem = Some(reason);
                        cx.notify();
                    }
                }
            });
        }));
        cx.notify();
    }

    pub(super) fn git_verified(
        &mut self,
        program: GitProgram,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        gitok_core::set_git_program(Some(program.path.clone()));
        self.git_check.verified = Some(program);
        self.git_check.problem = None;
        self.refresh(window, cx);
    }

    pub(super) fn git_requirement(&self, action: &Action) -> Option<&'static str> {
        match self.git_check.verified.as_ref() {
            None => Some("Check Git before continuing"),
            Some(git)
                if !git.supports_switch
                    && matches!(
                        action,
                        Action::Switch(_) | Action::CreateBranch(_) | Action::CheckoutCommit { .. }
                    ) =>
            {
                Some("Switching branches requires Git 2.23 or newer")
            }
            _ => None,
        }
    }

    pub(super) fn git_guide(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let problem = self.git_check.problem.as_ref()?;
        let enabled = self.can_change_git();
        let url = if cfg!(target_os = "macos") {
            "https://git-scm.com/install/mac"
        } else if cfg!(windows) {
            "https://git-scm.com/install/windows"
        } else {
            "https://git-scm.com/install/linux"
        };
        let message = if self.project.workspace().is_some() {
            format!("{problem} Displayed data may be out of date.")
        } else {
            problem.clone()
        };
        let settings = button("git-settings", "Git settings", true, cx)
            .on_click(cx.listener(|app, _, _, cx| app.open_settings(cx)));
        #[cfg(not(feature = "production"))]
        let settings = super::flows::measure(settings, super::flows::GIT_SETTINGS);
        Some(
            v_flex()
                .flex_none()
                .p_3()
                .gap_1()
                .text_sm()
                .bg(cx.theme().secondary)
                .child(div().child(message))
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap_1()
                        .child(
                            button("git-pick", "Choose Git…", enabled, cx).when(enabled, |b| {
                                b.on_click(cx.listener(|app, _, window, cx| {
                                    app.open_settings(cx);
                                    app.choose_git_program(window, cx);
                                }))
                            }),
                        )
                        .child(
                            button("git-reset", "Use PATH", enabled, cx).when(enabled, |b| {
                                b.on_click(cx.listener(|app, _, window, cx| {
                                    app.reset_git_program(window, cx)
                                }))
                            }),
                        )
                        .when(self.preferences.is_none(), |row| row.child(settings))
                        .child(
                            button("git-install", "Installation guide", true, cx)
                                .on_click(move |_, _, cx| cx.open_url(url)),
                        )
                        .child(button("git-retry", "Check again", enabled, cx).when(
                            enabled,
                            |b| {
                                b.on_click(
                                    cx.listener(|app, _, window, cx| {
                                        app.probe_git(true, window, cx)
                                    }),
                                )
                            },
                        )),
                )
                .into_any_element(),
        )
    }
}
