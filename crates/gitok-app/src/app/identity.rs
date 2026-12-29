//! Acuan identitas lokal Gitok. Jangan menulis konfigurasi Git.
use super::Gitok;
use crate::i18n::operations as operations_text;
use crate::{
    components::{button, hint},
    theme,
};
use gitok_core::RepoStatus;
use gpui_kit::{
    Context, IntoElement, ParentElement as _, StatefulInteractiveElement as _, Styled as _,
    component::{ActiveTheme as _, h_flex},
    div,
    prelude::FluentBuilder as _,
};

impl Gitok {
    pub(super) fn identity_scope(&self) -> Option<String> {
        if let Some(saved) = &self.project.saved {
            return Some(format!("workspace:{}", saved.name));
        }
        Some(format!("project:{}", self.project.root()?.to_str()?))
    }

    pub(super) fn identity_warning(&self, status: &RepoStatus) -> Option<String> {
        self.identity_difference(status.identity.as_deref().map(String::as_str))
    }

    pub(super) fn identity_difference(&self, active: Option<&str>) -> Option<String> {
        let scope = self.identity_scope()?;
        let expected = self.settings.expected_identity(&scope)?;
        (Some(expected) != active).then(|| {
            format!(
                "Identity mismatch · expected {expected} · active {}",
                active.unwrap_or("unavailable")
            )
        })
    }

    pub(super) fn identity_row(
        &self,
        status: &RepoStatus,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let scope = self.identity_scope();
        let expected = scope
            .as_deref()
            .and_then(|s| self.settings.expected_identity(s));
        let current = status.identity.as_deref().cloned();
        let warning = self.identity_warning(status);
        let label = warning.clone().unwrap_or_else(|| {
            format!(
                "{} · {}",
                status.branch.label(),
                current
                    .as_deref()
                    .unwrap_or(operations_text::GIT_IDENTITY_UNAVAILABLE)
            )
        });
        let saved = expected.is_some();
        let action = if saved {
            operations_text::CLEAR_EXPECTATION
        } else {
            operations_text::EXPECT_THIS_IDENTITY
        };
        let enabled = scope.is_some() && (saved || current.is_some());
        let tip = if saved {
            operations_text::CLEAR_IDENTITY_HINT
        } else {
            operations_text::SAVE_IDENTITY_HINT
        };
        h_flex()
            .gap_2()
            .py_1()
            .min_w_0()
            .text_size(theme::SMALL)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(if warning.is_some() {
                        cx.theme().warning
                    } else {
                        cx.theme().muted_foreground
                    })
                    .child(label),
            )
            .child(hint(
                button("expected-identity", action, enabled, cx).when(enabled, |b| {
                    b.on_click(cx.listener(move |app, _, _, cx| {
                        let Some(key) = scope.clone() else { return };
                        if app.identity_scope().as_ref() != Some(&key) {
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
    }
}
