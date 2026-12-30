use super::{Gitok, navigation::Page, operations::typed};
use crate::{
    components::{button, choice_with_id, primary_button},
    i18n::{controls, workspace_search as text},
};
use gitok_core::{Commit, WorktreeGuard};
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, StatefulInteractiveElement as _, Styled as _, Task, WeakEntity, Window,
    component::{
        WindowExt as _,
        dialog::DialogId,
        h_flex,
        input::{Input, InputEvent, InputState},
        v_flex,
    },
    div,
};
use std::{collections::HashSet, path::PathBuf, sync::Arc};

const LIMIT: usize = 30;
const WORKERS: usize = 3;

struct Matches {
    guard: WorktreeGuard,
    commits: Vec<Commit>,
}

struct Repo {
    path: PathBuf,
    selected: bool,
    result: Option<Result<Matches, String>>,
}

pub(super) struct Panel {
    owner: WeakEntity<Gitok>,
    session: Arc<()>,
    id: Option<DialogId>,
    repos: Vec<Repo>,
    input: Entity<InputState>,
    until: Option<Entity<InputState>>,
    query: Option<String>,
    workers: Vec<Task<()>>,
    note: Option<String>,
}

fn unique_repos<'a>(paths: impl Iterator<Item = &'a PathBuf>) -> Vec<Repo> {
    let mut seen = HashSet::new();
    paths
        .filter(|path| seen.insert(*path))
        .map(|path| Repo {
            path: path.clone(),
            selected: true,
            result: None,
        })
        .collect()
}

impl Gitok {
    pub(super) fn workspace_search(
        &self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Panel>> {
        self.history_panel(false, w, cx)
    }

    pub(super) fn workspace_timeline(
        &self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Panel>> {
        self.history_panel(true, w, cx)
    }

    fn history_panel(
        &self,
        timeline: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Panel>> {
        if w.has_active_dialog(cx) || self.operations.is_closing() {
            return None;
        }
        let repos = unique_repos(self.project.workspace()?.repos.iter().map(|r| &r.path));
        let owner = cx.weak_entity();
        let input = cx.new(|cx| {
            InputState::new(w, cx).placeholder(if timeline { text::SINCE } else { text::QUERY })
        });
        let until = timeline.then(|| cx.new(|cx| InputState::new(w, cx).placeholder(text::UNTIL)));
        let panel = cx.new(|cx: &mut Context<Panel>| {
            for field in std::iter::once(&input).chain(until.as_ref()) {
                cx.subscribe_in(field, w, |p, _, event, _, cx| match event {
                    InputEvent::PressEnter { .. } => p.search(cx),
                    InputEvent::Change => p.clear(cx),
                    _ => {}
                })
                .detach();
            }
            Panel {
                until,
                owner,
                session: self.project.session.clone(),
                id: None,
                repos,
                input,
                query: None,
                workers: vec![],
                note: None,
            }
        });
        let content = panel.clone();
        let id = w.open_dialog(cx, move |d, w, _| {
            d.title(if timeline {
                text::TIMELINE
            } else {
                text::TITLE
            })
            .width(w.viewport_size().width * 0.85)
            .centered()
            .child(content.clone())
        });
        panel.update(cx, |p, cx| {
            p.id = Some(id);
            if timeline {
                p.search(cx);
            }
        });
        Some(panel)
    }
}

fn date_range(first: &str, last: &str) -> Option<String> {
    let mut args = vec![];
    let mut start = None;
    for (filter, value) in [("since", first), ("until", last)] {
        if value.is_empty() {
            continue;
        }
        let day = value.parse::<jiff::civil::Date>().ok()?;
        if day.to_string() != value || start.is_some_and(|from| from > day) {
            return None;
        }
        args.push(format!("{filter}:{day}"));
        start = Some(day);
    }
    Some(args.join(" "))
}

impl Panel {
    pub(super) fn timeline(&self) -> Vec<(usize, usize)> {
        let mut entries = vec![];
        for (i, r) in self.repos.iter().enumerate().filter(|(_, r)| r.selected) {
            if let Some(Ok(found)) = &r.result {
                for (j, c) in found.commits.iter().take(LIMIT).enumerate() {
                    entries.push((std::cmp::Reverse(c.committed_at), i, j));
                }
            }
        }
        entries.sort_unstable();
        entries.into_iter().map(|(_, i, j)| (i, j)).collect()
    }

    #[cfg(not(feature = "production"))]
    pub(super) fn through(&self, value: &str, w: &mut Window, cx: &mut Context<Self>) {
        self.until
            .as_ref()
            .unwrap()
            .update(cx, |field, cx| field.set_value(value.to_owned(), w, cx));
    }

    fn clear(&mut self, cx: &mut Context<Self>) {
        self.workers.clear();
        self.query = None;
        self.note = None;
        for r in &mut self.repos {
            r.result = None;
        }
        cx.notify();
    }

    pub(super) fn select(&mut self, index: Option<usize>, enabled: bool, cx: &mut Context<Self>) {
        for (i, r) in self.repos.iter_mut().enumerate() {
            if index.is_none_or(|v| v == i) {
                r.selected = enabled;
            }
        }
        self.clear(cx);
    }

    pub(super) fn search(&mut self, cx: &mut Context<Self>) {
        self.clear(cx);
        let first = typed(&self.input, cx);
        let query = if let Some(until) = &self.until {
            let Some(range) = date_range(&first, &typed(until, cx)) else {
                self.note = Some(text::RANGE_ERROR.into());
                return;
            };
            range
        } else if first.is_empty() {
            return;
        } else {
            first
        };
        let mut groups: [Vec<_>; WORKERS] = std::array::from_fn(|_| vec![]);
        for (worker, (i, r)) in self
            .repos
            .iter()
            .enumerate()
            .filter(|(_, r)| r.selected)
            .enumerate()
        {
            groups[worker % WORKERS].push((i, r.path.clone()));
        }
        self.query = Some(query.clone());
        for group in groups.into_iter().filter(|g| !g.is_empty()) {
            let query = query.clone();
            self.workers.push(cx.spawn(async move |this, cx| {
                for (i, path) in group {
                    let q = query.clone();
                    let result = cx
                        .background_spawn(async move {
                            let guard = WorktreeGuard::capture(&path).ok_or(text::UNAVAILABLE)?;
                            let commits = gitok_core::workspace_commits(&path, &q, LIMIT + 1)
                                .map_err(|e| e.to_string())?;
                            if !guard.matches(&path) {
                                return Err(text::MOVED.to_owned());
                            }
                            Ok(Matches { guard, commits })
                        })
                        .await;
                    if this
                        .update(cx, |p, cx| {
                            p.repos[i].result = Some(result);
                            cx.notify();
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            }));
        }
    }

    pub(super) fn open(&mut self, i: usize, j: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(repo) = self.repos.get(i) else {
            return;
        };
        let Some(Ok(found)) = &repo.result else {
            return;
        };
        let Some(commit) = found.commits.get(j).cloned() else {
            return;
        };
        let Some(query) = self.query.clone() else {
            return;
        };
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let path = repo.path.clone();
        let app = owner.read(cx);
        if !Arc::ptr_eq(&self.session, &app.project.session)
            || !app.project.contains(&path)
            || WorktreeGuard::capture(&path).as_ref() != Some(&found.guard)
        {
            self.note = Some(text::MOVED.into());
            cx.notify();
            return;
        }
        let Some(id) = self.id.take() else { return };
        self.workers.clear();
        w.close_dialog_by_id(id, cx);
        owner.update(cx, |app, cx| {
            app.select(path.clone(), w, cx);
            if app.navigation.repo() == Some(&path) {
                app.show_page(Page::History, cx);
                if self.until.is_some() {
                    app.open_details(commit, None, cx);
                } else {
                    app.open_search_result(commit, query, cx);
                }
            }
        });
    }

    #[cfg(not(feature = "production"))]
    pub(super) fn sample(&self, q: &str, w: &mut Window, cx: &mut Context<Self>) {
        self.input
            .update(cx, |input, cx| input.set_value(q.to_owned(), w, cx));
    }
    #[cfg(not(feature = "production"))]
    pub(super) fn results(&self) -> Option<Vec<(PathBuf, Option<usize>)>> {
        self.repos
            .iter()
            .filter(|r| r.selected)
            .map(|r| {
                Some((
                    r.path.clone(),
                    r.result.as_ref()?.as_ref().ok().map(|m| m.commits.len()),
                ))
            })
            .collect()
    }
}

impl Render for Panel {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let height = w.viewport_size().height;
        let total = self.repos.iter().filter(|r| r.selected).count();
        let mut choices = v_flex()
            .id("repositories")
            .gap_1()
            .max_h(height * 0.18)
            .overflow_y_scroll();
        for (i, r) in self.repos.iter().enumerate() {
            let selected = r.selected;
            choices = choices.child(
                choice_with_id(("repo", i), r.path.display().to_string(), selected, cx)
                    .on_click(cx.listener(move |p, _, _, cx| p.select(Some(i), !selected, cx))),
            );
        }
        let mut body = v_flex()
            .gap_2()
            .text_sm()
            .child(if self.until.is_some() {
                text::PERIOD
            } else {
                text::HELP
            })
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        button("all", text::ALL, true, cx)
                            .on_click(cx.listener(|p, _, _, cx| p.select(None, true, cx))),
                    )
                    .child(
                        button("none", text::NONE, true, cx)
                            .on_click(cx.listener(|p, _, _, cx| p.select(None, false, cx))),
                    ),
            )
            .child(choices)
            .child(
                h_flex()
                    .gap_2()
                    .child(div().flex_1().child(Input::new(&self.input)))
                    .children(
                        self.until
                            .as_ref()
                            .map(|u| div().flex_1().child(Input::new(u))),
                    )
                    .child(
                        primary_button(
                            "search",
                            if self.until.is_some() {
                                text::APPLY
                            } else {
                                text::SEARCH
                            },
                            total > 0
                                && (self.until.is_some() || !typed(&self.input, cx).is_empty()),
                            cx,
                        )
                        .on_click(cx.listener(|p, _, _, cx| p.search(cx))),
                    ),
            )
            .children(self.note.clone());
        if self.query.is_none() {
            return body;
        }
        let checked = self.repos.iter().filter(|r| r.result.is_some()).count();
        body = body.child(text::progress(checked, total));
        let mut list = v_flex()
            .id("matches")
            .gap_2()
            .max_h(height * 0.38)
            .overflow_y_scroll();
        if self.until.is_some() {
            for r in &self.repos {
                if let Some(Err(error)) = &r.result {
                    list = list.child(format!("{} · {}", r.path.display(), error));
                }
            }
            let timeline = self.timeline();
            if timeline.is_empty() && checked == total {
                list = list.child(text::EMPTY);
            }
            for (i, j) in timeline {
                let repo = &self.repos[i];
                let Some(Ok(found)) = &repo.result else {
                    continue;
                };
                let commit = &found.commits[j];
                list = list.child(
                    h_flex()
                        .gap_2()
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .font_weight(gpui_kit::FontWeight::BOLD)
                                        .truncate()
                                        .child(repo.path.display().to_string()),
                                )
                                .child(div().truncate().child(text::summary(commit))),
                        )
                        .child(
                            button(("entry", i * LIMIT + j), text::OPEN, true, cx)
                                .on_click(cx.listener(move |p, _, w, cx| p.open(i, j, w, cx))),
                        ),
                );
            }
            return body.child(list);
        }
        for (i, r) in self.repos.iter().enumerate().filter(|(_, r)| r.selected) {
            list = list.child(
                div()
                    .font_weight(gpui_kit::FontWeight::BOLD)
                    .child(r.path.display().to_string()),
            );
            match &r.result {
                None => list = list.child(controls::LOADING),
                Some(Err(e)) => list = list.child(e.clone()),
                Some(Ok(found)) => {
                    if found.commits.is_empty() {
                        list = list.child(text::EMPTY);
                    }
                    for (j, c) in found.commits.iter().take(LIMIT).enumerate() {
                        list = list.child(
                            h_flex()
                                .gap_2()
                                .child(div().flex_1().min_w_0().truncate().child(text::summary(c)))
                                .child(
                                    button(("open", i * LIMIT + j), text::OPEN, true, cx).on_click(
                                        cx.listener(move |p, _, w, cx| p.open(i, j, w, cx)),
                                    ),
                                ),
                        );
                    }
                    if found.commits.len() > LIMIT {
                        list = list.child(text::more(LIMIT));
                    }
                }
            }
        }
        body.child(list)
    }
}

#[cfg(test)]
mod tests {
    use super::{date_range, unique_repos};
    #[test]
    fn the_same_repository_in_multiple_groups_only_appears_once() {
        let paths = ["one/lib", "two/lib", "one/lib"].map(std::path::PathBuf::from);
        let repos = unique_repos(paths.iter());
        assert_eq!(repos.len(), 2);
        assert_eq!(repos[0].path, paths[0]);
        assert_eq!(repos[1].path, paths[1]);
    }
    #[test]
    fn timeline_dates_are_optional_ordered_and_cannot_inject_other_filters() {
        assert_eq!(date_range("", "").as_deref(), Some(""));
        assert_eq!(
            date_range("", "2024-02-29").as_deref(),
            Some("until:2024-02-29")
        );
        for (a, b) in [
            ("2024-02-29", "2024-02-28"),
            ("2025-02-29", ""),
            ("", "2024-02-29 branch:main"),
        ] {
            assert!(date_range(a, b).is_none());
        }
    }
}
