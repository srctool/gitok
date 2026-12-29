//! Laporan hanya memuat bidang yang aman. Jangan serialisasi Event secara utuh:
//! step, misalnya, dapat berisi nama branch milik pengguna.
use super::{ActivityView, Event, button};
use gpui_kit::{
    AppContext as _, ClipboardItem, Context, Div, SharedString, Stateful,
    StatefulInteractiveElement as _,
};
use std::{
    io::{self, Write as _},
    path::Path,
};

#[derive(Clone)]
pub(in crate::app) struct Report {
    pub(in crate::app) text: SharedString,
}

impl Report {
    pub(super) fn new(events: &[Event]) -> Self {
        let rows = events
            .iter()
            .map(|event| {
                serde_json::json!({
                    "time": event.time,
                    "operation": event.operation,
                    "duration_ms": event.duration_ms,
                    "result": event.result,
                })
            })
            .collect::<Vec<_>>();
        Self {
            text: serde_json::to_string_pretty(&rows)
                .expect("diagnostic fields are JSON values")
                .into(),
        }
    }

    pub(in crate::app) fn clipboard(&self) -> ClipboardItem {
        ClipboardItem::new_string(self.text.to_string())
    }

    pub(in crate::app) fn save(&self, path: &Path) -> io::Result<()> {
        let mut file = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
        file.write_all(self.text.as_bytes())?;
        file.persist_noclobber(path)?;
        Ok(())
    }
}

impl ActivityView {
    pub(super) fn export_buttons(&self, cx: &mut Context<Self>) -> [Stateful<Div>; 2] {
        let copy = button("copy-diagnostics", "Copy JSON", true, cx).on_click(cx.listener(
            |view, _, _, cx| {
                if let Some(report) = &view.report {
                    cx.write_to_clipboard(report.clipboard());
                    view.feedback = Some("Copied the previewed JSON.".into());
                    cx.notify();
                }
            },
        ));
        let save = button("export-diagnostics", "Save JSON…", true, cx).on_click(cx.listener(
            |view, _, _, cx| {
                let Some(report) = view.report.clone() else {
                    return;
                };
                let home = std::env::home_dir().unwrap_or_else(std::env::temp_dir);
                let choice = cx.prompt_for_new_path(&home, Some("gitok-diagnostics.json"));
                cx.spawn(async move |this, cx| {
                    let message = match choice.await {
                        Ok(Ok(Some(path))) => {
                            match cx.background_spawn(async move { report.save(&path) }).await {
                                Ok(()) => "Saved the previewed JSON.".to_owned(),
                                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                                    "File already exists. Choose a new name.".to_owned()
                                }
                                Err(e) => format!("Could not save diagnostics. {e}"),
                            }
                        }
                        Ok(Ok(None)) | Err(_) => return,
                        Ok(Err(e)) => format!("Could not choose a file. {e}"),
                    };
                    let _ = this.update(cx, |view, cx| {
                        if view.report.is_some() {
                            view.feedback = Some(message);
                            cx.notify();
                        }
                    });
                })
                .detach();
            },
        ));
        [copy, save]
    }
}
