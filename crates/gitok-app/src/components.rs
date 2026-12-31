//! Bagian kecil yang dipakai di beberapa tempat, sepadan dengan milik Togok.
//! Tidak tahu apa-apa tentang keadaan aplikasi.

mod combobox;
pub(crate) use combobox::combobox;

use std::{cell::RefCell, collections::HashMap, ops::Range, path::Path, rc::Rc};

use gpui_kit::{
    AnyElement, App, Div, ElementId, Entity, FocusHandle, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Role, ScrollStrategy,
    SharedString, Stateful, StatefulInteractiveElement, Styled, UniformListScrollHandle, Window,
    assets::IconName,
    black,
    component::{
        ActiveTheme as _, Icon, h_flex,
        input::{Input, InputState},
        scroll::Scrollbar,
        tooltip::Tooltip,
    },
    div,
    prelude::FluentBuilder as _,
    px, transparent_black, uniform_list, white,
};

use crate::{
    motion::{Flash, Glow, Since},
    theme::{COMPACT, GUTTER, RING, ROW_ICON, SMALL, TINY},
};

/// Tinggi baris di sidebar dan daftar.
pub(crate) const ROW: f32 = 26.;
/// Tombol yang belum bisa ditekan. Latarnya juga tidak berubah saat ditunjuk.
const DISABLED: f32 = 0.45;

/// Bisa ditekan dengan mouse maupun keyboard.
pub(crate) trait Pressable: StatefulInteractiveElement {
    /// Cincin fokus hanya muncul saat berpindah dengan Tab. Tempatnya
    /// disediakan [`ringed`], jadi ukuran elemennya tidak berubah.
    fn pressable(self, label: impl Into<SharedString>, cx: &App) -> Self
    where
        Self: Styled,
    {
        let ring = cx.theme().ring;
        self.role(Role::Button)
            .aria_label(label)
            .tab_index(0)
            .cursor_pointer()
            .focus_visible(move |style| style.border_color(ring))
    }
}

impl<E: StatefulInteractiveElement> Pressable for E {}

/// Sediakan tempat untuk cincin fokus di tepi dalam elemen; di luar ia bisa
/// terpotong daftar. Tebalnya ikut dihitung sebagai jarak ke isinya.
pub(crate) fn ringed(element: Stateful<Div>) -> Stateful<Div> {
    element
        .relative()
        .border(RING)
        .border_color(transparent_black())
}

/// Tombol yang dimatikan adalah elemen lain. Tooltip yang telanjur menunggu saat
/// tombolnya ditekan tidak boleh muncul sesudahnya, karena isinya sudah usang.
fn button_id(id: impl Into<ElementId>, enabled: bool) -> ElementId {
    let id = id.into();
    if enabled { id } else { (id, "off").into() }
}

const BUTTON_PADDING_Y: Pixels = px(1.);

/// Tinggi baris, padding dan cincin fokus. Tetapkan tinggi total
/// sebelum GPUI membulatkan tepi masing-masing kontrol ke piksel layar.
fn button_height(cx: &App) -> Pixels {
    let line = gpui_kit::phi().to_pixels(COMPACT.into(), cx.theme().font_size);
    line + (RING + BUTTON_PADDING_Y) * 2.
}

pub(crate) fn menu_button(id: &'static str, cx: &App) -> gpui_kit::component::button::Button {
    let height = button_height(cx);
    gpui_kit::component::button::Button::new(id)
        .compact()
        .h(height)
        .min_w(height)
}

/// Bentuk [`button`] dan [`choice`], tanpa warna. `glow` ada di belakang
/// tulisannya.
fn small_button(
    id: impl Into<ElementId>,
    label: SharedString,
    glow: Option<Glow>,
    cx: &App,
) -> Stateful<Div> {
    ringed(div().id(id))
        .flex_none()
        .h(button_height(cx))
        .px(px(7.))
        .py(BUTTON_PADDING_Y)
        .rounded_md()
        .text_size(COMPACT)
        .text_center()
        .whitespace_nowrap()
        .children(glow)
        .child(div().truncate().child(label))
}

/// Tombol biasa.
pub(crate) fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    enabled: bool,
    cx: &App,
) -> Stateful<Div> {
    let label = label.into();
    let theme = cx.theme();
    let glow = Glow::new(theme.border, theme.secondary_active);
    let id = button_id(id, enabled);
    let button = small_button(id, label.clone(), enabled.then_some(glow), cx).bg(theme.secondary);
    if enabled {
        button.pressable(label, cx)
    } else {
        button.opacity(DISABLED)
    }
}

/// Garis tepi untuk [`button`] di atas latar yang sewarna dengannya.
pub(crate) fn outlined(button: Stateful<Div>, cx: &App) -> Stateful<Div> {
    button.child(
        div()
            .absolute()
            .inset(-RING)
            .rounded_md()
            .border_1()
            .border_color(cx.theme().border),
    )
}

/// Tempat untuk tulisan terpanjang yang akan muncul di sebuah tombol, supaya
/// tombol di sebelahnya tidak bergeser saat tulisannya berubah.
pub(crate) fn room_for(widest: impl IntoElement) -> Div {
    div().h_0().overflow_hidden().invisible().child(widest)
}

/// Satu dari beberapa pilihan yang berdampingan.
pub(crate) fn choice(label: impl Into<SharedString>, is_chosen: bool, cx: &App) -> Stateful<Div> {
    let label = label.into();
    choice_with_id(label.clone(), label, is_chosen, cx)
}

pub(crate) fn choice_with_id(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    is_chosen: bool,
    cx: &App,
) -> Stateful<Div> {
    let label = label.into();
    let theme = cx.theme();
    let glow = Glow::new(theme.border, theme.secondary_active)
        .selected(is_chosen.then_some(theme.primary));
    small_button(id, label.clone(), Some(glow), cx)
        .bg(theme.secondary)
        .when(is_chosen, |this| this.text_color(theme.primary_foreground))
        .pressable(label, cx)
        .aria_selected(is_chosen)
}

/// Tombol untuk tindakan utama sebuah halaman.
pub(crate) fn primary_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    enabled: bool,
    cx: &App,
) -> Stateful<Div> {
    let label = label.into();
    primary(id, label.clone(), label, enabled, cx)
}

/// Seperti [`primary_button`], dengan jumlah yang akan kena, misalnya
/// "Commit 3".
pub(crate) fn counted_button(
    id: impl Into<ElementId>,
    label: &'static str,
    count: usize,
    enabled: bool,
    cx: &App,
) -> Stateful<Div> {
    let line = |count: usize| {
        h_flex()
            .justify_center()
            .gap(px(6.))
            .child(label)
            .when(count > 0, |this| {
                this.child(
                    div()
                        .flex_none()
                        .min_w(px(16.))
                        .px(px(4.))
                        .rounded_full()
                        .bg(white().opacity(0.24))
                        .text_center()
                        .text_size(TINY)
                        .line_height(px(15.))
                        .child(count.to_string()),
                )
            })
    };
    let content = div().child(line(count)).child(room_for(line(99)));
    primary(id, label.into(), content, enabled, cx)
}

fn primary(
    id: impl Into<ElementId>,
    label: SharedString,
    content: impl IntoElement,
    enabled: bool,
    cx: &App,
) -> Stateful<Div> {
    let theme = cx.theme();
    // Menggelap, supaya tulisan putihnya tetap terbaca.
    let glow = Glow::new(black().opacity(0.12), black().opacity(0.25));
    let button = ringed(div().id(button_id(id, enabled)))
        .flex_none()
        .px(px(11.))
        .py(px(2.))
        .rounded_md()
        .bg(theme.primary)
        .text_sm()
        .text_center()
        .text_color(theme.primary_foreground)
        .font_weight(FontWeight::SEMIBOLD)
        .whitespace_nowrap()
        .children(enabled.then_some(glow))
        .child(content);
    if enabled {
        button.pressable(label, cx)
    } else {
        button.opacity(DISABLED)
    }
}

pub(crate) fn hint(element: Stateful<Div>, text: impl Into<SharedString>) -> Stateful<Div> {
    /// Yang lebih panjang dilipat, supaya tidak keluar dari jendela.
    const WIDEST: Pixels = px(420.);
    let text = text.into();
    element.tooltip(move |window, cx| {
        let tooltip = Tooltip::new(text.clone()).max_w(WIDEST);
        tooltip.build(window, cx)
    })
}

/// Fokus elemen yang ditandai dengan urutannya. Disimpan di luar elemennya,
/// supaya tidak hilang saat elemennya digambar ulang di tempat lain.
#[derive(Clone, Default)]
pub(crate) struct Focuses(Rc<RefCell<HashMap<usize, FocusHandle>>>);

impl Focuses {
    /// Untuk `track_focus` elemen ke-`ix`.
    pub(crate) fn of(&self, ix: usize, cx: &App) -> FocusHandle {
        let mut all = self.0.borrow_mut();
        let new = || cx.focus_handle().tab_index(0).tab_stop(true);
        all.entry(ix).or_insert_with(new).clone()
    }

    pub(crate) fn focused(&self, window: &Window) -> Option<usize> {
        let all = self.0.borrow();
        let mut all = all.iter();
        all.find_map(|(ix, focus)| focus.is_focused(window).then_some(*ix))
    }

    /// Yang tadinya ke-`from` sekarang ke-`to`, beserta fokusnya.
    pub(crate) fn rename(&self, from: usize, to: usize) {
        let mut all = self.0.borrow_mut();
        if let Some(focus) = all.remove(&from) {
            all.insert(to, focus);
        }
    }
}

/// Posisi gulir sebuah daftar, dan fokus barisnya. Dengan ini tombol panah bisa
/// memindahkan fokus ke baris yang belum digambar.
#[derive(Clone, Default)]
pub(crate) struct ListPlace {
    pub(crate) scroll: UniformListScrollHandle,
    pub(crate) rows: Focuses,
    /// Tombol utama di ujung setiap baris, bila ada.
    pub(crate) buttons: Focuses,
}

impl ListPlace {
    /// Baris teratas yang terlihat. `None` bila daftarnya belum digulir.
    pub(crate) fn top_row(&self) -> Option<usize> {
        let hidden = -self.scroll.0.borrow().base_handle.offset().y;
        (hidden > px(0.)).then(|| (hidden / px(ROW)) as usize)
    }

    /// Sesuaikan setelah `rows` baris ditambahkan di atas yang terlihat, atau
    /// dibuang bila negatif, supaya yang terlihat tetap di tempatnya.
    pub(crate) fn make_room(&self, rows: isize) {
        let list = self.scroll.0.borrow();
        let mut offset = list.base_handle.offset();
        offset.y -= px(ROW) * rows as f32;
        list.base_handle.set_offset(offset);
    }

    /// Pindahkan fokus ke baris `ix`, dan gulir secukupnya sampai terlihat.
    pub(crate) fn go_to(&self, ix: usize, window: &mut Window, cx: &mut App) {
        self.rows.of(ix, cx).focus(window, cx);
        self.scroll.scroll_to_item(ix, ScrollStrategy::Nearest);
    }
}

/// Daftar panjang beserta scrollbar-nya. Hanya baris yang terlihat yang dibuat.
pub(crate) fn list(
    id: &'static str,
    count: usize,
    scroll: &UniformListScrollHandle,
    row: impl Fn(usize, &App) -> AnyElement + 'static,
) -> AnyElement {
    list_in_view(id, count, scroll, move |ix, _, cx| row(ix, cx))
}

/// Seperti [`list`], untuk baris yang perlu tahu baris mana saja yang sedang
/// terlihat.
pub(crate) fn list_in_view(
    id: &'static str,
    count: usize,
    scroll: &UniformListScrollHandle,
    row: impl Fn(usize, &Range<usize>, &App) -> AnyElement + 'static,
) -> AnyElement {
    div()
        .relative()
        .size_full()
        .px(GUTTER)
        .child(
            uniform_list(id, count, move |range, _, cx| {
                range.clone().map(|ix| row(ix, &range, cx)).collect()
            })
            .size_full()
            .track_scroll(scroll),
        )
        .child(scrollbar(scroll))
        .into_any_element()
}

/// Scrollbar di tepi kanan elemen terdekat yang `relative`, di atas jaraknya.
pub(crate) fn scrollbar(scroll: &UniformListScrollHandle) -> Div {
    div()
        .absolute()
        .inset_0()
        // Tanpa ini ia mengikuti tepi daftarnya, jadi menutupi baris.
        .child(Scrollbar::vertical(scroll).viewport_from_layout())
}

/// Judul kelompok di dalam daftar.
pub(crate) fn group(title: impl Into<SharedString>, cx: &App) -> Div {
    let title = div().flex_1().min_w_0().truncate().child(title.into());
    group_line(cx).child(title)
}

/// Seperti [`group`], dengan jumlah isinya. Jumlah itu disorot bila isinya baru
/// saja bertambah.
pub(crate) fn counted_group(
    title: &'static str,
    count: usize,
    grown: Option<Since>,
    cx: &App,
) -> Div {
    let flash = grown.map(|since| Flash::new(since, px(-2.), px(4.)));
    let title = h_flex()
        .flex_1()
        .min_w_0()
        .gap_1()
        .child(div().min_w_0().truncate().child(title))
        .child(
            div()
                .relative()
                .flex_none()
                .children(flash)
                .child(format!("({count})")),
        );
    group_line(cx).child(title)
}

fn group_line(cx: &App) -> Div {
    h_flex()
        .w_full()
        .h(px(ROW))
        .items_end()
        .pl_3()
        .pr_2()
        .pb_1()
        .text_size(SMALL)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(cx.theme().muted_foreground)
}

/// Kerangka baris daftar.
pub(crate) fn row(ix: usize, cx: &App) -> Stateful<Div> {
    let hover = cx.theme().list_hover;
    row_with(ix, Glow::new(hover, hover))
}

/// Baris yang membuka sesuatu; `is_open` selama isinya sedang tampil.
pub(crate) fn open_row(
    ix: usize,
    is_open: bool,
    label: impl Into<SharedString>,
    cx: &App,
) -> Stateful<Div> {
    let theme = cx.theme();
    let glow = Glow::new(theme.list_hover, theme.border).selected(is_open.then_some(theme.muted));
    row_with(ix, glow).pressable(label, cx)
}

/// Sorot baris yang baru saja datang. Pasang sebelum isi barisnya.
pub(crate) fn flash_row(row: Stateful<Div>, since: Option<Since>) -> Stateful<Div> {
    row.children(since.map(|since| Flash::new(since, -RING, px(8.))))
}

fn row_with(ix: usize, glow: Glow) -> Stateful<Div> {
    ringed(h_flex().id(ix))
        .w_full()
        .h(px(ROW))
        // Bersama tempat cincin fokus, 12 px di kiri dan 8 px di kanan.
        .pl(px(10.))
        .pr(px(6.))
        .gap_3()
        .rounded_lg()
        .text_sm()
        .child(glow.radius(px(8.)))
}

pub(crate) fn row_icon(icon: IconName, color: Hsla) -> Icon {
    Icon::new(icon).size(ROW_ICON).flex_none().text_color(color)
}

/// Hash pendek selalu utuh walau subjek commit harus dipotong.
pub(crate) fn short_hash(oid: &str, cx: &App) -> Div {
    div()
        .flex_none()
        .text_size(crate::theme::IDENTIFIER)
        .font_family(cx.theme().mono_font_family.clone())
        .text_color(cx.theme().info)
        .child(oid.get(..7).unwrap_or(oid).to_owned())
}

pub(crate) fn row_name(name: impl Into<SharedString>) -> Div {
    div()
        .flex_none()
        .max_w_1_2()
        .truncate()
        .font_weight(FontWeight::MEDIUM)
        .child(name.into())
}

/// Keterangan setelah nama, yang mengisi sisa baris.
pub(crate) fn row_facts(facts: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .truncate()
        .text_size(SMALL)
        .text_color(cx.theme().muted_foreground)
        .child(facts.into())
}

/// Kotak isian dan tombol yang memakai isinya, di atas sebuah daftar.
pub(crate) fn entry(
    input: &Entity<InputState>,
    label: &'static str,
    button: impl IntoElement,
) -> Div {
    h_flex()
        .flex_none()
        .px_6()
        .gap_2()
        .child(
            div().flex_1().min_w_0().child(
                Input::new(input)
                    .cleanable(true)
                    .text_sm()
                    .aria_label(label),
            ),
        )
        .child(button)
}

/// Tooltip untuk baris daftar, dipasang sebagai isi pertamanya.
///
/// Baris ditandai dengan posisinya supaya fokus keyboard bertahan saat daftar
/// bergeser. Tooltipnya ditandai dengan isinya, supaya tidak menempel pada
/// baris lain yang kini ada di tempat itu.
pub(crate) fn row_hint(text: impl Into<SharedString>) -> Stateful<Div> {
    let text = text.into();
    hint(div().id(text.clone()).absolute().inset_0(), text)
}

/// Tombol ikon di ujung baris. Redup sampai disorot, supaya daftar yang
/// panjang tetap mudah dibaca.
pub(crate) fn icon_button(
    id: impl Into<ElementId>,
    icon: IconName,
    label: impl Into<SharedString>,
    cx: &App,
) -> Stateful<Div> {
    let label = label.into();
    let theme = cx.theme();
    let bright = theme.foreground;
    let button = ringed(div().id(id))
        .flex_none()
        .p(px(1.))
        .rounded_md()
        .text_color(theme.muted_foreground)
        .hover(move |style| style.text_color(bright))
        .pressable(label.clone(), cx)
        .child(Glow::new(theme.border, theme.secondary_active))
        .child(Icon::new(icon).size(ROW_ICON));
    hint(button, label)
}

/// Tindakan kecil berupa tulisan saja. Bila `is_busy`, ia redup tetapi tetap di
/// tempatnya dan tetap memegang fokus.
pub(crate) fn waiting_link(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    is_busy: bool,
    cx: &App,
) -> Stateful<Div> {
    link(id, label, cx).when(is_busy, |this| this.opacity(DISABLED))
}

/// Tindakan kecil berupa tulisan saja.
pub(crate) fn link(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    cx: &App,
) -> Stateful<Div> {
    let label = label.into();
    let theme = cx.theme();
    let bright = theme.foreground;
    ringed(div().id(id))
        .flex_none()
        .px(px(2.))
        // Tinggi barisnya tetap setinggi tulisannya.
        .my(-RING)
        .rounded_sm()
        .text_size(SMALL)
        .font_weight(FontWeight::NORMAL)
        .text_color(theme.muted_foreground)
        .whitespace_nowrap()
        .hover(move |style| style.text_color(bright))
        .active(|style| style.opacity(0.65))
        .pressable(label.clone(), cx)
        .child(label)
}

/// GPUI mengirim label untuk navigasi, sedangkan AccessKit macOS 0.26
/// memakai nilai dan prioritas live untuk pengumuman tanpa perpindahan fokus.
pub(crate) trait LiveRegion: StatefulInteractiveElement {
    fn live_message(self, role: Role, text: impl Into<SharedString>) -> Self {
        let text = text.into();
        self.role(role)
            .aria_label(text.clone())
            .aria_value(text)
            .a11y_synthetic_children(move |builder| {
                let priority = if role == Role::Alert {
                    accesskit::Live::Assertive
                } else {
                    accesskit::Live::Polite
                };
                builder.parent_node().set_live(priority);
            })
    }
}

impl<E: StatefulInteractiveElement> LiveRegion for E {}

/// Kotak pesan di bawah judul halaman. Pesan git bisa panjang, jadi isinya
/// bergulir daripada mendorong daftar keluar layar.
pub(crate) fn message(
    id: impl Into<ElementId>,
    icon: impl IntoElement,
    text: impl Into<SharedString>,
    color: Hsla,
    cx: &App,
) -> AnyElement {
    message_with(id, icon, text, color, None, cx)
}

/// Seperti [`message`], dengan tombol di ujungnya.
pub(crate) fn message_with(
    id: impl Into<ElementId>,
    icon: impl IntoElement,
    text: impl Into<SharedString>,
    color: Hsla,
    end: Option<AnyElement>,
    cx: &App,
) -> AnyElement {
    let text = text.into();
    h_flex()
        .flex_none()
        .items_start()
        .mx_6()
        .mb_2()
        .px_3()
        .py_2()
        .gap_2()
        .rounded_lg()
        .bg(cx.theme().secondary)
        .text_sm()
        .child(div().flex_none().pt(px(2.)).text_color(color).child(icon))
        .child(
            div()
                .id(id)
                .live_message(Role::Alert, text.clone())
                .flex_1()
                .min_w_0()
                .max_h(px(140.))
                .overflow_y_scroll()
                .child(text),
        )
        .children(end)
        .into_any_element()
}

/// Keterangan di tengah halaman yang tidak punya isi.
pub(crate) fn blank(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .w_full()
        .px_6()
        .py_12()
        .text_center()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

/// Path dengan nama terakhir ditebalkan. Bila sempit, foldernya yang
/// dipotong, bukan namanya.
pub(crate) fn path(path: &Path, struck: bool, cx: &App) -> Div {
    let name = path
        .file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned();
    let folder = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .map(|parent| format!("{}/", parent.display()));
    h_flex()
        .flex_1()
        .min_w_0()
        .text_sm()
        .when_some(folder, |this, folder| {
            this.child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_ellipsis_start()
                    .text_color(cx.theme().muted_foreground)
                    .child(folder),
            )
        })
        .child(
            div()
                .flex_none()
                .max_w_full()
                .truncate()
                .text_ellipsis_middle()
                .font_weight(FontWeight::MEDIUM)
                .when(struck, |this| this.line_through())
                .child(name),
        )
}
