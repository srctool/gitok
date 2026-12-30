use super::{Gitok, compare::Range, operations::typed};
use crate::{
    components::{button, primary_button},
    i18n::{controls, range_diff as text},
};
use gitok_core::range_diff::{Kind, Series};
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, StatefulInteractiveElement as _, Styled as _, Task, WeakEntity, Window,
    component::{
        ActiveTheme as _, WindowExt as _,
        dialog::DialogId,
        h_flex,
        input::{Input, InputState},
        v_flex,
    },
    div,
};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Weak},
};

#[derive(Default)]
pub(super) struct Recent {
    session: Weak<()>,
    by_repo: HashMap<PathBuf, [String; 4]>,
}
impl Recent {
    pub(super) fn record(&mut self, repo: &Path, session: &Arc<()>, bounds: [String; 4]) {
        let current = Arc::downgrade(session);
        if !self.session.ptr_eq(&current) {
            self.by_repo.clear();
            self.session = current;
        }
        self.by_repo.insert(repo.to_owned(), bounds);
    }
    fn get(&self, repo: &Path, session: &Arc<()>) -> Option<[String; 4]> {
        if !self.session.ptr_eq(&Arc::downgrade(session)) {
            return None;
        }
        self.by_repo.get(repo).cloned()
    }
}

pub(super) struct Panel {
    repo: PathBuf,
    session: Arc<()>,
    owner: WeakEntity<Gitok>,
    id: Option<DialogId>,
    fields: [Entity<InputState>; 4],
    last: Option<[String; 4]>,
    task: Option<Task<()>>,
    pub(super) series: Option<Arc<Series>>,
    expanded: Option<usize>,
    pub(super) message: Option<String>,
}

impl Gitok {
    pub(super) fn range_diff(
        &self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Panel>> {
        self.compare_series(None, w, cx)
    }
    pub(super) fn compare_series(
        &self,
        tips: Option<[String; 2]>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Panel>> {
        if w.has_active_dialog(cx) || self.operations.is_closing() {
            return None;
        }
        let repo = self.navigation.repo()?.clone();
        let session = self.project.session.clone();
        let owner = cx.weak_entity();
        let last = self.rebases.get(&repo, &session);
        let initial = if let Some([before, after]) = tips {
            [String::new(), before, String::new(), after]
        } else {
            last.clone().unwrap_or_else(|| {
                [
                    String::new(),
                    "ORIG_HEAD".into(),
                    String::new(),
                    "HEAD".into(),
                ]
            })
        };
        let panel = cx.new(|cx| {
            let fields = initial.map(|s| {
                let input = cx.new(|cx| InputState::new(w, cx));
                input.update(cx, |f, cx| f.set_value(s, w, cx));
                input
            });
            Panel {
                repo,
                owner,
                session,
                id: None,
                fields,
                last,
                task: None,
                series: None,
                expanded: None,
                message: None,
            }
        });
        let content = panel.clone();
        let id = w.open_dialog(cx, move |d, w, _| {
            d.title(text::TITLE)
                .width(w.viewport_size().width * 0.82)
                .centered()
                .child(content.clone())
        });
        panel.update(cx, |p, _| p.id = Some(id));
        Some(panel)
    }
}

impl Panel {
    fn fill(&self, values: &[String; 4], w: &mut Window, cx: &mut Context<Self>) {
        for (input, value) in self.fields.iter().zip(values) {
            input.update(cx, |f, cx| f.set_value(value.clone(), w, cx));
        }
    }
    pub(super) fn review(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.task.is_some() {
            return;
        }
        let repo = self.repo.clone();
        let bounds = self.fields.each_ref().map(|f| typed(f, cx));
        self.message = None;
        self.task = Some(cx.spawn_in(w, async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    Series::read(&repo, bounds.each_ref().map(String::as_str))
                })
                .await;
            let _ = this.update_in(cx, |v, w, cx| {
                v.task = None;
                match result {
                    Ok(series) => {
                        v.fill(&series.bounds, w, cx);
                        v.series = Some(Arc::new(series));
                    }
                    Err(e) => v.message = Some(e.to_string()),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn files(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(series) = self.series.clone() else {
            return;
        };
        if self.task.is_some() {
            return;
        }
        let repo = self.repo.clone();
        self.task = Some(cx.spawn_in(w, async move |this, cx| {
            let pair = cx
                .background_spawn(async move { series.compare(&repo, i) })
                .await;
            let _ = this.update_in(cx, |v, w, cx| {
                v.task = None;
                match pair {
                    Err(e) => v.message = Some(e.to_string()),
                    Ok(pair) => {
                        if let Some(owner) = v.owner.upgrade()
                            && owner.read(cx).navigation.repo() == Some(&v.repo)
                            && Arc::ptr_eq(&owner.read(cx).project.session, &v.session)
                            && let Some(id) = v.id.take()
                        {
                            w.close_dialog_by_id(id, cx);
                            owner.update(cx, |app, cx| {
                                app.open_comparison(
                                    Range {
                                        pair: Arc::new(pair),
                                        filter: Default::default(),
                                    },
                                    cx,
                                )
                            });
                        } else {
                            v.message = Some(text::MOVED.into());
                        }
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
}

impl Render for Panel {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = v_flex()
            .gap_2()
            .text_sm()
            .child(self.repo.display().to_string())
            .children(self.message.clone());
        if self.task.is_some() {
            return body.child(controls::LOADING);
        }
        let Some(series) = &self.series else {
            body = body.child(text::HELP);
            for pair in [0, 2] {
                let mut line = h_flex().gap_2();
                for i in [pair, pair + 1] {
                    line = line.child(
                        v_flex()
                            .min_w_0()
                            .flex_1()
                            .child(text::LABELS[i])
                            .child(Input::new(&self.fields[i]).aria_label(text::LABELS[i])),
                    );
                }
                body = body.child(line);
            }
            let mut actions = h_flex().gap_2().flex_wrap();
            if self.last.is_some() {
                actions = actions.child(button("last", text::LAST, true, cx).on_click(
                    cx.listener(|v, _, w, cx| {
                        if let Some(values) = &v.last {
                            v.fill(values, w, cx);
                            v.message = None;
                            cx.notify();
                        }
                    }),
                ));
            }
            return body.child(
                actions.child(
                    primary_button("review", text::RUN, true, cx)
                        .on_click(cx.listener(|v, _, w, cx| v.review(w, cx))),
                ),
            );
        };
        let [a, b, c, d] = series.bounds.each_ref().map(|s| &s[..10]);
        body = body.child(format!("{a}..{b} → {c}..{d}"));
        let mut list = v_flex()
            .id("series")
            .gap_2()
            .max_h(w.viewport_size().height * 0.50)
            .overflow_y_scroll();
        for (i, entry) in series.entries.iter().enumerate() {
            let (label, color) = match entry.kind {
                Kind::Same => (text::SAME, cx.theme().muted_foreground),
                Kind::Added => (text::ADDED, cx.theme().success),
                Kind::Dropped => (text::REMOVED, cx.theme().danger),
                Kind::Changed => (text::CHANGED, cx.theme().warning),
            };
            let mut row = h_flex()
                .flex_wrap()
                .gap_2()
                .child(div().text_color(color).child(label));
            let expanded = self.expanded == Some(i);
            if !entry.detail.is_empty() {
                row = row.child(
                    button(
                        ("detail", i),
                        if expanded { text::HIDE } else { text::DETAIL },
                        true,
                        cx,
                    )
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.expanded = (!expanded).then_some(i);
                        cx.notify();
                    })),
                );
            }
            if entry.pair().is_some_and(|(a, b)| a != b) {
                row = row.child(
                    button(("files", i), text::FILES, true, cx)
                        .on_click(cx.listener(move |v, _, w, cx| v.files(i, w, cx))),
                );
            }
            list = list.child(row).child(entry.header.clone());
            if expanded {
                list = list.child(entry.detail.clone());
            }
        }
        body.child(list).child(
            button("back", controls::BACK, true, cx).on_click(cx.listener(|v, _, _, cx| {
                v.expanded = None;
                v.series = None;
                v.message = None;
                cx.notify();
            })),
        )
    }
}
