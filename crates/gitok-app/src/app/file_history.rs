//! Riwayat satu file di tab History. Diff, daftar dan Blame mengacu ke
//! commit yang sama walaupun pengguna mengubah HEAD dari terminal.

use std::{path::PathBuf, sync::Arc};

use gitok_core::{BlameLine, ChangeKind, FileHistory, FileRevision, GitError};
use gpui_kit::{
    AnyElement, AppContext as _, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Task, Window,
    assets::IconName,
    component::{ActiveTheme as _, h_flex, v_flex},
    div, px,
};

use super::{
    Gitok,
    diff::{OpenedFile, Source},
    listing::LOG_STEP,
    navigation::{Page, step},
};
use crate::{
    components::{self, ListPlace, blank, button, choice, hint, icon_button, open_row, row_hint},
    theme,
};

pub(super) struct Timeline {
    path: PathBuf,
    oid: String,
    limit: usize,
    place: ListPlace,
    pub(super) history: Option<Result<Arc<FileHistory>, GitError>>,
    load: Option<Task<()>>,
    pub(super) blame: Option<Attribution>,
}

pub(super) struct Attribution {
    path: PathBuf,
    oid: String,
    revision: Option<FileRevision>,
    pub(super) lines: Option<Result<Arc<Vec<BlameLine>>, GitError>>,
    place: ListPlace,
    _load: Task<()>,
    lookup: Option<Task<()>>,
    problem: Option<String>,
}

impl Timeline {
    pub(super) fn summary(&self) -> String {
        if let Some(blame) = &self.blame {
            return match &blame.lines {
                Some(Ok(lines)) if lines.len() == 1 => "1 line".into(),
                Some(Ok(lines)) => format!("{} lines", lines.len()),
                _ => String::new(),
            };
        }
        match &self.history {
            Some(Ok(history)) if history.has_more => {
                format!("Latest {} revisions", history.revisions.len())
            }
            Some(Ok(history)) if history.revisions.len() == 1 => "1 revision".into(),
            Some(Ok(history)) => format!("{} revisions", history.revisions.len()),
            _ => String::new(),
        }
    }

    fn version(&self, opened: Option<&OpenedFile>) -> (String, PathBuf) {
        if let Some(OpenedFile {
            source: Source::Commit(commit),
            change,
            ..
        }) = opened
        {
            if change.kind == ChangeKind::Deleted
                && let Some(parent) = commit.parents.first()
            {
                return (parent.clone(), change.path.clone());
            }
            return (commit.oid.clone(), change.path.clone());
        }
        if let Some(Ok(history)) = &self.history
            && let Some(first) = history.revisions.first()
            && first.change.kind == ChangeKind::Deleted
            && let Some(parent) = first.commit.parents.first()
        {
            return (parent.clone(), first.change.path.clone());
        }
        (self.oid.clone(), self.path.clone())
    }
}

impl Gitok {
    pub(super) fn file_history_button(
        &self,
        file: &OpenedFile,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let tab = self.navigation.tab();
        if file.change.is_submodule
            || tab.timeline.is_some()
            || self.navigation.page() == Page::Stashes
        {
            return None;
        }
        let repo = self.selected_repo()?;
        let status = repo.status()?;
        let (oid, path) = match &file.source {
            Source::Commit(commit) => (commit.oid.clone(), file.change.path.clone()),
            Source::Area(_) => {
                // Path di Changes bisa sudah berganti nama di staging.
                let change = status
                    .staged
                    .iter()
                    .find(|change| change.path == file.change.path)
                    .unwrap_or(&file.change);
                if matches!(change.kind, ChangeKind::Added | ChangeKind::Untracked) {
                    return None;
                }
                (
                    status.branch.oid.clone()?,
                    change
                        .original
                        .clone()
                        .unwrap_or_else(|| change.path.clone()),
                )
            }
        };
        let repo = repo.path.clone();
        Some(
            button("file-history", "History", true, cx)
                .aria_label("File history and blame")
                .on_click(cx.listener(move |this, _, window, cx| {
                    if this.navigation.repo() == Some(&repo) {
                        this.open_timeline(oid.clone(), path.clone(), window, cx);
                    }
                }))
                .into_any_element(),
        )
    }

    pub(super) fn open_timeline(
        &mut self,
        oid: String,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_page(Page::History, cx);
        self.focus.focus(window, cx);
        self.navigation.open_timeline(Timeline {
            path,
            oid,
            limit: 0,
            place: ListPlace::default(),
            history: None,
            load: None,
            blame: None,
        });
        self.more_revisions(cx);
    }

    fn more_revisions(&mut self, cx: &mut Context<Self>) {
        let Some(repo) = self.navigation.repo().cloned() else {
            return;
        };
        let Some(view) = self.navigation.timeline_mut() else {
            return;
        };
        if view.load.is_some() {
            return;
        }
        view.limit += LOG_STEP;
        let (path, oid, limit) = (view.path.clone(), view.oid.clone(), view.limit);
        view.load = Some(cx.spawn(async move |this, cx| {
            let history = cx
                .background_spawn(async move {
                    gitok_core::file_history(&repo, &oid, &path, limit).map(Arc::new)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some(view) = this.navigation.timeline_mut() {
                    view.load = None;
                    view.history = Some(history);
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    pub(super) fn step_timeline(
        &mut self,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_covered() {
            return;
        }
        let tab = self.navigation.tab();
        let Some(view) = &tab.timeline else { return };
        if let Some(blame) = &view.blame {
            if let Some(Ok(lines)) = &blame.lines
                && let Some(next) = step(blame.place.rows.focused(window), lines.len(), forward)
            {
                blame.place.go_to(next, window, cx);
            }
            return;
        }
        let Some(Ok(history)) = &view.history else {
            return;
        };
        let current = match tab.file.as_ref().map(|file| &file.source) {
            Some(Source::Commit(commit)) => history
                .revisions
                .iter()
                .position(|r| r.commit.oid == commit.oid),
            _ => view.place.rows.focused(window),
        };
        if let Some(next) = step(current, history.revisions.len(), forward) {
            view.place.go_to(next, window, cx);
            self.select_revision(next, cx);
        }
    }

    fn select_revision(&mut self, index: usize, cx: &mut Context<Self>) {
        let tab = self.navigation.tab();
        let Some(view) = &tab.timeline else { return };
        if view.blame.is_some() || tab.commit.is_some() {
            return;
        }
        let Some(Ok(history)) = &view.history else {
            return;
        };
        if let Some(revision) = history.revisions.get(index) {
            self.toggle_file(
                Source::Commit(revision.commit.clone()),
                revision.change.clone(),
                cx,
            );
        }
    }

    pub(super) fn close_blame(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(blame) = self.navigation.timeline_mut().and_then(|v| v.blame.take()) else {
            return false;
        };
        if let Some(revision) = blame.revision {
            self.open_file(Source::Commit(revision.commit), revision.change, cx);
        }
        cx.notify();
        true
    }

    pub(super) fn show_blame(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(repo) = self.navigation.repo().cloned() else {
            return;
        };
        let tab = self.navigation.tab();
        let Some(view) = &tab.timeline else { return };
        if view.blame.is_some() || tab.commit.is_some() {
            return;
        }
        let (oid, path) = view.version(tab.file.as_ref());
        // Simpan pilihan, bukan task pembacaan diff yang masih berjalan.
        let revision = tab.file.as_ref().and_then(|file| match &file.source {
            Source::Commit(commit) => Some(FileRevision {
                commit: commit.clone(),
                change: file.change.clone(),
            }),
            _ => None,
        });
        self.focus.focus(window, cx);
        self.navigation.close_file();
        let (source, file) = (oid.clone(), path.clone());
        let load = cx.spawn(async move |this, cx| {
            let lines = cx
                .background_spawn(
                    async move { gitok_core::blame(&repo, &source, &file).map(Arc::new) },
                )
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some(view) = this
                    .navigation
                    .timeline_mut()
                    .and_then(|t| t.blame.as_mut())
                {
                    view.lines = Some(lines);
                    cx.notify();
                }
            });
        });
        if let Some(view) = self.navigation.timeline_mut() {
            view.blame = Some(Attribution {
                path,
                oid,
                revision,
                lines: None,
                place: ListPlace::default(),
                _load: load,
                lookup: None,
                problem: None,
            });
            cx.notify();
        }
    }

    pub(super) fn open_blame_commit(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(repo) = self.navigation.repo().cloned() else {
            return;
        };
        let Some(view) = self
            .navigation
            .timeline_mut()
            .and_then(|t| t.blame.as_mut())
        else {
            return;
        };
        let Some(Ok(lines)) = &view.lines else { return };
        let Some(line) = lines.get(index) else { return };
        let oid = line.oid.clone();
        view.problem = None;
        view.lookup = Some(cx.spawn(async move |this, cx| {
            let commit = cx
                .background_spawn(async move { gitok_core::commit_by_oid(&repo, &oid) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some(view) = this
                    .navigation
                    .timeline_mut()
                    .and_then(|t| t.blame.as_mut())
                {
                    view.lookup = None;
                    match commit {
                        Ok(commit) => this.open_details(commit, None, cx),
                        Err(error) => view.problem = Some(error.to_string()),
                    }
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    pub(super) fn render_timeline(&self, view: &Timeline, cx: &mut Context<Self>) -> AnyElement {
        let blame = view.blame.is_some();
        let (oid, path) = match &view.blame {
            Some(blame) => (blame.oid.clone(), blame.path.clone()),
            None => view.version(self.navigation.tab().file.as_ref()),
        };
        let header = h_flex()
            .flex_none()
            .px_3()
            .pb_2()
            .gap_2()
            .child(
                icon_button(
                    "leave-file-history",
                    IconName::ArrowLeft,
                    "Back to commit graph",
                    cx,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.navigation.close_timeline();
                    cx.notify();
                })),
            )
            .child(components::path(&path, false, cx))
            .child(hint(
                div()
                    .id("revision-hash")
                    .text_size(theme::SMALL)
                    .text_color(cx.theme().muted_foreground)
                    .font_family(cx.theme().mono_font_family.clone())
                    .child(oid[..7].to_owned()),
                format!("Committed version at {oid}"),
            ))
            .child(
                choice("File history", !blame, cx).on_click(cx.listener(|this, _, _, cx| {
                    this.close_blame(cx);
                })),
            )
            .child(if view.history.is_none() {
                hint(
                    button("loading-blame", "Blame", false, cx),
                    "Reading the committed version…",
                )
            } else {
                choice("Blame", blame, cx)
                    .on_click(cx.listener(|this, _, window, cx| this.show_blame(window, cx)))
            });
        let content = if let Some(blame) = &view.blame {
            self.render_blame(blame, cx)
        } else {
            self.render_revisions(view, cx)
        };
        v_flex()
            .size_full()
            .child(header)
            .child(div().flex_1().min_h_0().child(content))
            .into_any_element()
    }

    fn render_revisions(&self, view: &Timeline, cx: &mut Context<Self>) -> AnyElement {
        let history = match &view.history {
            None => return blank("Reading file history…", cx).into_any_element(),
            Some(Err(error)) => return blank(error.to_string(), cx).into_any_element(),
            Some(Ok(history)) if history.revisions.is_empty() => {
                return blank("No commits for this file at this revision.", cx).into_any_element();
            }
            Some(Ok(history)) => history.clone(),
        };
        let active = self
            .navigation
            .tab()
            .file
            .as_ref()
            .and_then(|f| match &f.source {
                Source::Commit(commit) => Some(commit.oid.clone()),
                _ => None,
            });
        let count = history.revisions.len() + usize::from(history.has_more);
        let more = if view.load.is_some() {
            "Reading older revisions…"
        } else {
            "Show older revisions"
        };
        let owner = cx.entity().downgrade();
        let focus = view.place.rows.clone();
        let list = components::list(
            "file-revisions",
            count,
            &view.place.scroll,
            move |ix, cx| {
                let owner = owner.clone();
                let Some(revision) = history.revisions.get(ix) else {
                    return open_row(ix, false, more, cx)
                        .child(more)
                        .on_click(move |_, _, cx| {
                            let _ = owner.update(cx, |this, cx| this.more_revisions(cx));
                        })
                        .into_any_element();
                };
                let commit = &revision.commit;
                let selected = active.as_ref() == Some(&commit.oid);
                let hash = commit.short_oid().to_owned();
                let label = format!(
                    "{} · {} · {} · {}\n{}",
                    hash,
                    commit.author,
                    commit.day,
                    commit.subject,
                    super::changes::describe(&revision.change)
                );
                open_row(ix, selected, label.clone(), cx)
                    .track_focus(&focus.of(ix, cx))
                    .aria_selected(selected)
                    .child(row_hint(label))
                    .child(
                        div()
                            .flex_none()
                            .text_size(theme::SMALL)
                            .font_family(cx.theme().mono_font_family.clone())
                            .text_color(cx.theme().info)
                            .child(hash),
                    )
                    .children(revision.change.original.as_ref().map(|from| {
                        div()
                            .max_w_1_3()
                            .truncate()
                            .text_size(theme::SMALL)
                            .text_color(cx.theme().muted_foreground)
                            .child(format!(
                                "{} → {}",
                                from.display(),
                                revision.change.path.display()
                            ))
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(commit.subject.clone()),
                    )
                    .child(
                        div()
                            .max_w_1_3()
                            .truncate()
                            .text_size(theme::SMALL)
                            .text_color(cx.theme().muted_foreground)
                            .child(format!("{} · {}", commit.day, commit.author)),
                    )
                    .on_click(move |_, _, cx| {
                        let _ = owner.update(cx, |this, cx| this.select_revision(ix, cx));
                    })
                    .into_any_element()
            },
        );
        self.render_files(list, cx)
    }

    fn render_blame(&self, blame: &Attribution, cx: &Context<Self>) -> AnyElement {
        let lines = match &blame.lines {
            None => return blank("Reading line history…", cx).into_any_element(),
            Some(Err(error)) => return blank(error.to_string(), cx).into_any_element(),
            Some(Ok(lines)) if lines.is_empty() => {
                return blank("This file is empty.", cx).into_any_element();
            }
            Some(Ok(lines)) => lines.clone(),
        };
        let owner = cx.entity().downgrade();
        let focus = blame.place.rows.clone();
        let list = components::list(
            "blame-lines",
            lines.len(),
            &blame.place.scroll,
            move |ix, cx| {
                let line = &lines[ix];
                let owner = owner.clone();
                let mono = cx.theme().mono_font_family.clone();
                let label = format!(
                    "{} · {} · Line {}\n{}",
                    line.oid,
                    line.author,
                    ix + 1,
                    line.text
                );
                open_row(ix, false, label.clone(), cx)
                    .track_focus(&focus.of(ix, cx))
                    .child(row_hint(label))
                    .text_size(theme::MEDIUM)
                    .child(
                        div()
                            .flex_none()
                            .font_family(mono.clone())
                            .text_color(cx.theme().info)
                            .child(line.oid[..7].to_owned()),
                    )
                    .child(
                        div()
                            .w(px(108.))
                            .truncate()
                            .text_color(cx.theme().muted_foreground)
                            .child(line.author.to_string()),
                    )
                    .child(
                        div()
                            .w(px(44.))
                            .text_right()
                            .font_family(mono.clone())
                            .text_color(cx.theme().muted_foreground)
                            .child((ix + 1).to_string()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_family(mono)
                            .child(line.text.replace('\t', "    ")),
                    )
                    .on_click(move |_, _, cx| {
                        let _ = owner.update(cx, |this, cx| this.open_blame_commit(ix, cx));
                    })
                    .into_any_element()
            },
        );
        v_flex()
            .size_full()
            .children(
                blame
                    .problem
                    .clone()
                    .map(|problem| div().px_3().text_color(cx.theme().danger).child(problem)),
            )
            .child(div().flex_1().min_h_0().child(list))
            .into_any_element()
    }
}
