//! Uji menu dan panel folder AppKit di proses Gitok Dev sendiri.
use super::Flow;
use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::{NSApplication, NSOpenPanel};
use objc2_foundation::NSString;
use std::time::{Duration, Instant};

fn panel(app: &NSApplication) -> Option<Retained<NSOpenPanel>> {
    app.windows()
        .iter()
        .find_map(|w| w.downcast::<NSOpenPanel>().ok().filter(|p| p.isVisible()))
}

async fn cancel(flow: &mut Flow<'_>, app: &NSApplication, multiple: bool) {
    let start = Instant::now();
    let picker = loop {
        if let Some(picker) = panel(app) {
            break picker;
        }
        assert!(
            start.elapsed() < Duration::from_secs(8),
            "Open Folder did not appear"
        );
        flow.pause(Duration::from_millis(50)).await;
    };
    let mode = (
        picker.canChooseDirectories(),
        picker.canChooseFiles(),
        picker.allowsMultipleSelection(),
    );
    let title = picker.prompt().to_string();
    // SAFETY: AppKit menerima nil bila tindakan tidak memiliki pengirim.
    unsafe { picker.cancel(None) };
    assert_eq!(mode, (true, false, multiple));
    assert_eq!(title, "Open");
    flow.pause(Duration::from_millis(350)).await;
    assert!(panel(app).is_none(), "Open Folder is still visible");
}

pub(super) async fn run(flow: &mut Flow<'_>) {
    let app = NSApplication::sharedApplication(MainThreadMarker::new().unwrap());
    assert!(panel(&app).is_none());
    let root = flow.with(|app, _, _| app.navigation.repo().unwrap().clone());
    let draft = "Unchanged after cancellation · 東京";
    flow.write(&root, draft);
    let focus = flow.with(|app, w, cx| {
        let ix = app.sidebar_index(&root, cx).unwrap();
        let target = app.repositories_place.rows.of(ix, cx);
        target.focus(w, cx);
        target
    });
    flow.draw();
    let menu = app
        .mainMenu()
        .unwrap()
        .itemWithTitle(&NSString::from_str("File"))
        .unwrap()
        .submenu()
        .unwrap();
    let open = menu.indexOfItemWithTitle(&NSString::from_str("Open Folder…"));
    assert!(open >= 0);
    for multiple in [true, false] {
        if multiple {
            menu.performActionForItemAtIndex(open);
        } else {
            flow.with(|app, w, cx| app.choose_folder(Some(root.clone()), w, cx));
        }
        cancel(flow, &app, multiple).await;
        flow.draw();
        assert!(flow.with(|app, w, cx| app.navigation.repo() == Some(&root)
            && app.notice.is_none()
            && focus.is_focused(w)
            && !app.project.is_reading()
            && app.sidebar_index(&root, cx).is_some()));
        assert_eq!(flow.message(&root), draft);
        flow.press("down");
        assert!(flow.with(|app, _, _| app.navigation.repo() != Some(&root)));
        flow.press("up");
        flow.draw();
        assert_eq!(flow.message(&root), draft);
        assert!(flow.with(|app, _, _| app.navigation.repo() == Some(&root)));
        println!(
            "Folder selection multiple={multiple}: cancelled with focus, repo, draft and keyboard intact"
        );
    }
}
