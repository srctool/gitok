//! Panel di sebelah daftar changes yang menampilkan isi perubahan satu file.

mod images;

use images::Images;
use std::{cell::Cell, rc::Rc};

use gitok_core::{Area, Change, Commit, Diff as Patch, GitError, Hunk, Span};
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, ElementId, Entity, InteractiveElement as _,
    IntoElement, MouseButton, ParentElement as _, Pixels, SharedString, Size,
    StatefulInteractiveElement as _, Styled as _, Task, Window,
    assets::IconName,
    component::{
        ActiveTheme as _, ElementExt as _,
        diff::{Diff, DiffAnnotation, DiffFile, DiffLinePosition, DiffMode, DiffSide, DiffState},
        h_flex,
        resizable::{h_resizable, resizable_panel},
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

use super::{Gitok, queue::Action};
use crate::{
    components::{self, Focuses, ROW, blank, icon_button, waiting_link},
    motion::{Appear, Since},
    platform::shortcuts,
    settings::Panel,
    theme,
};

/// Asal perubahan yang diff-nya dibuka.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Source {
    Area(Area),
    Commit(Commit),
}

/// File yang diff-nya sedang dibuka, selalu milik repo terpilih.
pub(super) struct OpenedFile {
    pub(super) source: Source,
    pub(super) change: Change,
    view: Entity<DiffState>,
    /// Ukuran panel saat terakhir digambar.
    size: Rc<Cell<Size<Pixels>>>,
    /// Yang sedang tampil; `None` sampai pembacaan pertama selesai.
    shown: Option<Shown>,
    /// Saat pembacaan pertama itu selesai.
    since: Option<Since>,
    /// Sisi yang nomor barisnya tidak berubah saat sebagian isi yang tampil
    /// berpindah antara Staged dan Changes.
    steady: DiffSide,
    /// Bagian yang bisa di-stage atau dibuang satu per satu.
    pub(super) parts: Vec<Part>,
    /// Fokus tombol di setiap bagian itu.
    pub(super) toggles: Focuses,
    /// Alasan tidak ada diff yang bisa ditampilkan.
    note: Option<SharedString>,
    load: Task<()>,
}

enum Shown {
    Text(Result<Patch, GitError>),
    Images(Entity<Images>),
}

enum Loaded {
    Text(
        Result<Patch, GitError>,
        Result<Vec<DiffFile>, String>,
        Vec<Hunk>,
    ),
    Images(Images),
}

pub(super) struct Part {
    hunk: Hunk,
    /// Baru saja ditekan, atau isinya sudah berpindah. Tombolnya dibiarkan di
    /// tempatnya sampai diff yang baru datang, supaya isinya tidak bergeser dan
    /// fokus keyboard tidak hilang.
    pub(super) is_busy: bool,
}

fn parse(patch: &Result<Patch, GitError>) -> Result<Vec<DiffFile>, String> {
    match patch {
        Ok(Patch::Patch(patch)) => {
            let files = DiffFile::parse(patch)
                .map_err(|error| format!("This change could not be displayed. {error}"))?;
            if files.is_empty() {
                return Err("The content is the same.".into());
            }
            Ok(files)
        }
        Ok(Patch::TooLarge) => Err("This change is too large to display.".into()),
        Err(error) => Err(error.to_string()),
    }
}

impl Gitok {
    pub(super) fn set_diff_mode(&mut self, mode: DiffMode, cx: &mut Context<Self>) {
        if let Err(error) = self.settings.set_split_diff(mode == DiffMode::Split) {
            self.notice = Some(error.into());
        } else if let Some(opened) = self.navigation.file_mut() {
            opened.view.update(cx, |view, cx| view.set_mode(mode, cx));
        }
        cx.notify();
    }

    /// Buka diff sebuah file, atau tutup bila sudah terbuka.
    pub(super) fn toggle_file(&mut self, source: Source, change: Change, cx: &mut Context<Self>) {
        let shown = self.navigation.tab().file.as_ref();
        if shown.is_some_and(|opened| opened.is(&source, &change)) {
            self.close_file(cx);
        } else {
            self.open_file(source, change, cx);
        }
    }

    /// Yang lama dibuang seluruhnya, juga pembacaannya, jadi isinya tidak
    /// pernah tampil di bawah judul yang baru.
    pub(super) fn open_file(&mut self, source: Source, change: Change, cx: &mut Context<Self>) {
        let mode = if self.settings.split_diff() {
            DiffMode::Split
        } else {
            DiffMode::Unified
        };
        self.navigation.open_file(OpenedFile {
            source,
            change,
            view: cx.new(|cx| DiffState::new([], cx).with_mode(mode)),
            size: Rc::default(),
            shown: None,
            since: None,
            steady: DiffSide::Modified,
            parts: Vec::new(),
            toggles: Focuses::default(),
            note: None,
            load: Task::ready(()),
        });
        self.load_file(cx);
        cx.notify();
    }

    pub(super) fn close_file(&mut self, cx: &mut Context<Self>) {
        if self.navigation.close_file() {
            cx.notify();
        }
    }

    /// Cocokkan dengan status terbaru: ikuti file yang pindah antara Staged dan
    /// Changes, dan tutup bila perubahannya sudah tidak ada.
    pub(super) fn follow_file(&mut self, cx: &mut Context<Self>) {
        let Some(opened) = &self.navigation.tab().file else {
            return;
        };
        // Isi commit tidak pernah berubah.
        let Source::Area(area) = opened.source else {
            return;
        };
        let found = self
            .selected_repo()
            .and_then(|repo| repo.status())
            .and_then(|status| {
                [area, Area::Staged, Area::Unstaged, Area::Conflicts]
                    .into_iter()
                    .find_map(|area| {
                        let change = status
                            .changes(area)
                            .iter()
                            .find(|change| change.path == opened.change.path)?;
                        Some((area, change.clone()))
                    })
            });
        match (found, self.navigation.file_mut()) {
            (Some((area, change)), Some(opened)) => {
                let source = Source::Area(area);
                if opened.source != source {
                    // Bagian yang tampil masih milik sisi yang lama.
                    for part in &mut opened.parts {
                        part.is_busy = true;
                    }
                    // Tombolnya sekarang berarti sebaliknya. Tanpa ini, Enter
                    // berikutnya membatalkan yang baru saja dilakukan.
                    opened.toggles = Focuses::default();
                    opened.source = source;
                }
                opened.change = change;
                self.load_file(cx);
            }
            _ => {
                self.navigation.close_file();
            }
        }
    }

    fn load_file(&mut self, cx: &mut Context<Self>) {
        let repo = self.navigation.repo().cloned();
        let (Some(repo), Some(opened)) = (repo, self.navigation.file_mut()) else {
            return;
        };
        let (source, change) = (opened.source.clone(), opened.change.clone());
        opened.load = cx.spawn(async move |this, cx| {
            let loaded = cx
                .background_spawn(async move {
                    if let Some(images) = Images::load(&repo, &source, &change) {
                        return Loaded::Images(images);
                    }
                    let patch = match &source {
                        Source::Area(area) => gitok_core::diff(&repo, *area, &change),
                        Source::Commit(commit) => gitok_core::commit_diff(&repo, commit, &change),
                    };
                    let files = parse(&patch);
                    let parts = match (&source, &patch) {
                        (Source::Area(area), Ok(Patch::Patch(patch))) => {
                            gitok_core::hunks(*area, &change, patch)
                        }
                        _ => Vec::new(),
                    };
                    Loaded::Text(patch, files, parts)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some(opened) = this.navigation.file_mut() {
                    match loaded {
                        Loaded::Text(patch, files, parts) => {
                            let parts = parts.into_iter().map(|hunk| Part {
                                hunk,
                                is_busy: false,
                            });
                            opened.show(patch, files, parts.collect(), cx);
                        }
                        Loaded::Images(images) => {
                            opened.shown = Some(Shown::Images(images.track(cx)));
                            opened.since.get_or_insert_with(|| Since::now(cx));
                            opened.parts.clear();
                            opened.note = None;
                            opened
                                .view
                                .update(cx, |view, cx| view.set_files(Vec::new(), cx));
                        }
                    }
                    cx.notify();
                }
            });
        });
    }
}

impl OpenedFile {
    pub(super) fn is(&self, source: &Source, change: &Change) -> bool {
        self.source == *source && self.change.path == change.path
    }

    #[cfg(not(feature = "production"))]
    pub(super) fn mode(&self, cx: &App) -> DiffMode {
        self.view.read(cx).mode()
    }

    #[cfg(not(feature = "production"))]
    pub(super) fn has_images(&self) -> bool {
        matches!(self.shown, Some(Shown::Images(_)))
    }

    #[cfg(not(feature = "production"))]
    pub(super) fn image_widths(&self, cx: &App) -> Option<[Option<u32>; 2]> {
        match &self.shown {
            Some(Shown::Images(images)) => Some(images.read(cx).widths()),
            _ => None,
        }
    }

    /// File yang isinya sedang tampil.
    #[cfg(not(feature = "production"))]
    pub(super) fn shown_path(&self, cx: &App) -> Option<SharedString> {
        let files = self.view.read(cx).files();
        files.first().map(|file| file.path().clone())
    }

    /// Fokus berpindah ke bagian berikutnya, yang kini di urutan yang sama,
    /// atau ke yang sebelumnya bila tadi yang terakhir.
    fn replace_parts(&mut self, parts: Vec<Part>) {
        let done = self.parts.iter().position(|part| part.is_busy);
        if let (Some(done), Some(last)) = (done, parts.len().checked_sub(1))
            && done > last
        {
            self.toggles.rename(done, last);
        }
        self.parts = parts;
    }

    fn show(
        &mut self,
        patch: Result<Patch, GitError>,
        files: Result<Vec<DiffFile>, String>,
        parts: Vec<Part>,
        cx: &mut App,
    ) {
        // Dibaca ulang setiap kali jendela aktif; bila isinya sama, posisi
        // gulir dan teks yang dipilih tidak boleh hilang.
        let is_same = matches!(&self.shown, Some(Shown::Text(old)) if old == &patch);
        let steady = match self.source {
            Source::Area(Area::Staged) => DiffSide::Original,
            _ => DiffSide::Modified,
        };
        let side = std::mem::replace(&mut self.steady, steady);
        let first = spans(&self.parts, side).next().map_or(1, |span| span.start);
        self.replace_parts(parts);
        if is_same {
            return;
        }
        self.shown = Some(Shown::Text(patch));
        self.since.get_or_insert_with(|| Since::now(cx));
        let files = match files {
            Ok(files) => {
                self.note = None;
                files
            }
            Err(note) => {
                self.note = Some(note.into());
                Vec::new()
            }
        };
        self.view.update(cx, |view, cx| {
            let top = view.top_visible_line(side);
            view.set_files(files, cx);
            // Di paling atas, judul bagian pertamanya juga harus terlihat.
            if let Some(top) = top.filter(|top| top.line() > first) {
                let line = nearest_line(spans(&self.parts, side), top.line());
                let line = line.unwrap_or(top.line());
                view.scroll_to_line(DiffLinePosition::new(top.path().clone(), side, line), cx);
            }
        });
    }
}

/// Baris yang dimuat setiap bagian di `side`.
fn spans(parts: &[Part], side: DiffSide) -> impl Iterator<Item = Span> {
    let spans = parts.iter().map(move |part| match side {
        DiffSide::Original => part.hunk.old,
        DiffSide::Modified => part.hunk.new,
    });
    spans.filter(|span| span.count > 0)
}

/// Baris `line`, atau yang terdekat sesudahnya bila bagiannya sudah berpindah.
/// Bila tidak ada lagi sesudahnya, yang terakhir.
fn nearest_line(spans: impl Iterator<Item = Span>, line: usize) -> Option<usize> {
    let mut last = None;
    for span in spans {
        let end = span.start + span.count;
        if line < end {
            return Some(line.max(span.start));
        }
        last = Some(end - 1);
    }
    last
}

/// Tindakan untuk satu bagian diff.
#[derive(Clone, Copy)]
pub(super) enum PartAction {
    /// Pindahkan ke sisi lain area stage.
    Toggle,
    Discard,
}

impl Gitok {
    pub(super) fn act_on_part(
        &mut self,
        ix: usize,
        action: PartAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(repo), Some(opened)) = (self.navigation.repo(), &self.navigation.tab().file)
        else {
            return;
        };
        let (Source::Area(area), Some(part)) = (&opened.source, opened.parts.get(ix)) else {
            return;
        };
        // Diff yang baru datang sesaat kemudian; klik ganda jangan sampai
        // mengulanginya.
        if part.is_busy {
            return;
        }
        let (repo, change, hunk) = (repo.clone(), opened.change.clone(), part.hunk.clone());
        let action = match (action, area) {
            (PartAction::Discard, _) => {
                self.discard_part(&change, hunk, window, cx);
                return;
            }
            (PartAction::Toggle, Area::Staged) => Action::UnstageHunk(change, hunk),
            (PartAction::Toggle, _) => Action::StageHunk(change, hunk),
        };
        let is_accepted = self.refusal_of(&repo, &action).is_none();
        if let Some(part) = self
            .navigation
            .file_mut()
            .and_then(|opened| opened.parts.get_mut(ix))
        {
            part.is_busy = is_accepted;
        }
        self.act(repo, action, window, cx);
    }

    /// Diff dengan tombol di bawah setiap bagiannya.
    fn render_diff(&self, opened: &OpenedFile, cx: &Context<Self>) -> Diff {
        let files = opened.view.read(cx).files();
        let path = files.first().map(|file| file.path().clone());
        let bars = opened.parts.iter().enumerate().filter_map(|(ix, part)| {
            let hunk = &part.hunk;
            let (side, span) = if hunk.ends_with_deletion() {
                (DiffSide::Original, hunk.old)
            } else {
                (DiffSide::Modified, hunk.new)
            };
            let line = DiffLinePosition::new(path.clone()?, side, span.start + span.count - 1);
            Some(DiffAnnotation::line(ix, line))
        });
        let toggle = match opened.source {
            Source::Area(Area::Staged) => "Unstage this part",
            _ => "Stage this part",
        };
        let can_discard = opened.source == Source::Area(Area::Unstaged);
        let busy = opened.parts.iter().map(|part| part.is_busy);
        let busy = busy.collect::<Vec<_>>();
        let toggles = opened.toggles.clone();
        let owner = cx.entity().downgrade();
        Diff::new(&opened.view)
            .header_visible(false)
            .sticky_header(false)
            // Panelnya sering sempit; baris panjang lebih baik dilipat daripada
            // digulir ke samping.
            .soft_wrap(true)
            .size_full()
            .annotations(bars.collect::<Vec<_>>())
            .render_annotation(move |bar, _, cx| {
                let ix = match bar.id() {
                    ElementId::Integer(ix) => *ix as usize,
                    _ => usize::MAX,
                };
                let button = |label: &'static str, action: PartAction| {
                    let owner = owner.clone();
                    let is_busy = busy.get(ix).copied().unwrap_or_default();
                    waiting_link(label, label, is_busy, cx).on_click(move |_, window, cx| {
                        let _ = owner.update(cx, |this, cx| {
                            this.act_on_part(ix, action, window, cx);
                        });
                    })
                };
                h_flex()
                    // Tanpa ini klik di sini dianggap awal seleksi teks, dan
                    // diff merebut fokus dari dialog yang baru dibuka.
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    // Komponen diff memberi jarak untuk komentar yang panjang;
                    // di sini cukup setinggi satu baris daftar.
                    .my(px(-9.))
                    .justify_end()
                    .gap_2()
                    .when(can_discard, |this| {
                        this.child(button("Discard this part", PartAction::Discard))
                    })
                    .child(button(toggle, PartAction::Toggle).track_focus(&toggles.of(ix, cx)))
            })
    }

    /// Daftar file, dan diff di sebelahnya bila ada yang dibuka.
    pub(super) fn render_files(&self, list: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        let Some(opened) = &self.navigation.tab().file else {
            return list;
        };
        h_resizable("file")
            .with_state(&self.file_panels)
            .child(self.panel(Panel::Files).child(list))
            .child(resizable_panel().child(self.render_file(opened, cx)))
            .into_any_element()
    }

    fn render_file(&self, opened: &OpenedFile, cx: &mut Context<Self>) -> AnyElement {
        let files = opened.view.read(cx).files();
        let count = |lines: fn(&DiffFile) -> usize| files.iter().map(lines).sum::<usize>();
        let (additions, deletions) = (count(DiffFile::additions), count(DiffFile::deletions));
        let theme = cx.theme();
        let content = match (&opened.note, &opened.shown) {
            (Some(note), _) => blank(note.clone(), cx).into_any_element(),
            // Hampir selalu selesai dalam sekejap; tulisan sementara hanya
            // akan berkedip.
            (None, None) => div().into_any_element(),
            (None, Some(Shown::Images(images))) => images.read(cx).render(cx).into_any_element(),
            (None, Some(Shown::Text(_))) => {
                let size = opened.size.clone();
                div()
                    .size_full()
                    .child(self.render_diff(opened, cx))
                    // Diff melipat baris memakai lebar dari gambar sebelumnya,
                    // lalu minta digambar ulang selagi menggambar, dan
                    // permintaan itu dibuang GPUI. Tanpa ini diff tampak kosong
                    // sampai ada hal lain yang berubah.
                    .on_prepaint(move |bounds, window, _| {
                        if size.replace(bounds.size) != bounds.size {
                            window.on_next_frame(|window, _| window.refresh());
                        }
                    })
                    .into_any_element()
            }
        };
        v_flex()
            .size_full()
            .min_w_0()
            .border_l_1()
            .border_color(theme.border)
            .child(
                h_flex()
                    .flex_none()
                    .h(px(ROW + 6.))
                    .pl_3()
                    .pr_2()
                    .gap_2()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(components::path(&opened.change.path, false, cx))
                    .child(
                        h_flex()
                            .flex_none()
                            .gap_1()
                            .text_size(theme::SMALL)
                            .when(additions > 0, |this| {
                                this.child(
                                    div()
                                        .text_color(theme.success)
                                        .child(format!("+{additions}")),
                                )
                            })
                            .when(deletions > 0, |this| {
                                this.child(
                                    div()
                                        .text_color(theme.danger)
                                        .child(format!("−{deletions}")),
                                )
                            }),
                    )
                    .children(self.file_history_button(opened, cx))
                    .when(!files.is_empty(), |bar| {
                        let (label, next) = if self.settings.split_diff() {
                            ("Unified", DiffMode::Unified)
                        } else {
                            ("Side by side", DiffMode::Split)
                        };
                        bar.child(components::button("diff-mode", label, true, cx).on_click(
                            cx.listener(move |this, _, _, cx| this.set_diff_mode(next, cx)),
                        ))
                    })
                    .child(
                        icon_button(
                            "close",
                            IconName::X,
                            shortcuts::with_key("Close", shortcuts::BACK),
                            cx,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.close_file(cx))),
                    ),
            )
            .child(
                div()
                    .id("diff")
                    .flex_1()
                    .min_h_0()
                    .children(opened.since.map(|since| Appear::new(since, content))),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, process::Command};

    use gitok_core::Workspace;

    use super::*;

    /// Setelah bagian yang sedang dibaca di-stage, barisnya tidak ada lagi.
    #[test]
    fn the_reading_position_moves_to_the_nearest_line_left() {
        let nearest = |starts: &[usize], line| {
            let spans = starts.iter().map(|start| Span {
                start: *start,
                count: 3,
            });
            nearest_line(spans, line)
        };
        assert_eq!(nearest(&[10, 30, 50], 31), Some(31), "still present");
        assert_eq!(nearest(&[10, 50], 31), Some(50), "next hunk");
        assert_eq!(nearest(&[10, 30], 51), Some(32), "end of the last hunk");
        assert_eq!(nearest(&[], 51), None);
    }

    /// Ditulis git dengan kutip dan kode. Windows menolak kutip dan tab.
    #[cfg(not(windows))]
    const ODD_NAME: &str = "é \"quote\"\t.txt";
    #[cfg(windows)]
    const ODD_NAME: &str = "é 'quote' &.txt";

    /// Yang dihasilkan git harus bisa dibaca komponen diff, juga setelah
    /// gpui-kit dinaikkan versinya.
    #[test]
    fn patches_from_git_can_be_displayed() {
        let temp = tempfile::TempDir::new().unwrap();
        let dir = temp.path();
        let init = Command::new("git")
            .args(["init", "-q"])
            .arg(dir)
            .status()
            .unwrap();
        assert!(init.success());
        let files: [(&str, &[u8]); 7] = [
            ("ordinary.txt", b"one\ntwo\n"),
            ("no final newline.txt", b"one"),
            ("empty", b""),
            ("binary", &[0, 159, 146, 150]),
            ("non-utf8.txt", &[b'a', 0xff, b'\n']),
            (ODD_NAME, b"x\r\ny\r\n"),
            ("-u", b"--- a/x\n+++ b/x\n@@ -1 +1 @@\n"),
        ];
        for (name, content) in files {
            fs::write(dir.join(name), content).unwrap();
        }
        let workspace = Workspace::open(dir).unwrap();
        let changes = &workspace.root().status().unwrap().unstaged;
        assert_eq!(changes.len(), files.len());
        for change in changes {
            let patch = gitok_core::diff(dir, Area::Unstaged, change);
            let files = parse(&patch).unwrap_or_else(|note| panic!("{change:?}: {note}"));
            assert_eq!(files.len(), 1, "{change:?}");
            assert_eq!(files[0].deletions(), 0);
            let lines = match change.path.to_str().unwrap() {
                "empty" | "binary" => 0,
                "-u" => 3,
                "ordinary.txt" | ODD_NAME => 2,
                _ => 1,
            };
            assert_eq!(files[0].additions(), lines, "{change:?}");
        }
    }
}
