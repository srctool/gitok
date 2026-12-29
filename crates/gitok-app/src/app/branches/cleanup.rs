use super::*;
use crate::i18n::cleanup as text;
use gitok_core::Cleanup;

pub(in crate::app) struct Review {
    owner: WeakEntity<Gitok>,
    repo: PathBuf,
    dialog: Option<DialogId>,
    data: Option<Result<Cleanup, String>>,
    selected: Option<usize>,
}

impl Gitok {
    pub(in crate::app) fn cleanup(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Review>> {
        if window.has_active_dialog(cx) {
            return None;
        }
        let repo = self.navigation.repo()?.clone();
        let owner = cx.entity().downgrade();
        let view = cx.new(|_| Review {
            owner,
            repo: repo.clone(),
            dialog: None,
            data: None,
            selected: None,
        });
        let content = view.clone();
        let id = window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .title(text::TITLE)
                .centered()
                .width(px(610.))
                .child(content.clone())
        });
        view.update(cx, |v, cx| {
            v.dialog = Some(id);
            cx.spawn(async move |this, cx| {
                let result = cx
                    .background_spawn(async move { Cleanup::read(&repo) })
                    .await;
                let _ = this.update(cx, |v, cx| {
                    v.data = Some(result.map_err(|e| e.to_string()));
                    cx.notify()
                });
            })
            .detach();
        });
        Some(view)
    }
}

impl Review {
    #[cfg(not(feature = "production"))]
    pub(in crate::app) fn review_named(&mut self, name: &str, cx: &mut Context<Self>) -> bool {
        self.selected = self
            .data
            .as_ref()
            .and_then(|r| r.as_ref().ok())
            .and_then(|d| {
                d.candidates
                    .iter()
                    .position(|c| c.branch.name == name && c.merged)
            });
        cx.notify();
        self.selected.is_some()
    }
    pub(in crate::app) fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(Ok(data)), Some(ix), Some(id)) = (&self.data, self.selected, self.dialog) else {
            return;
        };
        let Some(row) = data.candidates.get(ix).filter(|r| r.merged) else {
            return;
        };
        let action = Action::Cleanup(Box::new(row.clone()));
        let _ = self.owner.update(cx, |app, cx| {
            if app.navigation.repo() != Some(&self.repo) {
                return;
            }
            self.dialog = None;
            window.close_dialog_by_id(id, cx);
            app.act(self.repo.clone(), action, window, cx);
        });
    }
}
impl Render for Review {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = v_flex().text_sm().gap_2();
        let data = match &self.data {
            None => return body.child(controls::LOADING),
            Some(Err(e)) => return body.child(e.clone()),
            Some(Ok(d)) => d,
        };
        let fetch = data.fetched.and_then(|t| t.elapsed().ok()).map_or_else(
            || review_text::LAST_FETCH_UNKNOWN.to_owned(),
            |age| review_text::fetched_ago(age.as_secs()),
        );
        body = body.child(text::heading(&data.base, &fetch));
        if data.candidates.is_empty() {
            return body.child(text::EMPTY);
        }
        if let Some(ix) = self.selected {
            let row = &data.candidates[ix];
            return body
                .child(text::question(&row.branch.name, &data.base))
                .child(
                    h_flex()
                        .gap_2()
                        .justify_end()
                        .child(button("keep", text::KEEP, true, cx).on_click(cx.listener(
                            |view, _, _, cx| {
                                view.selected = None;
                                cx.notify()
                            },
                        )))
                        .child(
                            primary_button("confirm-cleanup", text::CONFIRM, true, cx).on_click(
                                cx.listener(|view, _, window, cx| view.submit(window, cx)),
                            ),
                        ),
                );
        }
        let mut list = v_flex()
            .id("cleanup-list")
            .max_h(window.viewport_size().height * 0.57)
            .overflow_y_scroll()
            .gap_2();
        for (ix, row) in data.candidates.iter().enumerate() {
            let mut tags = vec![];
            if row.merged {
                tags.push(text::MERGED)
            }
            if row.gone {
                tags.push(text::GONE)
            }
            if row.inactive {
                tags.push(text::INACTIVE)
            }
            list = list.child(text::summary(&row.branch.name, &row.branch.updated, &tags));
            for commit in row.pending.iter().take(5) {
                list = list.child(div().pl_2().child(format!(
                    "{}  {}",
                    commit.short_oid(),
                    commit.subject
                )));
            }
            if row.pending.len() > 5 {
                list = list.child(text::MORE)
            }
            if row.merged {
                list = list.child(h_flex().child(
                    button(("review-delete", ix), text::REVIEW, true, cx).on_click(cx.listener(
                        move |view, _, _, cx| {
                            view.selected = Some(ix);
                            cx.notify()
                        },
                    )),
                ));
            }
        }
        body.child(list)
    }
}
