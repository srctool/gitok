//! Perubahan skala GPUI dalam jendela yang sama, tanpa mengubah layar OS.
use std::{path::Path, time::Duration};

use super::{
    super::{COMMIT_TOOLS, FIRST_TAB, FontSize, Page, Panel, Settings, folders, px},
    Appearance, Flow, Scheme, capture, resize, results_for,
};

#[cfg(target_os = "macos")]
fn check_title_bar() {
    use objc2_app_kit::NSWindowButton;

    let window = super::test_window();
    assert!(window.isMovable());
    for kind in [
        NSWindowButton::CloseButton,
        NSWindowButton::MiniaturizeButton,
        NSWindowButton::ZoomButton,
    ] {
        let button = window
            .standardWindowButton(kind)
            .expect("standard title bar button");
        assert!(
            button.isEnabled() && !button.isHiddenOrHasHiddenAncestor(),
            "{kind:?}"
        );
    }
    // Pindahkan jendela uji sebentar. Kembalikan letaknya sebelum memeriksa hasil.
    let start = window.frame().origin;
    let mut target = start;
    target.x += 12.;
    window.setFrameOrigin(target);
    let moved = window.frame().origin;
    window.setFrameOrigin(start);
    assert_eq!(moved, target);
    assert_eq!(window.frame().origin, start);
}

fn check_glyphs(flow: &mut Flow<'_>) {
    use gpui_kit::component::ActiveTheme as _;
    flow.with_window(|w, cx| {
        for sample in ["café", "東京", "مرحبا", "🚀"] {
            let mut run = w.text_style().to_run(sample.len());
            run.font.family = cx.theme().font_family.clone();
            let line =
                w.text_system()
                    .shape_line(sample.into(), cx.theme().font_size, &[run], None);
            assert!(
                line.width > px(0.) && !line.runs.is_empty(),
                "blank {sample}"
            );
            // ID nol adalah glyph .notdef.
            for run in &line.runs {
                assert!(
                    run.glyphs.iter().all(|glyph| glyph.id.0 != 0),
                    "missing glyph in {sample}"
                );
            }
        }
    });
}

pub(super) async fn run(flow: &mut Flow<'_>) {
    const DRAFT: &str = "Review café · 東京 · مرحبا · 🚀";
    // Tes interaksi juga bisa berjalan di layar 1×. Ekspor gambar hanya
    // bila permukaan render cukup untuk seluruh rangkaian.
    let results = (cfg!(target_os = "macos") && flow.with_window(|w, _| w.scale_factor() >= 2.))
        .then(|| results_for("scale"));
    let repo = flow.with(|app, _, _| app.navigation.repo().unwrap().clone());
    resize(flow, 900, 540).await;
    #[cfg(target_os = "macos")]
    check_title_bar();
    flow.with(|app, w, cx| {
        app.update = None;
        app.choose_appearance(
            Appearance {
                theme: Scheme::Light,
                font: FontSize::Large,
            },
            w,
            cx,
        );
        app.panes
            .update(cx, |panes, cx| panes.resize_panel(0, px(225.), w, cx));
    });
    flow.write(&repo, DRAFT);
    flow.open_file(Path::new("long.txt"));
    flow.until("the two hunks", |app| {
        app.navigation
            .tab()
            .file
            .as_ref()
            .is_some_and(|f| f.parts.len() == 2)
    })
    .await;
    flow.draw();
    flow.with(|app, w, cx| {
        app.file_panels
            .update(cx, |panes, cx| panes.resize_panel(0, px(265.), w, cx))
    });
    flow.pause(Duration::from_millis(350)).await;
    let focus = flow.with(|app, w, cx| {
        let ix = app.sidebar_index(&repo, cx).unwrap();
        let focus = app.repositories_place.rows.of(ix, cx);
        focus.focus(w, cx);
        focus
    });
    for percent in [100, 125, 150, 200, 100] {
        flow.with_window(|w, _| w.set_scale_factor(percent as f32 / 100.));
        flow.draw();
        flow.draw();
        let (sidebar, files, focused) = flow.with(|app, w, cx| {
            (
                app.panes.read(cx).sizes()[0],
                app.file_panels.read(cx).sizes()[0],
                focus.is_focused(w),
            )
        });
        // Pembulatan tepi saat skala pecahan tidak boleh menggeser panel
        // lebih dari satu piksel fisik atau mengubah preferensi tersimpan.
        for (actual, expected) in [(sidebar, 225.), (files, 265.)] {
            let error = (f32::from(actual) - expected).abs() * percent as f32 / 100.;
            assert!(error <= 1., "{percent}% {actual:?} expected {expected}");
        }
        assert!(focused, "repository focus at {percent}%");
        assert_eq!(flow.message(&repo), DRAFT);
        assert_eq!(
            flow.with_window(|w, _| w.scale_factor()),
            percent as f32 / 100.
        );
        check_glyphs(flow);
        if let Some(results) = &results {
            let frame = capture(flow, 900, 540, percent);
            frame.save(results.join(format!("{percent}.png"))).unwrap();
        }
        for expanded in [true, false] {
            flow.click_control(COMMIT_TOOLS);
            assert!(
                flow.with(|app, _, _| app
                    .navigation
                    .tab()
                    .file
                    .as_ref()
                    .is_some_and(|file| file.commit_tools == expanded)),
                "Commit tools at {percent}%"
            );
        }
        flow.with(|_, w, cx| focus.focus(w, cx));
        println!(
            "Scale {percent}%, panels {sidebar:?} and {files:?}, glyphs, draft and clicks verified"
        );
    }
    let saved = Settings::load(folders::settings()).0;
    assert_eq!(
        (saved.width(Panel::Sidebar), saved.width(Panel::Files)),
        (225., 265.)
    );
    flow.with(|app, _, cx| app.close_file(cx));
    for percent in [100, 125, 150, 200] {
        flow.with_window(|w, _| w.set_scale_factor(percent as f32 / 100.));
        for page in [Page::History, Page::Changes] {
            flow.click_control(FIRST_TAB + page as usize);
            assert_eq!(flow.with(|app, _, _| app.navigation.page()), page);
        }
        flow.with(|_, w, cx| focus.focus(w, cx));
        for key in ["down", "up"] {
            flow.press(key);
            flow.draw();
            assert_eq!(
                flow.with(|app, _, _| app.navigation.repo() == Some(&repo)),
                key == "up"
            );
        }
        assert_eq!(flow.message(&repo), DRAFT);
        println!("Scale {percent}%, tab clicks and repository keys verified");
    }
}
