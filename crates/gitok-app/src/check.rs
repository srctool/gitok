//! `gitok --check-window`: buka jendela sungguhan, tunggu sampai isinya benar-
//! benar tergambar, lalu keluar. Dipakai CI untuk membuktikan bahwa tampilan
//! berjalan di tiap OS, yang tidak terlihat dari kompilasi.
//!
//! `gitok --check-flows` juga menjalankan alur kerja di jendela itu.

use std::{ffi::OsStr, process, thread, time::Duration};

use gpui_kit::Window;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Check {
    Window,
    /// Hanya ada di build Dev.
    #[cfg(not(feature = "production"))]
    Flows,
}

/// Frame pertama bisa selesai sebelum font dan ikon dimuat.
const FRAMES: usize = 5;

impl Check {
    pub(crate) fn named(argument: &OsStr) -> Option<Self> {
        match argument.to_str()? {
            "--check-window" => Some(Self::Window),
            #[cfg(not(feature = "production"))]
            "--check-flows" => Some(Self::Flows),
            _ => None,
        }
    }

    /// Jendela yang tidak pernah tergambar tidak memberi galat, jadi dibatasi.
    pub(crate) fn start(self) {
        let timeout = Duration::from_secs(match self {
            Self::Window => 60,
            #[cfg(not(feature = "production"))]
            // Di Windows rangkaian GUI lengkap bisa melewati lima menit
            // saat membuat repo sementara dan menjalankan proses Git.
            Self::Flows => {
                if cfg!(windows) {
                    10 * 60
                } else {
                    5 * 60
                }
            }
        });
        thread::spawn(move || {
            thread::sleep(timeout);
            fail(format_args!("not finished in {timeout:?}"));
        });
    }
}

pub(crate) fn fail(reason: impl std::fmt::Display) -> ! {
    eprintln!("Check failed: {reason}");
    process::exit(1);
}

pub(crate) fn watch(window: &Window) {
    wait(FRAMES, window);
}

fn wait(frames: usize, window: &Window) {
    window.on_next_frame(move |window, cx| {
        if frames > 1 {
            window.refresh();
            return wait(frames - 1, window);
        }
        // Keduanya hanya diketahui di Linux.
        let graphics = window.gpu_specs().map_or_else(
            || "unknown".into(),
            |gpu| {
                format!(
                    "{} ({}, software: {})",
                    gpu.device_name, gpu.driver_info, gpu.is_software_emulated
                )
            },
        );
        println!(
            "Window drawn. Display server: {:?}. Graphics: {graphics}",
            cx.compositor_name()
        );
        cx.quit();
    });
}
