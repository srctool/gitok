//! Kerangka halaman: judul, tab, pesan, dan footer yang sama untuk semua isi.

use crate::i18n::navigation as text;
use gitok_core::{Branch, RepoKind, RepoNode, RepoState, RepoStatus, UpstreamPresence};
use gpui_kit::AppContext as _;
use gpui_kit::{
    AnyElement, Context, Div, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window,
    component::{ActiveTheme as _, Sizable as _, h_flex, spinner::Spinner, v_flex},
    div,
    prelude::FluentBuilder as _,
    px,
};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use super::{
    Gitok,
    navigation::Page,
    notice::Place,
    queue::{Action, Kind},
    repositories::{branch_label, drift_label},
};
use crate::{
    components::{
        LiveRegion as _, Pressable as _, blank, button, counted_button, hint, primary_button,
        ringed,
    },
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

pub(super) struct UpstreamCheck {
    repo: PathBuf,
    branch: Branch,
    request: Arc<()>,
    result: Option<UpstreamPresence>,
}

impl Gitok {
    fn upstream_result(&self, repo: &Path, branch: &Branch) -> Option<&UpstreamCheck> {
        self.upstream_check
            .as_ref()
            .filter(|check| check.repo == repo && &check.branch == branch)
    }

    pub(super) fn check_upstream(
        &mut self,
        repo: PathBuf,
        branch: Branch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.navigation.repo() != Some(&repo)
            || branch.missing_upstream.is_none()
            || !self.git_ready()
        {
            return;
        }
        let request = Arc::new(());
        self.upstream_check = Some(UpstreamCheck {
            repo: repo.clone(),
            branch: branch.clone(),
            request: request.clone(),
            result: None,
        });
        cx.notify();
        cx.spawn_in(window, async move |owner, cx| {
            let result = cx
                .background_spawn(async move {
                    branch
                        .check_upstream(&repo)
                        .unwrap_or(UpstreamPresence::Unknown)
                })
                .await;
            let _ = owner.update(cx, |app, cx| {
                if let Some(check) = &mut app.upstream_check
                    && Arc::ptr_eq(&check.request, &request)
                {
                    check.result = Some(result);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn upstream_note(&self, repo: &Path, branch: &Branch) -> &'static str {
        if branch.missing_upstream.is_none() {
            return text::NO_UPSTREAM;
        }
        match self.upstream_result(repo, branch).map(|check| check.result) {
            None => text::LOCAL_REF_MISSING,
            Some(None) => crate::i18n::operations::CHECKING_REMOTE,
            Some(Some(UpstreamPresence::Present)) => text::REMOTE_PRESENT,
            Some(Some(UpstreamPresence::Absent)) => text::REMOTE_ABSENT,
            Some(Some(UpstreamPresence::Unknown)) => text::REMOTE_UNKNOWN,
        }
    }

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
                if let Some(upstream) = &branch.missing_upstream {
                    if !target.push_config.pushes_to_upstream(upstream) {
                        if branch.outgoing.is_some() {
                            add(
                                "push",
                                text::PUSH,
                                branch.outgoing,
                                target.push_config.summary().into(),
                                Action::Push(target),
                            );
                        }
                        return actions;
                    }
                    if self
                        .upstream_result(&repo.path, branch)
                        .and_then(|check| check.result)
                        != Some(UpstreamPresence::Absent)
                    {
                        return actions;
                    }
                }
                add(
                    "publish",
                    if target.push_config.sets_upstream() {
                        text::PUBLISH_AND_TRACK
                    } else {
                        text::PUBLISH
                    },
                    branch.outgoing,
                    if target.push_config.sets_upstream() {
                        text::publish_hint(&target.push_config.summary()).into()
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
        let compact = self.compact_repository(repo, window, cx);
        let content = match &repo.state {
            RepoState::Ready(_)
                if tab.commit.is_none() && tab.timeline.is_none() && tab.pending.visible() =>
            {
                super::skeleton::Shape::List.render(cx)
            }
            RepoState::Ready(status) => match self.navigation.page() {
                Page::Changes => self.render_changes(repo, status, &draft, cx),
                Page::History => self.render_history(compact, cx),
                Page::Branches => self.render_branches(repo, cx),
                Page::Stashes => self.render_stashes(repo, status, cx),
                Page::Worktrees => self.render_worktrees(repo, cx),
                Page::Remotes => self.render_remotes(repo, cx),
            },
            RepoState::Uninitialized => blank(
                match &repo.kind {
                    RepoKind::Submodule { url: Some(url), .. } => text::initialize_hint(url),
                    _ => text::SUBMODULE_MISSING_URL.into(),
                },
                cx,
            )
            .into_any_element(),
            RepoState::Failed(error) => blank(text::unreadable(error), cx).into_any_element(),
        };
        page.children(self.render_repo_tabs(cx))
            .child(self.render_heading(repo, compact, cx))
            .when(repo.status().is_some(), |this| {
                this.child(self.render_tabs(cx))
            })
            .children(self.render_closing(cx))
            .children(self.render_notices(cx))
            .child(div().flex_1().min_h_0().child(content))
            .child(self.render_footer(repo, compact, cx))
            .into_any_element()
    }

    fn render_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (bright, dim) = (theme.foreground, theme.muted_foreground);
        let all = self.navigation.tab().all_changes.is_some();
        h_flex()
            .id("repository-pages")
            .role(gpui_kit::Role::TabList)
            .aria_label(text::REPOSITORY_PAGES)
            .flex_none()
            .flex_wrap()
            .px_6()
            .pb_2()
            .when(self.navigation.page() == Page::History, |tabs| tabs.pb_1())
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
                    .role(gpui_kit::Role::Tab)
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
                            .role(gpui_kit::Role::Tab)
                            .on_click(cx.listener(|this, _, _, cx| this.open_all_changes(cx))),
                    )
                },
            )
    }

    fn push_in_footer(&self) -> bool {
        matches!(self.navigation.page(), Page::Changes | Page::History)
    }

    fn compact_repository(&self, repo: &RepoNode, window: &Window, cx: &Context<Self>) -> bool {
        let split = self.push_in_footer() && repo.status().is_some();
        let sidebar = self
            .panes
            .read(cx)
            .sizes()
            .first()
            .copied()
            .unwrap_or_else(|| px(self.settings.width(crate::settings::Panel::Sidebar)));
        let available = window.viewport_size().width - sidebar;
        split && available < cx.theme().font_size * 48.
    }

    fn render_heading(
        &self,
        repo: &RepoNode,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mut notes = Vec::new();
        if let Some(status) = repo.status() {
            notes.push(branch_label(&status.branch));
            if !status.branch.has_remote {
                notes.push(text::NO_REMOTE.into());
            } else if status.branch.upstream.is_none() && !status.branch.is_detached() {
                notes.push(self.upstream_note(&repo.path, &status.branch).into());
            }
        }
        if repo.drift.is_some() {
            notes.push(text::compared_to_parent(&drift_label(repo.drift)));
        }
        let split = self.push_in_footer() && repo.status().is_some();
        let name = repo.name();
        let summary = notes.join("  ·  ");
        let identity = h_flex()
            .id("repo-identity")
            .flex_1()
            .min_w_0()
            .gap_2()
            .child(title(name.clone()))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(theme::MEDIUM)
                    .text_color(cx.theme().muted_foreground)
                    .child(summary.clone()),
            );
        let tip = if summary.is_empty() {
            name
        } else {
            format!("{name} · {summary}")
        };
        let mut row = heading_row()
            .when(split, |row| row.gap_2().pb_1())
            .child(hint(identity, tip))
            .when(!compact, |row| {
                row.child(self.render_outside(&repo.path, cx))
            })
            .children(
                repo.status()
                    .map(|status| self.render_remote_buttons(repo, status, false, cx)),
            );
        if split {
            row = if compact {
                row.child(self.repository_menu(cx))
            } else {
                row.child(self.refresh_button(cx))
            };
        }
        row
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
        let split = self.push_in_footer();
        for remote in self.remote_actions(repo, status) {
            if footer != (split && matches!(remote.action, Action::Push(_))) {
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
                let (id, filter, title) = if incoming {
                    (
                        "incoming",
                        gitok_core::GraphFilter::Incoming,
                        text::PREVIEW_INCOMING,
                    )
                } else {
                    (
                        "outgoing",
                        gitok_core::GraphFilter::Outgoing,
                        text::PREVIEW_OUTGOING,
                    )
                };
                let count = text::preview_count(incoming, remote.count);
                let path = repo.path.clone();
                let preview = button(id, count, true, cx)
                    .aria_label(text::preview_label(title, remote.count))
                    .on_click(cx.listener(move |app, _, _, cx| {
                        if app.navigation.repo() == Some(&path) {
                            app.show_page(Page::History, cx);
                            app.filter_graph(Some(filter.clone()), cx);
                        }
                    }));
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
            let label = match &remote.action {
                Action::Push(target) => {
                    text::push_label(remote.name, target.push_config.label().as_deref())
                }
                _ => remote.name.to_owned(),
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
            buttons.push(
                hint(button, tip).when(footer, |button| button.flex_shrink(1.).min_w(px(68.))),
            );
            buttons.extend(preview);
        }
        if !footer && status.branch.missing_upstream.is_some() && status.branch.has_remote {
            let repo = repo.path.clone();
            let branch = status.branch.clone();
            let ready = self.git_ready()
                && self
                    .upstream_result(&repo, &branch)
                    .is_none_or(|check| check.result.is_some());
            buttons.push(
                button(
                    "check-upstream",
                    crate::i18n::controls::CHECK_REMOTE,
                    ready,
                    cx,
                )
                .when(ready, |button| {
                    button.on_click(cx.listener(move |app, _, window, cx| {
                        app.check_upstream(repo.clone(), branch.clone(), window, cx)
                    }))
                }),
            );
        }
        if footer == split
            && let Some(target) = self.confirmed_pushes.get(&repo.path)
            && status.branch.oid.as_ref() == Some(&target.commit)
            && status.branch.label() == target.branch
            && let Some(link) = target.push_config.pull_request().cloned()
        {
            let repo = repo.path.clone();
            let target = target.clone();
            buttons.push(
                button("open-pr", text::OPEN_PR, true, cx).on_click(cx.listener(
                    move |app, _, window, cx| {
                        app.compose_pull(repo.clone(), target.clone(), link.clone(), window, cx);
                    },
                )),
            );
        }
        h_flex()
            .flex_none()
            .when(footer, |group| group.flex_shrink(1.).min_w_0())
            .gap(px(6.))
            .children(buttons)
    }

    fn refresh_button(&self, cx: &Context<Self>) -> impl IntoElement {
        hint(
            button("refresh", text::REFRESH, true, cx),
            self.refresh_hint(cx),
        )
        .on_click(cx.listener(|this, _, window, cx| this.reload(window, cx)))
    }

    /// Sisakan ruang untuk progres dan Cancel saat operasi berjalan di panel sempit.
    fn render_footer(
        &self,
        repo: &RepoNode,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let current = self.operations.shown(&repo.path);
        let progress = current.map(|(job, waiting)| {
            let with_queue = |progress: String| match waiting {
                0 => progress,
                _ => text::waiting(&progress, waiting),
            };
            let text = with_queue(job.progress());
            h_flex()
                .id("operation-progress")
                .when_some(job.progress_announcement(), |line, label| {
                    line.live_message(gpui_kit::Role::Status, with_queue(label))
                })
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
            hint(
                div().id("footer-summary").truncate().child(summary.clone()),
                summary,
            )
            .into_any_element()
        });
        // Yang sudah berjalan dan yang masih mengantre dibatalkan terpisah.
        let cancel = current.and_then(|(job, waiting)| match waiting {
            _ if job.can_cancel() => Some(text::CANCEL.to_owned()),
            0 => None,
            _ => Some(text::cancel_waiting(waiting)),
        });
        h_flex()
            .flex_none()
            .h(px(46.))
            .px_6()
            .gap_2()
            .when(compact, |bar| bar.px_3().gap_1())
            .when(compact && cancel.is_some(), |bar| {
                bar.h_auto().min_h(px(46.)).flex_wrap().py_1()
            })
            .border_t_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .when(compact, |summary| {
                        summary.flex_initial().flex_grow(1.).min_w(px(64.))
                    })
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
            .when(!compact, |bar| {
                bar.child(
                    hint(
                        button("open", text::OPEN_FOLDER, true, cx),
                        shortcuts::with_key(
                            text::CHOOSE_ANOTHER_PROJECT,
                            &shortcuts::OpenFolder,
                            cx,
                        ),
                    )
                    .on_click(
                        cx.listener(|this, _, window, cx| this.choose_folder(None, window, cx)),
                    ),
                )
            })
            .when(!self.push_in_footer() || repo.status().is_none(), |bar| {
                bar.child(self.refresh_button(cx))
            })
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
                },
            )
            .when_some(
                repo.status().filter(|status| {
                    self.push_in_footer()
                        && status.branch.has_remote
                        && status.branch.push_target().is_some()
                }),
                |bar, status| bar.child(self.render_remote_buttons(repo, status, true, cx)),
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

fn heading_row() -> Div {
    h_flex().flex_none().gap_3().pt(px(26.)).pb_2().px_6()
}

fn title(name: impl Into<SharedString>) -> Div {
    div()
        .min_w_0()
        .max_w_1_2()
        .truncate()
        .text_size(theme::TITLE)
        .font_weight(FontWeight::SEMIBOLD)
        .child(name.into())
}

pub(super) fn heading(name: impl Into<SharedString>) -> Div {
    heading_row().child(title(name))
}
