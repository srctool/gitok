//! Sidebar: merek, repo utama dan semua submodule-nya, dan penanda update.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
};

use gitok_core::{Branch, Drift, RepoKind, RepoState, Workspace};
use gpui_kit::{
    AnyElement, App, Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    Role, StatefulInteractiveElement as _, Styled as _, Window,
    assets::IconName,
    component::{ActiveTheme as _, Icon, Sizable as _, h_flex, spinner::Spinner, v_flex},
    div,
    prelude::FluentBuilder as _,
    px, rgb, uniform_list,
};

use super::{
    Gitok,
    chooser::project_name,
    navigation::step,
    notice::{Batch, Place},
    queue::{Action, Job},
    updates,
};
use crate::{
    channel,
    components::{Pressable as _, ROW, button, hint, icon_button, outlined, ringed, scrollbar},
    motion::Glow,
    platform::{
        shortcuts::{self, SelectNext, SelectPrevious},
        window,
    },
    theme,
};

/// Ringkasan dibuat di latar belakang, sekali per pembacaan. Menggambar
/// sidebar tidak perlu menyalin semua perubahan dan snapshot file.
pub(super) struct RepoSummary {
    path: PathBuf,
    name: String,
    depth: usize,
    pub(super) description: String,
    state: SummaryState,
}

enum SummaryState {
    Ready {
        sync: Option<String>,
        changes: usize,
        warning: bool,
    },
    Uninitialized,
    Failed,
}

pub(super) fn summarize(workspace: &Workspace) -> Arc<[RepoSummary]> {
    let mut occurrences = HashMap::new();
    for repo in workspace
        .repos
        .iter()
        .filter(|repo| repo.kind == RepoKind::Root)
    {
        *occurrences.entry(repo.name()).or_insert(0) += 1;
    }
    workspace
        .repos
        .iter()
        .map(|repo| {
            let mut name = repo.name();
            if repo.kind == RepoKind::Root
                && occurrences.get(&name).is_some_and(|count| *count > 1)
                && let Some(parent) = repo.path.parent()
            {
                name = format!("{}/{}", project_name(parent), name);
            }
            let (state, description) = match &repo.state {
                RepoState::Ready(status) => {
                    let changes = status.changed_path_count();
                    let branch = &status.branch;
                    let conflicts = status.conflicts.len();
                    let mut description = format!(
                        "{}, {} changed {}",
                        branch_label(branch),
                        changes,
                        if changes == 1 { "path" } else { "paths" }
                    );
                    if conflicts > 0 {
                        description.push_str(&format!(", {conflicts} unresolved"));
                    }
                    if branch.upstream.is_some() {
                        description.push_str(&format!(
                            ", {} to pull, {} to push",
                            branch.behind, branch.ahead
                        ));
                    } else if !branch.has_remote {
                        description.push_str(", no remote");
                    } else if !branch.is_detached() {
                        description
                            .push_str(&format!(", no upstream, {} to publish", branch.ahead));
                    }
                    (
                        SummaryState::Ready {
                            sync: sync_label(branch),
                            changes,
                            warning: branch.is_detached() || conflicts > 0,
                        },
                        description,
                    )
                }
                RepoState::Uninitialized => {
                    (SummaryState::Uninitialized, "not initialized".to_owned())
                }
                RepoState::Failed(error) => (SummaryState::Failed, error.to_string()),
            };
            RepoSummary {
                path: repo.path.clone(),
                name,
                depth: repo.depth,
                description,
                state,
            }
        })
        .collect()
}

impl Gitok {
    pub(super) fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let marker = self
            .update
            .map(|version| updates::marker(version, cx).into_any_element());
        v_flex()
            .size_full()
            .pt(window::SIDEBAR_TOP)
            .pb_4()
            .px_2()
            .gap(px(2.))
            .bg(cx.theme().sidebar)
            .on_action(cx.listener(|this, _: &SelectNext, window, cx| {
                this.step_repository(true, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SelectPrevious, window, cx| {
                this.step_repository(false, window, cx);
            }))
            .child(brand(cx))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    // Sampai ke tepi panel, supaya scrollbar punya jalurnya
                    // sendiri di kanan baris.
                    .mr(px(-8.))
                    .pr(theme::GUTTER)
                    .child(self.render_repositories(cx))
                    .child(scrollbar(&self.repositories_place.scroll)),
            )
            .children(self.render_other_jobs(cx))
            .children(self.render_batches(cx))
            .children(marker)
            .child(self.render_project(cx))
    }

    /// Tindakan yang tidak terlihat di daftar repo. Push All sudah punya
    /// tempat sendiri, termasuk selama berpindah proyek.
    pub(super) fn other_jobs(&self) -> Vec<&Job> {
        let pushing = self.operations.pushing_all().map(|(repo, _)| repo);
        let mut jobs = self
            .operations
            .active()
            .filter(|job| {
                job.quiet_left().is_zero()
                    && !self.project.contains(&job.repo)
                    && !(matches!(job.action, Action::Push(_)) && pushing == Some(&job.repo))
            })
            .collect::<Vec<_>>();
        jobs.sort_by_key(|job| (&job.repo, job.action.name()));
        jobs
    }

    fn render_other_jobs(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let jobs = self.other_jobs();
        if jobs.is_empty() {
            return None;
        }
        let rows = jobs
            .into_iter()
            .enumerate()
            .map(|(ix, job)| {
                let (project, repo) = (job.project.clone(), job.repo.clone());
                let name = if project == repo {
                    project_name(&repo)
                } else {
                    format!("{} / {}", project_name(&project), project_name(&repo))
                };
                let progress = job.progress();
                let label = format!("{} · {progress} Open this repository", short_path(&repo));
                let glow = Glow::new(cx.theme().muted, cx.theme().secondary_active);
                let row = ringed(h_flex().id(ix))
                    .flex_none()
                    .px(px(6.))
                    .py_1()
                    .gap_2()
                    .rounded_md()
                    .pressable(label.clone(), cx)
                    .child(glow)
                    .child(Spinner::new().xsmall())
                    .child(
                        v_flex()
                            .min_w_0()
                            .text_size(theme::COMPACT)
                            .child(div().truncate().child(name))
                            .child(
                                div()
                                    .truncate()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(progress),
                            ),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.show_job(&project, &repo, window, cx);
                    }));
                hint(row, label)
            })
            .collect::<Vec<_>>();
        Some(
            v_flex()
                .id("other-jobs")
                .flex_none()
                .max_h(px(140.))
                .overflow_y_scroll()
                .children(rows)
                .into_any_element(),
        )
    }

    pub(super) fn show_job(
        &mut self,
        project: &Path,
        repo: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_open_now(project) && self.project.contains(repo) {
            self.select(repo.to_owned(), window, cx);
        } else {
            self.open(project.to_owned(), Some(repo.to_owned()), window, cx);
        }
    }

    /// Aksi massal di sidebar. Saat diam semuanya sebaris sebagai tombol
    /// ringkas; yang sedang berjalan atau barunya selesai mendapat barisnya
    /// sendiri, supaya tetap terlihat.
    fn render_batches(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut rows = Vec::new();
        for lane in [Batch::Push, Batch::Fetch, Batch::Compose] {
            rows.extend(self.render_batch(cx, lane));
        }
        rows.extend(self.render_batch_buttons(cx));
        rows
    }

    /// Baris proses atau hasil untuk `lane`, bila ada.
    fn render_batch(&self, cx: &mut Context<Self>, lane: Batch) -> Option<AnyElement> {
        let (running, stopping, waiting, stop, done) = match lane {
            Batch::Push => (
                self.operations.pushing_all(),
                self.operations.is_stopping(),
                self.operations.waiting_to_push().collect::<Vec<_>>(),
                Batch::Push,
                Place::PushAll,
            ),
            Batch::Fetch => (
                self.operations.fetching_all(),
                self.operations.is_stopping_fetch(),
                self.operations.waiting_to_fetch().collect::<Vec<_>>(),
                Batch::Fetch,
                Place::FetchAll,
            ),
            Batch::Compose => (
                self.operations.composing_all(),
                self.operations.is_stopping_compose(),
                self.operations.waiting_to_compose().collect::<Vec<_>>(),
                Batch::Compose,
                Place::ComposeAll,
            ),
        };
        let (verb, stop_id, stop_hint) = match lane {
            Batch::Push => (
                "Pushing",
                "stop-push-all",
                "Stop pushing. What has already been sent stays on the remote",
            ),
            Batch::Fetch => (
                "Fetching",
                "stop-fetch-all",
                "Stop fetching. What has already been fetched stays local",
            ),
            Batch::Compose => (
                "Filling the message of",
                "stop-compose-all",
                "Stop filling. Messages already filled stay",
            ),
        };
        let content = if let Some((repo, turn)) = running {
            let name = self.repo_name(repo);
            let shown = if self.project.contains(repo) {
                name.clone()
            } else {
                project_name(repo)
            };
            let next = waiting
                .iter()
                .map(|repo| self.repo_name(repo))
                .collect::<Vec<_>>();
            let rest = if next.is_empty() {
                "This is the last one".to_owned()
            } else {
                format!("Next: {}", next.join(", then "))
            };
            let progress = div()
                .id("batching")
                .role(Role::Status)
                .aria_label(format!("{verb} {name}, {turn}"))
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(theme::COMPACT)
                .text_color(cx.theme().muted_foreground)
                .child(if stopping {
                    "Stopping...".to_owned()
                } else {
                    format!("{turn}: {shown}")
                });
            let stopping_hint = match lane {
                Batch::Push => format!("Pushing {name}. {rest}"),
                Batch::Fetch => format!("Fetching {name}. {rest}"),
                Batch::Compose => format!("Filling the message of {name}. {rest}"),
            };
            h_flex()
                .gap(px(6.))
                .child(hint(progress, stopping_hint))
                .child(hint(
                    outlined(button(stop_id, "Stop".to_owned(), !stopping, cx), cx).on_click(
                        cx.listener(move |this, _, _, cx| {
                            match stop {
                                Batch::Push => this.operations.stop_push_all(),
                                Batch::Fetch => this.operations.stop_fetch_all(),
                                Batch::Compose => this.operations.stop_compose_all(),
                            };
                            cx.notify();
                        }),
                    ),
                    stop_hint,
                ))
                .into_any_element()
        } else {
            self.render_done(done, cx)?
        };
        Some(
            div()
                .flex_none()
                // Sama tinggi untuk semua barisnya, supaya daftar repo di
                // atasnya tidak bergeser saat isinya berganti.
                .h(px(ROW))
                .flex()
                .flex_col()
                .justify_center()
                .px_2()
                .child(content)
                .into_any_element(),
        )
    }

    /// Tombol ikon sebaris untuk tiap aksi massal yang tidak sedang
    /// berjalan. Ikannya cuma ikon supaya muat di sidebar yang sempit;
    /// jumlah dan urutannya ada di petunjuknya.
    fn render_batch_buttons(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let workspace = self.project.workspace()?;
        if workspace.repos.len() < 2 {
            return None;
        }
        let project = workspace.root().path.clone();
        let push_project = project.clone();
        let mut buttons = Vec::new();
        if self.operations.pushing_all().is_none() {
            let targets = self.push_all_targets();
            if !targets.is_empty() {
                let blocked = self.push_all_refusal(&targets);
                let order = targets.iter().map(|(repo, _)| self.repo_name(repo));
                let tip = match blocked {
                    Some((repo, reason)) => {
                        format!("Push all. {}: {reason}", self.repo_name(repo))
                    }
                    None => format!(
                        "Push all. {} repositories, submodules first: {}",
                        targets.len(),
                        order.collect::<Vec<_>>().join(", then ")
                    ),
                };
                let button = icon_button("push-all", IconName::ArrowUp, tip, cx).when(
                    blocked.is_none(),
                    |this| {
                        this.on_click(cx.listener(move |this, _, window, cx| {
                            this.push_all(&push_project, window, cx)
                        }))
                    },
                );
                buttons.push(button.into_any_element());
            }
        }
        if self.operations.fetching_all().is_none() {
            let targets = self.fetch_all_targets();
            if !targets.is_empty() {
                let blocked = self.fetch_all_refusal(&targets);
                let order = targets.iter().map(|repo| self.repo_name(repo));
                let tip = match blocked {
                    Some((repo, reason)) => {
                        format!("Fetch all. {}: {reason}", self.repo_name(repo))
                    }
                    None => format!(
                        "Fetch all. {} repositories, one by one: {}",
                        targets.len(),
                        order.collect::<Vec<_>>().join(", then ")
                    ),
                };
                let button = icon_button("fetch-all", IconName::ArrowDown, tip, cx).when(
                    blocked.is_none(),
                    |this| {
                        this.on_click(cx.listener(move |this, _, window, cx| {
                            this.fetch_all(&project, window, cx)
                        }))
                    },
                );
                buttons.push(button.into_any_element());
            }
        }
        // Setiap repo yang sudah terbaca bisa diberi pesan.
        let ready = workspace
            .repos
            .iter()
            .filter(|repo| repo.status().is_some())
            .count();
        if ready > 0 && self.operations.composing_all().is_none() {
            let tip = "Auto Commit all. Fill the message of each repository. Nothing is committed until you choose Commit";
            let button = icon_button("compose-all", IconName::Sparkles, tip, cx)
                .on_click(cx.listener(|this, _, window, cx| this.edit_compose_all(window, cx)));
            buttons.push(button.into_any_element());
        }
        if let Some(root) = self.sync_root() {
            let tip = format!(
                "Smart Submodule Sync. Review pointer commits and pushes for {}",
                short_path(root)
            );
            let root = root.to_owned();
            buttons.push(
                icon_button("smart-sync", IconName::FolderSync, tip, cx)
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.review_sync(&root, window, cx)),
                    )
                    .into_any_element(),
            );
        }
        if buttons.is_empty() {
            return None;
        }
        Some(
            div()
                .flex_none()
                .h(px(ROW))
                .flex()
                .flex_col()
                .justify_center()
                .px_2()
                .child(
                    h_flex()
                        .gap(px(4.))
                        .min_w_0()
                        .children(buttons)
                        .into_any_element(),
                )
                .into_any_element(),
        )
    }

    fn render_repositories(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let repos = self.project.summaries.clone();
        let selected = self.navigation.repo().cloned();
        let owner = cx.entity().downgrade();
        let place = self.repositories_place.clone();
        let busy = repos
            .iter()
            .map(|repo| Some(self.operations.shown(&repo.path)?.0.progress()))
            .collect::<Vec<_>>();
        uniform_list("repositories", repos.len(), move |range, _, cx| {
            range
                .map(|ix| {
                    let repo = &repos[ix];
                    let path = repo.path.clone();
                    let owner = owner.clone();
                    let item = repo_item(
                        ix,
                        repo,
                        busy[ix].as_deref(),
                        selected.as_ref() == Some(&path),
                        cx,
                    )
                    .track_focus(&place.rows.of(ix, cx))
                    .on_click(move |_, window, cx| {
                        let _ = owner.update(cx, |this, cx| this.select(path.clone(), window, cx));
                    });
                    // Celah antarbaris ikut tinggi baris, karena semua baris
                    // di uniform_list harus setinggi yang pertama.
                    div().pb(px(2.)).child(item)
                })
                .collect()
        })
        .size_full()
        .track_scroll(&self.repositories_place.scroll)
    }

    /// Pindah ke repo di bawah atau di atas yang sedang ditampilkan.
    pub(super) fn step_repository(
        &mut self,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(workspace) = self.project.workspace() else {
            return;
        };
        let repos = &workspace.repos;
        let shown = repos
            .iter()
            .position(|repo| self.navigation.repo() == Some(&repo.path));
        if let Some(ix) = step(shown, repos.len(), forward) {
            let path = repos[ix].path.clone();
            self.select(path, window, cx);
            self.repositories_place.go_to(ix, window, cx);
        }
    }

    /// Letak proyek dan versi aplikasi. Tingginya tetap selama memuat ulang.
    fn render_project(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let path = self.project.root();
        v_flex()
            .flex_none()
            .px_2()
            .gap_1()
            .text_size(theme::SMALL)
            .text_color(cx.theme().muted_foreground)
            .when_some(path, |this, path| {
                let glow = Glow::new(cx.theme().muted, cx.theme().secondary_active);
                let (name, path) = match &self.project.saved {
                    Some(saved) => (
                        saved.name.clone(),
                        format!(
                            "Workspace {} · {}",
                            saved.name,
                            super::workspaces::repository_count(saved.roots.len())
                        ),
                    ),
                    None => (project_name(path), short_path(path)),
                };
                let project = ringed(h_flex().id("project"))
                    .h(px(ROW))
                    // Tulisannya, bukan latarnya, yang sejajar dengan yang lain.
                    .mx(px(-8.))
                    .px(px(6.))
                    .gap_1()
                    .rounded_md()
                    .pressable(format!("Projects, {path} is open"), cx)
                    .child(glow)
                    .child(div().flex_1().min_w_0().truncate().child(name))
                    .child(
                        Icon::new(IconName::ChevronsUpDown)
                            .size(px(12.))
                            .flex_none(),
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        // Menekannya lagi menutup daftarnya.
                        if !this.close_chooser(cx) {
                            this.open_chooser(window, cx);
                        }
                    }));
                this.child(hint(project, format!("{path}. Choose another project")))
            })
            .child(
                h_flex()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(if self.project.is_slow() {
                                "Refreshing..."
                            } else {
                                concat!("Version ", env!("CARGO_PKG_VERSION"))
                            }),
                    )
                    .child(
                        icon_button(
                            "palette",
                            IconName::Search,
                            shortcuts::with_key("Command Palette", shortcuts::PALETTE),
                            cx,
                        )
                        .on_click(cx.listener(|this, _, window, cx| this.open_palette(window, cx))),
                    )
                    .child(
                        icon_button(
                            "settings",
                            IconName::Settings,
                            shortcuts::with_key("Settings", shortcuts::SETTINGS),
                            cx,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.open_settings(cx))),
                    ),
            )
    }
}

/// Path dengan folder home disingkat menjadi `~`.
pub(super) fn short_path(path: &Path) -> String {
    match std::env::home_dir().and_then(|home| Some(path.strip_prefix(home).ok()?.to_owned())) {
        Some(inside) => format!("~/{}", inside.display()),
        None => path.display().to_string(),
    }
}

fn brand(cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    h_flex()
        .flex_none()
        .gap_2()
        .px_2()
        .pb_3()
        .child(
            div()
                .flex_none()
                .size(px(24.))
                .rounded(px(6.))
                // Ungu seperti ikon Gitok Dev, supaya kedua jendela tidak tertukar.
                .bg(if channel::PRODUCTION {
                    theme.primary
                } else {
                    rgb(0x7653cc).into()
                })
                .flex()
                .items_center()
                .justify_center()
                .child(
                    Icon::new(IconName::GitBranch)
                        .size(px(14.))
                        .text_color(theme.primary_foreground),
                ),
        )
        .child(
            v_flex()
                .min_w_0()
                .child(
                    div()
                        .text_size(theme::text(13.5))
                        .line_height(px(16.))
                        .font_weight(FontWeight::BOLD)
                        .child(channel::NAME),
                )
                .child(
                    div()
                        .text_size(theme::TINY)
                        .line_height(px(13.))
                        .text_color(theme.muted_foreground)
                        .truncate()
                        .child(if channel::PRODUCTION {
                            "Git with submodules"
                        } else {
                            "Local build"
                        }),
                ),
        )
}

fn repo_item(
    ix: usize,
    repo: &RepoSummary,
    progress: Option<&str>,
    active: bool,
    cx: &App,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    let theme = cx.theme();
    let name = repo.name.clone();
    let dim = theme.muted_foreground;
    let description = progress.unwrap_or(&repo.description);
    let state = match &repo.state {
        _ if progress.is_some() => Spinner::new().xsmall().into_any_element(),
        SummaryState::Ready {
            sync,
            changes,
            warning,
        } => h_flex()
            .gap(px(6.))
            .when(*warning, |this| {
                this.child(
                    Icon::new(IconName::TriangleAlert)
                        .xsmall()
                        .text_color(theme.warning),
                )
            })
            .children(sync.clone())
            .when(*changes > 0, |this| this.child(changes.to_string()))
            .into_any_element(),
        SummaryState::Uninitialized => "not initialized".into_any_element(),
        SummaryState::Failed => Icon::new(IconName::CircleAlert)
            .xsmall()
            .text_color(theme.danger)
            .into_any_element(),
    };
    let glow =
        Glow::new(theme.muted, theme.secondary_active).selected(active.then_some(theme.border));
    let item = ringed(h_flex().id(ix))
        .h(px(ROW))
        // Bersama tempat cincin fokus, 8 px di kedua sisi.
        .pr(px(6.))
        .pl(px(6. + 12. * repo.depth as f32))
        .gap_2()
        .rounded_md()
        .text_size(theme::text(12.5))
        .text_color(if active { theme.foreground } else { dim })
        .when(active, |this| this.font_weight(FontWeight::MEDIUM))
        .pressable(format!("{name}, {description}"), cx)
        .aria_selected(active)
        .child(glow)
        .child(
            Icon::new(if repo.depth == 0 {
                IconName::FolderGit2
            } else {
                IconName::Package
            })
            .size(px(14.))
            .text_color(if active { theme.info } else { dim }),
        )
        .child(div().flex_1().min_w_0().truncate().child(name))
        .child(
            div()
                .flex_none()
                .text_size(theme::SMALL)
                .font_weight(FontWeight::NORMAL)
                .text_color(dim)
                .child(state),
        );
    hint(item, format!("{} · {description}", repo.path.display()))
}

/// Nama branch, atau commit-nya bila HEAD terlepas.
pub(super) fn branch_label(branch: &Branch) -> String {
    if branch.is_detached() {
        format!("detached at {}", branch.label())
    } else {
        branch.label()
    }
}

/// Commit yang belum di-pull (↓) dan belum di-push (↑), bila ada.
pub(super) fn sync_label(branch: &Branch) -> Option<String> {
    let parts = [('↓', branch.behind), ('↑', branch.ahead)]
        .into_iter()
        .filter(|(_, count)| *count > 0)
        .map(|(arrow, count)| format!("{arrow}{count}"))
        .collect::<Vec<_>>();
    (!parts.is_empty()).then(|| parts.join(" "))
}

/// Selisih pointer submodule dalam kata-kata, bukan hash.
pub(super) fn drift_label(drift: Option<Drift>) -> String {
    let commits = |count: u32, kind: &str| match count {
        1 => format!("1 {kind} commit"),
        _ => format!("{count} {kind} commits"),
    };
    match drift {
        Some(Drift { ahead, behind: 0 }) if ahead > 0 => commits(ahead, "new"),
        Some(Drift { ahead: 0, behind }) if behind > 0 => commits(behind, "missing"),
        Some(Drift { ahead, behind }) if ahead > 0 => {
            format!("{}, {behind} missing", commits(ahead, "new"))
        }
        _ => "different commit".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drift_is_described_in_commits() {
        let label = |ahead, behind| drift_label(Some(Drift { ahead, behind }));
        assert_eq!(label(1, 0), "1 new commit");
        assert_eq!(label(2, 0), "2 new commits");
        assert_eq!(label(0, 3), "3 missing commits");
        assert_eq!(label(1, 4), "1 new commit, 4 missing");
        assert_eq!(drift_label(None), "different commit");
    }
}
