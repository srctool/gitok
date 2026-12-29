//! Ringkas repo yang sudah dibaca, satu baris per path tanpa duplikat pin.
use super::*;
use crate::components::choice;
use crate::i18n::controls;
use gpui_kit::{
    AppContext as _, Entity, Render, WeakEntity,
    component::{WindowExt as _, dialog::DialogId},
};
use std::collections::HashSet;

pub(in crate::app) struct Dashboard {
    owner: WeakEntity<Gitok>,
    project: PathBuf,
    id: Option<DialogId>,
    selected: HashSet<PathBuf>,
}

impl Gitok {
    pub(in crate::app) fn dashboard(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Dashboard>> {
        let project = self.project.root()?.to_owned();
        if window.has_active_dialog(cx) {
            return None;
        }
        let owner = cx.entity();
        let view = cx.new(|cx| {
            cx.observe(&owner, |_: &mut Dashboard, _, cx| cx.notify())
                .detach();
            Dashboard {
                owner: owner.downgrade(),
                project,
                id: None,
                selected: HashSet::new(),
            }
        });
        let content = view.clone();
        let id = window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .title(crate::i18n::navigation::REPOSITORY_DASHBOARD)
                .centered()
                .width(px(690.))
                .child(content.clone())
        });
        view.update(cx, |view, _| view.id = Some(id));
        Some(view)
    }
}

impl Dashboard {
    pub(in crate::app) fn toggle(&mut self, path: &Path, cx: &mut Context<Self>) {
        if !self.selected.remove(path) {
            self.selected.insert(path.to_owned());
        }
        cx.notify();
    }

    pub(in crate::app) fn review(
        &mut self,
        batch: Batch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.id.take() else { return };
        window.close_dialog_by_id(id, cx);
        let _ = self.owner.update(cx, |app, cx| {
            app.review_selected(&self.project, batch, Some(&self.selected), window, cx);
        });
    }

    pub(in crate::app) fn open(
        &mut self,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.id.take() else { return };
        window.close_dialog_by_id(id, cx);
        let _ = self.owner.update(cx, |app, cx| {
            if app.project.root() == Some(&self.project) && app.project.contains(path) {
                app.select(path.to_owned(), window, cx);
            }
        });
    }
}

impl Render for Dashboard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(owner) = self.owner.upgrade() else {
            return div().into_any_element();
        };
        let app = owner.read(cx);
        if app.project.root() != Some(&self.project) {
            return div().child(controls::DASHBOARD_STALE).into_any_element();
        }
        let repos = app.project.summaries.clone();
        self.selected.retain(|p| app.project.contains(p));
        let count = |filter| repos.iter().filter(|r| r.counts.matches(filter)).count();
        let totals = format!(
            "{} repositories    ·    {} changed    ·    {} with conflicts    ·    {} unpushed",
            repos.len(),
            count(Filter::Changed),
            count(Filter::Conflicts),
            count(Filter::Unpushed)
        );
        let fetch = app
            .fetch_all_targets()
            .iter()
            .filter(|p| self.selected.contains(*p))
            .count();
        let push = app
            .push_all_targets()
            .iter()
            .filter(|(p, _)| self.selected.contains(p))
            .count();
        let selected = self.selected.clone();
        let list = uniform_list(
            "dashboard",
            repos.len(),
            cx.processor(move |_, range: std::ops::Range<usize>, _, cx| {
                range
                    .map(|i| {
                        let repo = &repos[i];
                        let path = repo.path.clone();
                        let target = path.clone();
                        let checked = selected.contains(&path);
                        let status = match repo.state {
                            SummaryState::Ready { .. } => format!(
                                "{} changed    {} conflicts    ↓{} ↑{}",
                                repo.counts.changes,
                                repo.counts.conflicts,
                                repo.counts.behind,
                                repo.counts.outgoing_label()
                            ),
                            SummaryState::Failed => crate::i18n::operations::UNAVAILABLE.into(),
                            SummaryState::Uninitialized => {
                                crate::i18n::navigation::NOT_INITIALIZED.into()
                            }
                        };
                        let name = format!("{}  ·  {}", repo.name, repo.branch);
                        h_flex()
                            .h(px(46.))
                            .gap_2()
                            .child(
                                choice(
                                    format!("{} {}", if checked { "✓" } else { "○" }, i + 1),
                                    checked,
                                    cx,
                                )
                                .on_click(
                                    cx.listener(move |view, _, _, cx| view.toggle(&target, cx)),
                                ),
                            )
                            .child(
                                ringed(h_flex().id(i))
                                    .pressable(format!("Open {name}, {status}"), cx)
                                    .flex_1()
                                    .min_w_0()
                                    .gap_2()
                                    .px_1()
                                    .rounded_md()
                                    .hover(|row| row.bg(cx.theme().list_hover))
                                    .child(
                                        v_flex()
                                            .flex_1()
                                            .min_w_0()
                                            .child(div().truncate().child(name))
                                            .child(
                                                div()
                                                    .text_size(theme::TINY)
                                                    .truncate()
                                                    .child(short_path(&path)),
                                            ),
                                    )
                                    .child(div().text_size(theme::SMALL).flex_none().child(status))
                                    .on_click(cx.listener(move |view, _, window, cx| {
                                        view.open(&path, window, cx)
                                    })),
                            )
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .h(px(225.));
        v_flex()
            .gap_2()
            .text_sm()
            .child(totals)
            .child(list)
            .child(
                h_flex()
                    .gap_2()
                    .child(format!("{} selected", self.selected.len()))
                    .children(
                        [
                            (Batch::Fetch, crate::i18n::navigation::FETCH, fetch),
                            (Batch::Push, crate::i18n::navigation::PUSH, push),
                        ]
                        .into_iter()
                        .map(|(batch, title, n)| {
                            button(title, format!("Review {title} ({n})"), n > 0, cx).when(
                                n > 0,
                                |btn| {
                                    btn.on_click(cx.listener(move |view, _, window, cx| {
                                        view.review(batch, window, cx)
                                    }))
                                },
                            )
                        }),
                    ),
            )
            .into_any_element()
    }
}
