use super::{Gitok, hosting};
use crate::{
    components::button,
    i18n::{controls, dashboard as text, navigation},
};
use gitok_core::{
    Cancel,
    hosting::{ActionJob, ActionRun, Error, GitHubProvider, Page},
};
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, StatefulInteractiveElement as _, Styled as _, Window,
    component::{
        WindowExt as _, h_flex,
        input::{Input, InputState},
        v_flex,
    },
    px,
};
use std::path::PathBuf;

enum Rows {
    Runs(Page<ActionRun>),
    Jobs(Page<ActionJob>),
}

pub(super) struct Dashboard {
    repo: PathBuf,
    source: (String, String),
    program: Option<PathBuf>,
    filters: [Entity<InputState>; 2],
    applied: [String; 2],
    head: Option<String>,
    run: Option<ActionRun>,
    run_page: u32,
    page: u32,
    account: Option<String>,
    cancel: Cancel,
    stale: bool,
    data: Option<Result<Rows, Error>>,
}

impl Drop for Dashboard {
    fn drop(&mut self) {
        self.cancel.request();
    }
}

impl Gitok {
    pub(super) fn actions_dashboard(
        &self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Dashboard>> {
        self.actions_at(None, w, cx)
    }

    pub(super) fn actions_at(
        &self,
        commit: Option<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Dashboard>> {
        if w.has_active_dialog(cx) {
            return None;
        }
        let repo = self.navigation.repo()?.clone();
        let source = self.settings.github_source(&repo)?.clone();
        let head = self.selected_repo()?.status()?.branch.oid.clone();
        let program = self.settings.github_cli().map(PathBuf::from);
        let owner = cx.entity();
        let view = cx.new(|cx: &mut Context<Dashboard>| {
            let filters = [text::BRANCH, text::COMMIT].map(|hint| {
                let field = cx.new(|cx| InputState::new(w, cx).placeholder(hint));
                cx.observe(&field, |_, _, cx| cx.notify()).detach();
                field
            });
            cx.observe(&owner, |v, app, cx| {
                if !v.stale && !hosting::current(app.read(cx), &v.repo, &v.source) {
                    v.stale = true;
                    v.cancel.request();
                    v.data = Some(Err(Error::SourceChanged));
                    cx.notify();
                }
            })
            .detach();
            Dashboard {
                repo,
                source,
                program,
                filters,
                applied: Default::default(),
                head,
                run: None,
                run_page: 1,
                page: 1,
                account: None,
                cancel: Cancel::default(),
                stale: false,
                data: None,
            }
        });
        let content = view.clone();
        w.open_dialog(cx, move |d, _, _| {
            d.title(text::TITLE)
                .centered()
                .width(px(740.))
                .child(content.clone())
        });
        view.update(cx, |v, cx| {
            if let Some(oid) = commit {
                v.filters[1].update(cx, |input, cx| input.set_value(oid.clone(), w, cx));
                v.applied[1] = oid;
            }
            v.load(1, cx);
        });
        Some(view)
    }
}

impl Dashboard {
    fn load(&mut self, page: u32, cx: &mut Context<Self>) {
        if self.stale {
            return;
        }
        self.page = page;
        self.data = None;
        cx.notify();
        let repo = self.repo.clone();
        let source = self.source.clone();
        let program = self.program.clone();
        let run = self.run.clone();
        let [branch, sha] = self.applied.clone();
        let cancel = self.cancel.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    let remote = gitok_core::remotes(&repo)
                        .map_err(|_| Error::SourceChanged)?
                        .into_iter()
                        .find(|r| hosting::matches_source(r, &source))
                        .ok_or(Error::SourceChanged)?;
                    let provider = GitHubProvider::new(&remote, cancel)
                        .ok_or(Error::SourceChanged)?
                        .with_program(program.as_deref());
                    if let Some(run) = run {
                        provider.action_jobs(&run, page).map(Rows::Jobs)
                    } else {
                        provider.action_runs(&branch, &sha, page).map(Rows::Runs)
                    }
                })
                .await;
            let _ = this.update(cx, |v, cx| {
                if v.stale {
                    return;
                }
                v.data = Some(result.and_then(|rows| {
                    let user = match &rows {
                        Rows::Jobs(page) => &page.account,
                        Rows::Runs(page) => &page.account,
                    };
                    if v.account.as_ref().is_some_and(|prev| prev != user) {
                        return Err(Error::AccountChanged);
                    }
                    v.account = Some(user.clone());
                    Ok(rows)
                }));
                cx.notify();
            });
        })
        .detach();
    }

    fn jobs(&mut self, run: ActionRun, cx: &mut Context<Self>) {
        if self.data.is_none() || self.stale {
            return;
        }
        self.run_page = self.page;
        self.run = Some(run);
        self.load(1, cx);
    }
}

impl Render for Dashboard {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = v_flex().text_sm().gap_2().child(self.source.1.clone());
        if self.stale {
            return body.child(Error::SourceChanged.to_string());
        }
        let Some(result) = &self.data else {
            return body.child(controls::LOADING);
        };
        if let Some(run) = &self.run {
            body = body.child(text::summary(run)).child(
                h_flex()
                    .gap_2()
                    .child(
                        button("runs", controls::BACK, true, cx).on_click(cx.listener(
                            |v, _, _, cx| {
                                v.run = None;
                                v.load(v.run_page, cx)
                            },
                        )),
                    )
                    .child(
                        button("refresh-jobs", navigation::REFRESH, true, cx)
                            .on_click(cx.listener(|v, _, _, cx| v.load(v.page, cx))),
                    ),
            );
        } else {
            let values = self
                .filters
                .each_ref()
                .map(|f| f.read(cx).value().trim().to_owned());
            let sha = &values[1];
            let valid = sha.is_empty()
                || matches!(sha.len(), 40 | 64) && sha.bytes().all(|b| b.is_ascii_hexdigit());
            let mut actions =
                h_flex()
                    .gap_2()
                    .child(
                        button("filter", text::APPLY, valid, cx).on_click(cx.listener(
                            move |v, _, _, cx| {
                                if valid && v.data.is_some() {
                                    v.applied = values.clone();
                                    v.load(1, cx);
                                }
                            },
                        )),
                    );
            if let Some(head) = self.head.clone() {
                actions = actions.child(button("head", text::HEAD, true, cx).on_click(
                    cx.listener(move |v, _, w, cx| {
                        if v.data.is_none() {
                            return;
                        }
                        v.applied = [String::new(), head.clone()];
                        for (field, value) in v.filters.iter().zip(&v.applied) {
                            field.update(cx, |input, cx| input.set_value(value.clone(), w, cx));
                        }
                        v.load(1, cx);
                    }),
                ));
            }
            body = body
                .child(Input::new(&self.filters[0]))
                .child(Input::new(&self.filters[1]))
                .child(actions)
                .children((!valid).then_some(text::INVALID));
        }
        let mut list = v_flex()
            .id("actions-list")
            .gap_2()
            .max_h(w.viewport_size().height * 0.46)
            .overflow_y_scroll();
        let next = match result {
            Err(e) => return body.child(e.to_string()),
            Ok(Rows::Runs(page)) => {
                if page.items.is_empty() {
                    list = list.child(text::EMPTY);
                }
                for (i, run) in page.items.iter().enumerate() {
                    let item = run.clone();
                    list = list.child(text::summary(run)).child(
                        h_flex()
                            .child(button(("jobs", i), text::JOBS, true, cx).on_click(
                                cx.listener(move |v, _, _, cx| v.jobs(item.clone(), cx)),
                            )),
                    );
                }
                page.next.is_some()
            }
            Ok(Rows::Jobs(page)) => {
                if page.items.is_empty() {
                    list = list.child(text::NO_JOBS);
                }
                for (i, job) in page.items.iter().enumerate() {
                    let url = job.url.clone();
                    list = list
                        .child(format!("{} · {}", job.name, job.status.replace('_', " ")))
                        .child(
                            h_flex().child(
                                button(("job-log", i), text::LOG, true, cx)
                                    .on_click(move |_, _, cx| cx.open_url(&url)),
                            ),
                        );
                    for (j, step) in job.failures.iter().enumerate() {
                        let url = step.url.clone();
                        list = list.child(
                            h_flex().child(
                                button(
                                    ("failed-step", i * 10000 + j),
                                    text::step(&step.name),
                                    true,
                                    cx,
                                )
                                .on_click(move |_, _, cx| cx.open_url(&url)),
                            ),
                        );
                    }
                }
                page.next.is_some()
            }
        };
        let mut nav = h_flex().gap_2().child(text::page(self.page));
        if self.page > 1 {
            nav =
                nav.child(button("previous", controls::PREVIOUS, true, cx).on_click(
                    cx.listener(|v, _, _, cx| v.load(v.page.saturating_sub(1).max(1), cx)),
                ));
        }
        if next {
            nav = nav.child(
                button("next", controls::NEXT, true, cx)
                    .on_click(cx.listener(|v, _, _, cx| v.load(v.page.saturating_add(1), cx))),
            );
        }
        body.child(list).child(nav)
    }
}

#[cfg(not(feature = "production"))]
impl Dashboard {
    pub(super) fn loaded(&self) -> bool {
        self.data.is_some()
    }
    pub(super) fn check_step(&mut self, step: usize, cx: &mut Context<Self>) -> bool {
        match (&self.data, step) {
            (Some(Ok(Rows::Runs(page))), 0) if page.items.len() == 1 => {
                self.jobs(page.items[0].clone(), cx);
                true
            }
            (Some(Ok(Rows::Jobs(page))), 1) => page
                .items
                .first()
                .and_then(|j| j.failures.first())
                .is_some_and(|s| s.url.ends_with("/runs/123/job/9#step:2:1")),
            _ => false,
        }
    }
}
