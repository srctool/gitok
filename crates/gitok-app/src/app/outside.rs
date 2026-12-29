//! Membuka repo di program lain, dan folder yang diseret dari program lain.

use crate::i18n::controls;
use std::path::{Path, PathBuf};

use gpui_kit::{
    App, AppContext as _, Context, DragMoveEvent, ExternalPaths, InteractiveElement as _,
    IntoElement, ParentElement as _, PlatformInput, SharedString, StatefulInteractiveElement as _,
    Styled as _, Task, Window,
    assets::IconName,
    component::{ActiveTheme as _, h_flex},
    div, px,
};

use super::{Gitok, notice::Notice};
use crate::{
    components::icon_button,
    platform::programs::{self, Kind, Program},
};

/// Terminal dan editor yang terpasang di komputer ini.
pub(super) struct Outside {
    terminals: Vec<&'static Program>,
    editors: Vec<&'static Program>,
    search: Task<()>,
    pub(super) comparisons: Vec<tempfile::TempDir>,
}

impl Outside {
    pub(super) fn new() -> Self {
        Self {
            terminals: Vec::new(),
            editors: Vec::new(),
            search: Task::ready(()),
            comparisons: Vec::new(),
        }
    }

    pub(super) fn installed(&self, kind: Kind) -> &[&'static Program] {
        match kind {
            Kind::Terminal => &self.terminals,
            Kind::Editor => &self.editors,
        }
    }
}

/// Setelah tombol keyboard ditekan, GPUI menganggap tidak ada yang ditunjuk
/// sampai mouse bergerak di jendela. Seretan dari program lain tidak dihitung,
/// sehingga foldernya akan diabaikan tanpa ini.
pub(super) fn notice_drag(event: &DragMoveEvent<ExternalPaths>, window: &mut Window, cx: &mut App) {
    if window.last_input_was_keyboard() {
        let moved = PlatformInput::MouseMove(event.event.clone());
        window.defer(cx, move |window, cx| {
            window.dispatch_event(moved, cx);
        });
    }
}

impl Gitok {
    /// Cari lagi, karena bisa baru saja dipasang.
    pub(super) fn look_for_programs(&mut self, cx: &mut Context<Self>) {
        let search =
            cx.background_spawn(async { (Kind::Terminal.installed(), Kind::Editor.installed()) });
        self.outside.search = cx.spawn(async move |this, cx| {
            let (terminals, editors) = search.await;
            let _ = this.update(cx, |this, cx| {
                this.outside.terminals = terminals;
                this.outside.editors = editors;
                cx.notify();
            });
        });
    }

    /// Pilihan pengguna. Bila belum memilih, atau pilihannya sudah tidak
    /// terpasang, yang pertama ditemukan.
    pub(super) fn chosen_program(&self, kind: Kind) -> Option<&'static Program> {
        let installed = self.outside.installed(kind);
        let chosen = self.settings.program(kind);
        let chosen = installed.iter().find(|program| Some(program.id) == chosen);
        chosen.or_else(|| installed.first()).copied()
    }

    pub(super) fn open_outside(
        &mut self,
        program: &'static Program,
        folder: PathBuf,
        cx: &mut Context<Self>,
    ) {
        let opening = cx.background_spawn(async move { program.open(&folder) });
        self.report_opening(opening, cx);
    }

    fn show_files(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        let target = folder.clone();
        let check =
            cx.background_spawn(
                async move { programs::no_file_manager(&target).map_or(Ok(()), Err) },
            );
        let opening = cx.spawn(async move |_, cx| {
            check.await?;
            #[cfg(all(unix, not(target_os = "macos")))]
            if std::env::var_os("FLATPAK_ID").is_some() {
                return cx
                    .background_spawn({
                        let folder = folder.clone();
                        async move { programs::reveal(&folder) }
                    })
                    .await;
            }
            cx.update(|cx| cx.open_with_system(&folder));
            Ok(())
        });
        self.report_opening(opening, cx);
    }

    /// Hanya kegagalannya yang disebut: programnya sendiri tampil di layar.
    pub(super) fn report_opening(
        &mut self,
        opening: Task<Result<(), String>>,
        cx: &mut Context<Self>,
    ) {
        self.clear_news();
        cx.notify();
        let report = cx.spawn(async move |this, cx| {
            if let Err(reason) = opening.await {
                let _ = this.update(cx, |this, cx| {
                    this.notice = Some(Notice::from(reason));
                    cx.notify();
                });
            }
        });
        report.detach();
    }

    /// Tombol di sebelah nama repo.
    pub(super) fn render_outside(&self, repo: &Path, cx: &mut Context<Self>) -> impl IntoElement {
        let folder = repo.to_owned();
        let files = icon_button("show-files", IconName::FolderOpen, programs::SHOW_FILES, cx)
            .on_click(cx.listener(move |this, _, _, cx| this.show_files(folder.clone(), cx)));
        let programs = Kind::ALL.into_iter().filter_map(|kind| {
            let program = self.chosen_program(kind)?;
            let (id, icon) = match kind {
                Kind::Terminal => ("open-terminal", IconName::SquareTerminal),
                Kind::Editor => ("open-editor", IconName::CodeXml),
            };
            let label = SharedString::from(format!("Open in {}", program.name));
            let folder = repo.to_owned();
            let button =
                icon_button(id, icon, label, cx).on_click(cx.listener(move |this, _, _, cx| {
                    this.open_outside(program, folder.clone(), cx)
                }));
            Some(button)
        });
        let programs = programs.collect::<Vec<_>>();
        h_flex()
            .flex_none()
            .gap(px(2.))
            .child(files)
            .children(programs)
    }

    /// Buka folder yang dijatuhkan ke jendela. Untuk file, folder tempatnya. Bila
    /// lebih dari satu, yang pertama.
    pub(super) fn open_dropped(
        &mut self,
        dropped: &ExternalPaths,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(path) = dropped.paths().first().cloned() else {
            return;
        };
        let opening = cx.spawn_in(window, async move |this, cx| {
            let folder = cx.background_spawn(async move {
                match path.parent() {
                    Some(parent) if path.is_file() => parent.to_owned(),
                    _ => path,
                }
            });
            let folder = folder.await;
            let _ = this.update_in(cx, |this, window, cx| this.open(folder, None, window, cx));
        });
        self.navigation.open_project_later(opening);
    }

    /// Hanya terlihat selama file atau folder diseret di atas jendela.
    pub(super) fn render_drop_target(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        div()
            .invisible()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(theme.background.opacity(0.9))
            .border_2()
            .border_color(theme.info)
            .child(controls::DROP_FOLDER_HINT)
            .drag_over::<ExternalPaths>(|style, _, _, _| style.visible())
    }
}
