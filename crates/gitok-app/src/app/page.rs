//! Kerangka halaman: judul, tab, pesan, dan footer yang sama untuk semua isi.

use crate::i18n::navigation as text;
use gitok_core::{RepoKind, RepoNode, RepoState, RepoStatus};
use gpui_kit::{
    AnyElement, Context, Div, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window,
    component::{ActiveTheme as _, Sizable as _, h_flex, spinner::Spinner, v_flex},
    div,
    prelude::FluentBuilder as _,
    px,
};

use super::{
    Gitok,
    navigation::Page,
    notice::Place,
    queue::{Action, Kind},
    repositories::{branch_label, drift_label},
};
use crate::{
    components::{Pressable as _, blank, button, counted_button, hint, primary_button, ringed},
    motion::Glow,
    platform::shortcuts,
    theme,
};

/// Tombol di judul repo dan pilihan yang sama di Command Palette.
pub(super) struct RemoteAction {
    id: &'static str,
    pub(super) name: &'static str,
    count: Option<u32>,
    tip: SharedString,
    pub(super) action: Action,
}

impl Gitok {
    pub(super) fn remote_actions(&self, repo: &RepoNode, status: &RepoStatus) -> Vec<RemoteAction> {
        let branch = &status.branch;
        let mut actions = Vec::new();
        let mut add = |id, name, count, tip, action| {
            actions.push(RemoteAction {
                id,
                name,
                count,
                tip,
                action,
            })
        };
        if branch.has_remote {
            add(
                "fetch",
                text::FETCH,
                None,
                self.fetch_hint(&repo.path),
                Action::Fetch,
            );
        }
        if let Some(target) = branch.push_target() {
            let pull = |then_push: bool| Action::Pull {
                branch: target.branch.clone(),
                then_push: then_push.then(|| branch.push_config.clone()),
                strategy: self.settings.pull().strategy(),
            };
            if branch.upstream.is_some() {
                add(
                    "pull",
                    text::PULL,
                    Some(branch.behind),
                    text::PULL_HINT.into(),
                    pull(false),
                );
                add(
                    "push",
                    text::PUSH,
                    branch.outgoing,
                    target.push_config.summary().into(),
                    Action::Push(target.clone()),
                );
                add(
                    "sync",
                    text::SYNC,
                    None,
                    text::PULL_THEN_PUSH.into(),
                    pull(true),
                );
            } else if branch.has_remote {
                add(
                    "publish",
                    if target.push_config.sets_upstream() {
                        text::PUBLISH_AND_TRACK
                    } else {
                        text::PUBLISH
                    },
                    branch.outgoing,
                    if target.push_config.sets_upstream() {
                        format!("{} · Set this destination as the Pull upstream. For a one-time push, use Remotes → Push to…",target.push_config.summary()).into()
                    } else {
                        target.push_config.summary().into()
                    },
                    Action::Push(target),
                );
            }
        }
        actions
    }

    pub(super) fn render_page(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let content = self.render_page_content(window, cx);
        if let Some(guide) = self.git_guide(cx) {
            return v_flex()
                .size_full()
                .child(guide)
                .child(div().flex_1().min_h_0().child(content))
                .into_any_element();
        }
        content
    }

    fn render_page_content(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if let Some(preferences) = &self.preferences {
            return self.render_settings(preferences, cx);
        }
        if self.chooser.is_open {
            return self.render_chooser(cx);
        }
        let draft = self
            .navigation
            .repo()
            .cloned()
            .map(|repo| self.draft(&repo, window, cx));
        let page = v_flex().size_full().min_w_0();
        let (Some(repo), Some(draft)) = (self.selected_repo(), draft) else {
            let is_reading = self.project.is_reading();
            if let Some(folder) = self.project.folder().filter(|_| is_reading) {
                let name = folder.file_name().unwrap_or(folder.as_os_str());
                let title = self
                    .project
                    .saved
                    .as_ref()
                    .map(|saved| saved.name.clone())
                    .unwrap_or_else(|| name.display().to_string());
                return page
                    .child(heading(title))
                    .when(self.project.is_slow(), |this| {
                        this.child(super::skeleton::Shape::Project.render(cx))
                    })
                    .into_any_element();
            }
            return self.render_chooser(cx);
        };
        let tab = self.navigation.tab();
        let content = match &repo.state {
            RepoState::Ready(_)
                if tab.commit.is_none() && tab.timeline.is_none() && tab.pending.visible() =>
            {
                super::skeleton::Shape::List.render(cx)
            }
            RepoState::Ready(status) => match self.navigation.page() {
                Page::Changes => self.render_changes(repo, status, &draft, cx),
                Page::History => self.render_history(cx),
                Page::Branches => self.render_branches(repo, cx),
                Page::Stashes => self.render_stashes(repo, status, cx),
                Page::Worktrees => self.render_worktrees(repo, cx),
                Page::Remotes => self.render_remotes(repo, cx),
            },
            RepoState::Uninitialized => blank(
                match &repo.kind {
                    RepoKind::Submodule { url: Some(url), .. } => {
                        format!("Submodule not initialized. Choose Initialize to get its files from {url}.")
                    }
                    _ => {
                        text::SUBMODULE_MISSING_URL.into()
                    }
                },
                cx,
            )
            .into_any_element(),
            RepoState::Failed(error) => {
                blank(format!("This repository could not be read. {error}"), cx).into_any_element()
            }
        };
        page.children(self.render_repo_tabs(cx))
            .child(self.render_heading(repo, cx))
            .when(repo.status().is_some(), |this| {
                this.child(self.render_tabs(cx))
            })
            .children(self.render_closing(cx))
            .children(self.render_notices(cx))
            .child(div().flex_1().min_h_0().child(content))
            .child(self.render_footer(repo, cx))
            .into_any_element()
    }

    fn render_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (bright, dim) = (theme.foreground, theme.muted_foreground);
        let all = self.navigation.tab().all_changes.is_some();
        h_flex()
            .flex_none()
            .flex_wrap()
            .px_6()
            .pb_2()
            // Tulisannya, bukan latarnya, yang sejajar dengan judul.
            .ml(px(-8.))
            .gap(px(2.))
            .children(Page::ALL.map(|page| {
                let active = !all && self.navigation.page() == page;
                let glow = Glow::new(theme.list_hover, theme.border)
                    .selected(active.then_some(theme.muted));
                let title = page.title();
                #[cfg(not(feature = "production"))]
                let title = super::flows::tab_title(page, title);
                let tab = ringed(div().id(("repo-page", page as usize)))
                    .px(px(6.))
                    .rounded_md()
                    .text_size(theme::MEDIUM)
                    // Tebalnya tetap, supaya tab lain tidak bergeser.
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if active { bright } else { dim })
                    .hover(move |style| style.text_color(bright))
                    .pressable(title, cx)
                    .aria_selected(active)
                    .child(glow)
                    .child(title)
                    .on_click(cx.listener(move |this, _, _, cx| this.show_page(page, cx)));
                #[cfg(not(feature = "production"))]
                let tab = super::flows::measure(tab, super::flows::FIRST_TAB + page as usize);
                tab
            }))
            .when(
                self.project.workspace().is_some_and(|w| w.repos.len() > 1),
                |bar| {
                    bar.child(
                        crate::components::choice(text::ALL_CHANGES, all, cx)
                            .on_click(cx.listener(|this, _, _, cx| this.open_all_changes(cx))),
                    )
                },
            )
    }

    fn render_heading(&self, repo: &RepoNode, cx: &mut Context<Self>) -> impl IntoElement {
        let mut notes = Vec::new();
        if let Some(status) = repo.status() {
            notes.push(branch_label(&status.branch));
            if !status.branch.has_remote {
                notes.push(text::NO_REMOTE.into());
            } else if status.branch.upstream.is_none() && !status.branch.is_detached() {
                notes.push(text::NOT_ON_THE_REMOTE_YET.into());
            }
        }
        if repo.drift.is_some() {
            notes.push(format!(
                "{} compared to the parent",
                drift_label(repo.drift)
            ));
        }
        heading(repo.name())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(theme::MEDIUM)
                    .text_color(cx.theme().muted_foreground)
                    .child(notes.join("  ·  ")),
            )
            .child(self.render_outside(&repo.path, cx))
            .children(
                repo.status()
                    .map(|status| self.render_remote_buttons(repo, status, false, cx)),
            )
    }

    /// Hanya tombol yang masuk akal untuk repo ini; yang belum bisa ditekan
    /// menjelaskan alasannya.
    fn render_remote_buttons(
        &self,
        repo: &RepoNode,
        status: &RepoStatus,
        footer: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mut buttons = Vec::new();
        let changes = self.navigation.page() == Page::Changes;
        for remote in self.remote_actions(repo, status) {
            if footer != (changes && matches!(remote.action, Action::Push(_))) {
                continue;
            }
            // Tujuan ambigu tidak boleh memulai Push atau Pull dari Sync.
            // Buka pilihan remote secara eksplisit tanpa menjalankan Git tulis.
            if let Action::Push(target) = &remote.action
                && let Some(reason) = target.push_config.problem()
                && self.navigation.page() != Page::Remotes
            {
                let path = repo.path.clone();
                let review = button("review-push", text::REVIEW_PUSH_TARGET, true, cx).on_click(
                    cx.listener(move |app, _, window, cx| {
                        if app.project.contains(&path) {
                            app.select(path.clone(), window, cx);
                            app.show_page(Page::Remotes, cx);
                        }
                    }),
                );
                #[cfg(not(feature = "production"))]
                let review = super::flows::measure(review, super::flows::REVIEW_PUSH);
                buttons.push(hint(review, reason.to_owned()));
                continue;
            }
            // Pratinjau harus tetap bisa dibuka saat Pull atau Push diblokir.
            let incoming = remote.id == "pull";
            let preview = if incoming || matches!(remote.action, Action::Push(_)) {
                let (id, arrow, filter, title) = if incoming {
                    (
                        "incoming",
                        '↓',
                        gitok_core::GraphFilter::Incoming,
                        text::PREVIEW_INCOMING,
                    )
                } else {
                    (
                        "outgoing",
                        '↑',
                        gitok_core::GraphFilter::Outgoing,
                        text::PREVIEW_OUTGOING,
                    )
                };
                let count = remote.count.map_or_else(|| "?".into(), |n| n.to_string());
                let path = repo.path.clone();
                let preview = button(id, format!("{arrow}{count}"), true, cx).on_click(
                    cx.listener(move |app, _, _, cx| {
                        if app.navigation.repo() == Some(&path) {
                            app.show_page(Page::History, cx);
                            app.filter_graph(Some(filter.clone()), cx);
                        }
                    }),
                );
                #[cfg(not(feature = "production"))]
                let preview = super::flows::measure(
                    preview,
                    if incoming {
                        super::flows::INCOMING
                    } else {
                        super::flows::OUTGOING
                    },
                );
                Some(hint(preview, title))
            } else {
                None
            };
            let label = remote.name.to_owned();
            let label = match &remote.action {
                Action::Push(target) => match target.push_config.label() {
                    Some(destination) if destination.chars().count() <= 24 => {
                        format!("{label} · {destination}")
                    }
                    Some(destination) => format!(
                        "{label} · {}…",
                        destination.chars().take(21).collect::<String>()
                    ),
                    None => format!("{label} · Review target"),
                },
                _ => label,
            };
            let action = remote.action;
            let blocked = self.refusal_of(&repo.path, &action);
            let tip = match &action {
                Action::Push(target) if target.push_config.problem().is_some() => remote.tip,
                _ => blocked.map_or(remote.tip, SharedString::from),
            };
            let path = repo.path.clone();
            let button =
                button(remote.id, label, blocked.is_none(), cx).when(blocked.is_none(), |this| {
                    this.on_click(cx.listener(move |this, _, window, cx| {
                        this.act(path.clone(), action.clone(), window, cx);
                    }))
                });
            #[cfg(not(feature = "production"))]
            let button = match remote.id {
                "push" => super::flows::measure(button, 4),
                "sync" => super::flows::measure(button, super::flows::SYNC),
                _ => button,
            };
            buttons.push(hint(button, tip));
            buttons.extend(preview);
        }
        if footer == changes
            && let Some(target) = self.confirmed_pushes.get(&repo.path)
            && status.branch.oid.as_ref() == Some(&target.commit)
            && status.branch.label() == target.branch
            && let Some(link) = target.push_config.pull_request().cloned()
        {
            use gpui_kit::component::WindowExt as _;
            buttons.push(button("open-pr", text::OPEN_PR, true, cx).on_click(
                move |_, window, cx| {
                    let link = link.clone();
                    window.open_alert_dialog(cx, move |alert, _, _| {
                        let url = link.url.clone();
                        alert
                            .title(text::OPEN_PR_CONFIRM)
                            .description(format!(
                                "From {}\nInto {}\n\nReview the comparison and submit on GitHub.",
                                link.from, link.to
                            ))
                            .confirm()
                            .ok_text(text::OPEN_ON_GITHUB)
                            .centered()
                            .on_ok(move |_, _, cx| {
                                cx.open_url(&url);
                                true
                            })
                    });
                },
            ));
        }
        let row = h_flex().flex_none().gap(px(6.)).children(buttons);
        if !footer && changes {
            row.child(self.refresh_button(cx))
        } else {
            row
        }
    }

    fn refresh_button(&self, cx: &Context<Self>) -> impl IntoElement {
        hint(
            button("refresh", text::REFRESH, true, cx),
            self.refresh_hint(cx),
        )
        .on_click(cx.listener(|this, _, window, cx| this.reload(window, cx)))
    }

    /// Ringkasan di kiri, tindakan di kanan. Tingginya sama di semua halaman.
    fn render_footer(&self, repo: &RepoNode, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self.operations.shown(&repo.path);
        let progress = current.map(|(job, waiting)| {
            let progress = job.progress();
            let text = match waiting {
                0 => progress,
                _ => format!("{progress}  ·  {waiting} waiting"),
            };
            h_flex()
                .gap_2()
                .child(Spinner::new().xsmall())
                .child(div().min_w_0().truncate().child(text))
                .into_any_element()
        });
        let text = progress.or_else(|| self.render_done(Place::Footer, cx));
        let text = text.unwrap_or_else(|| {
            let summary = match &repo.state {
                RepoState::Ready(status) => self.summary(status),
                RepoState::Uninitialized => text::NOT_INITIALIZED.into(),
                RepoState::Failed(_) => text::COULD_NOT_BE_READ.into(),
            };
            div().truncate().child(summary).into_any_element()
        });
        // Yang sudah berjalan dan yang masih mengantre dibatalkan terpisah.
        let cancel = current.and_then(|(job, waiting)| match waiting {
            _ if job.can_cancel() => Some(text::CANCEL.to_owned()),
            0 => None,
            _ => Some(format!("Cancel {waiting} waiting")),
        });
        h_flex()
            .flex_none()
            .h(px(46.))
            .px_6()
            .gap_2()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(text),
            )
            .when_some(cancel, |this, label| {
                let repo = repo.path.clone();
                this.child(button("cancel", label, true, cx).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.operations.cancel(&repo);
                        cx.notify();
                    },
                )))
            })
            .child(
                hint(
                    button("open", text::OPEN_FOLDER, true, cx),
                    shortcuts::with_key(text::CHOOSE_ANOTHER_PROJECT, &shortcuts::OpenFolder, cx),
                )
                .on_click(cx.listener(|this, _, window, cx| this.choose_folder(None, window, cx))),
            )
            .when(
                self.navigation.page() != Page::Changes || repo.status().is_none(),
                |bar| bar.child(self.refresh_button(cx)),
            )
            .when_some(
                repo.status()
                    .filter(|_| self.navigation.page() == Page::Changes),
                |this, status| {
                    let blocked = self
                        .new_commit(cx)
                        .and_then(|action| self.refusal_of(&repo.path, &action));
                    let count = status.staged.len();
                    let commit =
                        counted_button("commit", text::COMMIT, count, blocked.is_none(), cx);
                    #[cfg(not(feature = "production"))]
                    let commit = super::flows::measure(commit, super::flows::COMMIT_BUTTON);
                    let commit = commit.when(blocked.is_none(), |this| {
                        this.on_click(cx.listener(|this, _, window, cx| this.commit(window, cx)))
                    });
                    let tip = shortcuts::with_key(
                        blocked.unwrap_or(text::COMMIT_HINT),
                        &shortcuts::Commit,
                        cx,
                    );
                    this.child(self.render_auto_commit_button(&repo.path, status, cx))
                        .child(hint(commit, tip))
                        .when(
                            status.branch.has_remote && status.branch.push_target().is_some(),
                            |bar| bar.child(self.render_remote_buttons(repo, status, true, cx)),
                        )
                },
            )
            .when(repo.state == RepoState::Uninitialized, |this| {
                let blocked = self.refusal(&repo.path, Kind::Initialize);
                let (path, action) = (repo.path.clone(), Action::Initialize(repo.clone()));
                let initialize =
                    primary_button("initialize", text::INITIALIZE, blocked.is_none(), cx);
                this.child(match blocked {
                    None => initialize.on_click(cx.listener(move |this, _, window, cx| {
                        this.act(path.clone(), action.clone(), window, cx);
                    })),
                    Some(reason) => hint(initialize, reason),
                })
            })
    }
}

pub(super) fn heading(title: impl Into<SharedString>) -> Div {
    h_flex()
        .flex_none()
        .gap_3()
        .pt(px(26.))
        .pb_2()
        .px_6()
        .child(
            div()
                .min_w_0()
                .max_w_1_2()
                .truncate()
                .text_size(theme::TITLE)
                .font_weight(FontWeight::SEMIBOLD)
                .child(title.into()),
        )
}
