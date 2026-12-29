//! Satu folder pilihan selama proyek aktif. Hasil pindai hanya usulan.
use super::{Gitok, repositories::short_path};
use crate::components::{button, hint};
use crate::i18n::controls;
use crate::i18n::review as review_text;
use gitok_core::{Cancel, scan_repositories};
use gpui_kit::{
    AnyElement, AppContext as _, Context, IntoElement, ParentElement as _, PathPromptOptions,
    StatefulInteractiveElement as _, Styled as _, Task, Window,
    component::{WindowExt as _, h_flex},
};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

pub(super) struct Discovery {
    folder: PathBuf,
    anchor: PathBuf,
    pub(super) found: Vec<PathBuf>,
    problem: Option<String>,
    cancel: Cancel,
    _task: Task<()>,
}

impl Drop for Discovery {
    fn drop(&mut self) {
        self.cancel.request();
    }
}

impl Gitok {
    pub(super) fn choose_watch(&mut self, repo: &Path, cx: &mut Context<Self>) {
        let Some(anchor) = self
            .project
            .workspace()
            .and_then(|ws| ws.root_for(repo))
            .map(Path::to_owned)
        else {
            return;
        };
        let choice = cx.prompt_for_paths(PathPromptOptions {
            directories: true,
            files: false,
            multiple: false,
            prompt: Some(review_text::WATCH_FOLDER_TITLE.into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(result) = choice.await else { return };
            let _ = this.update(cx, |app, cx| {
                if !app.project.contains(&anchor) {
                    return;
                }
                match result {
                    Ok(Some(paths)) => {
                        if let Some(folder) = paths.into_iter().next() {
                            app.watch_folder(anchor, folder, Duration::from_secs(30), cx);
                        }
                    }
                    Err(e) => {
                        app.notice = Some(e.to_string().into());
                        cx.notify();
                    }
                    _ => {}
                }
            });
        })
        .detach();
    }

    pub(super) fn watch_folder(
        &mut self,
        anchor: PathBuf,
        folder: PathBuf,
        interval: Duration,
        cx: &mut Context<Self>,
    ) {
        let cancel = Cancel::default();
        let stop = cancel.clone();
        let root = folder.clone();
        let task = cx.spawn(async move |this, cx| {
            loop {
                let path = root.clone();
                let cancel = stop.clone();
                let result = cx
                    .background_spawn(async move { scan_repositories(&path, &cancel) })
                    .await;
                if stop.is_requested() {
                    break;
                }
                if this
                    .update(cx, |app, cx| {
                        let (found, problem) = match result {
                            Ok(scan) => (
                                scan.roots
                                    .into_iter()
                                    .filter(|p| !app.project.contains(p))
                                    .collect(),
                                (scan.skipped > 0)
                                    .then(|| format!("Skipped {} folders", scan.skipped)),
                            ),
                            Err(e) => (Vec::new(), Some(e.to_string())),
                        };
                        if let Some(watch) = &mut app.project.discovery
                            && (watch.found != found || watch.problem != problem)
                        {
                            watch.found = found;
                            watch.problem = problem;
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
                cx.background_executor().timer(interval).await;
            }
        });
        self.project.discovery = Some(Discovery {
            folder,
            anchor,
            found: vec![],
            problem: None,
            cancel,
            _task: task,
        });
        cx.notify();
    }

    pub(super) fn review_discovery(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.has_active_dialog(cx) || self.operations.is_closing() {
            return;
        }
        let Some(watch) = &self.project.discovery else {
            return;
        };
        let group = self.sidebar.group_for(&watch.anchor);
        let found = watch
            .found
            .iter()
            .filter(|p| !self.project.contains(p))
            .cloned()
            .collect::<Vec<_>>();
        if found.is_empty() {
            return;
        }
        self.add_repository(window, cx);
        if let Some(view) = self.workspace_editor.as_ref().and_then(|v| v.upgrade()) {
            view.update(cx, |editor, cx| editor.suggest(found, group, cx));
        }
    }

    pub(super) fn discovery_row(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let watch = self.project.discovery.as_ref()?;
        let n = watch
            .found
            .iter()
            .filter(|p| !self.project.contains(p))
            .count();
        let title = if n > 0 {
            format!("Review {n} new")
        } else if watch.problem.is_some() {
            review_text::SCAN_WARNING.into()
        } else {
            review_text::WATCHING.into()
        };
        let mut tip = format!(
            "Watching {} every 30 seconds until you switch projects.",
            short_path(&watch.folder)
        );
        if let Some(problem) = &watch.problem {
            tip.push_str(&format!(" {problem}"));
        }
        Some(
            h_flex()
                .gap_1()
                .flex_none()
                .child(hint(
                    button("review-detected", title, n > 0, cx).on_click(
                        cx.listener(|app, _, window, cx| app.review_discovery(window, cx)),
                    ),
                    tip,
                ))
                .child(
                    button("stop-folder", controls::STOP, true, cx).on_click(cx.listener(
                        |app, _, _, cx| {
                            app.project.discovery = None;
                            cx.notify();
                        },
                    )),
                )
                .into_any_element(),
        )
    }
}
