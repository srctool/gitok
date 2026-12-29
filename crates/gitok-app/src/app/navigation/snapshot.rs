//! Simpan posisi dan identitas revisi. Baca kembali isi dari Git saat dibuka.
use super::{Gitok, Layout, Navigation, Page, Source};
use crate::app::compare::Range;
use gitok_core::{Area, ChangeFilter, Comparison};
use gpui_kit::{
    App, AppContext as _, Context,
    component::diff::{DiffLinePosition, DiffSide},
};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, path::PathBuf};

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct FilePlace {
    pub(super) area: Option<Area>,
    pub(super) path: PathBuf,
    position: Option<(bool, usize)>,
}

impl FilePlace {
    pub(super) fn line(&self) -> Option<DiffLinePosition> {
        let (original, line) = self.position?;
        let side = if original {
            DiffSide::Original
        } else {
            DiffSide::Modified
        };
        Some(DiffLinePosition::new(
            self.path.to_str()?.to_owned(),
            side,
            line,
        ))
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Revision {
    oid: String,
    comparison: Option<(String, ChangeFilter)>,
    top: usize,
}

impl Navigation {
    pub(super) fn snapshot(&self, line: Option<DiffLinePosition>) -> Layout {
        let revision = self
            .tab
            .commit
            .as_ref()
            .filter(|c| c.stash.is_none() && self.page == Page::History)
            .map(|c| Revision {
                oid: c.commit.oid.clone(),
                comparison: c
                    .comparison
                    .as_ref()
                    .map(|range| (range.pair.before().oid.clone(), range.filter.clone())),
                top: self.tab.commit_place.top_row().unwrap_or_default(),
            });
        let file = self.tab.file.as_ref().and_then(|file| {
            let area = match file.source {
                Source::Area(area) => Some(area),
                _ if revision.is_some() => None,
                _ => return None,
            };
            Some(FilePlace {
                area,
                path: file.change.path.clone(),
                position: line.map(|p| (p.side() == DiffSide::Original, p.line())),
            })
        });
        Layout {
            page: self.page,
            widths: self.widths,
            top: self.place().top_row().unwrap_or_default(),
            file,
            revision,
            log_limit: self.tab.log_limit,
            all_branches: self.tab.all_branches,
            filter: self.tab.filter.clone(),
            first_lane: self.tab.first_lane,
        }
    }

    pub(in crate::app) fn snapshots(&self, cx: &App) -> HashMap<PathBuf, Layout> {
        let mut layouts = self.saved.clone();
        if let Some(repo) = &self.repo {
            let line = self.tab.file.as_ref().and_then(|f| f.reading_position(cx));
            layouts.insert(repo.clone(), self.snapshot(line));
        }
        layouts
    }

    pub(in crate::app) fn from_session(
        selected: PathBuf,
        tabs: Vec<PathBuf>,
        saved: HashMap<PathBuf, Layout>,
    ) -> Self {
        let mut nav = Self {
            saved,
            ..Self::default()
        };
        nav.tabs.0 = tabs;
        nav.go_to(selected);
        nav
    }
}

impl Layout {
    pub(in crate::app) fn branch_changed(&mut self) {
        self.filter = None;
        self.first_lane = 0;
        self.top = 0;
        if self.revision.is_none() {
            self.file = None;
        }
    }
}

impl Gitok {
    pub(super) fn resume_revision(&mut self, revision: Revision, cx: &mut Context<Self>) {
        let Some(repo) = self.navigation.repo().cloned() else {
            return;
        };
        let file = self.navigation.tab.restore.take();
        let task = cx.spawn(async move |app, cx| {
            let result = cx
                .background_spawn(async move {
                    let (commit, range) = if let Some((before, filter)) = revision.comparison {
                        let pair = Comparison::read(&repo, &before, &revision.oid).ok()?;
                        (
                            pair.after().clone(),
                            Some(Range {
                                pair: pair.into(),
                                filter,
                            }),
                        )
                    } else {
                        (gitok_core::commit_by_oid(&repo, &revision.oid).ok()?, None)
                    };
                    let change = file.and_then(|place| {
                        let details = match &range {
                            Some(range) => range.details(&repo),
                            None => gitok_core::details(&repo, &commit),
                        }
                        .ok()?;
                        let change = details.changes.into_iter().find(|c| c.path == place.path)?;
                        Some((change, place.line()))
                    });
                    Some((commit, range, change))
                })
                .await;
            let _ = app.update(cx, |app, cx| {
                let tab = app.navigation.tab();
                if tab.commit.is_some() || tab.timeline.is_some() || tab.file.is_some() {
                    return;
                }
                let Some((commit, range, change)) = result else {
                    return;
                };
                app.navigation.trail.restoring = true;
                let source = if let Some(range) = range {
                    let source = Source::Compare(range.pair.clone());
                    app.open_comparison(range, cx);
                    source
                } else {
                    app.open_details(commit.clone(), None, cx);
                    Source::Commit(commit)
                };
                app.navigation
                    .tab
                    .commit_place
                    .make_room(revision.top as isize);
                if let Some((change, line)) = change {
                    app.open_file(source, change, cx);
                    if let (Some(line), Some(file)) = (line, &app.navigation.tab.file) {
                        file.resume_at(line);
                    }
                }
                app.navigation.trail.restoring = false;
            });
        });
        self.navigation.open_project_later(task);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Panel;
    use gitok_core::{GraphFilter, Ref, RefKind};

    #[test]
    fn layout_round_trip_keeps_branch_filter_and_review_position() {
        let mut nav = Navigation::starting_at(Some("repo".into()));
        nav.show(Page::History);
        let filter = GraphFilter::Solo(Ref {
            kind: RefKind::Branch,
            name: "feature/report".into(),
        });
        nav.filter_graph(Some(filter.clone()));
        nav.resized(Panel::Sidebar, 240.);
        nav.place().make_room(17);
        let mut layout = nav.snapshot(None);
        layout.revision = Some(Revision {
            oid: "a".repeat(40),
            comparison: None,
            top: 3,
        });
        layout.file = Some(FilePlace {
            area: None,
            path: "notes.txt".into(),
            position: Some((true, 35)),
        });
        let bytes = serde_json::to_vec(&layout).unwrap();
        let layouts = HashMap::from([("repo".into(), serde_json::from_slice(&bytes).unwrap())]);
        let restored = Navigation::from_session("repo".into(), vec![], layouts);
        assert_eq!(restored.tab.filter, Some(filter));
        assert_eq!(restored.place().top_row(), Some(17));
        assert_eq!(restored.width(Panel::Sidebar), Some(240.));
        assert_eq!(restored.tab.revision.unwrap().top, 3);
        let line = restored.tab.restore.unwrap().line().unwrap();
        assert_eq!(line.side(), DiffSide::Original);
        assert_eq!(line.line(), 35);
    }
}
