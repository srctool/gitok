//! Tampilan baca-saja atas status terbaru dan masalah yang masih tersimpan.
use std::{path::PathBuf, sync::Arc};

use gitok_core::{RepoNode, RepoState, redact_diagnostic};
use gpui_kit::{
    AnyElement, AppContext as _, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, StatefulInteractiveElement as _, Styled as _, WeakEntity, Window,
    assets::IconName,
    component::{ActiveTheme as _, Icon, Sizable as _, WindowExt as _, h_flex, v_flex},
    div, px,
};

use super::{
    Gitok,
    navigation::Page,
    notice::{Kind, Notice},
};
use crate::{
    components::{button, message_with},
    i18n::{health as text, navigation},
};

pub(super) struct Health {
    owner: WeakEntity<Gitok>,
    session: Arc<()>,
}

#[derive(Clone, PartialEq)]
struct Item {
    line: String,
    notice: Option<Notice>,
    page: Page,
}

impl Item {
    fn new(line: impl AsRef<str>) -> Self {
        Self {
            line: redact_diagnostic(line.as_ref()),
            notice: None,
            page: Page::Changes,
        }
    }
}

struct Row {
    path: PathBuf,
    name: String,
    items: Vec<Item>,
    active: bool,
}

pub(super) fn summary(
    diagnosis: Option<&gitok_core::health::Diagnosis>,
    push: Option<&super::push_check::PushCheck>,
) -> Option<String> {
    let receipt = push.map(super::push_check::PushCheck::summary);
    match diagnosis {
        Some(report) => Some(text::summary(report, receipt)),
        None => receipt,
    }
}

impl Notice {
    pub(super) fn health_summary(&self) -> Option<String> {
        let Kind::Operation {
            step,
            diagnosis,
            push,
            ..
        } = &self.kind
        else {
            return None;
        };
        let summary = summary(diagnosis.as_deref(), push.as_deref())
            .unwrap_or_else(|| self.text.lines().next().unwrap_or_default().to_owned());
        Some(redact_diagnostic(&text::operation(step, &summary)))
    }
}

impl Gitok {
    fn health_row(&self, repo: &RepoNode) -> Row {
        let mut items = Vec::new();
        let mut active = false;
        match &repo.state {
            RepoState::Ready(status) => {
                active = status.ongoing.is_some() || !status.conflicts.is_empty();
                for issue in status.health_issues() {
                    let line = match issue {
                        gitok_core::health::Issue::MissingTrackingRef(name) => {
                            text::upstream(&name, self.upstream_note(&repo.path, &status.branch))
                        }
                        _ => text::issue(&issue, !status.conflicts.is_empty()),
                    };
                    items.push(Item::new(line));
                }
                if let Some(reason) = status.branch.push_config.problem() {
                    items.push(Item {
                        page: Page::Remotes,
                        ..Item::new(reason)
                    });
                }
            }
            RepoState::Failed(error) => items.push(Item::new(error.to_string())),
            RepoState::Uninitialized => items.push(Item::new(text::UNINITIALIZED)),
        }
        for notice in self.project.problems.for_repo(&repo.path) {
            if let Some(line) = notice.health_summary() {
                items.push(Item {
                    line,
                    notice: Some(notice.clone()),
                    page: Page::Changes,
                });
            }
        }
        if let Some(failure) = &self.batch_failure
            && failure.repo == repo.path
            && self.project.contains(&failure.project)
        {
            let line = summary(failure.diagnosis.as_deref(), failure.push.as_deref())
                .unwrap_or_else(|| failure.text.to_string());
            items.push(Item::new(line));
        }
        if self.project.fetching.problem(&repo.path).is_some() {
            items.push(Item::new(self.fetch_hint(&repo.path).as_ref()));
        }
        if let Some(drift) = repo.drift
            && (drift.ahead != 0 || drift.behind != 0)
        {
            items.push(Item::new(text::drift(drift.ahead, drift.behind)));
        }
        Row {
            name: repo.name(),
            path: repo.path.clone(),
            items,
            active,
        }
    }

    fn health_rows(&self) -> Vec<Row> {
        let Some(workspace) = self.project.workspace() else {
            return Vec::new();
        };
        let mut rows = workspace
            .repos
            .iter()
            .map(|repo| self.health_row(repo))
            .collect::<Vec<_>>();
        rows.sort_by_key(|row| (!row.active, row.items.is_empty()));
        rows
    }

    #[cfg(not(feature = "production"))]
    pub(super) fn health_lines(&self, path: &std::path::Path) -> Vec<String> {
        self.health_rows()
            .into_iter()
            .find(|row| row.path == path)
            .map(|row| row.items.into_iter().map(|item| item.line).collect())
            .unwrap_or_default()
    }

    pub(super) fn health_hint(
        &self,
        repo: &RepoNode,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.notice.is_some() || self.navigation.tab().all_changes.is_some() {
            return None;
        }
        let problem = self.project.problems.for_repo(&repo.path).next()?;
        let open = button("open-health", text::TITLE, true, cx).on_click(cx.listener(
            |app, _, window, cx| {
                app.show_health(window, cx);
            },
        ));
        Some(message_with(
            "health-summary",
            Icon::new(IconName::TriangleAlert).xsmall(),
            problem.health_summary()?,
            cx.theme().warning,
            Some(open.into_any_element()),
            cx,
        ))
    }

    pub(super) fn show_health(&self, window: &mut Window, cx: &mut Context<Self>) {
        if window.has_active_dialog(cx) || self.project.workspace().is_none() {
            return;
        }
        let owner = cx.entity();
        let view = cx.new(|cx: &mut Context<Health>| {
            cx.observe(&owner, |_, _, cx| cx.notify()).detach();
            Health {
                owner: owner.downgrade(),
                session: self.project.session.clone(),
            }
        });
        window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .title(text::TITLE)
                .centered()
                .width(px(650.))
                .child(view.clone())
        });
    }
}

impl Health {
    fn review(&self, path: PathBuf, item: &Item, window: &mut Window, cx: &mut Context<Self>) {
        let _ = self.owner.update(cx, |app, cx| {
            if !Arc::ptr_eq(&self.session, &app.project.session) {
                return;
            }
            let Some(repo) = app.project.workspace().and_then(|w| w.find(&path)) else {
                return;
            };
            if !app.health_row(repo).items.contains(item) {
                return;
            }
            window.close_dialog(cx);
            app.select(path, window, cx);
            app.show_page(item.page, cx);
            app.notice = item.notice.clone();
            cx.notify();
        });
    }
}

impl Render for Health {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let panel = v_flex().gap_3().text_sm();
        let Some((rows, ready)) = self
            .owner
            .read_with(cx, |app, _| {
                Arc::ptr_eq(&self.session, &app.project.session).then(|| {
                    (
                        app.health_rows(),
                        app.git_ready() && !app.project.is_reading(),
                    )
                })
            })
            .ok()
            .flatten()
        else {
            return panel.child(text::CHANGED);
        };
        let mut list = v_flex()
            .id("health-list")
            .gap_3()
            .max_h(px(320.))
            .overflow_y_scroll();
        for (index, row) in rows.into_iter().enumerate() {
            let mut section = v_flex()
                .flex_none()
                .gap_1()
                .border_b_1()
                .border_color(cx.theme().border)
                .pb_2()
                .child(row.name)
                .child(
                    div()
                        .text_color(cx.theme().muted_foreground)
                        .child(redact_diagnostic(&row.path.display().to_string())),
                );
            if row.items.is_empty() {
                section = section.child(div().text_color(cx.theme().success).child(text::CLEAR));
            }
            for (i, item) in row.items.into_iter().enumerate() {
                let path = row.path.clone();
                let line = item.line.clone();
                #[cfg(not(feature = "production"))]
                let has_notice = item.notice.is_some();
                let review = button(format!("health-review-{index}-{i}"), text::REVIEW, true, cx)
                    .on_click(cx.listener(move |view, _, window, cx| {
                        view.review(path.clone(), &item, window, cx)
                    }));
                #[cfg(not(feature = "production"))]
                let review = if has_notice {
                    super::flows::measure(review, super::flows::HEALTH_REVIEW)
                } else {
                    review
                };
                section = section.child(
                    h_flex()
                        .gap_2()
                        .child(div().flex_1().min_w_0().child(line))
                        .child(review),
                );
            }
            list = list.child(section);
        }
        let refresh = button("health-check", navigation::CHECK_AGAIN, ready, cx).on_click(
            cx.listener(|view, _, window, cx| {
                let _ = view.owner.update(cx, |app, cx| {
                    if Arc::ptr_eq(&view.session, &app.project.session)
                        && app.git_ready()
                        && !app.project.is_reading()
                    {
                        app.refresh(window, cx);
                    }
                });
            }),
        );
        #[cfg(not(feature = "production"))]
        let refresh = super::flows::measure(refresh, super::flows::HEALTH_CHECK);
        panel
            .child(list)
            .child(h_flex().justify_end().child(refresh))
    }
}
