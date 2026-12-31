//! Regresi visual dari scene GPUI, tanpa menangkap isi desktop.
use std::{env, fs, path::Path, time::Duration};

use image::RgbaImage;

use super::{Appearance, Flow, Scheme, check};
use crate::app::{
    chooser::Chooser, git_check::NOT_INSTALLED, navigation::Navigation, project::Project,
};

mod accessibility;
#[cfg(target_os = "macos")]
mod folder;
mod scale;

#[cfg(target_os = "macos")]
fn test_window() -> objc2::rc::Retained<objc2_app_kit::NSWindow> {
    let app =
        objc2_app_kit::NSApplication::sharedApplication(objc2::MainThreadMarker::new().unwrap());
    app.windows()
        .iter()
        .find(|window| window.title().to_string() == crate::channel::NAME)
        .expect("Gitok window")
}

pub(super) async fn run(flow: &mut Flow<'_>) {
    let record = match env::var("GITOK_VISUAL").as_deref() {
        Ok("accessibility") => return accessibility::run(flow).await,
        Ok("changes") => return changes(flow).await,
        Ok("sidebar") => return sidebar(flow).await,
        Ok("history") => return history(flow).await,
        #[cfg(target_os = "macos")]
        Ok("folder") => return folder::run(flow).await,
        Ok("scale") => return scale::run(flow).await,
        Ok("settings") => return settings(flow).await,
        Ok("record") => true,
        Ok("check") => false,
        _ => check::fail(
            "GITOK_VISUAL must be record, check, accessibility, changes, history, scale, settings, sidebar or folder (macOS)",
        ),
    };
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let references = manifest.join("tests/visual").join(env::consts::OS);
    let results = manifest.join("../../target/visual").join(env::consts::OS);
    fs::create_dir_all(if record { &references } else { &results }).unwrap();
    flow.with(|app, _, _| {
        app.chooser = Chooser::new(Default::default());
        app.navigation = Navigation::starting_at(None);
        app.project = Project::default();
        app.update = None;
    });
    let (appearance, verified) =
        flow.with(|app, _, _| (app.settings.appearance(), app.git_check.verified.clone()));
    for (name, theme) in [("light", Scheme::Light), ("dark", Scheme::Dark)] {
        flow.with(|app, window, cx| {
            app.choose_appearance(
                Appearance {
                    theme,
                    ..appearance
                },
                window,
                cx,
            );
        });
        flow.pause(Duration::from_millis(250)).await;
        for scale in [1, 2] {
            for state in ["empty", "loading", "failed"] {
                flow.with(|app, window, cx| {
                    app.project = if state == "loading" {
                        Project::visual_loading()
                    } else {
                        Project::default()
                    };
                    app.git_check.verified = if state == "failed" {
                        None
                    } else {
                        verified.clone()
                    };
                    app.git_check.problem = (state == "failed").then(|| NOT_INSTALLED.to_owned());
                    window.set_scale_factor(scale as f32);
                    cx.notify();
                });
                // Beri komponen resizable satu frame untuk menetapkan lebar panel.
                flow.draw();
                flow.draw();
                let actual = capture(flow, 900, 540, scale * 100);
                let file = format!("{name}-{state}-{scale}x.png");
                let reference = references.join(&file);
                if record {
                    actual.save(&reference).unwrap();
                    println!("recorded {file}");
                } else {
                    let expected = image::open(&reference).map(|img| img.into_rgba8());
                    let difference = expected
                        .map_err(|err| err.to_string())
                        .and_then(|expected| compare(&expected, &actual));
                    if let Err(reason) = difference {
                        let output = results.join(&file);
                        actual.save(&output).unwrap();
                        flow.failures += 1;
                        eprintln!(
                            "failed {file}: {reason}. Actual image: {}",
                            output.display()
                        );
                    } else {
                        println!("passed {file}");
                    }
                }
            }
        }
    }
}

fn capture(flow: &mut Flow<'_>, width: u32, height: u32, percent: u32) -> RgbaImage {
    flow.with_window(|window, _| {
        assert_eq!(window.scale_factor(), percent as f32 / 100.);
        let expected = gpui_kit::size(super::px(width as f32), super::px(height as f32));
        if window.viewport_size() != expected {
            check::fail(format_args!(
                "visual tests require a {width}x{height} logical viewport"
            ));
        }
        let frame = window
            .render_to_image()
            .unwrap_or_else(|err| check::fail(err));
        let (width, height) = (width * percent / 100, height * percent / 100);
        if frame.width() < width || frame.height() < height {
            check::fail(format_args!(
                "frame {:?} smaller than {width}x{height}",
                frame.dimensions()
            ));
        }
        // GPU tetap memakai ukuran layar asli ketika GPUI menggambar pada 1x.
        image::imageops::crop_imm(&frame, 0, 0, width, height).to_image()
    })
}

fn results_for(section: &str) -> std::path::PathBuf {
    let results = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/visual")
        .join(env::consts::OS)
        .join(section);
    fs::create_dir_all(&results).unwrap();
    results
}

async fn settled_frame(flow: &mut Flow<'_>, width: u32, height: u32) -> RgbaImage {
    flow.pause(Duration::from_millis(350)).await;
    // macOS dapat mengembalikan skala Retina selama resize.
    flow.with_window(|w, _| w.set_scale_factor(1.));
    flow.draw();
    flow.draw();
    capture(flow, width, height, 100)
}

async fn sidebar(flow: &mut Flow<'_>) {
    use super::{FontSize, Panel, Settings, folders, px};
    let results = results_for("sidebar");
    let root = flow.with(|app, _, _| app.navigation.repo().unwrap().clone());
    let extra =
        root.with_file_name("long-repository-name-with-unicode-東京-and-a-very-long-suffix");
    flow.with(|app, w, cx| app.open_folders(vec![extra.clone()], w, cx));
    flow.idle().await;
    assert_eq!(flow.status(&extra).unstaged.len(), 12);
    for width in [158., 380., 210.] {
        flow.draw();
        flow.with(|app, w, cx| {
            app.panes
                .update(cx, |state, cx| state.resize_panel(0, px(width), w, cx));
        });
        flow.draw();
        for (name, theme) in [("light", Scheme::Light), ("dark", Scheme::Dark)] {
            flow.with(|app, w, cx| {
                app.update = None;
                app.choose_appearance(
                    Appearance {
                        theme,
                        font: FontSize::Large,
                    },
                    w,
                    cx,
                );
                let ix = app.sidebar_index(&extra, cx).expect("added repository");
                app.repositories_place.rows.of(ix, cx).focus(w, cx);
            });
            flow.draw();
            flow.press("up");
            flow.draw();
            assert!(flow.with(|app, _, _| app.navigation.repo() != Some(&extra)));
            flow.press("down");
            flow.draw();
            assert!(flow.with(|app, _, _| app.navigation.repo() == Some(&extra)));
            let frame = settled_frame(flow, 900, 540).await;
            let file = format!("{name}-{width}.png");
            frame.save(results.join(&file)).unwrap();
            let actual = flow.with(|app, _, cx| app.panes.read(cx).sizes()[0]);
            assert_eq!(actual, px(width));
            assert_eq!(
                Settings::load(folders::settings()).0.width(Panel::Sidebar),
                width
            );
            println!("recorded {file}, sidebar width retained");
        }
    }
}

async fn resize(flow: &mut Flow<'_>, width: u32, height: u32) {
    use super::px;
    flow.with_window(|w, _| w.resize(gpui_kit::size(px(width as f32), px(height as f32))));
    flow.pause(Duration::from_millis(350)).await;
    flow.draw();
    flow.with(|app, window, cx| {
        app.panes
            .update(cx, |state, cx| state.resize_panel(0, px(210.), window, cx));
    });
}

async fn settings(flow: &mut Flow<'_>) {
    use super::{FontSize, Settings, folders};
    let results = results_for("settings");
    flow.with(|app, _, cx| {
        app.update = None;
        app.open_settings(cx);
        app.reopen_last(true, cx);
        // Jangan sertakan path pengguna atau folder acak runner pada gambar acuan.
        app.git_check.verified.as_mut().unwrap().path = "/usr/bin/git".into();
    });
    flow.until("settings agent scan", |app| {
        app.preferences
            .as_ref()
            .is_some_and(|p| p.installed.is_some())
    })
    .await;
    for (width, height) in [(800, 480), (1280, 800)] {
        resize(flow, width, height).await;
        for (size, font) in [("default", FontSize::Default), ("large", FontSize::Large)] {
            for (name, theme) in [("light", Scheme::Light), ("dark", Scheme::Dark)] {
                flow.with(|app, w, cx| {
                    app.choose_appearance(Appearance { theme, font }, w, cx);
                });
                let frame = settled_frame(flow, width, height).await;
                let file = format!("{name}-{size}-{width}x{height}.png");
                frame.save(results.join(&file)).unwrap();
                let (x, y) = flow.control_center(0).expect("Start with selector");
                assert!(x > 210. && x < width as f32 && y > 0. && y < height as f32);
                println!("recorded {file}, Start with at {x},{y}");
            }
        }
        for (key, expected) in [("down", false), ("up", true)] {
            flow.click_control(0);
            flow.pause(super::PAUSE).await;
            flow.press(key);
            flow.press("enter");
            flow.pause(super::PAUSE).await;
            assert_eq!(
                Settings::load(folders::settings()).0.reopens_last(),
                expected
            );
        }
    }
    flow.press("escape");
    flow.until("back to the repository", |app| app.preferences.is_none())
        .await;
}

async fn history(flow: &mut Flow<'_>) {
    use super::{FontSize, HistoryRow, Listing, Page, ROW};
    let results = results_for("history");
    flow.click_control(super::FIRST_TAB + Page::History as usize);
    flow.until("history rows", |app| {
        matches!(&app.navigation.tab().listing, Some(Ok(Listing::History { rows, .. })) if rows.len() > 32)
    }).await;
    for (width, height) in [(800, 480), (1280, 800)] {
        resize(flow, width, height).await;
        for (size, font) in [("default", FontSize::Default), ("large", FontSize::Large)] {
            for (name, theme) in [("light", Scheme::Light), ("dark", Scheme::Dark)] {
                flow.with(|app, w, cx| {
                    app.update = None;
                    app.choose_appearance(Appearance { theme, font }, w, cx);
                });
                let frame = settled_frame(flow, width, height).await;
                let file = format!("{name}-{size}-{width}x{height}.png");
                frame.save(results.join(&file)).unwrap();
                let count = flow.with(|app, _, _| {
                    let tab = app.navigation.tab();
                    let Some(Ok(Listing::History { rows, .. })) = &tab.listing else {
                        check::fail("History must be loaded");
                    };
                    let scroll = tab.listing_place.scroll.0.borrow();
                    let height = f32::from(scroll.base_handle.bounds().size.height);
                    assert_eq!(scroll.base_handle.offset().y, super::px(0.));
                    rows.iter()
                        .take((height / ROW).floor() as usize)
                        .filter(|row| matches!(row, HistoryRow::Commit(_)))
                        .count()
                });
                assert_eq!(
                    flow.control_center(super::MORE_REPO).is_some(),
                    width == 800
                );
                let (x, y) = flow
                    .control_center(super::OUTGOING)
                    .expect("outgoing preview");
                assert!(x > 210. && x < width as f32 && y > height as f32 - 46.);
                println!("recorded {file}, {count} complete commits");
            }
        }
        flow.click_control(super::HISTORY_FILE);
        flow.query("a.txt");
        let start = std::time::Instant::now();
        while flow.palette_state().1 != 1 && start.elapsed() < Duration::from_secs(5) {
            flow.pause(super::PAUSE).await;
        }
        assert_eq!(flow.palette_state().1, 1);
        flow.press("enter");
        flow.until("file history from toolbar", |app| {
            app.navigation
                .tab()
                .timeline
                .as_ref()
                .is_some_and(|v| v.history.is_some())
        })
        .await;
        flow.draw();
        flow.press("escape");
        flow.until("return to history", |app| {
            app.navigation.tab().timeline.is_none()
        })
        .await;
    }
}

async fn changes(flow: &mut Flow<'_>) {
    use super::{FontSize, px};
    let results = results_for("changes");
    let repo = flow.with(|app, _, _| app.navigation.repo().unwrap().to_owned());
    assert_eq!(flow.status(&repo).unstaged.len(), 40);
    for (width, height) in [(800, 480), (1280, 800)] {
        resize(flow, width, height).await;
        for (size, font) in [("default", FontSize::Default), ("large", FontSize::Large)] {
            for (name, theme) in [("light", Scheme::Light), ("dark", Scheme::Dark)] {
                flow.with(|app, window, cx| {
                    app.update = None;
                    app.choose_appearance(Appearance { theme, font }, window, cx);
                    cx.notify();
                });
                for state in ["changes", "diff"] {
                    if state == "diff" {
                        flow.with(|app, window, cx| {
                            let rows = app.shown_rows().unwrap();
                            let ix = rows
                                .iter()
                                .position(|row| {
                                    matches!(row, crate::app::changes::Row::File { change, .. }
                                    if change.path == Path::new("a.txt"))
                                })
                                .expect("a.txt in Changes");
                            let place = &app.navigation.tab().changes_place;
                            place.rows.of(ix, cx).focus(window, cx);
                        });
                        flow.draw();
                        flow.press("enter");
                        flow.until("one visible hunk", |app| {
                            app.navigation.tab().file.as_ref().is_some_and(|file| {
                                file.change.path == Path::new("a.txt") && file.parts.len() == 1
                            })
                        })
                        .await;
                        flow.draw();
                        flow.with(|app, window, cx| {
                            app.file_panels.update(cx, |state, cx| {
                                state.resize_panel(0, px(250.), window, cx)
                            });
                        });
                    }
                    let frame = settled_frame(flow, width, height).await;
                    let more = flow.control_center(super::MORE_REPO);
                    assert_eq!(more.is_some(), width == 800);
                    if let Some((x, y)) = more {
                        assert!(x > 210. && x < width as f32 && y > 0. && y < 80.);
                    }
                    let file = format!("{name}-{size}-{width}x{height}-{state}.png");
                    frame.save(results.join(&file)).unwrap();
                    let visible = flow.with(|app, _, _| {
                        let place = &app.navigation.tab().changes_place;
                        let scroll = place.scroll.0.borrow();
                        let height = f32::from(scroll.base_handle.bounds().size.height);
                        assert_eq!(scroll.base_handle.offset().y, px(0.));
                        app.shown_rows()
                            .unwrap()
                            .iter()
                            .take((height / super::ROW).floor() as usize)
                            .filter(|row| matches!(row, crate::app::changes::Row::File { .. }))
                            .count()
                    });
                    println!("recorded {file}, {visible} complete file rows");
                }
                flow.write(&repo, "Keep this draft");
                for expanded in [true, false] {
                    flow.click_control(super::COMMIT_TOOLS);
                    let file_ok = flow.with(|app, _, _| {
                        app.navigation.tab().file.as_ref().is_some_and(|file| {
                            file.change.path == Path::new("a.txt") && file.commit_tools == expanded
                        })
                    });
                    assert!(file_ok);
                    assert_eq!(flow.message(&repo), "Keep this draft");
                    let (x, y) = flow
                        .control_center(super::COMMIT_BUTTON)
                        .expect("Commit visible");
                    assert!(x > 210. && x < width as f32 && y > 0. && y < height as f32);
                }
                flow.write(&repo, "");
                flow.with(|app, _, cx| app.close_file(cx));
                assert!(flow.control_center(super::COMMIT_TOOLS).is_none());
            }
        }
        if width == 800 {
            // Watcher dimatikan dalam tes. Hanya Refresh dapat menemukan file baru.
            let marker = tempfile::Builder::new()
                .prefix("refresh-")
                .tempfile_in(&repo)
                .unwrap();
            flow.click_control(super::MORE_REPO);
            flow.pause(super::PAUSE).await;
            flow.press("down");
            flow.press("enter");
            flow.until("refresh from the repository menu", |app| {
                app.selected_repo()
                    .and_then(|repo| repo.status())
                    .is_some_and(|status| status.unstaged.len() == 41)
            })
            .await;
            drop(marker);
            flow.reload().await;
            assert_eq!(flow.status(&repo).unstaged.len(), 40);
        }
    }
}

fn compare(expected: &RgbaImage, actual: &RgbaImage) -> Result<(), String> {
    if expected.dimensions() != actual.dimensions() {
        return Err(format!(
            "expected {:?}, got {:?}",
            expected.dimensions(),
            actual.dimensions()
        ));
    }
    let mut differences = expected
        .enumerate_pixels()
        .zip(actual.pixels())
        .filter(|((_, _, a), b)| a != b);
    if let Some(((x, y, _), _)) = differences.next() {
        let changed = 1 + differences.count();
        return Err(format!("{changed} pixels changed, first at ({x}, {y})"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_pixels_match_but_single_channel_changes_fail() {
        let reference = RgbaImage::new(3, 2);
        let mut actual = reference.clone();
        assert_eq!(compare(&reference, &actual), Ok(()));
        actual.get_pixel_mut(2, 0)[3] = 1;
        actual.get_pixel_mut(0, 1)[0] = 1;
        assert_eq!(
            compare(&reference, &actual).unwrap_err(),
            "2 pixels changed, first at (2, 0)"
        );
    }

    #[test]
    fn swapped_dimensions_fail_even_with_identical_bytes() {
        assert!(compare(&RgbaImage::new(3, 2), &RgbaImage::new(2, 3)).is_err());
    }
}
