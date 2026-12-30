use super::{Gitok, hosting};
use crate::{
    components::button,
    i18n::{controls, workspace_pulls as text},
};
use gitok_core::{
    Cancel, PullRequestLink, PushTarget,
    hosting::{Error, GitHubProvider, Page, PullGroup, WorkspacePull},
};
use gpui_kit::{
    AppContext as _, Context, Entity, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Task, WeakEntity,
    Window,
    component::{WindowExt as _, dialog::DialogId, h_flex, v_flex},
    div,
};
use std::{
    collections::{BTreeMap, HashSet, VecDeque},
    path::PathBuf,
    sync::Arc,
};

struct Source {
    path: PathBuf,
    remote: (String, String),
    pulls: Vec<WorkspacePull>,
    next: Option<String>,
    error: Option<Error>,
    loaded: bool,
}
impl Source {
    fn compose(&self, app: &Gitok) -> Option<(PushTarget, PullRequestLink)> {
        let target = app
            .project
            .workspace()?
            .find(&self.path)?
            .status()?
            .branch
            .push_target()?;
        let link = target.push_config.pull_request()?;
        let (base, _) = link.to.split_once(':')?;
        if !base.eq_ignore_ascii_case(&self.remote.1)
            || app.confirmed_pushes.get(&self.path) != Some(&target)
        {
            return None;
        }
        Some((target.clone(), link.clone()))
    }
    fn dependencies(&self, pull: &WorkspacePull) -> Vec<String> {
        let mut deps = pull.dependencies.clone();
        // Only a branch in the base repo can be the base of a stacked PR.
        for parent in &self.pulls {
            if parent.pr.number != pull.pr.number
                && parent.pr.source == pull.pr.target
                && parent
                    .pr
                    .head_repository
                    .as_deref()
                    .is_some_and(|r| r.eq_ignore_ascii_case(&self.remote.1))
            {
                deps.insert(format!(
                    "{}#{}",
                    self.remote.1.to_ascii_lowercase(),
                    parent.pr.number
                ));
            }
        }
        deps.into_iter().collect()
    }
}

pub(super) struct Panel {
    owner: WeakEntity<Gitok>,
    session: Arc<()>,
    id: Option<DialogId>,
    program: Option<PathBuf>,
    sources: Vec<Source>,
    missing: usize,
    account: Option<String>,
    cancel: Cancel,
    queue: VecDeque<usize>,
    task: Option<Task<()>>,
    stale: bool,
}

impl Drop for Panel {
    fn drop(&mut self) {
        self.cancel.request();
    }
}

impl Gitok {
    pub(super) fn workspace_pulls(
        &self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Panel>> {
        if w.has_active_dialog(cx) || self.operations.is_closing() {
            return None;
        }
        let mut seen = HashSet::new();
        let mut missing = 0;
        let mut sources = vec![];
        for node in &self.project.workspace()?.repos {
            let Some(remote) = self.settings.github_source(&node.path).cloned() else {
                missing += 1;
                continue;
            };
            if seen.insert(remote.1.to_ascii_lowercase()) {
                sources.push(Source {
                    path: node.path.clone(),
                    remote,
                    pulls: vec![],
                    next: None,
                    error: None,
                    loaded: false,
                });
            }
        }
        let owner = cx.entity();
        let panel = cx.new(|cx: &mut Context<Panel>| {
            cx.observe(&owner, |p, app, cx| {
                if !p.stale && !p.current(app.read(cx)) {
                    p.invalidate();
                }
                cx.notify();
            })
            .detach();
            Panel {
                owner: owner.downgrade(),
                session: self.project.session.clone(),
                id: None,
                program: self.settings.github_cli().map(PathBuf::from),
                sources,
                missing,
                account: None,
                cancel: Cancel::default(),
                queue: VecDeque::new(),
                task: None,
                stale: false,
            }
        });
        let content = panel.clone();
        let id = w.open_dialog(cx, move |d, w, _| {
            d.title(text::TITLE)
                .width(w.viewport_size().width * 0.88)
                .centered()
                .child(content.clone())
        });
        panel.update(cx, |p, cx| {
            p.id = Some(id);
            p.refresh(cx);
        });
        Some(panel)
    }
}

pub(super) enum Destination {
    Review(usize),
    Actions(usize),
    Compose,
}

impl Panel {
    fn current(&self, app: &Gitok) -> bool {
        Arc::ptr_eq(&self.session, &app.project.session)
            && self.program.as_deref() == app.settings.github_cli()
            && self.sources.iter().all(|s| {
                app.project.contains(&s.path)
                    && app.settings.github_source(&s.path) == Some(&s.remote)
            })
    }
    fn invalidate(&mut self) {
        self.stale = true;
        self.cancel.request();
        self.task = None;
        self.sources.clear();
        self.queue.clear();
        self.account = None;
    }
    fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.stale || self.task.is_some() {
            return;
        }
        for s in &mut self.sources {
            s.pulls.clear();
            s.next = None;
            s.error = None;
            s.loaded = false;
        }
        self.account = None;
        self.queue = (0..self.sources.len()).collect();
        self.next(cx);
    }
    pub(super) fn more(&mut self, i: usize, cx: &mut Context<Self>) {
        if self.task.is_some() || !self.sources.get(i).is_some_and(|s| s.next.is_some()) {
            return;
        }
        self.queue.push_back(i);
        self.next(cx);
    }
    fn next(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        let Some(i) = self.queue.pop_front() else {
            return;
        };
        let s = &self.sources[i];
        let (path, remote, after) = (s.path.clone(), s.remote.clone(), s.next.clone());
        let cancel = self.cancel.clone();
        let program = self.program.clone();
        self.task = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    if gitok_core::repository_root(&path).ok().as_ref() != Some(&path) {
                        return Err(Error::SourceChanged);
                    }
                    let entry = gitok_core::remotes(&path)
                        .map_err(|_| Error::SourceChanged)?
                        .into_iter()
                        .find(|entry| hosting::matches_source(entry, &remote))
                        .ok_or(Error::SourceChanged)?;
                    GitHubProvider::new(&entry, cancel)
                        .ok_or(Error::SourceChanged)?
                        .with_program(program.as_deref())
                        .workspace_pulls(after.as_deref())
                })
                .await;
            let _ = this.update(cx, |p, cx| {
                p.task = None;
                if p.stale {
                    return;
                }
                p.accept(i, result);
                p.next(cx);
            });
        }));
    }

    fn accept(&mut self, i: usize, result: Result<Page<WorkspacePull>, Error>) {
        let s = &mut self.sources[i];
        s.loaded = true;
        match result {
            Ok(page) => {
                if self
                    .account
                    .as_ref()
                    .is_some_and(|old| old != &page.account)
                {
                    self.invalidate();
                    return;
                }
                self.account = Some(page.account);
                s.error = None;
                s.next = page.next;
                for item in page.items {
                    if let Some(prev) = s
                        .pulls
                        .iter_mut()
                        .find(|old| old.pr.number == item.pr.number)
                    {
                        *prev = item;
                    } else {
                        s.pulls.push(item);
                    }
                }
            }
            Err(Error::Authentication | Error::AccountChanged) => self.invalidate(),
            Err(e) => {
                s.pulls.clear();
                s.next = None;
                s.error = Some(e);
            }
        }
    }

    pub(super) fn groups(&self) -> BTreeMap<PullGroup, Vec<(usize, usize)>> {
        let mut groups = BTreeMap::<_, Vec<_>>::new();
        for (i, s) in self.sources.iter().enumerate() {
            for (j, pull) in s.pulls.iter().enumerate() {
                for key in &pull.groups {
                    groups.entry(key.clone()).or_default().push((i, j));
                }
            }
        }
        groups
    }

    pub(super) fn open(
        &mut self,
        i: usize,
        action: Destination,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        if self.stale || !self.current(owner.read(cx)) {
            self.invalidate();
            cx.notify();
            return;
        }
        let Some(s) = self.sources.get(i) else { return };
        let Some(id) = self.id.take() else { return };
        self.cancel.request();
        self.task = None;
        w.close_dialog_by_id(id, cx);
        owner.update(cx, |app, cx| {
            app.select(s.path.clone(), w, cx);
            if app.navigation.repo() != Some(&s.path) {
                return;
            }
            match action {
                Destination::Review(j) => {
                    if let (Some(pull), Some(login)) = (s.pulls.get(j), &self.account) {
                        app.open_hosting_at(
                            hosting::Start::Pull(Box::new(pull.pr.clone()), login.clone()),
                            w,
                            cx,
                        );
                    }
                }
                Destination::Actions(j) => {
                    if let Some(sha) = s.pulls.get(j).and_then(|p| p.pr.head_oid.clone()) {
                        app.actions_at(Some(sha), w, cx);
                    }
                }
                Destination::Compose => {
                    if let Some((target, link)) = s.compose(app) {
                        app.compose_pull(s.path.clone(), target, link, w, cx);
                    }
                }
            }
        });
    }

    #[cfg(not(feature = "production"))]
    pub(super) fn done(&self) -> bool {
        self.task.is_none()
    }
}

impl Render for Panel {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = v_flex().gap_2().text_sm();
        if self.stale {
            return body.child(text::CHANGED);
        }
        let idle = self.task.is_none();
        body = body.child(
            h_flex()
                .gap_2()
                .child(div().flex_1().child(text::HELP))
                .child(
                    button("refresh", text::REFRESH, idle, cx)
                        .on_click(cx.listener(|p, _, _, cx| p.refresh(cx))),
                ),
        );
        let mut list = v_flex()
            .id("workspace-pulls")
            .gap_2()
            .max_h(w.viewport_size().height * 0.60)
            .overflow_y_scroll();
        if self.missing > 0 {
            list = list.child(text::missing(self.missing));
        }
        let owner = self.owner.upgrade();
        for (i, s) in self.sources.iter().enumerate() {
            let label = if let Some(e) = &s.error {
                format!("{} · {}", s.remote.1, e)
            } else if !s.loaded {
                format!("{} · {}", s.remote.1, controls::LOADING)
            } else {
                text::status(
                    &s.remote.1,
                    s.pulls.len(),
                    self.account.as_deref().unwrap_or_default(),
                )
            };
            let mut row = h_flex().gap_2().child(div().flex_1().child(label));
            if s.next.is_some() {
                row = row.child(
                    button(("more", i), text::MORE, idle, cx)
                        .on_click(cx.listener(move |p, _, _, cx| p.more(i, cx))),
                );
            }
            let compose = owner
                .as_ref()
                .is_some_and(|app| s.compose(app.read(cx)).is_some());
            row =
                row.child(button(("compose", i), text::COMPOSE, compose, cx).on_click(
                    cx.listener(move |p, _, w, cx| p.open(i, Destination::Compose, w, cx)),
                ));
            list = list.child(row);
        }
        if !self.sources.is_empty() {
            list = list.child(text::NEED_PUSH);
        }
        let groups = self.groups();
        if idle && groups.is_empty() {
            list = list.child(text::NONE);
        }
        for (group, entries) in groups {
            list = list.child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .child(text::heading(&group)),
            );
            for (i, j) in entries {
                let s = &self.sources[i];
                let item = &s.pulls[j];
                let pr = &item.pr;
                list = list.child(
                    h_flex()
                        .gap_2()
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .child(text::title(&s.remote.1, pr))
                                .child(text::facts(pr))
                                .child(text::dependencies(s.dependencies(item))),
                        )
                        .child(
                            button(format!("review-{group:?}-{i}-{j}"), text::REVIEW, true, cx)
                                .on_click(cx.listener(move |p, _, w, cx| {
                                    p.open(i, Destination::Review(j), w, cx)
                                })),
                        )
                        .child(
                            button(
                                format!("actions-{group:?}-{i}-{j}"),
                                text::CI,
                                pr.head_oid.is_some(),
                                cx,
                            )
                            .on_click(cx.listener(
                                move |p, _, w, cx| p.open(i, Destination::Actions(j), w, cx),
                            )),
                        ),
                );
            }
        }
        body.child(list)
    }
}
