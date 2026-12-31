//! Tab Changes: perubahan yang belum di-commit di repo atau submodule terpilih.

use crate::i18n::{changes as messages, navigation as text, replay as replay_text};
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    path::{Path, PathBuf},
};

use super::context_menu::Target as MenuTarget;
use gitok_core::{Area, Change, ChangeKind, Drift, RepoNode, RepoStatus};
use gpui_kit::component::menu::ContextMenuExt as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Div, Entity, Hsla, InteractiveElement as _,
    IntoElement, ParentElement as _, StatefulInteractiveElement as _, Styled as _, WeakEntity,
    Window,
    assets::IconName,
    component::{
        ActiveTheme as _, Icon, Sizable as _, h_flex,
        input::{Textarea, TextareaState},
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

use super::{
    Gitok,
    diff::Source,
    discard::discardable,
    navigation::{Page, step},
    queue::Action,
    repositories::drift_label,
    rules::is_ready_without_changes,
};
use crate::{
    components::{self, ListPlace, blank, hint, icon_button, link, row_hint},
    motion::Since,
    theme,
};

const DETACHED: &str = text::DETACHED_HEAD;

/// Satu baris daftar. Judul grup ikut menjadi baris supaya seluruh daftar
/// bisa divirtualisasi.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Row {
    Group {
        area: Area,
        count: usize,
        /// Submodule yang tertinggal dari commit yang dicatat di sini.
        outdated: Vec<PathBuf>,
        can_discard: bool,
    },
    File {
        area: Area,
        change: Change,
    },
    /// Pointer submodule; mengekliknya membuka submodule tersebut.
    Submodule {
        area: Area,
        change: Change,
        repo: PathBuf,
        note: String,
        /// Bisa dipindahkan ke commit yang dicatat di sini.
        can_update: bool,
    },
}

/// Judul grup tidak punya path.
type Key<'a> = (Area, Option<&'a Path>);

impl Row {
    /// Yang membuatnya baris yang sama di status berikutnya.
    pub(super) fn key(&self) -> Key<'_> {
        match self {
            Self::Group { area, .. } => (*area, None),
            Self::File { area, change } | Self::Submodule { area, change, .. } => {
                (*area, Some(&change.path))
            }
        }
    }
}

/// Letak setiap baris. Daftarnya bisa berisi ribuan file, jadi tidak dicari satu
/// per satu.
fn places(rows: &[Row]) -> HashMap<Key<'_>, usize> {
    let keys = rows.iter().map(Row::key);
    keys.enumerate().map(|(ix, key)| (key, ix)).collect()
}

/// Berapa jauh baris yang terlihat bergeser di `after`. `before` dimulai dari
/// baris teratas yang terlihat, yaitu baris ke-`top`. Bila baris itu sudah tidak
/// ada, yang diikuti adalah baris di bawahnya.
fn moved_by(before: &[Row], top: usize, after: &[Row]) -> Option<isize> {
    let after = places(after);
    before.iter().enumerate().find_map(|(ix, row)| {
        let now = *after.get(&row.key())?;
        Some(now as isize - (top + ix) as isize)
    })
}

/// Letak baris `ix` di `after`. Bila sudah tidak ada, misalnya karena baru saja
/// di-stage, yang dipilih adalah perubahan sesudahnya di kelompok yang sama,
/// atau sebelumnya bila tidak ada lagi.
fn successor(before: &[Row], ix: usize, after: &[Row]) -> Option<usize> {
    let (area, _) = before.get(ix)?.key();
    let below = before[ix..].iter();
    let mut near = below.chain(before[..ix].iter().rev()).map(Row::key);
    let after = places(after);
    near.find_map(|key| {
        let is_change = key.0 == area && key.1.is_some();
        after.get(&key).copied().filter(|_| is_change)
    })
}

/// Perubahan yang baru sampai di `area`, untuk disorot sekali.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Arrival {
    area: Area,
    /// `None` bila lebih dari satu.
    path: Option<PathBuf>,
    since: Since,
}

impl Arrival {
    /// `changes` adalah isi setiap area menurut status terbaru.
    pub(super) fn all(
        moved: Vec<(Area, PathBuf)>,
        changes: impl Fn(Area) -> Vec<Change>,
        since: Since,
    ) -> Vec<Self> {
        let moved = moved.iter().map(|(area, path)| (*area, path.as_path()));
        let moved = moved.collect::<HashSet<_>>();
        let arrived = [Area::Staged, Area::Unstaged].into_iter().map(|area| {
            let mut found = changes(area);
            found.retain(|change| moved.contains(&(area, change.path.as_path())));
            (area, found)
        });
        arrived
            .filter(|(_, found)| !found.is_empty())
            .map(|(area, mut found)| Self {
                area,
                path: found.pop().filter(|_| found.is_empty()).map(|one| one.path),
                since,
            })
            .collect()
    }

    /// Letak barisnya, bila hanya satu.
    fn row(&self, rows: &[Row]) -> Option<usize> {
        let target = (self.area, Some(self.path.as_deref()?));
        rows.iter().position(|row| row.key() == target)
    }
}

/// Sorotan untuk baris `ix`. Yang disorot adalah baris tujuannya, atau jumlah
/// di judul kelompoknya bila baris itu tidak terlihat atau lebih dari satu.
fn flash_of(
    ix: usize,
    row: &Row,
    arrivals: &[(Arrival, Option<usize>)],
    seen: &Range<usize>,
) -> Option<Since> {
    let is_here = |arrival: &Arrival, target: Option<usize>| match row {
        Row::Group { area, .. } => {
            arrival.area == *area && !target.is_some_and(|target| seen.contains(&target))
        }
        _ => target == Some(ix),
    };
    let mut arrivals = arrivals.iter();
    let found = arrivals.find(|(arrival, target)| is_here(arrival, *target));
    found.map(|(arrival, _)| arrival.since)
}

/// Susun daftar changes milik `repo`. `find` mencari node submodule.
fn rows<'a>(
    repo: &RepoNode,
    status: &RepoStatus,
    find: impl Fn(&Path) -> Option<&'a RepoNode>,
) -> Vec<Row> {
    let mut rows = Vec::new();
    for area in [Area::Conflicts, Area::Staged, Area::Unstaged] {
        let changes = status.changes(area);
        if changes.is_empty() {
            continue;
        }
        let submodule = |change: &Change| {
            Some(change)
                .filter(|change| change.is_submodule && area == Area::Unstaged)
                .and_then(|change| find(&repo.path.join(&change.path)))
        };
        rows.push(Row::Group {
            area,
            count: changes.len(),
            outdated: changes
                .iter()
                .filter(|change| submodule(change).is_some_and(is_outdated))
                .map(|change| change.path.clone())
                .collect(),
            can_discard: area == Area::Unstaged && !discardable(changes).is_empty(),
        });
        rows.extend(changes.iter().map(|change| {
            if !change.is_submodule {
                return Row::File {
                    area,
                    change: change.clone(),
                };
            }
            let path = repo.path.join(&change.path);
            // Selisih yang dihitung adalah index induk terhadap HEAD
            // submodule, jadi hanya berlaku untuk pointer yang belum di-stage.
            let note = if area == Area::Staged {
                messages::SUBMODULE.into()
            } else {
                drift_label(find(&path).and_then(|submodule| submodule.drift))
            };
            Row::Submodule {
                area,
                change: change.clone(),
                can_update: submodule(change).is_some_and(|repo| repo.status().is_some()),
                repo: path,
                note,
            }
        }));
    }
    rows
}

/// Benar bila submodule hanya tertinggal, misalnya setelah induknya di-pull
/// atau pindah branch. Submodule di sebuah branch dengan commit yang belum
/// dicatat induknya sedang dikerjakan pengguna, jadi tidak termasuk.
fn is_outdated(submodule: &RepoNode) -> bool {
    let detached = submodule.status().map(|status| status.branch.is_detached());
    match (detached, submodule.drift) {
        (Some(detached), Some(Drift { ahead, .. })) => detached || ahead == 0,
        _ => false,
    }
}

/// Ringkasan di footer.
pub(super) fn summary(status: &RepoStatus) -> String {
    use crate::i18n::Count;
    let parts = [
        (status.conflicts.len(), Count::InConflict),
        (status.staged.len(), Count::Staged),
        (status.unstaged.len(), Count::Unstaged),
    ]
    .into_iter()
    .filter(|(count, _)| *count > 0)
    .map(|(count, label)| label.label(count))
    .collect::<Vec<_>>();
    if is_ready_without_changes(status) && parts.is_empty() {
        text::MERGE_READY_TO_COMMIT.into()
    } else if parts.is_empty() {
        text::NOTHING_TO_COMMIT.into()
    } else {
        parts.join(", ")
    }
}

fn empty_changes(status: &RepoStatus) -> &'static str {
    if status.ongoing.is_some() {
        text::FINISH_OPERATION
    } else if status.branch.oid.is_none() {
        text::FIRST_COMMIT_HELP
    } else {
        text::CLEAN_WORKTREE
    }
}

impl Gitok {
    /// Daftar perubahan dan kotak pesan commit.
    pub(super) fn render_changes(
        &self,
        repo: &RepoNode,
        status: &RepoStatus,
        draft: &Entity<TextareaState>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let content = if let Some(overview) = &self.navigation.tab().all_changes {
            self.render_all_changes(overview, cx)
        } else if status.change_count() == 0 {
            blank(empty_changes(status), cx).into_any_element()
        } else {
            self.render_status(repo, status, cx)
        };
        // Pesan yang belum di-commit tetap terlihat walau perubahannya hilang.
        let shows_draft = !status.is_clean() || !draft.read(cx).value().is_empty();
        let warning = |id: &'static str, text: String| {
            let icon = Icon::new(IconName::TriangleAlert).xsmall();
            components::message(id, icon, text, cx.theme().warning, cx)
        };
        use gitok_core::Ongoing;
        let mut issues = status.active_issues();
        let ongoing = match issues.next() {
            Some(gitok_core::health::Issue::Ongoing(op)) => Some(op),
            _ => None,
        };
        let replay = match ongoing {
            Some(Ongoing::CherryPick { .. }) => Some(replay_text::CHERRY_PICK),
            Some(Ongoing::Revert { .. }) => Some(replay_text::REVERT),
            Some(Ongoing::Rebase) => Some(replay_text::REBASE),
            _ => None,
        };
        let unfinished = if let Some(name) = replay {
            Some(replay_text::unfinished(name))
        } else {
            match ongoing {
                Some(ongoing) => Some(ongoing.next_step(!status.conflicts.is_empty())),
                // Rebase juga melepaskan HEAD, tetapi hanya untuk sementara.
                None => status.branch.is_detached().then(|| DETACHED.to_owned()),
            }
        };
        // Tanda konflik lama tidak boleh menyembunyikan langkah selanjutnya
        // setelah pengguna menyelesaikan konflik di luar aplikasi.
        let reported = !status.conflicts.is_empty()
            && matches!(self.notice.as_ref().map(|n| &n.kind),
            Some(super::notice::Kind::Conflicts(path)) if path == &repo.path);
        let guidance = if reported {
            None
        } else {
            self.conflict_banner(&repo.path, None, cx)
                .or_else(|| unfinished.map(|text| warning("unfinished", text)))
        };
        v_flex()
            .size_full()
            .children(status.lock.as_ref().map(|lock| {
                let text = messages::locked(&repo.name());
                let check = components::button("check-lock", text::CHECK_AGAIN, true, cx)
                    .on_click(cx.listener(|app, _, window, cx| app.refresh(window, cx)));
                let location = gitok_core::redact_diagnostic(&lock.display().to_string());
                components::message_with(
                    "lock",
                    Icon::new(IconName::TriangleAlert).xsmall(),
                    text,
                    cx.theme().warning,
                    Some(hint(check, messages::check_lock(&location)).into_any_element()),
                    cx,
                )
            }))
            .children(guidance)
            .children(self.health_hint(repo, cx))
            .when(self.navigation.tab().all_changes.is_none(), |this| {
                this.children(self.fixup_action(&repo.path, status, cx))
            })
            .when(replay.is_some(), |page| {
                page.child(
                    h_flex().pl_3().gap_1().children(
                        [
                            gitok_core::Operation::Continue,
                            gitok_core::Operation::Abort,
                        ]
                        .map(|op| {
                            crate::components::button(op.label(), replay_text::action(op), true, cx)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.preview_history(op, window, cx)
                                }))
                        }),
                    ),
                )
            })
            .child(div().flex_1().min_h_0().child(content))
            .when(shows_draft, |this| {
                this.child(
                    v_flex()
                        .flex_none()
                        .px_6()
                        .py_2()
                        .when(self.navigation.tab().file.is_some(), |panel| panel.py_1())
                        .when(self.navigation.tab().all_changes.is_some(), |draft| {
                            draft.child(div().text_size(theme::SMALL).truncate().child(
                                messages::commit_target(
                                    &status.branch.label(),
                                    &super::repositories::short_path(&repo.path),
                                ),
                            ))
                        })
                        .child(self.identity_row(status, cx))
                        .child(
                            Textarea::new(draft)
                                .text_sm()
                                .aria_label(text::COMMIT_MESSAGE)
                                .disabled(self.is_committing(&repo.path)),
                        )
                        .child(self.render_auto_commit_note(&repo.path, status, cx)),
                )
            })
            .into_any_element()
    }

    fn render_status(
        &self,
        repo: &RepoNode,
        status: &RepoStatus,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let rows = self.change_rows(repo, status);
        let owner = cx.entity().downgrade();
        let tab = self.navigation.tab();
        let place = tab.changes_place.clone();
        let arrivals = tab.arrivals.iter().map(|arrival| {
            let target = arrival.row(&rows);
            (arrival.clone(), target)
        });
        let arrivals = arrivals.collect::<Vec<_>>();
        let opened = tab
            .file
            .as_ref()
            .map(|opened| (opened.source.clone(), opened.change.path.clone()));
        let scroll = &tab.changes_place.scroll;
        let zones = owner.clone();
        let origin = repo.path.clone();
        let list = components::list_in_view("changes", rows.len(), scroll, move |ix, seen, cx| {
            let flash = flash_of(ix, &rows[ix], &arrivals, seen);
            render_row(
                ix,
                &rows[ix],
                opened.as_ref(),
                flash,
                &place,
                (&owner, &origin),
                cx,
            )
        });
        let list = if cx.has_active_drag() {
            v_flex()
                .size_full()
                .child(div().flex_1().min_h_0().child(list))
                .child(
                    h_flex()
                        .flex_none()
                        .px_3()
                        .gap_2()
                        .child(drop_zone(Area::Unstaged, zones.clone(), cx))
                        .child(drop_zone(Area::Staged, zones, cx)),
                )
                .into_any_element()
        } else {
            list
        };
        self.render_files(list, cx)
    }

    fn change_rows(&self, repo: &RepoNode, status: &RepoStatus) -> Vec<Row> {
        rows(repo, status, |path| self.project.workspace()?.find(path))
    }

    /// Isi daftar Changes yang sedang tampil.
    pub(super) fn shown_rows(&self) -> Option<Vec<Row>> {
        let tab = self.navigation.tab();
        if self.navigation.page() != Page::Changes
            || tab.commit.is_some()
            || tab.all_changes.is_some()
        {
            return None;
        }
        let repo = self.selected_repo()?;
        Some(self.change_rows(repo, repo.status()?))
    }

    /// Daftarnya berubah dari `before`. Judul Staged yang baru muncul, misalnya,
    /// tidak boleh mendorong yang sedang dilihat atau difokus.
    pub(super) fn keep_rows_in_place(
        &self,
        before: &[Row],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let place = &self.navigation.tab().changes_place;
        let Some(after) = self.shown_rows() else {
            return;
        };
        // Saat fokus masih di dalam daftar, pertahankan letak kontrolnya,
        // termasuk ketika daftar belum digulir. Jika tidak, penambahan grup
        // Staged dapat mendorong tombol keluar dari baris yang digambar.
        for all in [&place.rows, &place.buttons] {
            if let Some(ix) = all.focused(window) {
                if let Some(next) = successor(before, ix, &after) {
                    place.make_room(next as isize - ix as isize);
                    all.of(next, cx).focus(window, cx);
                    place
                        .scroll
                        .scroll_to_item(next, gpui_kit::ScrollStrategy::Nearest);
                } else {
                    self.focus.focus(window, cx);
                }
                return;
            }
        }
        if let Some(top) = place.top_row()
            && let Some(rows) = moved_by(before.get(top..).unwrap_or_default(), top, &after)
        {
            place.make_room(rows);
        }
    }

    /// Sorot yang baru saja dipindahkan, menurut status yang baru dibaca.
    pub(super) fn show_arrivals(&mut self, cx: &App) {
        let status = self.selected_repo().and_then(|repo| repo.status()).cloned();
        let Some(status) = status else { return };
        self.navigation
            .show_arrivals(|area| status.changes(area).to_vec(), Since::now(cx));
    }

    /// Buka file di bawah atau di atas yang sedang terbuka, atau di sebelah
    /// baris yang terfokus bila belum ada yang terbuka.
    pub(super) fn step_file(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.navigation.tab().all_changes.is_some() && !self.is_covered() {
            return self.step_overview(forward, window, cx);
        }
        let (files, place) = self.listed_files();
        if self.is_covered() || files.is_empty() {
            return;
        }
        let opened = self.navigation.tab().file.as_ref();
        let focused = place.rows.focused(window);
        let current = files.iter().position(|(ix, source, change)| match opened {
            Some(opened) => opened.is(source, change),
            None => focused == Some(*ix),
        });
        if let Some(next) = step(current, files.len(), forward) {
            let (ix, source, change) = files[next].clone();
            self.open_file(source, change, cx);
            place.go_to(ix, window, cx);
        }
    }

    /// File di daftar yang sedang tampil, beserta letak barisnya.
    fn listed_files(&self) -> (Vec<(usize, Source, Change)>, ListPlace) {
        let tab = self.navigation.tab();
        if let Some(opened) = &tab.commit {
            let changes = match &opened.details {
                Some(Ok(details)) => &details.changes[..],
                _ => &[],
            };
            let source = opened.source();
            let files = changes.iter().enumerate();
            let files = files.map(|(ix, change)| (ix, source.clone(), change.clone()));
            return (files.collect(), tab.commit_place.clone());
        }
        let files = self.shown_rows().into_iter().flatten().enumerate();
        let files = files.filter_map(|(ix, row)| match row {
            Row::File { area, change } => Some((ix, Source::Area(area), change)),
            _ => None,
        });
        (files.collect(), tab.changes_place.clone())
    }

    /// Pindahkan submodule ke commit yang dicatat repo terpilih.
    fn update_submodules(
        &mut self,
        paths: &[PathBuf],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(parent) = self.navigation.repo().cloned() else {
            return;
        };
        for path in paths {
            let action = Action::UpdateSubmodule {
                parent: parent.clone(),
                path: path.clone(),
            };
            // Yang berubah adalah isi submodule, jadi mengantre di sana.
            self.act(parent.join(path), action, window, cx);
        }
    }

    /// Pindahkan perubahan ke sisi lain area stage.
    /// Tombol baris dan menu klik kanan harus memakai target yang sama.
    pub(super) fn toggle_staging_for_file(
        &mut self,
        area: Area,
        change: &Change,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .selected_repo()
            .and_then(|repo| repo.status())
            .is_some_and(|status| status.changes(area).contains(change))
        {
            self.toggle_stage(area, vec![change.clone()], window, cx);
        }
    }

    pub(super) fn toggle_stage(
        &mut self,
        area: Area,
        changes: Vec<Change>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(repo) = self.navigation.repo().cloned() {
            let action = match area {
                Area::Staged => Action::Unstage(changes),
                Area::Conflicts | Area::Unstaged => Action::Stage(changes),
            };
            self.act(repo, action, window, cx);
        }
    }

    pub(super) fn toggle_all(&mut self, area: Area, window: &mut Window, cx: &mut Context<Self>) {
        let changes = self
            .selected_repo()
            .and_then(|repo| repo.status())
            .map(|status| status.changes(area).to_vec())
            .unwrap_or_default();
        self.toggle_stage(area, changes, window, cx);
    }
}

#[derive(Clone)]
struct DraggedFile {
    repo: PathBuf,
    area: Area,
    change: Change,
}

impl gpui_kit::Render for DraggedFile {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .bg(cx.theme().background)
            .text_sm()
            .rounded_md()
            .p_2()
            .child(self.change.path.display().to_string())
    }
}

impl DraggedFile {
    fn valid(&self, app: &Gitok, destination: Area) -> bool {
        matches!(
            (self.area, destination),
            (Area::Staged, Area::Unstaged) | (Area::Unstaged, Area::Staged)
        ) && app.navigation.page() == Page::Changes
            && app.navigation.repo() == Some(&self.repo)
            && app
                .selected_repo()
                .and_then(|r| r.status())
                .is_some_and(|s| s.changes(self.area).contains(&self.change))
    }
}

fn drop_zone(destination: Area, owner: WeakEntity<Gitok>, cx: &App) -> Div {
    let check = owner.clone();
    let label = if destination == Area::Staged {
        text::DROP_TO_STAGE
    } else {
        text::DROP_TO_UNSTAGE
    };
    div()
        .flex_1()
        .text_sm()
        .text_center()
        .rounded_md()
        .p_2()
        .text_color(cx.theme().muted_foreground)
        .child(label)
        .drag_over::<DraggedFile>(move |style, file, _, cx| {
            if check
                .read_with(cx, |app, _| file.valid(app, destination))
                .unwrap_or(false)
            {
                style.bg(cx.theme().list_hover).text_color(cx.theme().info)
            } else {
                style
            }
        })
        .on_drop(move |file: &DraggedFile, window, cx| {
            let _ = owner.update(cx, |app, cx| {
                if file.valid(app, destination) {
                    app.toggle_stage(file.area, vec![file.change.clone()], window, cx);
                }
            });
        })
}

fn render_row(
    ix: usize,
    row: &Row,
    opened: Option<&(Source, PathBuf)>,
    flash: Option<Since>,
    place: &ListPlace,
    (owner, origin): (&WeakEntity<Gitok>, &Path),
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    match row {
        Row::Group {
            area,
            count,
            outdated,
            can_discard,
        } => {
            let (area, owner) = (*area, owner.clone());
            let (submodules, updater) = (outdated.clone(), owner.clone());
            let discarder = owner.clone();
            let scan_owner = owner.clone();
            let (title, all) = match area {
                Area::Conflicts => (text::CONFLICTS, None),
                Area::Staged => (text::STAGED, Some(text::UNSTAGE_ALL)),
                Area::Unstaged => (text::CHANGES, Some(text::STAGE_ALL)),
            };
            components::counted_group(title, *count, flash, cx)
                .when(area == Area::Conflicts, |this| {
                    this.text_color(theme.danger)
                })
                .when(area == Area::Staged, |this| {
                    let repo = origin.to_owned();
                    this.child(
                        link("scan-secrets", crate::i18n::git_tools::SCAN, cx).on_click(
                            move |_, window, cx| {
                                let _ = scan_owner.update(cx, |app, cx| {
                                    if app.navigation.repo() == Some(&repo) {
                                        app.scan_staged([repo.clone()].into(), window, cx);
                                    }
                                });
                            },
                        ),
                    )
                })
                .when(!submodules.is_empty(), |this| {
                    let update = link("update", text::UPDATE_SUBMODULES, cx).on_click(
                        move |_, window, cx| {
                            let _ = updater.update(cx, |this, cx| {
                                this.update_submodules(&submodules, window, cx);
                            });
                        },
                    );
                    this.child(hint(update, text::UPDATE_SUBMODULES_HINT))
                })
                .when(*can_discard, |this| {
                    this.child(link("discard", text::DISCARD_ALL, cx).on_click(
                        move |_, window, cx| {
                            let _ = discarder.update(cx, |this, cx| this.discard_all(window, cx));
                        },
                    ))
                })
                // Konflik diselesaikan satu per satu, supaya tidak ada yang
                // terlewat dengan penanda konflik masih di dalamnya.
                .children(all.map(|label| {
                    link(label, label, cx).on_click(move |_, window, cx| {
                        let _ = owner.update(cx, |this, cx| this.toggle_all(area, window, cx));
                    })
                }))
                .into_any_element()
        }
        Row::File { area, change } => {
            let active = opened.is_some_and(|(source, path)| {
                *source == Source::Area(*area) && *path == change.path
            });
            let discard = (*area == Area::Unstaged && change.can_discard())
                .then(|| discard_button(change, owner, cx));
            let toggle =
                stage_button(*area, change, owner, cx).track_focus(&place.buttons.of(ix, cx));
            #[cfg(not(feature = "production"))]
            let toggle = if change.path == std::path::Path::new("measure.txt") {
                super::flows::measure(toggle, super::flows::STAGE_FILE)
            } else {
                toggle
            };
            let (owner, area, target) = (owner.clone(), *area, change.clone());
            let menu = MenuTarget::File(Source::Area(area), target.clone()).menu(&owner);
            let line = change_line(ix, change, active, flash, describe(change), cx)
                .children(
                    owner
                        .read_with(cx, |app, _| app.review_label(&Source::Area(area), change))
                        .ok()
                        .flatten()
                        .map(|label| {
                            div()
                                .text_size(theme::SMALL)
                                .text_color(cx.theme().muted_foreground)
                                .child(label)
                        }),
                )
                .track_focus(&place.rows.of(ix, cx))
                .when(area != Area::Conflicts, |line| {
                    let file = DraggedFile {
                        repo: origin.to_owned(),
                        area,
                        change: change.clone(),
                    };
                    line.on_drag(file, |file, _, _, cx| cx.new(|_| file.clone()))
                })
                .child(h_flex().flex_none().children(discard).child(toggle))
                .on_click(move |_, _, cx| {
                    let _ = owner.update(cx, |this, cx| {
                        this.toggle_file(Source::Area(area), target.clone(), cx);
                    });
                });
            #[cfg(not(feature = "production"))]
            let line = if change.path == std::path::Path::new("measure.txt") {
                super::flows::measure(line, super::flows::CHANGE_ROW)
            } else {
                line
            };
            line.context_menu(menu).into_any_element()
        }
        Row::Submodule {
            area,
            change,
            repo,
            note,
            can_update,
        } => {
            let toggle =
                stage_button(*area, change, owner, cx).track_focus(&place.buttons.of(ix, cx));
            let update = can_update.then(|| update_button(change, owner, cx));
            let (owner, repo) = (owner.clone(), repo.clone());
            let menu = MenuTarget::Repo(repo.clone()).menu(&owner);
            let line = change_line(
                ix,
                change,
                false,
                flash,
                messages::with_note(&describe(change), note),
                cx,
            )
            .track_focus(&place.rows.of(ix, cx))
            .child(
                h_flex()
                    .flex_none()
                    .gap_1()
                    .text_size(theme::SMALL)
                    .text_color(theme.muted_foreground)
                    .child(note.clone())
                    .child(Icon::new(IconName::ChevronRight).size(px(12.))),
            )
            .children(update)
            .child(toggle)
            .on_click(move |_, window, cx| {
                let _ = owner.update(cx, |this, cx| {
                    // Submodule yang dihapus tidak lagi punya node.
                    if this
                        .project
                        .workspace()
                        .is_some_and(|workspace| workspace.find(&repo).is_some())
                    {
                        this.select(repo.clone(), window, cx);
                    }
                });
            });
            line.context_menu(menu).into_any_element()
        }
    }
}

fn update_button(change: &Change, owner: &WeakEntity<Gitok>, cx: &App) -> gpui_kit::Stateful<Div> {
    let (owner, path) = (owner.clone(), change.path.clone());
    icon_button("update", IconName::FolderSync, text::UPDATE_HINT, cx).on_click(
        move |_, window, cx| {
            // Barisnya sendiri juga bisa ditekan.
            cx.stop_propagation();
            let _ = owner.update(cx, |this, cx| {
                this.update_submodules(std::slice::from_ref(&path), window, cx);
            });
        },
    )
}

fn discard_button(change: &Change, owner: &WeakEntity<Gitok>, cx: &App) -> gpui_kit::Stateful<Div> {
    let label = match change.kind {
        ChangeKind::Deleted => text::RESTORE_FILE,
        _ => text::DISCARD_CHANGES,
    };
    let (owner, change) = (owner.clone(), change.clone());
    // Ditandai dengan artinya: saat daftar bergeser, tooltip tombol lama tidak
    // boleh menempel pada baris yang kini ada di tempatnya.
    icon_button(label, IconName::Undo2, label, cx).on_click(move |_, window, cx| {
        // Barisnya sendiri juga bisa ditekan.
        cx.stop_propagation();
        let _ = owner.update(cx, |this, cx| this.discard_file(&change, window, cx));
    })
}

fn stage_button(
    area: Area,
    change: &Change,
    owner: &WeakEntity<Gitok>,
    cx: &App,
) -> gpui_kit::Stateful<Div> {
    let (icon, label) = match area {
        Area::Conflicts => (IconName::Check, text::MARK_AS_RESOLVED),
        Area::Staged => (IconName::Minus, text::UNSTAGE),
        Area::Unstaged => (IconName::Plus, text::STAGE),
    };
    let (owner, change) = (owner.clone(), change.clone());
    icon_button(label, icon, label, cx).on_click(move |_, window, cx| {
        // Barisnya sendiri juga bisa ditekan.
        cx.stop_propagation();
        let _ = owner.update(cx, |this, cx| {
            this.toggle_staging_for_file(area, &change, window, cx);
        });
    })
}

/// Huruf status, lalu path dengan nama filenya ditebalkan.
pub(super) fn change_line(
    ix: usize,
    change: &Change,
    is_open: bool,
    flash: Option<Since>,
    label: String,
    cx: &App,
) -> gpui_kit::Stateful<Div> {
    let (letter, color) = badge(change.kind, cx);
    components::flash_row(components::open_row(ix, is_open, label, cx), flash)
        .child(row_hint(describe(change)))
        .child(
            div()
                .flex_none()
                .min_w(px(8.))
                .text_size(theme::IDENTIFIER)
                .font_family(cx.theme().mono_font_family.clone())
                .text_color(color)
                .child(letter),
        )
        .child(components::path(
            &change.path,
            change.kind == ChangeKind::Deleted,
            cx,
        ))
}

/// Path lengkap dan apa yang terjadi padanya.
pub(super) fn describe(change: &Change) -> String {
    let kind = kind_name(change.kind);
    messages::describe(&change.path, kind, change.original.as_deref())
}

pub(super) fn kind_name(kind: ChangeKind) -> &'static str {
    match kind {
        ChangeKind::Added => text::ADDED,
        ChangeKind::Modified => text::MODIFIED,
        ChangeKind::Deleted => text::DELETED,
        ChangeKind::Renamed => text::RENAMED,
        ChangeKind::Copied => text::COPIED,
        ChangeKind::TypeChanged => text::FILE_TYPE_CHANGED,
        ChangeKind::Untracked => text::UNTRACKED,
        ChangeKind::Conflicted => text::IN_CONFLICT,
    }
}

/// Huruf status yang sama dengan VS Code.
fn badge(kind: ChangeKind, cx: &App) -> (&'static str, Hsla) {
    let theme = cx.theme();
    match kind {
        ChangeKind::Added => ("A", theme.success),
        ChangeKind::Modified => ("M", theme.warning),
        ChangeKind::Deleted => ("D", theme.danger),
        ChangeKind::Renamed => ("R", theme.info),
        ChangeKind::Copied => ("C", theme.info),
        ChangeKind::TypeChanged => ("T", theme.warning),
        ChangeKind::Untracked => ("U", theme.success),
        ChangeKind::Conflicted => ("!", theme.danger),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_empty_repository_is_not_described_as_matching_a_commit() {
        let dir = tempfile::tempdir().unwrap();
        let run = |args: &[&str]| {
            assert!(
                std::process::Command::new("git")
                    .current_dir(dir.path())
                    .args(args)
                    .status()
                    .unwrap()
                    .success()
            );
        };
        run(&["init", "-q"]);
        let message = || {
            super::empty_changes(
                gitok_core::Workspace::open(dir.path()).unwrap().repos[0]
                    .status()
                    .unwrap(),
            )
        };
        assert!(message().contains("first commit"));
        run(&[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.com",
            "-c",
            "commit.gpgSign=false",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "Initial",
        ]);
        assert!(message().contains("Open History"));
    }

    use std::time::{Duration, Instant};

    use super::*;

    fn change(path: &str) -> Change {
        Change {
            path: path.into(),
            original: None,
            kind: ChangeKind::Modified,
            is_submodule: false,
            snapshot: Default::default(),
        }
    }

    /// Daftar dengan nama file di Staged dan Changes.
    fn list(staged: &str, unstaged: &str) -> Vec<Row> {
        let areas = [(Area::Staged, staged), (Area::Unstaged, unstaged)];
        let groups = areas.into_iter().filter(|(_, names)| !names.is_empty());
        let rows = groups.flat_map(|(area, names)| {
            let files = names.split(' ').map(move |name| Row::File {
                area,
                change: change(name),
            });
            let group = Row::Group {
                area,
                count: names.split(' ').count(),
                outdated: Vec::new(),
                can_discard: false,
            };
            [group].into_iter().chain(files)
        });
        rows.collect()
    }

    #[test]
    fn rows_in_view_stay_where_they_are() {
        // Yang terlihat mulai dari c.
        let before = list("", "a b c d");
        let moved = |after: &[Row]| moved_by(&before[3..], 3, after);
        assert_eq!(moved(&before), Some(0));
        assert_eq!(moved(&list("d", "a b c")), Some(2), "Staged heading and d");
        assert_eq!(moved(&list("c", "a b d")), Some(1), "c moves above d");
        assert_eq!(moved(&list("", "b c d")), Some(-1), "a was discarded");
        assert_eq!(moved(&list("a b c d", "")), None);
    }

    #[test]
    fn focus_moves_on_to_the_next_change() {
        let before = list("x", "a b c");
        let next = |ix, after: &[Row]| successor(&before, ix, after);
        // Baris ke-4 adalah b.
        assert_eq!(next(4, &before), Some(4), "still present");
        assert_eq!(next(4, &list("b x", "a c")), Some(5), "to c");
        assert_eq!(next(5, &list("c x", "a b")), Some(5), "to b");
        // Tidak melompat ke kelompok lain, yang tombolnya berarti sebaliknya.
        assert_eq!(next(1, &list("", "a b c x")), None);
        assert_eq!(next(9, &before), None);
    }

    /// Sorotan setelah `names` pindah ke Staged.
    fn flashed(names: &str, rows: &[Row], seen: Range<usize>, since: Since) -> Vec<usize> {
        let moved = names.split(' ').map(|name| (Area::Staged, name.into()));
        let changes = |area| {
            let rows = rows.iter().filter_map(|row| match row {
                Row::File {
                    area: other,
                    change,
                } if *other == area => Some(change.clone()),
                _ => None,
            });
            rows.collect()
        };
        let arrivals = Arrival::all(moved.collect(), changes, since);
        let arrivals = arrivals.into_iter().map(|arrival| {
            let row = arrival.row(rows);
            (arrival, row)
        });
        let arrivals = arrivals.collect::<Vec<_>>();
        let is_flashed = |ix: &usize| flash_of(*ix, &rows[*ix], &arrivals, &seen).is_some();
        seen.clone().filter(is_flashed).collect()
    }

    #[test]
    fn the_destination_or_its_count_is_highlighted() {
        let since = Since::for_test();
        let rows = list("a b c", "b d");
        let flashed = |names, seen| flashed(names, &rows, seen, since);
        assert_eq!(flashed("b", 0..7), [2]);
        assert_eq!(flashed("b", 0..2), [0], "the row is not visible");
        assert_eq!(flashed("a b", 0..7), [0], "more than one");
        assert_eq!(flashed("d", 0..7), [0; 0], "selection did not move");
    }

    /// Bila setiap file dicocokkan dengan semua file lain, ini perlu belasan
    /// detik, dan selama itu jendela tidak menanggapi.
    #[test]
    fn staging_very_many_files_at_once_does_not_freeze_the_window() {
        let names = (0..20_000).map(|ix| format!("folder/file-{ix}"));
        let names = names.collect::<Vec<_>>().join(" ");
        let (before, after) = (list("", &names), list(&names, ""));
        let started = Instant::now();
        assert_eq!(moved_by(&before, 0, &after), None);
        assert_eq!(successor(&before, 5, &after), None);
        assert_eq!(flashed(&names, &after, 0..20, Since::for_test()), [0]);
        let elapsed = started.elapsed();
        assert!(elapsed < Duration::from_secs(3), "{elapsed:?}");
    }
}
