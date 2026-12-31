//! Panel di sebelah daftar changes yang menampilkan isi perubahan satu file.

mod external;
mod find;
mod images;
mod lines;
mod review;
mod structural;

use crate::i18n::review as review_text;
use crate::i18n::{changes as changes_text, controls};
use images::Images;
use std::{cell::Cell, rc::Rc};

use gitok_core::{
    Area, Change, Commit, Diff as Patch, DiffContext, DiffOptions, GitError, Hunk, Span,
};
use gpui_kit::component::menu::ContextMenuExt as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, Bounds, Context, DragMoveEvent, ElementId, Entity,
    InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Pixels, SharedString,
    StatefulInteractiveElement as _, Styled as _, Task, Window,
    assets::IconName,
    component::{
        ActiveTheme as _, ElementExt as _,
        diff::{
            Diff, DiffAnnotation, DiffFile, DiffInlineUnit, DiffLinePosition, DiffMode, DiffSide,
            DiffState,
        },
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

/// Perbandingan kata dilakukan saat komponen menyiapkan tampilan.
/// Jangan bandingkan token pada satu baris keluaran build yang sangat besar.
pub(super) const WORD_LIMIT: usize = 4 * 1024;

pub(super) fn change_controls(view: &Entity<DiffState>, cx: &App) -> [impl IntoElement; 2] {
    [
        (review_text::PREVIOUS_CHANGE, false),
        (review_text::NEXT_CHANGE, true),
    ]
    .map(|(label, forward)| {
        let view = view.clone();
        components::button(label, label, true, cx).on_click(move |_, _, cx| {
            view.update(cx, |state, cx| {
                if forward {
                    state.next_change(cx)
                } else {
                    state.previous_change(cx)
                }
            })
        })
    })
}

/// Asal perubahan yang diff-nya dibuka.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Source {
    Area(Area),
    Commit(Commit),
    Compare(std::sync::Arc<gitok_core::Comparison>),
}

impl Source {
    fn versions(&self, repo: &std::path::Path, change: &Change) -> [gitok_core::FileContent; 2] {
        match self {
            Source::Area(area) => gitok_core::versions(repo, *area, change),
            Source::Compare(pair) => pair.versions(repo, change),
            Source::Commit(commit) => gitok_core::commit_versions(repo, commit, change),
        }
    }
}

/// File yang diff-nya sedang dibuka, selalu milik repo terpilih.
pub(super) struct OpenedFile {
    pub(super) source: Source,
    pub(super) change: Change,
    pub(super) view: Entity<DiffState>,
    full_screen: bool,
    pub(super) commit_tools: bool,
    structural: Option<structural::View>,
    find: Option<find::Find>,
    bands: Vec<find::Band>,
    anchor: Rc<Cell<Option<DiffLinePosition>>>,
    /// Ukuran panel saat terakhir digambar.
    bounds: Rc<Cell<Bounds<Pixels>>>,
    ratio: f32,
    wrap: bool,
    syntax: bool,
    display: DiffOptions,
    restoring_patch: bool,
    /// Yang sedang tampil; `None` sampai pembacaan pertama selesai.
    shown: Option<Shown>,
    pending: super::skeleton::Pending,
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

#[derive(Clone)]
struct Divider;

impl gpui_kit::Render for Divider {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().cursor_col_resize()
    }
}

enum Shown {
    Pointer(Result<gitok_core::PointerComparison, GitError>),
    Text(Result<Patch, GitError>),
    Images(Entity<Images>),
}

enum Loaded {
    Pointer(Result<gitok_core::PointerComparison, GitError>),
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

impl Part {
    fn last_line(&self) -> (DiffSide, usize) {
        let (side, span) = if self.hunk.ends_with_deletion() {
            (DiffSide::Original, self.hunk.old)
        } else {
            (DiffSide::Modified, self.hunk.new)
        };
        (side, span.start + span.count - 1)
    }
}

fn parse(patch: &Result<Patch, GitError>) -> Result<Vec<DiffFile>, String> {
    match patch {
        Ok(Patch::Patch(patch)) => {
            let files = DiffFile::parse(patch).map_err(changes_text::display_error)?;
            if files.is_empty() {
                return Err(review_text::SAME_CONTENT.into());
            }
            Ok(files)
        }
        Ok(Patch::TooLarge) => Err(review_text::DIFF_TOO_LARGE.into()),
        Err(error) => Err(error.to_string()),
    }
}

impl OpenedFile {
    #[cfg(not(feature = "production"))]
    pub(super) fn reveal_first_part(&self, cx: &mut Context<Gitok>) {
        let Some(part) = self.parts.first() else {
            return;
        };
        self.view.update(cx, |view, cx| {
            if let Some(file) = view.files().first() {
                let (side, line) = part.last_line();
                view.scroll_to_line(DiffLinePosition::new(file.path().clone(), side, line), cx);
            }
        });
    }

    pub(super) fn reading_position(&self, cx: &App) -> Option<DiffLinePosition> {
        let view = self.view.read(cx);
        view.top_visible_line(self.steady)
            .or_else(|| view.top_visible_line(DiffSide::Original))
    }

    pub(super) fn resume_at(&self, line: DiffLinePosition) {
        self.anchor.set(Some(line));
    }
}

impl Gitok {
    pub(super) fn full_screen(&self) -> bool {
        !self.is_covered()
            && self
                .navigation
                .tab()
                .file
                .as_ref()
                .is_some_and(|file| file.full_screen)
    }

    pub(super) fn toggle_full_screen(&mut self, cx: &mut Context<Self>) {
        if let Some(file) = self.navigation.file_mut() {
            // Gunakan DiffState yang sama agar posisi gulir dan seleksi tetap
            // mengikuti baris sumber saat lebar panel berubah.
            file.anchor.set(file.reading_position(cx));
            file.full_screen = !file.full_screen;
            if !file.full_screen
                && (file.structural.is_some() || file.display != DiffOptions::default())
            {
                self.display_diff(DiffOptions::default(), cx);
            }
            cx.notify();
        }
    }

    pub(super) fn render_full_screen(&self, cx: &mut Context<Self>) -> AnyElement {
        let file = self.navigation.tab().file.as_ref().expect("open diff");
        v_flex()
            .size_full()
            .pt(crate::platform::window::SIDEBAR_TOP)
            .children(self.render_closing(cx))
            .children(self.render_notices(cx))
            .child(div().flex_1().min_h_0().child(self.render_file(file, cx)))
            .into_any_element()
    }

    pub(super) fn display_diff(&mut self, display: DiffOptions, cx: &mut Context<Self>) {
        if let Some(file) = self.navigation.file_mut() {
            file.display = display;
            file.restoring_patch = display == DiffOptions::default();
            file.parts.clear();
            file.note = Some(review_text::LOADING_CHANGES.into());
            file.shown = None;
            self.load_file(cx);
            cx.notify();
        }
    }

    pub(super) fn toggle_diff_wrap(&mut self, cx: &mut Context<Self>) {
        if let Some(file) = self.navigation.file_mut() {
            file.wrap = !file.wrap;
            cx.notify();
        }
    }

    pub(super) fn toggle_diff_syntax(&mut self, cx: &mut Context<Self>) {
        if let Some(file) = self.navigation.file_mut() {
            file.syntax = !file.syntax;
            cx.notify();
        }
    }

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
        let saved = self.review_line(&source, &change);
        self.navigation.open_file(OpenedFile {
            source,
            change,
            full_screen: false,
            commit_tools: false,
            structural: None,
            find: None,
            bands: vec![],
            anchor: Rc::new(Cell::new(saved)),
            view: cx.new(|cx| {
                DiffState::new([], cx)
                    .with_mode(mode)
                    .with_inline_unit(Some(DiffInlineUnit::Word))
                    .with_inline_max_line_length(WORD_LIMIT)
            }),
            bounds: Rc::default(),
            ratio: 0.5,
            wrap: true,
            syntax: true,
            display: DiffOptions::default(),
            restoring_patch: false,
            shown: None,
            pending: super::skeleton::Pending::start(cx),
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
        if opened.structural.take().is_some() {
            // A refresh invalidates the snapshots and must restore a real patch.
            opened.display = DiffOptions::default();
            opened.restoring_patch = true;
            opened.shown = None;
            opened.note = Some(review_text::LOADING_CHANGES.into());
        }
        let display = opened.display;
        let (source, change) = (opened.source.clone(), opened.change.clone());
        opened.load = cx.spawn(async move |this, cx| {
            let loaded = cx
                .background_spawn(async move {
                    if change.is_submodule
                        && let Source::Compare(pair) = &source
                    {
                        return Loaded::Pointer(pair.submodule(&repo, &change));
                    }
                    if let Some(images) = Images::load(&repo, &source, &change) {
                        return Loaded::Images(images);
                    }
                    let patch = match &source {
                        Source::Area(area) => display.changes(&repo, *area, &change),
                        Source::Compare(pair) => display.comparison(&repo, pair, &change),
                        Source::Commit(commit) => display.commit(&repo, commit, &change),
                    };
                    let files = if display.ignore_whitespace
                        && matches!(&patch,Ok(Patch::Patch(text)) if text.is_empty())
                    {
                        Err(review_text::ONLY_WHITESPACE.into())
                    } else {
                        parse(&patch)
                    };
                    let parts = match (&source, &patch) {
                        (Source::Area(area), Ok(Patch::Patch(patch)))
                            if display == DiffOptions::default() =>
                        {
                            gitok_core::hunks(*area, &change, patch)
                        }
                        _ => Vec::new(),
                    };
                    Loaded::Text(patch, files, parts)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some(opened) = this.navigation.file_mut() {
                    opened.pending.finish();
                    opened.restoring_patch = false;
                    match loaded {
                        Loaded::Pointer(pointer) => {
                            opened.shown = Some(Shown::Pointer(pointer));
                            opened.since.get_or_insert_with(|| Since::now(cx));
                        }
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
    pub(super) fn reviewing(&self) -> bool {
        self.structural.is_some()
            || (matches!(self.source, Source::Area(_))
                && (self.restoring_patch || self.display != DiffOptions::default()))
    }

    pub(super) fn is(&self, source: &Source, change: &Change) -> bool {
        self.source == *source && self.change.path == change.path
    }

    #[cfg(not(feature = "production"))]
    pub(super) fn mode(&self, cx: &App) -> DiffMode {
        self.view.read(cx).mode()
    }

    #[cfg(not(feature = "production"))]
    pub(super) fn pointer_pair(&self) -> Option<&gitok_core::Comparison> {
        match &self.shown {
            Some(Shown::Pointer(Ok(gitok_core::PointerComparison::Ready { pair, .. }))) => {
                Some(pair)
            }
            _ => None,
        }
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

    #[cfg(not(feature = "production"))]
    pub(super) fn search_state(
        &self,
    ) -> Option<(
        Entity<gpui_kit::component::input::InputState>,
        usize,
        usize,
        usize,
    )> {
        self.find.as_ref().map(|f| {
            let (i, n) = f.index();
            (f.input.clone(), i, n, self.bands.len())
        })
    }

    #[cfg(not(feature = "production"))]
    pub(super) fn patch_text(&self) -> Option<&str> {
        match &self.shown {
            Some(Shown::Text(Ok(Patch::Patch(patch)))) => Some(patch),
            _ => None,
        }
    }

    #[cfg(not(feature = "production"))]
    pub(super) fn display_options(&self) -> (Bounds<Pixels>, f32, bool, bool) {
        (self.bounds.get(), self.ratio, self.wrap, self.syntax)
    }

    #[cfg(not(feature = "production"))]
    pub(super) fn painted_width(&self) -> Pixels {
        self.bounds.get().size.width
    }

    #[cfg(not(feature = "production"))]
    pub(super) fn compares_words(&self, cx: &App) -> bool {
        let view = self.view.read(cx);
        view.inline_unit() == Some(DiffInlineUnit::Word)
            && view.inline_max_line_length() == WORD_LIMIT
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
        self.bands = match (&patch, &files) {
            (Ok(Patch::Patch(text)), Ok(files)) if !files.is_empty() => {
                find::overview(text, &files[0])
            }
            _ => Vec::new(),
        };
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
        if let Some(find) = &mut self.find {
            find.refresh(&self.view, cx);
        }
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
    Lines,
    Stash,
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
            (PartAction::Lines, _) => {
                lines::open(self, ix, window, cx);
                return;
            }
            (PartAction::Stash, _) => {
                self.confirm_stash(&change, Some(hunk), window, cx);
                return;
            }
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
            let (side, last) = part.last_line();
            let line = DiffLinePosition::new(path.clone()?, side, last);
            Some(DiffAnnotation::line(ix, line))
        });
        let toggle = match opened.source {
            Source::Area(Area::Staged) => review_text::UNSTAGE_THIS_PART,
            _ => review_text::STAGE_THIS_PART,
        };
        let can_discard = opened.source == Source::Area(Area::Unstaged);
        let busy = opened.parts.iter().map(|part| part.is_busy);
        let busy = busy.collect::<Vec<_>>();
        let toggles = opened.toggles.clone();
        let owner = cx.entity().downgrade();
        Diff::new(&opened.view)
            .span_highlights(opened.find.iter().flat_map(find::Find::highlights))
            .header_visible(false)
            .sticky_header(false)
            // Panelnya sering sempit; baris panjang lebih baik dilipat daripada
            // digulir ke samping.
            .soft_wrap(opened.wrap)
            .syntax_highlight(opened.syntax)
            .split_ratio(opened.ratio)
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
                let handler = owner.clone();
                let lines = button(review_text::LINES, PartAction::Lines);
                #[cfg(not(feature = "production"))]
                let lines = super::flows::measure(lines, super::flows::OPEN_LINES);
                h_flex()
                    .id(("part-actions", ix))
                    // Tanpa ini klik di sini dianggap awal seleksi teks, dan
                    // diff merebut fokus dari dialog yang baru dibuka.
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    // Komponen diff memberi jarak untuk komentar yang panjang;
                    // di sini cukup setinggi satu baris daftar.
                    .my(px(-9.))
                    .justify_end()
                    .gap_2()
                    .when(can_discard, |this| {
                        this.child(button(review_text::DISCARD_THIS_PART, PartAction::Discard))
                    })
                    .child(lines)
                    .child(button(toggle, PartAction::Toggle).track_focus(&toggles.of(ix, cx)))
                    .context_menu(move |menu, _, cx| {
                        let Some((view, source, hunk)) = handler
                            .read_with(cx, |app, _| {
                                let file = app.navigation.tab().file.as_ref()?;
                                let part = file.parts.get(ix)?;
                                (!part.is_busy).then(|| {
                                    (file.view.clone(), file.source.clone(), part.hunk.clone())
                                })
                            })
                            .ok()
                            .flatten()
                        else {
                            return menu;
                        };
                        let action = |label, action| {
                            let (view, source, hunk) = (view.clone(), source.clone(), hunk.clone());
                            super::context_menu::item(
                                &handler,
                                cx,
                                label,
                                move |app, window, cx| {
                                    if app.navigation.tab().file.as_ref().is_some_and(|f| {
                                        f.view == view
                                            && f.source == source
                                            && f.parts.get(ix).is_some_and(|p| p.hunk == hunk)
                                    }) {
                                        app.act_on_part(ix, action, window, cx);
                                    }
                                },
                            )
                        };
                        let mut menu = menu
                            .item(action(toggle, PartAction::Toggle))
                            .item(action(review_text::SELECT_LINES, PartAction::Lines));
                        if can_discard {
                            menu = menu
                                .item(action(crate::i18n::changes::STASH_HUNK, PartAction::Stash))
                                .item(action(review_text::DISCARD_THIS_PART, PartAction::Discard));
                        }
                        menu.item(super::context_menu::copy(
                            review_text::COPY_CHANGES,
                            hunk.text.clone(),
                        ))
                    })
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
            .child(
                resizable_panel()
                    .size_range(px(221.)..Pixels::MAX)
                    .child(self.render_file(opened, cx)),
            )
            .into_any_element()
    }

    fn render_pointer(
        &self,
        opened: &OpenedFile,
        pointer: &Result<gitok_core::PointerComparison, GitError>,
        cx: &Context<Self>,
    ) -> AnyElement {
        use gitok_core::PointerComparison::*;
        let Some(parent) = self.navigation.repo() else {
            return div().into_any_element();
        };
        let repo = parent.join(&opened.change.path);
        let active = self
            .project
            .workspace()
            .and_then(|w| w.find(&repo))
            .and_then(|n| n.status())
            .is_some();
        let mut panel = v_flex().p_3().gap_2().text_sm();
        match pointer {
            Err(e) => {
                panel = panel.child(e.to_string());
            }
            Ok(Added(oid)) => {
                panel = panel
                    .child(controls::SUBMODULE_ADDED)
                    .child(components::short_hash(oid, cx))
            }
            Ok(Deleted(oid)) => {
                panel = panel
                    .child(controls::SUBMODULE_DELETED)
                    .child(components::short_hash(oid, cx))
            }
            Ok(Unavailable) => {
                panel = panel.child(controls::INITIALIZE_FOR_HISTORY);
            }
            Ok(Missing(ids)) => {
                panel = panel
                    .child(controls::MISSING_SUBMODULE_COMMITS)
                    .children(ids.iter().map(|id| components::short_hash(id, cx)));
                if active {
                    let allowed = self.refusal_of(&repo, &Action::Fetch).is_none();
                    panel = panel
                        .child(
                            components::button(
                                "fetch-pointer",
                                controls::FETCH_SUBMODULE,
                                allowed,
                                cx,
                            )
                            .on_click(cx.listener(
                                move |app, _, window, cx| {
                                    app.act(repo.clone(), Action::Fetch, window, cx)
                                },
                            )),
                        )
                        .child(
                            components::button(
                                "retry-pointer",
                                crate::i18n::navigation::CHECK_AGAIN,
                                true,
                                cx,
                            )
                            .on_click(cx.listener(|app, _, _, cx| app.load_file(cx))),
                        );
                }
            }
            Ok(Ready { pair, drift }) => {
                let direction = match (drift.ahead, drift.behind) {
                    (0, 0) => review_text::UNCHANGED_POINTER,
                    (_, 0) => review_text::ADVANCED,
                    (0, _) => review_text::REWOUND,
                    _ => review_text::DIVERGED,
                };
                panel = panel.child(changes_text::pointer(direction, drift.ahead, drift.behind));
                for commit in [pair.before(), pair.after()] {
                    panel = panel.child(
                        h_flex()
                            .gap_2()
                            .child(components::short_hash(&commit.oid, cx))
                            .child(commit.subject.clone()),
                    );
                }
                if active {
                    let pair = std::sync::Arc::new(*pair.clone());
                    panel = panel.child(
                        components::button(
                            "compare-pointer",
                            controls::COMPARE_SUBMODULE,
                            true,
                            cx,
                        )
                        .on_click(cx.listener(
                            move |app, _, window, cx| {
                                app.compare_child(repo.clone(), pair.clone(), window, cx)
                            },
                        )),
                    );
                }
            }
        }
        if !active && matches!(pointer, Ok(Missing(_) | Ready { .. })) {
            panel = panel.child(controls::OPEN_SUBMODULE_HINT);
        }
        panel
            .id("pointer-details")
            .size_full()
            .overflow_y_scroll()
            .into_any_element()
    }

    fn display_controls(&self, file: &OpenedFile, cx: &Context<Self>) -> impl IntoElement {
        let display = file.display;
        let mut bar = h_flex()
            .flex_none()
            .flex_wrap()
            .gap_2()
            .px_3()
            .py_1()
            .child(
                components::choice(controls::IGNORE_WHITESPACE, display.ignore_whitespace, cx)
                    .on_click(cx.listener(move |app, _, _, cx| {
                        app.display_diff(
                            DiffOptions {
                                ignore_whitespace: !display.ignore_whitespace,
                                ..display
                            },
                            cx,
                        )
                    })),
            );
        for (label, context) in [
            (review_text::EXPAND_CONTEXT, DiffContext::Expanded),
            (review_text::SHOW_FULL_FILE, DiffContext::Full),
        ] {
            let selected = display.context == context;
            let next = if selected {
                DiffContext::Standard
            } else {
                context
            };
            bar = bar.child(
                components::choice(label, selected, cx).on_click(cx.listener(
                    move |app, _, _, cx| {
                        app.display_diff(
                            DiffOptions {
                                context: next,
                                ..display
                            },
                            cx,
                        )
                    },
                )),
            );
        }
        bar = bar.child(
            components::button("find-diff", controls::FIND, true, cx)
                .on_click(cx.listener(|app, _, window, cx| app.find_diff(window, cx))),
        );
        if self.structural_program(file).is_some() {
            bar = bar.child(
                components::button("structural-diff", review_text::STRUCTURAL, true, cx)
                    .on_click(cx.listener(|app, _, _, cx| app.structural_diff(cx))),
            );
        }
        bar = bar.children(change_controls(&file.view, cx));
        if display.ignore_whitespace {
            bar = bar.child(
                div()
                    .text_color(cx.theme().warning)
                    .text_size(theme::SMALL)
                    .child(controls::WHITESPACE_HIDDEN),
            );
        }
        if display != DiffOptions::default() {
            bar = bar.child(
                components::button("restore-patch", controls::RESTORE_ORIGINAL_DIFF, true, cx)
                    .on_click(
                        cx.listener(|app, _, _, cx| app.display_diff(DiffOptions::default(), cx)),
                    ),
            );
            if file.reviewing() {
                bar = bar.child(
                    div()
                        .text_size(theme::SMALL)
                        .child(controls::READ_ONLY_DIFF),
                );
            }
        }
        bar
    }

    fn render_file(&self, opened: &OpenedFile, cx: &mut Context<Self>) -> AnyElement {
        if let Some(view) = &opened.structural {
            return view.render(opened, cx);
        }
        let files = opened.view.read(cx).files();
        let has_files = !files.is_empty();
        let count = |lines: fn(&DiffFile) -> usize| files.iter().map(lines).sum::<usize>();
        let (additions, deletions) = (count(DiffFile::additions), count(DiffFile::deletions));
        let theme = cx.theme();
        let content = match (&opened.note, &opened.shown) {
            (Some(note), _) => blank(note.clone(), cx).into_any_element(),
            // Hampir selalu selesai dalam sekejap; tulisan sementara hanya
            // akan berkedip.
            (None, None) => opened.pending.render(super::skeleton::Shape::Code, cx),
            (None, Some(Shown::Pointer(pointer))) => self.render_pointer(opened, pointer, cx),
            (None, Some(Shown::Images(images))) => images.read(cx).render(cx).into_any_element(),
            (None, Some(Shown::Text(_))) => {
                let area = opened.bounds.clone();
                let anchor = opened.anchor.clone();
                let view = opened.view.downgrade();
                div()
                    .size_full()
                    .relative()
                    .child(super::diff_theme::surface(
                        self.render_diff(opened, cx),
                        self.settings.diff_theme(),
                        cx,
                    ))
                    .when(
                        has_files && opened.view.read(cx).mode() == DiffMode::Split,
                        |body| {
                            body.on_drag_move(cx.listener(
                                |app, event: &DragMoveEvent<Divider>, window, cx| {
                                    let bounds = event.bounds;
                                    if let Some(file) = app.navigation.file_mut()
                                        && bounds.size.width > px(0.)
                                    {
                                        file.ratio = ((event.event.position.x - bounds.left())
                                            / bounds.size.width)
                                            .clamp(0.15, 0.85);
                                        cx.notify();
                                        window.on_next_frame(|window, _| window.refresh());
                                    }
                                },
                            ))
                            .child(
                                div()
                                    .id("diff-divider")
                                    .absolute()
                                    .top_0()
                                    .bottom_0()
                                    .left(gpui_kit::relative(opened.ratio))
                                    .ml(px(-3.))
                                    .w(px(6.))
                                    .occlude()
                                    .cursor_col_resize()
                                    .hover(|bar| bar.bg(theme.primary))
                                    .on_drag(Divider, |drag, _, _, cx| {
                                        cx.stop_propagation();
                                        cx.new(|_| drag.clone())
                                    }),
                            )
                        },
                    )
                    // Diff melipat baris memakai lebar dari gambar sebelumnya,
                    // lalu minta digambar ulang selagi menggambar, dan
                    // permintaan itu dibuang GPUI. Tanpa ini diff tampak kosong
                    // sampai ada hal lain yang berubah.
                    .on_prepaint(move |bounds, window, cx| {
                        // Tunggu sampai lebar stabil agar pelipatan ulang baris
                        // tidak menggeser posisi yang baru dipulihkan.
                        if area.replace(bounds).size != bounds.size {
                            window.on_next_frame(|window, _| window.refresh());
                        } else if let Some(position) = anchor.take() {
                            // Terapkan seusai layout ini, termasuk ketika macOS
                            // menunda frame berikutnya untuk jendela di belakang.
                            window.defer(cx, move |window, cx| {
                                let _ = view.update(cx, |state, cx| {
                                    if position.line() > 1
                                        || state.top_visible_line(position.side()).as_ref()
                                            != Some(&position)
                                    {
                                        state.scroll_to_line(position, cx);
                                        window.refresh();
                                    }
                                });
                            });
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
            .when(self.navigation.tab().all_changes.is_some(), |panel| {
                panel.child(self.change_target(cx))
            })
            .child(
                h_flex()
                    .flex_none()
                    .min_h(px(ROW + 6.))
                    .flex_wrap()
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
                                        .child(changes_text::additions(additions)),
                                )
                            })
                            .when(deletions > 0, |this| {
                                this.child(
                                    div()
                                        .text_color(theme.danger)
                                        .child(changes_text::deletions(deletions)),
                                )
                            }),
                    )
                    .when(
                        opened.source == Source::Area(Area::Conflicts)
                            && !opened.change.is_submodule,
                        |bar| {
                            bar.child(
                                components::button("resolve-file", controls::RESOLVE, true, cx)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.resolve_file(window, cx)
                                    })),
                            )
                        },
                    )
                    .when(!opened.full_screen, |bar| {
                        bar.children(self.file_history_button(opened, cx))
                    })
                    .child(
                        components::button(
                            "focus-diff",
                            if opened.full_screen {
                                review_text::EXIT_FULL_SCREEN
                            } else {
                                review_text::FULL_SCREEN
                            },
                            true,
                            cx,
                        )
                        .on_click(cx.listener(|app, _, _, cx| app.toggle_full_screen(cx))),
                    )
                    .when(
                        opened.full_screen && !opened.change.is_submodule && opened.shown.is_some(),
                        |bar| {
                            bar.child(
                                components::button(
                                    "external-diff",
                                    controls::EXTERNAL_DIFF,
                                    true,
                                    cx,
                                )
                                .on_click(cx.listener(|app, _, _, cx| app.external_diff(cx))),
                            )
                        },
                    )
                    .when(has_files, |bar| {
                        bar.child(super::diff_theme::picker(
                            cx.weak_entity(),
                            self.settings.diff_theme(),
                            cx,
                        ))
                    })
                    .children(self.review_controls(opened, cx))
                    .when(has_files, |bar| {
                        let (label, next) = if self.settings.split_diff() {
                            (review_text::UNIFIED, DiffMode::Unified)
                        } else {
                            (review_text::SIDE_BY_SIDE, DiffMode::Split)
                        };
                        bar.child(
                            components::choice(controls::WORD_WRAP, opened.wrap, cx).on_click(
                                cx.listener(|app, _, window, cx| {
                                    app.toggle_diff_wrap(cx);
                                    window.on_next_frame(|window, _| window.refresh());
                                }),
                            ),
                        )
                        .child(
                            components::choice(controls::SYNTAX, opened.syntax, cx)
                                .on_click(cx.listener(|app, _, _, cx| app.toggle_diff_syntax(cx))),
                        )
                        .child(
                            components::button("diff-mode", label, true, cx).on_click(
                                cx.listener(move |this, _, _, cx| this.set_diff_mode(next, cx)),
                            ),
                        )
                    })
                    .when(!opened.full_screen, |bar| {
                        bar.child(
                            icon_button(
                                "close",
                                IconName::X,
                                shortcuts::with_key(
                                    crate::i18n::preferences::CLOSE,
                                    &shortcuts::Back,
                                    cx,
                                ),
                                cx,
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.close_file(cx))),
                        )
                    }),
            )
            .when(
                opened.full_screen
                    && (has_files || opened.display != DiffOptions::default())
                    && !opened.change.is_submodule,
                |body| body.child(self.display_controls(opened, cx)),
            )
            .children(opened.find.as_ref().map(|find| self.find_bar(find, cx)))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .id("diff")
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .child(match opened.since {
                                Some(since) => Appear::new(since, content).into_any_element(),
                                None => content,
                            }),
                    )
                    .when(opened.full_screen && !opened.bands.is_empty(), |row| {
                        row.child(opened.minimap(cx))
                    }),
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
