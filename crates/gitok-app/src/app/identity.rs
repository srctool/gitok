//! Acuan identitas lokal Gitok. Jangan menulis konfigurasi Git.
use super::Gitok;
use crate::i18n::navigation as text;
use crate::i18n::operations as operations_text;
use crate::i18n::profiles as profile_text;
use crate::{
    components::{button, hint},
    theme,
};
use gitok_core::RepoStatus;
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _,
    component::{ActiveTheme as _, h_flex},
    div,
    prelude::FluentBuilder as _,
};
use std::path::Path;

impl Gitok {
    pub(super) fn identity_warning(&self, status: &RepoStatus) -> Option<String> {
        self.identity_difference(
            self.navigation.repo()?,
            status.identity.as_deref().map(String::as_str),
        )
    }

    pub(super) fn identity_difference(&self, repo: &Path, active: Option<&str>) -> Option<String> {
        let scope = self.settings_scope();
        let expected = self
            .settings
            .profiles()
            .active(repo)
            .map(|(_, value)| value)
            .or_else(|| self.settings.expected_identity(scope.as_deref()?))?;
        (Some(expected) != active).then(|| operations_text::identity_mismatch(expected, active))
    }

    pub(super) fn identity_row(
        &self,
        status: &RepoStatus,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let scope = self.settings_scope();
        let expected = scope
            .as_deref()
            .and_then(|s| self.settings.expected_identity(s));
        let current = status.identity.as_deref().cloned();
        let warning = self.identity_warning(status);
        let label = warning.clone().unwrap_or_else(|| {
            operations_text::branch_identity(&status.branch.label(), current.as_deref())
        });
        let profile = self
            .navigation
            .repo()
            .and_then(|repo| self.settings.profiles().active(repo));
        let label = if let Some((name, _)) = profile {
            profile_text::label(name, &label)
        } else {
            label
        };
        let saved = expected.is_some();
        let action = if profile.is_some() {
            profile_text::TITLE
        } else if saved {
            operations_text::CLEAR_EXPECTATION
        } else {
            operations_text::EXPECT_THIS_IDENTITY
        };
        let enabled = profile.is_some() || scope.is_some() && (saved || current.is_some());
        let tip = if profile.is_some() {
            profile_text::HELP
        } else if saved {
            operations_text::CLEAR_IDENTITY_HINT
        } else {
            operations_text::SAVE_IDENTITY_HINT
        };
        let assigned = profile.is_some();
        let tools = self
            .navigation
            .tab()
            .file
            .as_ref()
            .map(|file| file.commit_tools);
        h_flex()
            .gap_2()
            .py_1()
            .min_w_0()
            .text_size(theme::SMALL)
            .when(tools.is_some(), |row| {
                row.child(
                    div()
                        .flex_none()
                        .child(crate::i18n::Count::Staged.label(status.staged.len())),
                )
            })
            .child(hint(
                div()
                    .id("commit-identity")
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(if warning.is_some() {
                        cx.theme().warning
                    } else {
                        cx.theme().muted_foreground
                    })
                    .child(label.clone()),
                label,
            ))
            .when(tools != Some(false) || warning.is_some(), |row| {
                row.child(hint(
                    button("expected-identity", action, enabled, cx).when(enabled, |b| {
                        b.on_click(cx.listener(move |app, _, window, cx| {
                            if assigned {
                                app.profiles(window, cx);
                                return;
                            }
                            let Some(key) = scope.clone() else { return };
                            if app.settings_scope().as_ref() != Some(&key) {
                                return;
                            }
                            let next = if saved { None } else { current.clone() };
                            if let Err(error) = app.settings.set_expected_identity(key, next) {
                                app.notice = Some(error.into());
                            }
                            cx.notify();
                        }))
                    }),
                    tip,
                ))
            })
            .when_some(tools, |row, visible| {
                let title = if visible {
                    text::HIDE_COMMIT_TOOLS
                } else {
                    text::COMMIT_TOOLS
                };
                let toggle = button("commit-tools", title, true, cx)
                    .aria_expanded(visible)
                    .on_click(cx.listener(|app, _, _, cx| {
                        if let Some(file) = app.navigation.file_mut() {
                            file.commit_tools = !file.commit_tools;
                            cx.notify();
                        }
                    }));
                #[cfg(not(feature = "production"))]
                let toggle = super::flows::measure(toggle, super::flows::COMMIT_TOOLS);
                row.child(toggle)
            })
    }
}
