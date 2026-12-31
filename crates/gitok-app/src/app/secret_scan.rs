//! Read-only staged snapshots. Only opted-in repositories run a scanner.
use super::Gitok;
use crate::{
    components::button,
    i18n::{git_tools as text, navigation, preferences},
};
use gitok_core::{
    Cancel,
    git_tools::{BETTERLEAKS, secrets},
};
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, StatefulInteractiveElement as _, Styled as _, Task, Window,
    component::{ActiveTheme as _, WindowExt as _, dialog::DialogId, v_flex},
    div, px,
};
use std::{collections::BTreeSet, path::PathBuf};

pub(super) struct Results {
    dialog: Option<DialogId>,
    cancel: Cancel,
    task: Option<Task<()>>,
    pub(super) reports: Vec<(PathBuf, Result<secrets::Scan, &'static str>)>,
    pub(super) disabled: usize,
    total: usize,
}

impl Drop for Results {
    fn drop(&mut self) {
        self.cancel.request();
    }
}

impl Gitok {
    pub(super) fn scan_staged(
        &mut self,
        repos: BTreeSet<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Results>> {
        if repos.is_empty() || window.has_active_dialog(cx) || self.operations.is_closing() {
            return None;
        }
        let total = repos.len();
        let owner = cx.entity().downgrade();
        let view = cx.new(|cx: &mut Context<Results>| {
            let cancel = Cancel::default();
            let stop = cancel.clone();
            let task = cx.spawn(async move |view, cx| {
                for repo in repos {
                    if stop.is_requested() {
                        return;
                    }
                    let Ok(scanner) = owner.update(cx, |app, _| {
                        app.project.workspace()?.find(&repo)?;
                        app.settings.tool(&repo, BETTERLEAKS).map(PathBuf::from)
                    }) else {
                        return;
                    };
                    let Some(scanner) = scanner else {
                        let _ = view.update(cx, |v, cx| {
                            v.disabled += 1;
                            cx.notify();
                        });
                        continue;
                    };
                    let path = repo.clone();
                    let check = stop.clone();
                    let report = cx
                        .background_spawn(async move { secrets::staged(&path, &scanner, &check) })
                        .await;
                    if stop.is_requested() {
                        return;
                    }
                    if view
                        .update(cx, |v, cx| {
                            v.reports.push((repo, report));
                            cx.notify();
                        })
                        .is_err()
                    {
                        return;
                    }
                }
                let _ = view.update(cx, |v, cx| {
                    v.task = None;
                    cx.notify();
                });
            });
            Results {
                dialog: None,
                cancel,
                task: Some(task),
                reports: vec![],
                disabled: 0,
                total,
            }
        });
        let content = view.clone();
        let id = window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .centered()
                .width(px(610.))
                .title(text::SCAN)
                .child(content.clone())
        });
        view.update(cx, |view, _| view.dialog = Some(id));
        Some(view)
    }
}

impl Render for Results {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let busy = self.task.is_some();
        let mut body = v_flex()
            .id("secret-scan-results")
            .max_h(px(345.))
            .overflow_y_scroll()
            .gap_2()
            .text_sm();
        for (repo, result) in &self.reports {
            body = body.child(div().child(repo.display().to_string()));
            match result {
                Err(message) => {
                    body = body.child(div().text_color(cx.theme().danger).child(*message))
                }
                Ok(scan) => {
                    body = body.child(text::scan_summary(
                        scan.files,
                        scan.skipped,
                        scan.findings.len(),
                    ));
                    for finding in scan.findings.iter().take(100) {
                        body = body.child(div().text_color(cx.theme().danger).child(format!(
                            "{}:{} · {}",
                            finding.path.display(),
                            finding.line,
                            finding.kind
                        )));
                    }
                    if scan.findings.len() > 100 {
                        body = body.child(text::LIMITED);
                    }
                }
            }
        }
        if self.disabled > 0 {
            body = body.child(
                div()
                    .text_color(cx.theme().warning)
                    .child(text::disabled_scans(self.disabled)),
            );
        }
        if busy {
            body = body.child(text::scanning(
                self.reports.len() + self.disabled,
                self.total,
            ));
        }
        v_flex().gap_3().child(text::SCAN_SCOPE).child(body).child(
            button(
                "close-scan",
                if busy {
                    navigation::CANCEL
                } else {
                    preferences::CLOSE
                },
                true,
                cx,
            )
            .on_click(cx.listener(|view, _, window, cx| {
                view.cancel.request();
                if let Some(id) = view.dialog.take() {
                    window.close_dialog_by_id(id, cx);
                }
            })),
        )
    }
}
