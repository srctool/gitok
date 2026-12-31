//! Hosting stays read-only. An explicit action can create a local branch.
#[cfg(not(feature = "production"))]
pub(super) mod fixture;
mod issue_branch;
mod pull_worktree;
mod stack;
use super::{Gitok, listing::Listing};
use crate::i18n::operations as operations_text;
use crate::i18n::{controls, hosting as messages};
use crate::{
    components::{button, choice},
    theme,
};
use gitok_core::{
    Cancel, RemoteEntry,
    hosting::{
        ChangeDiff, ChangeRequest, Discussion, Error, GitHubProvider, GitLabProvider,
        HostingProvider, Issue, Page, QueueEntry, Repository,
    },
};
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, StatefulInteractiveElement as _, Styled as _, Task, Window,
    component::{
        ActiveTheme as _, WindowExt as _, h_flex,
        input::{Input, InputEvent, InputState},
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use std::{path::Path, sync::Arc};

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Issues,
    Changes,
    Queue,
}
#[derive(Clone, Copy, PartialEq)]
enum Filter {
    All,
    Mine,
    Awaiting,
    Requested,
    Changes,
    Pending,
}

enum Item {
    Issue(Issue),
    Change(ChangeRequest),
    Queue(QueueEntry),
}
impl Item {
    fn number(&self) -> u64 {
        match self {
            Self::Issue(i) => i.number,
            Self::Change(p) => p.number,
            Self::Queue(q) => q.number,
        }
    }
    fn title(&self) -> &str {
        match self {
            Self::Issue(i) => &i.title,
            Self::Change(p) => &p.title,
            Self::Queue(q) => &q.title,
        }
    }
    fn matches(&self, filter: Filter, login: &str, query: &str) -> bool {
        if !query.is_empty()
            && !self.title().to_lowercase().contains(query)
            && !self
                .number()
                .to_string()
                .contains(query.trim_start_matches(['#', '!']))
        {
            return false;
        }
        let mine = |s: &String| s.eq_ignore_ascii_case(login);
        match (self, filter) {
            (_, Filter::All) => true,
            (Self::Issue(i), Filter::Mine) => i.assignees.iter().any(mine),
            (Self::Change(p), Filter::Awaiting) => {
                p.review.as_deref() == Some("REVIEW_REQUIRED") || !p.requested.is_empty()
            }
            (Self::Change(p), Filter::Requested) => p.requested.iter().any(mine),
            (Self::Change(p), Filter::Changes) => p.review.as_deref() == Some("CHANGES_REQUESTED"),
            (Self::Change(p), Filter::Pending) => {
                matches!(
                    p.checks.as_deref(),
                    Some(
                        "PENDING"
                            | "EXPECTED"
                            | "CREATED"
                            | "RUNNING"
                            | "PREPARING"
                            | "WAITING_FOR_RESOURCE"
                            | "SCHEDULED"
                    )
                )
            }
            _ => false,
        }
    }
    fn facts(&self) -> String {
        match self {
            Self::Issue(i) => messages::issue(&i.labels, &i.assignees, &i.updated),
            Self::Change(p) => messages::pull_request(
                &p.author,
                &p.source,
                &p.target,
                p.draft,
                p.review.as_deref(),
                p.checks.as_deref(),
            ),
            Self::Queue(q) => messages::queue(&q.branch, q.position, &q.state),
        }
    }
}
fn map<T>(page: Page<T>, f: fn(T) -> Item) -> Page<Item> {
    Page {
        items: page.items.into_iter().map(f).collect(),
        next: page.next,
        account: page.account,
    }
}

enum Data {
    List(Page<Item>),
    Thread(Discussion),
    Diff(ChangeDiff),
}
enum Request {
    List(Tab, bool, String),
    Thread(u64, Tab),
    Diff(u64),
}

pub(super) enum Start {
    Issues,
    Changes,
    Pull(Box<ChangeRequest>, String),
}

pub(super) struct Panel {
    stack: Option<Result<Arc<gitok_core::BranchStack>, String>>,
    pull: Option<Result<Arc<gitok_core::PullWorktree>, String>>,
    plan: Option<issue_branch::Plan>,
    repository: Repository,
    provider: Arc<dyn HostingProvider>,
    cancel: Cancel,
    task: Option<Task<()>>,
    tab: Tab,
    closed: bool,
    filter: Filter,
    search: Entity<InputState>,
    branch: Entity<InputState>,
    rows: Vec<Item>,
    next: Option<String>,
    account: Option<String>,
    updated: String,
    detail: Option<(u64, String, bool)>,
    thread: Option<Discussion>,
    diff: Option<String>,
    error: Option<Error>,
    owner: gpui_kit::WeakEntity<Gitok>,
    remote: RemoteEntry,
    generation: usize,
    list_epoch: usize,
    stale: bool,
}
impl Drop for Panel {
    fn drop(&mut self) {
        self.cancel.request();
    }
}

fn provider_for(
    remote: &RemoteEntry,
    cancel: Cancel,
    program: Option<&Path>,
) -> Option<Arc<dyn HostingProvider>> {
    if let Some(provider) = GitHubProvider::new(remote, cancel.clone()) {
        Some(Arc::new(provider.with_program(program)))
    } else {
        Some(Arc::new(
            GitLabProvider::new(remote, cancel)?.with_program(program),
        ))
    }
}

impl Gitok {
    pub(super) fn open_hosting(&self, changes: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.open_hosting_at(
            if changes {
                Start::Changes
            } else {
                Start::Issues
            },
            window,
            cx,
        );
    }
    pub(super) fn open_hosting_at(
        &self,
        start: Start,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(repo) = self.navigation.repo().cloned() else {
            return;
        };
        let Some(source) = self.settings.hosting_source(&repo).cloned() else {
            return;
        };
        let path = repo.clone();
        // Pastikan alamat masih menunjuk ke sumber yang dipilih meski
        // remote diganti dari terminal sejak daftar terakhir digambar.
        cx.spawn_in(window, async move |owner, cx| {
            let result = cx
                .background_spawn(async move { gitok_core::remotes(&path) })
                .await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.navigation.repo() != Some(&repo)
                    || app.settings.hosting_source(&repo) != Some(&source)
                {
                    return;
                }
                let remote = result
                    .ok()
                    .and_then(|all| all.into_iter().find(|r| matches_source(r, &source)));
                let Some(remote) = remote else {
                    app.notice = Some(operations_text::NO_HOSTING_SOURCE.to_string().into());
                    cx.notify();
                    return;
                };
                let cancel = Cancel::default();
                let program = if app.settings.github_source(&repo).is_some() {
                    app.settings.github_cli()
                } else {
                    app.settings.gitlab_cli()
                };
                if let Some(provider) = provider_for(&remote, cancel.clone(), program) {
                    app.hosting_from(&remote, provider, cancel, start, window, cx);
                }
            });
        })
        .detach();
    }

    #[cfg(not(feature = "production"))]
    pub(super) fn hosting_panel(
        &self,
        remote: &RemoteEntry,
        provider: Arc<dyn HostingProvider>,
        cancel: Cancel,
        changes: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Panel>> {
        let start = if changes {
            Start::Changes
        } else {
            Start::Issues
        };
        self.hosting_from(remote, provider, cancel, start, window, cx)
    }

    fn hosting_from(
        &self,
        remote: &RemoteEntry,
        provider: Arc<dyn HostingProvider>,
        cancel: Cancel,
        start: Start,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Panel>> {
        if window.has_active_dialog(cx) {
            return None;
        }
        let repo = self.navigation.repo()?.clone();
        let repository = remote.hosting_repository()?;
        let title = messages::title(&repository);
        let source = (remote.name.clone(), repository.key());
        let owner = cx.entity();
        let view = cx.new(|cx: &mut Context<Panel>| {
            let search = cx.new(|cx| {
                InputState::new(window, cx).placeholder(controls::SEARCH_TITLE_OR_NUMBER)
            });
            let branch =
                cx.new(|cx| InputState::new(window, cx).placeholder(controls::TARGET_BRANCH_HINT));
            cx.observe(&search, |_, _, cx| cx.notify()).detach();
            cx.subscribe(&branch, |view, _, event, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    view.refresh(cx);
                }
                if matches!(event, InputEvent::Change) {
                    view.clear();
                    cx.notify();
                }
            })
            .detach();
            cx.observe(&owner, move |view, app, cx| {
                if !view.stale && !current(app.read(cx), &repo, &source) {
                    view.stale = true;
                    view.cancel.request();
                    view.clear();
                    view.error = Some(Error::SourceChanged);
                    cx.notify();
                }
            })
            .detach();
            Panel {
                stack: None,
                pull: None,
                plan: None,
                repository,
                provider,
                cancel,
                task: None,
                tab: if matches!(start, Start::Issues) {
                    Tab::Issues
                } else {
                    Tab::Changes
                },
                closed: false,
                filter: Filter::All,
                search,
                branch,
                rows: vec![],
                next: None,
                account: None,
                updated: String::new(),
                detail: None,
                thread: None,
                diff: None,
                owner: owner.downgrade(),
                remote: remote.clone(),
                error: None,
                generation: 0,
                list_epoch: 0,
                stale: false,
            }
        });
        let content = view.clone();
        window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .title(title.clone())
                .centered()
                .width(px(710.))
                .child(content.clone())
        });
        view.update(cx, |panel, cx| match start {
            Start::Pull(pr, account) => {
                panel.account = Some(account);
                panel.detail = Some((pr.number, pr.title.clone(), true));
                panel.rows.push(Item::Change(*pr));
                panel.load(false, cx);
            }
            _ => panel.refresh(cx),
        });
        Some(view)
    }
}
pub(super) fn matches_source(remote: &RemoteEntry, source: &(String, String)) -> bool {
    remote.name == source.0
        && remote
            .hosting_repository()
            .is_some_and(|repo| repo.key() == source.1)
}
pub(super) fn current(app: &Gitok, repo: &Path, source: &(String, String)) -> bool {
    app.navigation.repo().is_some_and(|path| path == repo)
        && app.settings.hosting_source(repo) == Some(source)
        && match &app.navigation.tab().listing {
            Some(Ok(Listing::Remotes(rows))) => rows.iter().any(|r| matches_source(r, source)),
            _ => true,
        }
}

impl Panel {
    fn open_label(&self) -> &'static str {
        if self.repository.is_gitlab() {
            messages::OPEN_ON_GITLAB
        } else {
            crate::i18n::navigation::OPEN_ON_GITHUB
        }
    }
    fn item_label(&self, n: u64, title: &str) -> String {
        if self.repository.is_gitlab() && self.tab == Tab::Changes {
            messages::merge_request(n, title)
        } else {
            messages::item(n, title)
        }
    }
    fn clear(&mut self) {
        self.stack = None;
        self.pull = None;
        self.plan = None;
        self.generation += 1;
        self.list_epoch += 1;
        self.task = None;
        self.rows.clear();
        self.next = None;
        self.account = None;
        self.updated.clear();
        self.detail = None;
        self.thread = None;
        self.diff = None;
        self.error = None;
    }
    fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.stale {
            return;
        }
        self.clear();
        self.load(false, cx)
    }
    fn load(&mut self, more: bool, cx: &mut Context<Self>) {
        if self.stale || self.task.is_some() {
            return;
        }
        let cursor = if !more {
            None
        } else if let Some(d) = &self.thread {
            d.comments.next.clone()
        } else {
            self.next.clone()
        };
        let request = match &self.detail {
            Some((n, _, true)) => Request::Diff(*n),
            Some((n, _, false)) => Request::Thread(*n, self.tab),
            None => Request::List(
                self.tab,
                self.closed,
                self.branch.read(cx).value().trim().to_owned(),
            ),
        };
        let provider = self.provider.clone();
        self.generation += 1;
        let generation = self.generation;
        self.error = None;
        let task = cx.background_spawn(async move {
            let cursor = cursor.as_deref();
            match request {
                Request::List(Tab::Issues, closed, _) => provider
                    .issues(closed, cursor)
                    .map(|page| Data::List(map(page, Item::Issue))),
                Request::List(Tab::Changes, ..) => provider
                    .changes(cursor)
                    .map(|page| Data::List(map(page, Item::Change))),
                Request::List(Tab::Queue, _, branch) => provider
                    .queue((!branch.is_empty()).then_some(branch.as_str()), cursor)
                    .map(|page| Data::List(map(page, Item::Queue))),
                Request::Thread(n, Tab::Issues) => provider.discussion(n, cursor).map(Data::Thread),
                Request::Thread(n, _) => provider.change_discussion(n, cursor).map(Data::Thread),
                Request::Diff(n) => provider.diff(n).map(Data::Diff),
            }
        });
        self.task = Some(cx.spawn(async move |view, cx| {
            let result = task.await;
            let _ = view.update(cx, |view, cx| {
                if view.generation == generation {
                    view.task = None;
                    view.accept(result);
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }
    fn accept(&mut self, result: Result<Data, Error>) {
        let data = match result {
            Ok(data) => data,
            Err(error) => {
                if matches!(
                    error,
                    Error::Authentication
                        | Error::Access
                        | Error::AccessAs(_)
                        | Error::AccountChanged
                ) {
                    self.clear()
                }
                self.error = Some(error);
                return;
            }
        };
        let account = match &data {
            Data::List(page) => Some(&page.account),
            Data::Thread(d) => Some(&d.comments.account),
            Data::Diff(d) => Some(&d.account),
        };
        if let Some(login) = account {
            if self.account.as_ref().is_some_and(|a| a != login) {
                self.clear();
                self.error = Some(Error::AccountChanged);
                return;
            }
            self.account = Some(login.clone());
        }
        match data {
            Data::List(page) => {
                for row in page.items {
                    if !self.rows.iter().any(|r| r.number() == row.number()) {
                        self.rows.push(row)
                    }
                }
                self.next = page.next;
                self.updated = crate::i18n::utc_time(jiff::Timestamp::now());
            }
            Data::Thread(d) => {
                if let Some(old) = &mut self.thread {
                    old.comments.items.extend(d.comments.items);
                    old.comments.next = d.comments.next;
                } else {
                    self.thread = Some(d)
                }
            }
            Data::Diff(diff) => self.diff = Some(diff.patch),
        }
    }
}

impl Render for Panel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let busy = self.task.is_some();
        let mut body = v_flex().gap_2().text_sm();
        let mut list = div()
            .id((
                if self.detail.is_some() {
                    "hosting-detail"
                } else {
                    "hosting-list"
                },
                self.list_epoch,
            ))
            .h(px(190.))
            .overflow_y_scroll();
        let dim = cx.theme().muted_foreground;
        let more;
        if let Some((n, title, is_diff)) = &self.detail {
            let url = self.repository.item_url(self.tab != Tab::Issues, *n);
            body =
                body.child(
                    h_flex()
                        .gap_2()
                        .child(button("back-hosting", controls::BACK, true, cx).on_click(
                            cx.listener(|view, _, _, cx| {
                                view.generation += 1;
                                view.task = None;
                                view.stack = None;
                                view.pull = None;
                                view.plan = None;
                                view.detail = None;
                                view.thread = None;
                                view.diff = None;
                                view.error = None;
                                cx.notify();
                            }),
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(self.item_label(*n, title)),
                        )
                        .child(
                            button("open-on-github", self.open_label(), true, cx)
                                .on_click(move |_, _, cx| cx.open_url(&url)),
                        ),
                );
            if self.tab == Tab::Issues && self.thread.is_some() && !self.stale {
                if self.plan.is_some() {
                    return body.child(self.branch_form(cx));
                }
                body = body.child(
                    button("issue-branch", messages::ISSUE_BRANCH, true, cx).on_click(
                        cx.listener(|panel, _, window, cx| panel.begin_branch(window, cx)),
                    ),
                );
            }
            if self.tab == Tab::Changes && !self.stale && !self.repository.is_gitlab() {
                if self.stack.is_some() {
                    return body.child(self.stack_preview(cx));
                }
                body = body.child(self.pull_form(*n, cx)).child(
                    button("review-stack", crate::i18n::stack::REVIEW, !busy, cx)
                        .on_click(cx.listener(|panel, _, _, cx| panel.review_stack(cx))),
                );
            }
            if *is_diff {
                if let Some(diff) = &self.diff {
                    list = list
                        .font_family(cx.theme().mono_font_family.clone())
                        .text_size(theme::SMALL)
                        .child(diff.clone());
                }
            } else if let Some(d) = &self.thread {
                list = list
                    .child(div().pb_2().child(if d.body.is_empty() {
                        operations_text::NO_DESCRIPTION.to_owned()
                    } else {
                        d.body.clone()
                    }))
                    .children(d.comments.items.iter().map(|c| {
                        v_flex()
                            .py_2()
                            .border_t_1()
                            .border_color(cx.theme().border)
                            .child(div().text_color(dim).child(messages::account(&c.author)))
                            .child(c.body.clone())
                    }));
            }
            more = self
                .thread
                .as_ref()
                .is_some_and(|d| d.comments.next.is_some());
        } else {
            let features = self.provider.capabilities();
            let tabs = [
                (Tab::Issues, operations_text::ISSUES),
                (Tab::Changes, features.changes),
                (Tab::Queue, operations_text::MERGE_QUEUE),
            ];
            let mut header = h_flex().gap_1();
            for (tab, label) in tabs {
                if tab == Tab::Queue && !features.merge_queue {
                    continue;
                }
                header = header.child(choice(label, self.tab == tab, cx).on_click(cx.listener(
                    move |view, _, window, cx| {
                        view.tab = tab;
                        view.filter = Filter::All;
                        view.search
                            .update(cx, |input, cx| input.set_value("", window, cx));
                        view.refresh(cx);
                    },
                )));
            }
            body = body.child(
                header.child(
                    button(
                        "refresh-hosting",
                        crate::i18n::navigation::REFRESH,
                        !busy && !self.stale,
                        cx,
                    )
                    .when(!busy && !self.stale, |btn| {
                        btn.on_click(cx.listener(|view, _, _, cx| view.refresh(cx)))
                    }),
                ),
            );
            let mut filters = h_flex().flex_wrap().gap_1();
            if self.tab == Tab::Queue {
                body = body.child(
                    h_flex()
                        .gap_2()
                        .child(div().flex_1().child(Input::new(&self.branch)))
                        .child(
                            button("queue-branch", controls::SHOW_BRANCH, true, cx)
                                .on_click(cx.listener(|view, _, _, cx| view.refresh(cx))),
                        ),
                );
            } else {
                if self.tab == Tab::Issues {
                    for (closed, label) in [
                        (false, crate::i18n::controls::OPEN),
                        (true, operations_text::CLOSED),
                    ] {
                        filters = filters.child(choice(label, self.closed == closed, cx).on_click(
                            cx.listener(move |view, _, _, cx| {
                                view.closed = closed;
                                view.refresh(cx);
                            }),
                        ));
                    }
                }
                let options: &[(Filter, &str)] = if self.tab == Tab::Issues {
                    &[
                        (Filter::All, crate::i18n::controls::ALL),
                        (Filter::Mine, operations_text::ASSIGNED_TO_ME),
                    ]
                } else {
                    &[
                        (Filter::All, crate::i18n::controls::ALL),
                        (Filter::Awaiting, operations_text::AWAITING_REVIEW),
                        (Filter::Requested, operations_text::REVIEW_REQUESTED_FROM_ME),
                        (Filter::Changes, operations_text::CHANGES_REQUESTED),
                        (Filter::Pending, operations_text::CHECKS_PENDING),
                    ]
                };
                for &(filter, label) in options {
                    filters = filters.child(choice(label, self.filter == filter, cx).on_click(
                        cx.listener(move |view, _, _, cx| {
                            view.filter = filter;
                            cx.notify();
                        }),
                    ));
                }
                body = body.child(filters).child(Input::new(&self.search));
            }
            let query = self.search.read(cx).value().trim().to_lowercase();
            let account = self.account.as_deref().unwrap_or_default();
            let mut count = 0;
            for (i, row) in self.rows.iter().enumerate() {
                if !row.matches(self.filter, account, &query) {
                    continue;
                }
                count += 1;
                let n = row.number();
                let title = row.title().to_owned();
                let open = |diff| {
                    let title = title.clone();
                    cx.listener(move |view, _, _, cx| {
                        if view.task.is_none() {
                            view.detail = Some((n, title.clone(), diff));
                            view.load(false, cx);
                        }
                    })
                };
                list = list.child(
                    h_flex()
                        .gap_2()
                        .py_1()
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .child(div().truncate().child(self.item_label(n, &title)))
                                .child(
                                    div()
                                        .text_size(theme::SMALL)
                                        .text_color(dim)
                                        .child(row.facts()),
                                ),
                        )
                        .child(
                            button(("host-view", i), operations_text::DETAILS, !busy, cx)
                                .on_click(open(false)),
                        )
                        .when(self.tab != Tab::Issues, |line| {
                            line.child(
                                button(("host-diff", i), crate::i18n::review::DIFF, !busy, cx)
                                    .on_click(open(true)),
                            )
                        }),
                );
            }
            if count == 0 && !busy && self.error.is_none() {
                list = list.child(if self.account.is_none() {
                    operations_text::QUEUE_BRANCH_HINT
                } else if self.tab == Tab::Queue {
                    operations_text::EMPTY_MERGE_QUEUE
                } else {
                    operations_text::NO_LOADED_MATCHES
                });
            }
            more = self.next.is_some();
        }
        let mut footer = h_flex().gap_2().text_size(theme::SMALL).text_color(dim);
        if let Some(login) = &self.account {
            footer = footer.child(messages::loaded(login, self.rows.len(), &self.updated));
        }
        if busy {
            footer = footer.child(controls::LOADING);
        } else if more {
            footer = footer.child(
                button("host-more", controls::LOAD_MORE, true, cx)
                    .on_click(cx.listener(|view, _, _, cx| view.load(true, cx))),
            );
        }
        if let Some(error) = &self.error {
            list = list.child(self.recovery(error, cx));
        }
        body.child(list).child(footer)
    }
}

mod recovery;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changing_only_the_host_invalidates_the_selection() {
        let remote = |host: &str| RemoteEntry {
            name: "origin".into(),
            fetch: format!("git@{host}:org/app.git"),
            push: None,
        };
        let gitlab = ("origin".into(), "https://git.example.org/org/app".into());
        let public = ("origin".into(), "org/app".into());
        assert!(matches_source(&remote("git.example.org"), &gitlab));
        assert!(!matches_source(&remote("other.example.org"), &gitlab));
        assert!(!matches_source(&remote("github.com"), &gitlab));
        assert!(!matches_source(&remote("git.example.org"), &public));
        assert!(matches_source(&remote("github.com"), &public));
    }
}
