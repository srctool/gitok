//! Bantuan hanya muncul saat pengguna membuka fitur GitHub.
use super::*;
use crate::i18n::controls;
use gpui_kit::{ClipboardItem, PathPromptOptions};
use std::path::PathBuf;

const SIGN_IN: &str = "gh auth login --hostname github.com --web";

impl Panel {
    fn choose_cli(&mut self, cx: &mut Context<Self>) {
        let path = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(crate::i18n::review::CHOOSE_GITHUB_CLI_EXECUTABLE.into()),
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
            if let Err(error) = app.settings.set_github_cli(path.clone()) {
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
        if let Some(provider) = GitHubProvider::new(&self.remote, self.cancel.clone()) {
            self.provider = Arc::new(provider.with_program(path.as_deref()));
            self.refresh(cx);
        }
    }

    pub(super) fn recovery(&self, error: &Error, cx: &Context<Self>) -> impl IntoElement {
        let url = format!("https://github.com/{}", self.slug);
        let mut actions = h_flex().gap_1().flex_wrap();
        let program = matches!(
            error,
            Error::MissingCli | Error::LaunchFailed | Error::PermissionDenied
        );
        if program {
            actions = actions
                .child(
                    button("choose-gh", controls::CHOOSE_GH, true, cx)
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
                    .on_click(|_, _, cx| cx.open_url("https://cli.github.com/")),
                );
        }
        if matches!(error, Error::Authentication) {
            actions = actions.child(
                button("gh-sign-in", controls::COPY_SIGN_IN_COMMAND, true, cx).on_click(
                    |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(SIGN_IN.into())),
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
                button(
                    "gh-browser",
                    crate::i18n::navigation::OPEN_ON_GITHUB,
                    true,
                    cx,
                )
                .on_click(move |_, _, cx| cx.open_url(&url)),
            );
        }
        v_flex()
            .gap_2()
            .p_2()
            .child(div().text_color(cx.theme().danger).child(error.to_string()))
            .child(actions)
    }
}
