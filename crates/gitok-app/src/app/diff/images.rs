//! Perbandingan dua versi gambar. Pembacaan dan dekode hanya di thread latar.

use std::{io::Cursor, path::Path, sync::Arc};

use gitok_core::{Change, FileContent};
use gpui_kit::{
    App, AppContext as _, Div, Entity, IntoElement, ParentElement as _, RenderImage, Styled as _,
    component::{ActiveTheme as _, h_flex, v_flex},
    div, img,
};
use image::{Frame, ImageFormat, ImageReader, Limits};

use super::Source;
use crate::theme;

pub(super) struct Images([Preview; 2]);

enum Preview {
    Image(Arc<RenderImage>, u32, u32),
    Note(&'static str),
}

fn supported(format: ImageFormat) -> bool {
    matches!(
        format,
        ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::Gif | ImageFormat::WebP
    )
}

impl Images {
    pub(super) fn load(repo: &Path, source: &Source, change: &Change) -> Option<Self> {
        let candidate = |path: &Path| ImageFormat::from_path(path).is_ok_and(supported);
        if change.is_submodule
            || !(candidate(&change.path) || change.original.as_deref().is_some_and(candidate))
        {
            return None;
        }
        let pair = match source {
            Source::Area(area) => gitok_core::versions(repo, *area, change),
            Source::Compare(pair) => pair.versions(repo, change),
            Source::Commit(commit) => gitok_core::commit_versions(repo, commit, change),
        };
        // Ekstensi saja tidak cukup. Misalnya pointer Git LFS tetap bisa
        // ditampilkan sebagai diff teks.
        if !pair.iter().any(|side| match side {
            FileContent::Bytes(bytes) => image::guess_format(bytes).is_ok_and(supported),
            FileContent::TooLarge => true,
            _ => false,
        }) {
            return None;
        }
        Some(Self(pair.map(Preview::read)))
    }

    pub(super) fn track(self, cx: &mut App) -> Entity<Self> {
        cx.new(|cx| {
            // GPUI menyimpan tekstur sampai diminta melepaskannya.
            cx.on_release(|images: &mut Self, cx| {
                for side in &images.0 {
                    if let Preview::Image(image, ..) = side {
                        cx.drop_image(image.clone(), None);
                    }
                }
            })
            .detach();
            self
        })
    }

    pub(super) fn render(&self, cx: &App) -> Div {
        h_flex()
            .size_full()
            .child(self.0[0].render("Before", cx))
            .child(
                self.0[1]
                    .render("After", cx)
                    .border_l_1()
                    .border_color(cx.theme().border),
            )
    }

    #[cfg(not(feature = "production"))]
    pub(super) fn widths(&self) -> [Option<u32>; 2] {
        self.0.each_ref().map(|side| match side {
            Preview::Image(_, width, _) => Some(*width),
            _ => None,
        })
    }
}

impl Preview {
    fn read(content: FileContent) -> Self {
        let bytes = match content {
            FileContent::Missing => return Self::Note("No file"),
            FileContent::TooLarge => return Self::Note("File exceeds 16 MiB"),
            FileContent::Unavailable => return Self::Note("File unavailable"),
            FileContent::Bytes(bytes) => bytes,
        };
        let Ok(format) = image::guess_format(&bytes) else {
            return Self::Note("No preview");
        };
        if !supported(format) {
            return Self::Note("Unsupported format");
        }
        let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
        let mut limits = Limits::default();
        limits.max_image_width = Some(4096);
        limits.max_image_height = Some(4096);
        limits.max_alloc = Some(64 * 1024 * 1024);
        reader.limits(limits);
        let image = match reader.decode() {
            Ok(image) => image,
            Err(image::ImageError::Limits(_)) => return Self::Note("Image too large"),
            Err(_) => return Self::Note("Cannot decode image"),
        };
        let mut rgba = image.into_rgba8();
        let (width, height) = rgba.dimensions();
        // GPUI memakai BGRA. Untuk animasi cukup tampilkan bingkai pertama.
        for pixel in rgba.pixels_mut() {
            pixel.0.swap(0, 2);
        }
        Self::Image(
            Arc::new(RenderImage::new([Frame::new(rgba)])),
            width,
            height,
        )
    }

    fn render(&self, label: &'static str, cx: &App) -> Div {
        let (title, content) = match self {
            Self::Note(note) => (label.to_owned(), div().child(*note).into_any_element()),
            Self::Image(image, w, h) => (
                format!("{label} · {w} × {h}"),
                img(image.clone()).size_full().into_any_element(),
            ),
        };
        v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .p_2()
            .gap_2()
            .text_size(theme::MEDIUM)
            .text_color(cx.theme().muted_foreground)
            .child(div().text_center().child(title))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .justify_center()
                    .overflow_hidden()
                    .child(content),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_raster_formats_but_keeps_text_pointers_in_the_patch_view() {
        use gitok_core::{Area, ChangeKind, Snapshot};

        let dir = tempfile::TempDir::new().unwrap();
        let mut change = Change {
            path: "test.PNG".into(),
            kind: ChangeKind::Untracked,
            original: None,
            is_submodule: false,
            snapshot: Snapshot::default(),
        };
        let load =
            |change: &Change| Images::load(dir.path(), &Source::Area(Area::Unstaged), change);
        let image = image::RgbImage::from_pixel(7, 5, image::Rgb([80, 130, 220]));
        for name in ["test.PNG", "test.jpg", "test.gif", "test.webp"] {
            change.path = name.into();
            let path = dir.path().join(name);
            image.save(&path).unwrap();
            let pair = load(&change).unwrap();
            assert!(
                matches!(pair.0, [Preview::Note("No file"), Preview::Image(_, 7, 5)]),
                "{name}"
            );
            std::fs::write(path, "version https://git-lfs.github.com/spec/v1\n").unwrap();
            assert!(load(&change).is_none(), "{name}");
        }
    }

    #[test]
    fn converts_to_bgra_and_refuses_invalid_or_oversized_images() {
        let preview = |width| {
            let image = image::RgbaImage::from_pixel(width, 1, image::Rgba([18, 27, 64, 192]));
            let mut bytes = Cursor::new(Vec::new());
            image.write_to(&mut bytes, ImageFormat::Png).unwrap();
            Preview::read(FileContent::Bytes(bytes.into_inner()))
        };
        let Preview::Image(image, 1, 1) = preview(1) else {
            panic!("PNG")
        };
        assert_eq!(image.as_bytes(0).unwrap(), &[64, 27, 18, 192]);
        assert!(matches!(preview(4097), Preview::Note("Image too large")));
        let broken = FileContent::Bytes(b"\x89PNG\r\n\x1a\n".to_vec());
        assert!(matches!(
            Preview::read(broken),
            Preview::Note("Cannot decode image")
        ));
    }
}
