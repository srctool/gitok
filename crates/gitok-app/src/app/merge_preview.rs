//! Persetujuan berlaku untuk dua commit yang terlihat saat dialog dibuka.
use super::{Gitok, queue::Action};
use crate::components::{button, primary_button};
use crate::i18n::controls;
use crate::i18n::operations as operations_text;
use gitok_core::{BranchEntry, MergePreview};
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, StatefulInteractiveElement as _, Styled as _, Task, WeakEntity, Window,
    component::{WindowExt as _, dialog::DialogId, h_flex, v_flex},
    div,
    prelude::FluentBuilder as _,
    px,
};
use std::path::PathBuf;

pub(super) struct Review {
    owner: WeakEntity<Gitok>,
    repo: PathBuf,
    source: BranchEntry,
    into: String,
    dialog: Option<DialogId>,
    pub(super) preview: Option<MergePreview>,
    pub(super) task: Option<Task<()>>,
    pub(super) note: Option<String>,
}

impl Gitok {
    pub(super) fn preview_merge(
        &self,
        source: BranchEntry,
        into: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Review>> {
        if window.has_active_dialog(cx) || self.operations.is_closing() {
            return None;
        }
        let repo = self.navigation.repo()?.clone();
        let owner = cx.weak_entity();
        let view = cx.new(|_| Review {
            owner,
            repo,
            source,
            into,
            dialog: None,
            preview: None,
            task: None,
            note: None,
        });
        let content = view.clone();
        let id = window.open_dialog(cx, move |d, _, _| {
            d.title(controls::MERGE_PREVIEW)
                .width(px(620.))
                .centered()
                .overlay_closable(false)
                .child(content.clone())
        });
        view.update(cx, |v, cx| {
            v.dialog = Some(id);
            v.check(false, window, cx);
        });
        Some(view)
    }
}

impl Review {
    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.task = None;
        if let Some(id) = self.dialog.take() {
            window.close_dialog_by_id(id, cx);
        }
    }

    pub(super) fn check(&mut self, approve: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.task.is_some() || self.dialog.is_none() || (approve && self.preview.is_none()) {
            return;
        }
        let repo = self.repo.clone();
        let source = self.source.clone();
        let into = self.into.clone();
        self.note = None;
        let pending =
            cx.background_spawn(async move { gitok_core::preview_merge(&repo, &source, &into) });
        self.task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = pending.await;
            let _ = this.update_in(cx, |v, window, cx| {
                v.task = None;
                if v.dialog.is_none() {
                    return;
                }
                match result {
                    Err(e) => {
                        v.preview = None;
                        v.note = Some(format!("Cannot preview this merge. {e}"));
                    }
                    Ok(next) if approve && v.preview.as_ref() == Some(&next) => {
                        let action = Action::Merge {
                            source: v.source.clone(),
                            into: v.into.clone(),
                            tips: next.tips,
                        };
                        v.close(window, cx);
                        let _ = v
                            .owner
                            .update(cx, |app, cx| app.act(v.repo.clone(), action, window, cx));
                    }
                    Ok(next) => {
                        if approve {
                            let reason = operations_text::MERGE_STALE;
                            v.note = Some(reason.into());
                        }
                        v.preview = Some(next);
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
}

impl Render for Review {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let idle = self.task.is_none();
        let mut body = v_flex()
            .gap_2()
            .text_sm()
            .child(format!("Merge {} into {}", self.source.name, self.into))
            .child(controls::MERGE_PREVIEW_SCOPE);
        if let Some(note) = &self.note {
            body = body.child(note.clone());
        }
        let mut label = crate::i18n::preferences::MERGE;
        if let Some(p) = &self.preview {
            body = body.child(format!(
                "{} at {}  →  {} at {}",
                self.source.name,
                &p.tips[1][..8],
                self.into,
                &p.tips[0][..8]
            ));
            let summary = match (p.incoming, p.local) {
                (0, _) => operations_text::ALREADY_MERGED.to_owned(),
                (incoming, 0) => format!("Fast-forward possible · {incoming} incoming"),
                (incoming, local) => {
                    format!("Diverged histories · {incoming} incoming · {local} local")
                }
            };
            body = body.child(summary);
            let mut list = v_flex()
                .id("merge-paths")
                .max_h(px(265.))
                .overflow_y_scroll()
                .gap_1();
            if p.has_conflicts {
                label = operations_text::MERGE_AND_RESOLVE;
                body = body.child(controls::MERGE_CONFLICTS);
                list = list
                    .child(format!("Conflicting paths ({})", p.conflicts.len()))
                    .children(
                        p.conflicts
                            .iter()
                            .map(|path| div().flex_none().child(path.display().to_string())),
                    );
            } else {
                body = body.child(controls::MERGE_CLEAN);
            }
            list = list
                .child(format!(
                    "Changes compared with {} ({})",
                    self.into,
                    p.changed.len()
                ))
                .children(
                    p.changed
                        .iter()
                        .map(|path| div().flex_none().child(path.display().to_string())),
                );
            body = body.child(list);
        }
        if !idle {
            body = body.child(controls::CHECKING_BOTH_BRANCHES);
        }
        let ready = idle && self.preview.is_some();
        body.child(
            h_flex()
                .justify_end()
                .gap_2()
                .child(
                    button("cancel-merge", crate::i18n::navigation::CANCEL, true, cx)
                        .on_click(cx.listener(|v, _, w, cx| v.close(w, cx))),
                )
                .child(
                    button("refresh-merge", crate::i18n::navigation::REFRESH, idle, cx)
                        .when(idle, |b| {
                            b.on_click(cx.listener(|v, _, w, cx| v.check(false, w, cx)))
                        }),
                )
                .child(
                    primary_button("approve-merge", label, ready, cx).when(ready, |b| {
                        b.on_click(cx.listener(|v, _, w, cx| v.check(true, w, cx)))
                    }),
                ),
        )
    }
}
