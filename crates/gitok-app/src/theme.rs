//! Tampilan Gitok mengikuti Togok: palet, ukuran teks, dan jaraknya sama.
//!
//! Paletnya dipasang sebagai tema gpui-kit, jadi komponen bawaan seperti
//! scrollbar dan diff ikut memakai warna yang sama. Warna untuk sebuah arti
//! selalu diambil dari nama yang sama:
//!
//! | Warna | Arti |
//! | --- | --- |
//! | `success` | Berhasil, atau file baru |
//! | `warning` | Perlu diperhatikan, atau file yang diubah |
//! | `danger` | Gagal, konflik, atau file yang dihapus |
//! | `info` | Yang sedang dipakai, atau file yang berpindah |
//! | `primary` | Latar tombol utama saja; terlalu gelap untuk tulisan |

use std::{rc::Rc, sync::Arc};

use gpui_kit::{
    App, FontFeatures, Pixels, Rems, Window,
    base::{self, ScrollbarThumbStyle},
    component::{Theme, ThemeMode, ThemeRegistry},
    px, rems,
};

use crate::settings::{Appearance, FontSize, Scheme};

/// Satu rem mengikuti ukuran dasar tema, semula 14 px.
pub(crate) const fn text(size: f32) -> Rems {
    rems(size / 14.)
}

const THEMES: &str = include_str!("../themes/gitok.json");

/// Tulisan pelengkap yang boleh terlewat, misalnya jumlah di dalam tombol.
pub(crate) const TINY: Rems = text(10.);
/// Keterangan, angka, dan tautan.
pub(crate) const SMALL: Rems = text(11.);
/// Tombol dan isi diff.
pub(crate) const COMPACT: Rems = text(11.5);
/// Tab dan penjelasan.
pub(crate) const MEDIUM: Rems = text(12.);

/// Judul halaman.
pub(crate) const TITLE: Rems = text(18.);

/// Ikon untuk satu baris daftar atau tindakan di ujungnya.
pub(crate) const ROW_ICON: Pixels = px(14.);
/// Hash, nomor baris, dan angka yang dibandingkan antarbaris.
pub(crate) const IDENTIFIER: Rems = MEDIUM;

/// Tebal cincin fokus.
pub(crate) const RING: Pixels = px(2.);

/// Jarak isi dari tepi panel yang bisa digulir. Seluruh jalur scrollbar ada di
/// dalamnya, jadi ia tidak menutupi baris maupun merebut klik tombolnya.
pub(crate) const GUTTER: Pixels = px(12.);
/// Tebal batang scrollbar dan jaraknya dari tepi. Bersama-sama 8 px, sama
/// dengan jarak kanan bawaan komponen diff yang tidak bisa diatur.
const THUMB: Pixels = px(6.);
const THUMB_INSET: Pixels = px(2.);

pub(crate) fn init(cx: &mut App) {
    let registry = ThemeRegistry::global_mut(cx);
    registry
        .load_themes_from_str(THEMES)
        .expect("themes/gitok.json must be valid");
    install_palette(Scheme::System, cx);
    slim_scrollbar(cx);
}

fn install_palette(scheme: Scheme, cx: &mut App) {
    let registry = ThemeRegistry::global(cx);
    let theme = |name: &str| Rc::clone(&registry.themes()[name]);
    let light = theme(if scheme == Scheme::Paper {
        "Gitok Paper"
    } else {
        "Gitok Light"
    });
    let dark = theme(if scheme == Scheme::Midnight {
        "Gitok Midnight"
    } else {
        "Gitok Dark"
    });
    Theme::update(cx, |theme| {
        theme.light_theme = light;
        theme.dark_theme = dark;
    });
}

pub(crate) fn apply(appearance: Appearance, window: &mut Window, cx: &mut App) {
    install_palette(appearance.theme, cx);
    match appearance.theme {
        Scheme::System => Theme::sync_system_appearance(Some(window), cx),
        Scheme::Light | Scheme::Paper => Theme::change(ThemeMode::Light, Some(window), cx),
        Scheme::Dark | Scheme::Midnight => Theme::change(ThemeMode::Dark, Some(window), cx),
    }
    // Memuat palet juga mengembalikan ukuran font ke bawaan tema.
    Theme::update(cx, |theme| {
        theme.font_size = px(match appearance.font {
            FontSize::Small => 12.,
            FontSize::Default => 14.,
            FontSize::Large => 16.,
        });
    });
    slim_scrollbar(cx);
}

/// gpui-kit menulis ulang gaya scrollbar setiap kali temanya berubah, jadi ini
/// dipanggil setelahnya.
fn slim_scrollbar(cx: &mut App) {
    let scrollbar = &mut base::Theme::global_mut(cx).scrollbar;
    let styles = scrollbar.styles().clone();
    let slim = |thumb: ScrollbarThumbStyle| thumb.width(THUMB).inset(THUMB_INSET);
    *scrollbar = scrollbar.clone().with_styles(
        styles
            .track(|track| track.width(GUTTER))
            .track_hover(|track| track.width(GUTTER))
            .track_active(|track| track.width(GUTTER))
            .thumb(slim)
            .thumb_hover(slim)
            .thumb_active(slim),
    );
}

/// Semua angka sama lebar, supaya tulisan di sebelahnya tidak bergeser saat
/// jumlahnya berubah.
pub(crate) fn steady_digits() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".into(), 1)]))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use serde::Deserialize;

    use super::*;

    #[derive(Deserialize)]
    struct File {
        themes: Vec<Colors>,
    }

    #[derive(Deserialize)]
    struct Colors {
        name: String,
        colors: HashMap<String, String>,
    }

    /// Rumus WCAG: 1 berarti sama terang, 21 berarti hitam di atas putih.
    fn contrast(one: &str, other: &str) -> f32 {
        let light = |color: &str| {
            let part = |at: usize| {
                let value = u8::from_str_radix(&color[at..at + 2], 16).unwrap();
                let value = f32::from(value) / 255.;
                if value <= 0.04045 {
                    value / 12.92
                } else {
                    ((value + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * part(1) + 0.7152 * part(3) + 0.0722 * part(5)
        };
        let (one, other) = (light(one), light(other));
        (one.max(other) + 0.05) / (one.min(other) + 0.05)
    }

    #[test]
    fn every_state_can_be_read_in_all_themes() {
        let file: File = serde_json::from_str(THEMES).unwrap();
        assert_eq!(file.themes.len(), 4);
        for Colors { name, colors } in file.themes {
            let color = |key: &str| colors[key].as_str();
            for fill in [
                "background",
                "sidebar.background",
                "secondary.background",
                "list.hover.background",
                "muted.background",
                "border",
                "secondary.active.background",
            ] {
                for text in [
                    "foreground",
                    "muted.foreground",
                    "success.background",
                    "warning.background",
                    "danger.background",
                    "info.background",
                    // Dipakai diff bawaan.
                    "base.green",
                    "base.yellow",
                    "base.red",
                    "base.blue",
                    // Garis fokus cukup 3, tetapi warnanya sama dengan `info`.
                    "ring",
                ] {
                    let contrast = contrast(color(text), color(fill));
                    assert!(contrast >= 4.5, "{name}: {text} on {fill}: {contrast}");
                }
            }
            for button in ["primary", "button.danger"] {
                let text = color(&format!("{button}.foreground"));
                let contrast = contrast(text, color(&format!("{button}.background")));
                assert!(contrast >= 4.5, "{name}: {button}: {contrast}");
            }
            // Setiap keadaan lebih kuat dari yang sebelumnya.
            for steps in [
                // Baris daftar: biasa, ditunjuk, terbuka, ditekan.
                [
                    "background",
                    "list.hover.background",
                    "muted.background",
                    "border",
                ],
                // Repo di sidebar: biasa, ditunjuk, terpilih, ditekan.
                [
                    "sidebar.background",
                    "muted.background",
                    "border",
                    "secondary.active.background",
                ],
                // Tombol, dari latar halaman: biasa, ditunjuk, ditekan.
                [
                    "background",
                    "secondary.background",
                    "border",
                    "secondary.active.background",
                ],
            ] {
                let steps = steps.map(|step| contrast(color("background"), color(step)));
                let is_stronger = steps.windows(2).all(|pair| pair[1] > pair[0] + 0.02);
                assert!(is_stronger, "{name}: {steps:?}");
            }
        }
    }
}
