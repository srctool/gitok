#![cfg_attr(windows, windows_subsystem = "windows")]

// Makro GPUI menyebut crate `gpui`, yang di sini disediakan oleh gpui-kit.
extern crate gpui_kit as gpui;

mod app;
mod channel;
mod check;
mod components;
mod i18n;
mod motion;
mod platform;
mod projects;
mod settings;
mod storage;
mod theme;

use std::path::PathBuf;

use gpui_kit::{App, AppContext as _, QuitMode, TaskExt as _, Window};

use app::Gitok;
use check::Check;
use platform::{
    console,
    shortcuts::{self, Quit},
    termination, window,
};

const USAGE: &str = "Usage: gitok [folder]";

fn main() {
    #[cfg(not(feature = "production"))]
    app::flows::MAIN_ENTERED.get_or_init(std::time::Instant::now);
    console::attach_parent();
    let mut arguments = std::env::args_os().skip(1).peekable();
    let restarted =
        channel::PRODUCTION && arguments.next_if(|arg| arg == "--gitok-updated").is_some();
    let check = arguments.peek().and_then(|argument| Check::named(argument));
    if let Some(check) = check {
        arguments.next();
        check.start();
    }
    let folder = arguments.next();
    match folder.as_ref().and_then(|argument| argument.to_str()) {
        Some("--help" | "-h") => {
            println!("{USAGE}");
            return;
        }
        Some("--version" | "-V") => {
            println!(
                "{} {} ({})",
                channel::NAME,
                env!("CARGO_PKG_VERSION"),
                channel::BUNDLE_ID
            );
            return;
        }
        _ => {}
    }
    if arguments.next().is_some() {
        eprintln!("{USAGE}");
        std::process::exit(2);
    }
    // Path absolut, supaya tidak bergantung pada direktori kerja. Bukan
    // `canonicalize`: di Windows hasilnya berawalan yang tidak dikenal git.
    let folder = folder
        .map(PathBuf::from)
        .map(|path| std::path::absolute(&path).unwrap_or(path));

    // Lebih awal dari jendela, karena bertanya pada shell butuh waktu.
    gitok_core::prepare_environment();
    termination::install();
    #[cfg(not(feature = "production"))]
    app::flows::GPUI_STARTED.get_or_init(std::time::Instant::now);
    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        // Belum ada cara membuka jendela baru, jadi aplikasi tanpa jendela
        // tidak ada gunanya dibiarkan hidup di Dock.
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx| {
            #[cfg(not(feature = "production"))]
            app::flows::RUN_ENTERED.get_or_init(std::time::Instant::now);
            gpui_kit::init(cx);
            #[cfg(not(feature = "production"))]
            app::flows::KIT_READY.get_or_init(std::time::Instant::now);
            theme::init(cx);
            shortcuts::install(cx);
            #[cfg(not(feature = "production"))]
            app::flows::OPEN_STARTED.get_or_init(std::time::Instant::now);
            let options = window::options(cx);
            #[cfg(not(feature = "production"))]
            app::flows::OPTIONS_READY.get_or_init(std::time::Instant::now);
            let window = gpui_kit::open_window(options, cx, move |window, cx| {
                if check == Some(Check::Window) {
                    check::watch(window);
                }
                #[cfg(not(feature = "production"))]
                if check == Some(Check::Flows) {
                    app::flows::WINDOW_CREATED.get_or_init(std::time::Instant::now);
                }
                let gitok = cx.new(|cx| Gitok::new(folder, restarted, window, cx));
                if restarted || check == Some(Check::Window) {
                    window.activate_window();
                }
                #[cfg(not(feature = "production"))]
                if check == Some(Check::Flows) {
                    gitok.update(cx, |_, cx| app::flows::start(window, cx));
                }
                let owner = gitok.downgrade();
                let may_close = move |window: &mut Window, cx: &mut App| {
                    let answer = owner.update(cx, |this, cx| this.may_close(window, cx));
                    answer.unwrap_or(true)
                };
                window.on_window_should_close(cx, may_close.clone());
                let handle = window.window_handle();
                let may_quit = move |cx: &mut App| {
                    let answer = handle.update(cx, |_, window, cx| may_close(window, cx));
                    answer.unwrap_or(true)
                };
                termination::ask_first(cx, may_quit.clone());
                cx.on_action(move |_: &Quit, cx| {
                    let may_quit = may_quit.clone();
                    // Jendelanya sendiri mungkin sedang mengirim aksi ini.
                    cx.defer(move |cx| {
                        if may_quit(cx) {
                            cx.quit();
                        }
                    });
                });
                gitok
            });
            // Jendela yang tertutup penuh oleh aplikasi lain tidak digambar.
            cx.activate(true);
            if restarted {
                cx.spawn(async move |cx| {
                    if window.await.is_err() {
                        cx.update(|cx| cx.quit());
                    }
                })
                .detach();
            } else if check.is_some() {
                cx.spawn(async move |_| {
                    if let Err(error) = window.await {
                        check::fail(error);
                    }
                })
                .detach();
            } else {
                window.detach_and_log_err(cx);
            }
        });
}
