//! Tab History: daftar commit, dan isi satu commit.

mod graph;
mod signature;
pub(super) use signature::Signatures;

use crate::i18n::review as review_text;
use crate::i18n::{controls, history as history_text};
pub(super) use graph::Graph;
use std::{collections::HashMap, sync::Arc};

use super::context_menu::Target as MenuTarget;
use gitok_core::{Change, Commit, CommitDetails, GitError, GraphFilter, Log, Ref, RefKind, Stash};
use gpui_kit::component::menu::ContextMenuExt as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, ClipboardItem, Context, Div, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, StatefulInteractiveElement as _,
    Styled as _, Task, WeakEntity, Window,
    assets::IconName,
    component::{ActiveTheme as _, Icon, h_flex, v_flex},
    div,
    prelude::FluentBuilder as _,
    px,
};

use super::{
    Gitok,
    changes::{change_line, describe},
    dialog::Question,
    diff::Source,
    listing::Listing,
    queue::Action,
    stashes,
};
use crate::{
    components::{self, ROW, blank, button, hint, icon_button, link, row_hint},
    platform::shortcuts,
    theme,
};

/// Nama branch dan tag yang muat di satu baris; sisanya ada di tooltip.
const REFS: usize = 2;
/// Yang ditampilkan di tooltip dan di isi commit. Satu commit bisa ditunjuk
/// oleh puluhan branch.
const MORE_REFS: usize = 12;

/// Satu baris daftar. Tanggal ikut menjadi baris supaya seluruh daftar bisa
/// divirtualisasi.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum HistoryRow {
    Day(String),
    Commit(Commit),
    More,
}

pub(super) struct OpenedCommit {
    pub(super) comparison: Option<super::compare::Range>,
    pub(super) commit: Commit,
    /// Commit ini adalah isi sebuah stash.
    pub(super) stash: Option<Stash>,
    /// `None` sampai selesai dibaca.
    pub(super) details: Option<Result<CommitDetails, GitError>>,
    pending: super::skeleton::Pending,
    _load: Task<()>,
}

pub(super) fn rows(log: Log) -> Vec<HistoryRow> {
    let mut rows = Vec::with_capacity(log.commits.len() + 1);
    let mut day = String::new();
    for commit in log.commits {
        if commit.day != day {
            day.clone_from(&commit.day);
            rows.push(HistoryRow::Day(day.clone()));
        }
        rows.push(HistoryRow::Commit(commit));
    }
    if log.has_more {
        rows.push(HistoryRow::More);
    }
    rows
}

/// Berapa jauh commit yang terlihat bergeser di `after`. `top` adalah baris
/// teratas yang terlihat di `before`.
pub(super) fn moved_by(before: &[HistoryRow], top: usize, after: &[HistoryRow]) -> Option<isize> {
    let commits = |rows| {
        let rows = <[HistoryRow]>::iter(rows).enumerate();
        rows.filter_map(|(ix, row)| match row {
            HistoryRow::Commit(commit) => Some((commit.oid.as_str(), ix)),
            _ => None,
        })
    };
    let after = commits(after).collect::<HashMap<_, _>>();
    let mut seen = commits(before).filter(|(_, ix)| *ix >= top);
    seen.find_map(|(oid, ix)| Some(*after.get(oid)? as isize - ix as isize))
}

impl Gitok {
    pub(super) fn open_stash(&mut self, stash: Stash, cx: &mut Context<Self>) {
        self.open_details(stash.commit.clone(), Some(stash), cx);
    }

    pub(super) fn open_details(
        &mut self,
        commit: Commit,
        stash: Option<Stash>,
        cx: &mut Context<Self>,
    ) {
        self.load_details(commit, stash, None, None, cx);
    }

    pub(super) fn open_comparison(&mut self, range: super::compare::Range, cx: &mut Context<Self>) {
        self.load_details(range.pair.after().clone(), None, Some(range), None, cx);
    }

    pub(super) fn open_search_result(
        &mut self,
        commit: Commit,
        query: String,
        cx: &mut Context<Self>,
    ) {
        self.load_details(commit, None, None, Some(query), cx)
    }

    fn load_details(
        &mut self,
        commit: Commit,
        stash: Option<Stash>,
        comparison: Option<super::compare::Range>,
        query: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let pair = comparison.clone();
        let Some(repo) = self.navigation.repo().cloned() else {
            return;
        };
        let (target, source) = (commit.clone(), stash.clone());
        let expected = (repo.clone(), commit.oid.clone());
        let load = cx.spawn(async move |this, cx| {
            let (details, matched) = cx
                .background_spawn(async move {
                    if let Some(range) = pair {
                        return (range.details(&repo), None);
                    }
                    let details = match source {
                        Some(stash) => gitok_core::stash_details(&repo, &stash),
                        None => gitok_core::details(&repo, &target),
                    };
                    let matched = match (query, details.as_ref()) {
                        (Some(q), Ok(data)) => {
                            gitok_core::matching_change(&repo, &q, &target, data).transpose()
                        }
                        _ => None,
                    };
                    (details, matched)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.navigation.repo() != Some(&expected.0) {
                    return;
                }
                if let Some(opened) = this.navigation.commit_mut()
                    && opened.commit.oid == expected.1
                {
                    opened.pending.finish();
                    opened.details = Some(details);
                    let source = Source::Commit(opened.commit.clone());
                    match matched {
                        Some(Ok(change)) => this.open_file(source, change, cx),
                        Some(Err(error)) => this.notice = Some(error.to_string().into()),
                        None => {}
                    }
                    cx.notify();
                }
            });
        });
        self.navigation.open_commit(OpenedCommit {
            commit,
            stash,
            comparison,
            details: None,
            pending: super::skeleton::Pending::start(cx),
            _load: load,
        });
        cx.notify();
    }

    fn show_more_history(&mut self, cx: &mut Context<Self>) {
        self.navigation.show_more_commits();
        self.load_listing(cx);
    }

    pub(super) fn filter_graph(&mut self, filter: Option<GraphFilter>, cx: &mut Context<Self>) {
        if self.navigation.page() != super::Page::History {
            return;
        }
        self.navigation.filter_graph(filter);
        self.load_listing(cx);
        cx.notify();
    }

    fn active_filter(&self, cx: &Context<Self>) -> Option<Div> {
        let filter = self.navigation.tab().filter.as_ref()?;
        let mut title = filter_title(filter);
        if matches!(filter, GraphFilter::Incoming | GraphFilter::Outgoing) {
            let repo = self.selected_repo()?;
            let branch = &repo.status()?.branch;
            let remote = if matches!(filter, GraphFilter::Incoming) {
                branch.upstream.clone()
            } else {
                branch.push_config.label()
            };
            if let Some(remote) = remote {
                let disk = match &self.navigation.tab().listing {
                    Some(Ok(Listing::History { fetched, .. })) => *fetched,
                    _ => None,
                };
                let fetched = self.project.fetching.last_fetch(&repo.path, &remote, disk);
                title = history_text::tracking(&title, &branch.label(), &remote, &fetched);
            }
        }
        Some(
            h_flex()
                .px_3()
                .flex_none()
                .gap_2()
                .child(div().flex_1().child(title))
                .when(
                    matches!(filter, GraphFilter::Outgoing)
                        && self.navigation.repo().is_some_and(|path| {
                            self.settings
                                .tool(path, gitok_core::git_tools::ACTIONLINT)
                                .is_some()
                        }),
                    |row| {
                        row.child(
                            button("workflow-check", crate::i18n::workflows::RUN, true, cx)
                                .on_click(cx.listener(|app, _, w, cx| {
                                    app.workflows(w, cx);
                                })),
                        )
                    },
                )
                .child(
                    button("clear-graph", controls::SHOW_ALL, true, cx)
                        .on_click(cx.listener(|app, _, _, cx| app.filter_graph(None, cx))),
                ),
        )
    }

    pub(super) fn render_history(&self, compact: bool, cx: &mut Context<Self>) -> AnyElement {
        let tab = self.navigation.tab();
        if let Some(opened) = &tab.commit {
            return self.render_commit(opened, cx);
        }
        if let Some(timeline) = &tab.timeline {
            return self.render_timeline(timeline, cx);
        }
        let (rows, graph) = match &tab.listing {
            Some(Ok(Listing::History { rows, graph, .. })) => (rows.clone(), graph.clone()),
            Some(Err(error)) => {
                return v_flex()
                    .size_full()
                    .children(self.active_filter(cx))
                    .child(blank(error.to_string(), cx))
                    .into_any_element();
            }
            _ => return div().into_any_element(),
        };
        if rows.is_empty() && tab.filter.is_some() {
            return v_flex()
                .size_full()
                .children(self.active_filter(cx))
                .child(blank(
                    match tab.filter.as_ref() {
                        Some(GraphFilter::Incoming) => review_text::NO_INCOMING,
                        Some(GraphFilter::Outgoing) => review_text::NO_OUTGOING,
                        _ => review_text::NO_COMMITS_MATCH,
                    },
                    cx,
                ))
                .into_any_element();
        }
        if rows.is_empty() {
            return blank(controls::EMPTY_HISTORY, cx).into_any_element();
        }
        let width = graph.width();
        let start = tab.first_lane.min(width.saturating_sub(graph::VISIBLE));
        let end = width.min(start + graph::VISIBLE);
        let owner = cx.entity().downgrade();
        let list = components::list(
            "history",
            rows.len(),
            &tab.listing_place.scroll,
            move |ix, cx| render_row(ix, &rows[ix], &graph, start, compact, &owner, cx),
        );
        let branches = h_flex().flex_none().gap(px(2.)).children(
            [
                (review_text::CURRENT_BRANCH, false),
                (review_text::ALL_BRANCHES, true),
            ]
            .map(|(label, all)| {
                components::choice(label, tab.filter.is_none() && tab.all_branches == all, cx)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.navigation.set_history_scope(all) {
                            this.load_listing(cx);
                            cx.notify();
                        }
                    }))
            }),
        );
        let history_file = button("history-file", controls::FILE_HISTORY_MENU, true, cx)
            .on_click(cx.listener(|this, _, window, cx| this.pick_history_file(window, cx)));
        #[cfg(not(feature = "production"))]
        let history_file = super::flows::measure(history_file, super::flows::HISTORY_FILE);
        let scope =
            h_flex()
                .flex_none()
                .flex_wrap()
                .px_3()
                .gap_2()
                .child(branches)
                .child(
                    h_flex()
                        .flex_none()
                        .gap_1()
                        .child(
                            button("compare-revisions", controls::COMPARE, true, cx).on_click(
                                cx.listener(|app, _, window, cx| app.compare_revisions(window, cx)),
                            ),
                        )
                        .child(history_file)
                        .child(button("activity", controls::ACTIVITY, true, cx).on_click(
                            cx.listener(|app, _, window, cx| {
                                app.show_activity(window, cx);
                            }),
                        )),
                )
                .when(width > graph::VISIBLE, |scope| {
                    let shift = |id, label, first, enabled| {
                        button(id, label, enabled, cx).when(enabled, |control| {
                            control.on_click(cx.listener(move |this, _, _, cx| {
                                this.navigation.show_lanes_from(first);
                                cx.notify();
                            }))
                        })
                    };
                    scope
                        .child(
                            shift(
                                "lanes-left",
                                "←",
                                start.saturating_sub(graph::VISIBLE),
                                start > 0,
                            )
                            .aria_label(controls::SHOW_PREVIOUS_GRAPH_LANES),
                        )
                        .child(div().text_size(theme::SMALL).child(history_text::lanes(
                            start + 1,
                            end,
                            width,
                        )))
                        .child(
                            shift(
                                "lanes-right",
                                "→",
                                end.min(width - graph::VISIBLE),
                                end < width,
                            )
                            .aria_label(controls::SHOW_NEXT_GRAPH_LANES),
                        )
                });
        v_flex()
            .size_full()
            .child(scope)
            .children(self.active_filter(cx))
            .child(div().flex_1().min_h_0().child(list))
            .into_any_element()
    }

    fn checkout_action(&self, oid: &str) -> Option<Action> {
        Some(Action::CheckoutCommit {
            from: self.selected_repo()?.status()?.branch.clone(),
            oid: oid.to_owned(),
        })
    }

    pub(super) fn confirm_checkout(&self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(opened) = &self.navigation.tab().commit else {
            return;
        };
        let commit = &opened.commit;
        let Some(repo) = self.navigation.repo() else {
            return;
        };
        let Some(action) = self.checkout_action(&commit.oid) else {
            return;
        };
        if opened.stash.is_some() || self.is_covered() || self.refusal_of(repo, &action).is_some() {
            return;
        }
        let question = Question {
            title: history_text::checkout(commit.short_oid()),
            description: review_text::CHECKOUT_DESCRIPTION.into(),
            button: review_text::CHECK_OUT_COMMIT,
        };
        self.confirm(question, repo.clone(), action, window, cx);
    }

    fn commit_buttons(&self, commit: &Commit, cx: &Context<Self>) -> Option<Div> {
        let repo = self.navigation.repo()?.clone();
        let oid = commit.oid.clone();
        let browse_repo = repo.clone();
        let browse_oid = oid.clone();
        let tag_oid = oid.clone();
        let zip_oid = oid.clone();
        let bad = oid.clone();
        let blocked = self.refusal_of(&repo, &self.checkout_action(&oid)?);
        let checkout = button("checkout", controls::CHECK_OUT, blocked.is_none(), cx).when(
            blocked.is_none(),
            |item| {
                item.on_click(cx.listener(move |this, _, window, cx| {
                    if this.reviewing(&repo, &oid) {
                        this.confirm_checkout(window, cx);
                    }
                }))
            },
        );
        Some(
            h_flex()
                .flex_none()
                .max_w_1_2()
                .flex_wrap()
                .justify_end()
                .gap_1()
                .child(
                    button("browse-commit", controls::BROWSE_FILES, true, cx).on_click(
                        cx.listener(move |_, _, window, cx| {
                            super::browse::open(
                                browse_repo.clone(),
                                browse_oid.clone(),
                                window,
                                cx,
                            );
                        }),
                    ),
                )
                .child(hint(
                    checkout,
                    blocked.unwrap_or(review_text::DETACHED_CHECKOUT),
                ))
                .child(
                    button("bisect", crate::i18n::bisect::TITLE, true, cx).on_click(cx.listener(
                        move |app, _, w, cx| {
                            app.bisect(&bad, w, cx);
                        },
                    )),
                )
                .child(
                    button("archive", crate::i18n::archive::TITLE, true, cx).on_click(cx.listener(
                        move |app, _, w, cx| {
                            app.archive(&zip_oid, w, cx);
                        },
                    )),
                )
                .child(
                    button("tag", crate::i18n::release::TITLE, true, cx).on_click(cx.listener(
                        move |app, _, w, cx| {
                            app.release(&tag_oid, w, cx);
                        },
                    )),
                )
                .child(
                    button("history-operation", controls::EDIT_HISTORY, true, cx).on_click(
                        cx.listener(|this, _, window, cx| {
                            this.preview_history(gitok_core::Operation::CherryPick, window, cx);
                        }),
                    ),
                )
                .child(
                    button("recover", controls::RECOVER, true, cx).on_click(cx.listener(
                        |app, _, window, cx| {
                            app.recovery_dialog(window, cx);
                        },
                    )),
                )
                .children(self.revision_buttons(&commit.oid, cx)),
        )
    }

    /// Isi satu commit: pesannya, lalu file yang berubah.
    pub(super) fn render_commit(
        &self,
        opened: &OpenedCommit,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let commit = &opened.commit;
        let content = match &opened.details {
            None => opened.pending.render(super::skeleton::Shape::List, cx),
            Some(Err(error)) => blank(error.to_string(), cx).into_any_element(),
            Some(Ok(details)) if details.changes.is_empty() => blank(
                if opened.comparison.is_some() {
                    review_text::NO_DIFF_MATCH
                } else {
                    review_text::NO_CHANGED_FILES
                },
                cx,
            )
            .into_any_element(),
            Some(Ok(details)) => {
                let list = self.render_commit_files(opened, &details.changes, cx);
                self.render_files(list, cx)
            }
        };
        let body = match &opened.details {
            Some(Ok(details)) if !details.body.is_empty() => Some(details.body.clone()),
            _ => None,
        };
        let dim = cx.theme().muted_foreground;
        let date = history_text::date(&commit.day, &commit.time);
        let (title, facts) = match (&opened.comparison, &opened.stash) {
            (Some(comparison), _) => {
                let range = &comparison.pair;
                (
                    history_text::comparison(range.before().short_oid(), range.after().short_oid()),
                    vec![
                        range.before().subject.clone(),
                        range.after().subject.clone(),
                    ],
                )
            }
            (_, Some(stash)) => (stashes::title(stash), vec![stashes::origin(stash), date]),
            (_, None) => {
                let mut facts = vec![commit.author.clone(), date];
                if commit.is_merge() {
                    facts.push(history_text::MERGE_BASE_HINT.into());
                }
                (commit.subject.clone(), facts)
            }
        };
        let buttons =
            match &opened.stash {
                _ if opened.comparison.is_some() => Some(h_flex().child(
                    button("edit-filter", controls::REVISIONS_AND_FILTERS, true, cx).on_click(
                        cx.listener(|app, _, window, cx| app.compare_revisions(window, cx)),
                    ),
                )),
                Some(stash) => Some(self.render_stash_buttons(stash, cx)),
                None => self.commit_buttons(commit, cx),
            };
        let oid = commit.oid.clone();
        let copy = link("copy", commit.short_oid().to_owned(), cx)
            .aria_label(controls::COPY_FULL_COMMIT_HASH)
            .text_size(theme::IDENTIFIER)
            .font_family(cx.theme().mono_font_family.clone())
            .on_click(move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(oid.clone()));
            });
        v_flex()
            .size_full()
            .child(
                h_flex()
                    .flex_none()
                    .items_start()
                    .pl(px(16.))
                    .pr_6()
                    .pb_2()
                    .gap_2()
                    .child(
                        icon_button(
                            "back",
                            IconName::ArrowLeft,
                            shortcuts::with_key(
                                review_text::BACK_TO_THE_LIST,
                                &shortcuts::Back,
                                cx,
                            ),
                            cx,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.close_commit(cx))),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(2.))
                            .child(
                                h_flex()
                                    .flex_wrap()
                                    .gap_x_2()
                                    .gap_y_1()
                                    .child(
                                        div()
                                            .min_w_0()
                                            .text_sm()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(title),
                                    )
                                    .children(chips(commit, MORE_REFS, cx)),
                            )
                            .child(
                                h_flex()
                                    .gap_1()
                                    .text_size(theme::SMALL)
                                    .text_color(dim)
                                    .child(
                                        div()
                                            .min_w_0()
                                            .truncate()
                                            .child(history_text::commit_facts(&facts)),
                                    )
                                    .child("·")
                                    .child(hint(copy, review_text::COPY_THE_FULL_HASH)),
                            )
                            .when(
                                opened.stash.is_none() && opened.comparison.is_none(),
                                |view| {
                                    let oid = commit.oid.clone();
                                    view.child(
                                        h_flex()
                                            .gap_2()
                                            .flex_wrap()
                                            .child(
                                                link("verify", crate::i18n::signature::VERIFY, cx)
                                                    .on_click(cx.listener(move |app, _, _, cx| {
                                                        app.verify_signature(&oid, cx)
                                                    })),
                                            )
                                            .children(self.signature_label(&commit.oid, true)),
                                    )
                                },
                            )
                            .children(body.map(|body| {
                                div()
                                    .id("body")
                                    .pt_1()
                                    .max_h(px(110.))
                                    .overflow_y_scroll()
                                    .text_size(theme::MEDIUM)
                                    .child(body)
                            })),
                    )
                    .children(buttons),
            )
            .child(div().flex_1().min_h_0().child(content))
            .into_any_element()
    }

    fn render_commit_files(
        &self,
        opened: &OpenedCommit,
        changes: &[Change],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let changes = Arc::new(changes.to_vec());
        let source = opened.source();
        let tab = self.navigation.tab();
        let active = tab.file.as_ref().map(|opened| opened.change.path.clone());
        let owner = cx.entity().downgrade();
        let count = changes.len();
        let place = tab.commit_place.clone();
        components::list(
            "commit-files",
            count,
            &tab.commit_place.scroll,
            move |ix, cx| {
                let change = &changes[ix];
                let (owner, source, target) = (owner.clone(), source.clone(), change.clone());
                let menu = MenuTarget::File(source.clone(), target.clone()).menu(&owner);
                let is_open = active.as_ref() == Some(&change.path);
                change_line(ix, change, is_open, None, describe(change), cx)
                    .children(
                        owner
                            .read_with(cx, |app, _| app.review_label(&source, change))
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
                    .on_click(move |_, _, cx| {
                        let _ = owner.update(cx, |this, cx| {
                            this.toggle_file(source.clone(), target.clone(), cx);
                        });
                    })
                    .context_menu(menu)
                    .into_any_element()
            },
        )
    }
}

pub(super) fn filter_title(filter: &GraphFilter) -> String {
    let (action, item) = match filter {
        GraphFilter::Solo(item) => (review_text::SOLO, item),
        GraphFilter::Hide(item) => (review_text::HIDE, item),
        GraphFilter::Incoming => return review_text::INCOMING_FROM_PULL_SOURCE.into(),
        GraphFilter::Outgoing => return review_text::OUTGOING_TO_PUSH_DESTINATION.into(),
    };
    let kind = match item.kind {
        RefKind::Remote => history_text::REMOTE,
        RefKind::Tag => history_text::TAG,
        RefKind::Head if item.name == "HEAD" => history_text::DETACHED,
        _ => history_text::BRANCH,
    };
    history_text::filter(action, kind, &item.name)
}

fn render_row(
    ix: usize,
    row: &HistoryRow,
    graph: &Graph,
    start: usize,
    compact: bool,
    owner: &WeakEntity<Gitok>,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let dim = theme.muted_foreground;
    let commit = match row {
        HistoryRow::Commit(commit) => commit,
        HistoryRow::Day(day) => {
            return h_flex()
                .h(px(ROW))
                .pl(px(12.))
                .gap_3()
                .child(graph.draw(ix, start, cx))
                .child(
                    div()
                        .text_size(theme::SMALL)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(dim)
                        .child(day.clone()),
                )
                .into_any_element();
        }
        HistoryRow::More => {
            let owner = owner.clone();
            return h_flex()
                .w_full()
                .h(px(ROW))
                .pl(px(12.))
                .gap_3()
                .child(graph.draw(ix, start, cx))
                .child(
                    link("more", controls::SHOW_OLDER_COMMITS, cx).on_click(move |_, _, cx| {
                        let _ = owner.update(cx, |this, cx| this.show_more_history(cx));
                    }),
                )
                .into_any_element();
        }
    };
    let (owner, target) = (owner.clone(), commit.clone());
    let menu = MenuTarget::Commit(commit.clone()).menu(&owner);
    let signature = owner
        .read_with(cx, |app, _| app.signature_label(&commit.oid, false))
        .ok()
        .flatten();
    let label = history_text::commit_label(&commit.subject, &commit.author, &commit.time);
    components::open_row(ix, false, label, cx)
        .child(row_hint(summary(commit)))
        .child(graph.draw(ix, start, cx))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .when(commit.is_merge(), |this| this.text_color(dim))
                .child(commit.subject.clone()),
        )
        .children(signature.map(|s| div().text_size(theme::SMALL).child(s)))
        .when(!commit.refs.is_empty(), |this| {
            this.child(h_flex().flex_none().gap_1().children(chips(
                commit,
                if compact { 1 } else { REFS },
                cx,
            )))
        })
        .child(
            div()
                .flex_none()
                .w(px(if compact { 72. } else { 96. }))
                .truncate()
                .text_size(theme::SMALL)
                .text_color(dim)
                .child(commit.author.clone()),
        )
        .child(
            div()
                .flex_none()
                .min_w(px(34.))
                .text_right()
                .text_size(theme::SMALL)
                .text_color(dim)
                .child(commit.time.clone()),
        )
        .on_click(move |_, _, cx| {
            let _ = owner.update(cx, |this, cx| this.open_details(target.clone(), None, cx));
        })
        .context_menu(menu)
        .into_any_element()
}

/// Yang tidak muat di barisnya: hash, pembuat, dan nama-nama yang menunjuknya.
fn summary(commit: &Commit) -> String {
    let names = commit.refs.iter().take(MORE_REFS);
    let hidden = commit.refs.len().saturating_sub(MORE_REFS);
    let parents = commit
        .parents
        .iter()
        .map(|oid| oid.get(..7).unwrap_or(oid))
        .collect::<Vec<_>>();
    history_text::commit_summary(
        commit.short_oid(),
        &parents,
        &commit.author,
        names.map(|item| item.name.as_str()),
        hidden,
    )
}

/// Paling banyak `limit` nama, lalu jumlah sisanya.
fn chips(commit: &Commit, limit: usize, cx: &App) -> Vec<Div> {
    let hidden = commit.refs.len().saturating_sub(limit);
    let shown = commit.refs.iter().take(limit).map(|item| chip(item, cx));
    let rest = (hidden > 0).then(|| {
        div()
            .flex_none()
            .text_size(theme::TINY)
            .text_color(cx.theme().muted_foreground)
            .child(history_text::hidden(hidden))
    });
    shown.chain(rest).collect()
}

/// Nama branch atau tag di sebelah commit yang ditunjuknya.
fn chip(item: &Ref, cx: &App) -> Div {
    let theme = cx.theme();
    let (icon, color) = match item.kind {
        RefKind::Head => (IconName::GitBranch, theme.info),
        RefKind::Branch => (IconName::GitBranch, theme.muted_foreground),
        RefKind::Remote => (IconName::Cloud, theme.muted_foreground),
        RefKind::Tag => (IconName::Tag, theme.warning),
    };
    h_flex()
        .flex_none()
        .max_w(px(130.))
        .px(px(5.))
        .gap(px(3.))
        .rounded_sm()
        .bg(theme.secondary)
        .text_size(theme::TINY)
        .line_height(px(15.))
        .font_weight(FontWeight::NORMAL)
        .text_color(color)
        .child(Icon::new(icon).size(px(10.)).flex_none())
        .child(div().min_w_0().truncate().child(item.name.clone()))
}

impl OpenedCommit {
    pub(super) fn source(&self) -> Source {
        match &self.comparison {
            Some(range) => Source::Compare(range.pair.clone()),
            None => Source::Commit(self.commit.clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commit(oid: &str, day: &str) -> Commit {
        Commit {
            oid: oid.into(),
            parents: Vec::new(),
            author: "Test".into(),
            day: day.into(),
            committed_at: 0,
            time: "10:00".into(),
            refs: Vec::new(),
            subject: String::new(),
        }
    }

    #[test]
    fn merge_summary_keeps_the_first_parent_first() {
        let mut merge = commit("abcdef1234", "2 Jan");
        merge.parents = vec!["fffffff99".into(), "111111122".into()];
        assert_eq!(summary(&merge), "abcdef1 ← fffffff, 1111111  ·  Test");
    }

    #[test]
    fn a_commit_with_many_branches_stays_readable() {
        let branches = |count: usize| {
            let names = (0..count).map(|ix| Ref {
                name: format!("b{ix}"),
                kind: RefKind::Branch,
            });
            let mut commit = commit("a1b2c3d4e5", "2 Jan");
            commit.refs = names.collect();
            summary(&commit)
        };
        assert_eq!(branches(1), "a1b2c3d  ·  Test  ·  b0");
        assert!(branches(MORE_REFS).ends_with("b11"));
        assert!(branches(46).ends_with("b11  ·  +34"));
    }

    #[test]
    fn new_commits_push_the_visible_ones_down() {
        let list = |commits: &[(&str, &str)]| {
            let commits = commits.iter().map(|(oid, day)| commit(oid, day));
            rows(Log {
                commits: commits.collect(),
                has_more: false,
            })
        };
        let before = list(&[("c", "2 Jan"), ("b", "2 Jan"), ("a", "1 Jan")]);
        let same_day = list(&[
            ("d", "2 Jan"),
            ("c", "2 Jan"),
            ("b", "2 Jan"),
            ("a", "1 Jan"),
        ]);
        assert_eq!(moved_by(&before, 2, &same_day), Some(1));
        // Judul harinya juga menambah satu baris.
        let next_day = list(&[
            ("d", "3 Jan"),
            ("c", "2 Jan"),
            ("b", "2 Jan"),
            ("a", "1 Jan"),
        ]);
        assert_eq!(moved_by(&before, 2, &next_day), Some(2));
        assert_eq!(moved_by(&next_day, 4, &before), Some(-2));
        // Yang teratas sudah diganti, misalnya oleh amend.
        let amended = list(&[("e", "2 Jan"), ("a", "1 Jan")]);
        assert_eq!(moved_by(&before, 1, &amended), Some(-1));
        assert_eq!(moved_by(&before, 0, &list(&[("x", "1 Jan")])), None);
    }

    #[test]
    fn commits_are_grouped_by_day() {
        let (a, b, c) = (
            commit("a", "2 Jan"),
            commit("b", "2 Jan"),
            commit("c", "1 Jan"),
        );
        let log = Log {
            commits: vec![a.clone(), b.clone(), c.clone()],
            has_more: true,
        };
        assert_eq!(
            rows(log),
            [
                HistoryRow::Day("2 Jan".into()),
                HistoryRow::Commit(a),
                HistoryRow::Commit(b),
                HistoryRow::Day("1 Jan".into()),
                HistoryRow::Commit(c),
                HistoryRow::More,
            ]
        );
        assert!(rows(Log::default()).is_empty());
    }
}
