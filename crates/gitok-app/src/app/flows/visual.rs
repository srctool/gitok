//! Regresi visual dari scene GPUI, tanpa menangkap isi desktop.
use std::{env, fs, path::Path, time::Duration};

use image::RgbaImage;

use super::{Appearance, Flow, Scheme, check};
use crate::app::{
    chooser::Chooser, git_check::NOT_INSTALLED, navigation::Navigation, project::Project,
};

pub(super) async fn run(flow: &mut Flow<'_>) {
    let record = match env::var("GITOK_VISUAL").as_deref() {
        Ok("record") => true,
        Ok("check") => false,
        _ => check::fail("GITOK_VISUAL must be record or check"),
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
                let actual = flow.with_window(|window, _| {
                    if window.viewport_size()
                        != gpui_kit::size(gpui_kit::px(900.), gpui_kit::px(540.))
                    {
                        check::fail("visual tests require a 900x540 logical viewport");
                    }
                    let frame = window
                        .render_to_image()
                        .unwrap_or_else(|err| check::fail(err));
                    let (width, height) = (900 * scale, 540 * scale);
                    if frame.width() < width || frame.height() < height {
                        check::fail(format_args!(
                            "frame {:?} smaller than {width}x{height}",
                            frame.dimensions()
                        ));
                    }
                    // GPU tetap memakai ukuran layar asli ketika GPUI menggambar pada 1x.
                    image::imageops::crop_imm(&frame, 0, 0, width, height).to_image()
                });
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
