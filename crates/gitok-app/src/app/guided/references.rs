use super::{Guide, text};
use crate::{app::hosting, components::choice_with_id};
use gitok_core::{
    Cancel,
    hosting::{Error, GitHubProvider, Reference},
};
use gpui_kit::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Task, Window,
    component::{
        h_flex,
        input::{Input, InputEvent, InputState},
        v_flex,
    },
};
use std::{path::PathBuf, time::Duration};

pub(super) struct Lookup {
    source: Option<(String, String)>,
    program: Option<PathBuf>,
    query: Entity<InputState>,
    cancel: Cancel,
    task: Option<Task<()>>,
    rows: Vec<Reference>,
    status: Option<&'static str>,
    account: Option<String>,
}

impl Drop for Lookup {
    fn drop(&mut self) {
        self.cancel.request();
    }
}

impl Lookup {
    pub(super) fn new(
        source: Option<(String, String)>,
        program: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Guide>,
    ) -> Self {
        let query = cx.new(|cx| InputState::new(window, cx).placeholder(text::SEARCH));
        cx.subscribe(&query, |guide, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                guide.lookup.refresh(guide.repo.clone(), cx)
            }
        })
        .detach();
        Self {
            source,
            program,
            query,
            cancel: Cancel::default(),
            task: None,
            rows: Vec::new(),
            status: None,
            account: None,
        }
    }
    fn refresh(&mut self, repo: PathBuf, cx: &mut Context<Guide>) {
        self.cancel.request();
        self.task = None;
        self.rows.clear();
        self.status = None;
        cx.notify();
        let Some(source) = self.source.clone() else {
            return;
        };
        let term = self.query.read(cx).value().trim().to_owned();
        if !term.starts_with('#') {
            return;
        }
        self.status = Some(text::LOADING);
        let program = self.program.clone();
        self.cancel = Cancel::default();
        let cancel = self.cancel.clone();
        self.task = Some(cx.spawn(async move |view, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(350))
                .await;
            let result = cx
                .background_spawn(async move {
                    let remote = gitok_core::remotes(&repo)
                        .map_err(|_| Error::SourceChanged)?
                        .into_iter()
                        .find(|r| hosting::matches_source(r, &source))
                        .ok_or(Error::SourceChanged)?;
                    GitHubProvider::new(&remote, cancel)
                        .ok_or(Error::SourceChanged)?
                        .with_program(program.as_deref())
                        .references(&term)
                })
                .await;
            let _ = view.update(cx, |guide, cx| {
                let lookup = &mut guide.lookup;
                lookup.task = None;
                match result {
                    Ok(page) if lookup.account.as_ref().is_none_or(|a| a == &page.account) => {
                        lookup.account = Some(page.account);
                        lookup.status = page.items.is_empty().then_some(text::EMPTY);
                        lookup.rows = page.items;
                    }
                    _ => lookup.status = Some(text::OFFLINE),
                }
                cx.notify()
            });
        }));
    }
}

fn actions(pr: bool) -> &'static [&'static str] {
    if pr {
        &text::ACTIONS[..1]
    } else {
        &text::ACTIONS
    }
}

fn append(footer: &str, action: &str, number: u64) -> String {
    let token = format!("#{number}");
    if footer
        .split(|c: char| c.is_whitespace() || c == ',')
        .any(|word| word == token)
    {
        return footer.to_owned();
    }
    format!("{}\n{action}: {token}", footer.trim_end())
        .trim()
        .to_owned()
}

impl Guide {
    fn source_current(&self, cx: &Context<Self>) -> bool {
        self.lookup.source.as_ref().is_some_and(|source| {
            self.owner
                .upgrade()
                .is_some_and(|app| hosting::current(app.read(cx), &self.repo, source))
        })
    }
    pub(in crate::app) fn insert_reference(
        &mut self,
        n: u64,
        action: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.source_current(cx)
            || !self
                .lookup
                .rows
                .iter()
                .any(|row| row.number == n && actions(row.pull_request).contains(&action))
        {
            return;
        }
        let value = append(&self.fields[4].read(cx).value(), action, n);
        self.fields[4].update(cx, |state, cx| state.set_value(value, window, cx));
        self.lookup.rows.clear();
        self.lookup
            .query
            .update(cx, |q, cx| q.set_value("", window, cx));
        cx.notify();
    }
    #[cfg(not(feature = "production"))]
    pub(in crate::app) fn search_input(&self) -> Entity<InputState> {
        self.lookup.query.clone()
    }
    #[cfg(not(feature = "production"))]
    pub(in crate::app) fn result_count(&self) -> usize {
        self.lookup.rows.len()
    }
    pub(super) fn reference_picker(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = v_flex().gap_1();
        let Some((_, slug)) = &self.lookup.source else {
            return body.child(text::NO_SOURCE);
        };
        if !self.source_current(cx) {
            return body.child(text::NO_SOURCE);
        }
        body = body
            .child(Input::new(&self.lookup.query))
            .children(self.lookup.status);
        if self.lookup.rows.iter().any(|row| !row.pull_request) {
            body = body.child(text::CLOSING)
        }
        for (i, row) in self.lookup.rows.iter().enumerate() {
            let n = row.number;
            let pr = row.pull_request;
            body = body.child(text::result(pr, slug, n, &row.title)).child(
                h_flex()
                    .flex_wrap()
                    .gap_1()
                    .children(actions(pr).iter().copied().enumerate().map(|(j, action)| {
                        choice_with_id(("mention", i * 4 + j), action, false, cx).on_click(
                            cx.listener(move |guide, _, window, cx| {
                                guide.insert_reference(n, action, window, cx);
                            }),
                        )
                    })),
            );
        }
        body
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_issues_can_close_and_duplicate_actions_cannot_escalate() {
        assert_eq!(actions(true), ["Refs"]);
        assert_eq!(actions(false), ["Refs", "Fixes", "Closes", "Resolves"]);
        let footer = append("Refs: owner/repo#12, PROJ-42", "Refs", 12);
        assert_eq!(append(&footer, "Fixes", 12), footer);
        assert_eq!(
            append(&footer, "Closes", 1),
            "Refs: owner/repo#12, PROJ-42\nRefs: #12\nCloses: #1"
        );
    }
}
