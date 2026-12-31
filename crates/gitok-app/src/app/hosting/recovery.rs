//! Bantuan hanya muncul saat pengguna membuka panel hosting.
use super::*;
use crate::i18n::controls;
use gpui_kit::{ClipboardItem, PathPromptOptions};
use std::path::PathBuf;

impl Panel {
    fn choose_cli(&mut self, cx: &mut Context<Self>) {
        let path = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(
                if self.repository.is_gitlab() {
                    messages::CHOOSE_GLAB_EXECUTABLE
                } else {
                    crate::i18n::review::CHOOSE_GITHUB_CLI_EXECUTABLE
                }
                .into(),
            ),
        });
        cx.spawn(async move |view, cx| {
            let Ok(result) = path.await else { return };
            let _ = view.update(cx, |panel, cx| match result {
                Ok(Some(paths)) => {
                    if let Some(path) = paths.into_iter().next() {
                        panel.use_cli(Some(path), cx)
                    }
                }
                Err(_) => {
                    panel.error = Some(Error::LaunchFailed);
                    cx.notify();
                }
                _ => {}
            });
        })
        .detach();
    }

    fn use_cli(&mut self, path: Option<PathBuf>, cx: &mut Context<Self>) {
        if self.stale {
            return;
        }
        let saved = self.owner.update(cx, |app, cx| {
            let result = if self.repository.is_gitlab() {
                app.settings.set_gitlab_cli(path.clone())
            } else {
                app.settings.set_github_cli(path.clone())
            };
            if let Err(error) = result {
                app.notice = Some(error.into());
                cx.notify();
                return false;
            }
            true
        });
        if !matches!(saved, Ok(true)) {
            return;
        }
        self.cancel.request();
        self.cancel = Cancel::default();
        if let Some(provider) = provider_for(&self.remote, self.cancel.clone(), path.as_deref()) {
            self.provider = provider;
            self.refresh(cx);
        }
    }

    pub(super) fn recovery(&self, error: &Error, cx: &Context<Self>) -> impl IntoElement {
        let url = self.repository.url();
        let gitlab = self.repository.is_gitlab();
        let (choose, guide) = if gitlab {
            (messages::CHOOSE_GLAB, "https://docs.gitlab.com/cli/")
        } else {
            (controls::CHOOSE_GH, "https://cli.github.com/")
        };
        let mut actions = h_flex().gap_1().flex_wrap();
        let program = matches!(
            error,
            Error::MissingCli | Error::LaunchFailed | Error::PermissionDenied
        );
        if program {
            actions = actions
                .child(
                    button("choose-gh", choose, true, cx)
                        .on_click(cx.listener(|view, _, _, cx| view.choose_cli(cx))),
                )
                .child(
                    button("gh-path", crate::i18n::navigation::USE_PATH, true, cx)
                        .on_click(cx.listener(|view, _, _, cx| view.use_cli(None, cx))),
                )
                .child(
                    button(
                        "gh-install",
                        crate::i18n::navigation::INSTALLATION_GUIDE,
                        true,
                        cx,
                    )
                    .on_click(move |_, _, cx| cx.open_url(guide)),
                );
        }
        if matches!(error, Error::Authentication) {
            let sign_in = self.repository.login_command();
            actions = actions.child(
                button("gh-sign-in", controls::COPY_SIGN_IN_COMMAND, true, cx).on_click(
                    move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(sign_in.clone()))
                    },
                ),
            );
        }
        if program
            || matches!(
                error,
                Error::Authentication | Error::Access | Error::AccessAs(_)
            )
        {
            actions = actions.child(
                button("gh-recheck", crate::i18n::navigation::CHECK_AGAIN, true, cx)
                    .on_click(cx.listener(|view, _, _, cx| view.refresh(cx))),
            );
        }
        if !self.stale {
            actions = actions.child(
                button("gh-browser", self.open_label(), true, cx)
                    .on_click(move |_, _, cx| cx.open_url(&url)),
            );
        }
        v_flex()
            .gap_2()
            .p_2()
            .child(div().text_color(cx.theme().danger).child(if gitlab {
                messages::gitlab_error(error)
            } else {
                error.to_string()
            }))
            .child(actions)
    }
}
