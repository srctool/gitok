//! Skenario semantik GPUI dari jendela Gitok Dev dan repo sementara.
use std::{path::Path, time::Duration};

use super::{
    super::{Action, COMMIT_TOOLS, FIRST_TAB, Page, git},
    Flow, resize,
};
use serde_json::Value;

// Minta anak aksesibilitas jendela ini agar AccessKit aktif tanpa menyalakan
// VoiceOver atau meminta akses ke jendela aplikasi lain.
#[cfg(target_os = "macos")]
fn activate() {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSAccessibility, NSApplication};

    let app = NSApplication::sharedApplication(MainThreadMarker::new().unwrap());
    let window = app
        .mainWindow()
        .or_else(|| app.keyWindow())
        .expect("Gitok window");
    let view = window.contentView().unwrap();
    let _ = view.accessibilityChildren();
}

struct Tree(Value);

impl Tree {
    fn read(flow: &mut Flow<'_>) -> Self {
        flow.draw();
        let data = flow
            .with_window(|w, _| w.debug_a11y_tree_json())
            .expect("active accessibility tree");
        Self(serde_json::from_str(&data).unwrap())
    }

    fn nodes(&self) -> impl Iterator<Item = &Value> {
        self.0["nodes"]
            .as_object()
            .unwrap()
            .values()
            .map(|n| &n["aria"])
    }

    fn node(&self, role: &str, label: &str) -> &Value {
        self.nodes()
            .find(|a| a["role"] == role && a["label"] == label)
            .unwrap_or_else(|| panic!("missing {role} {label:?}"))
    }

    fn alert(&self) -> &str {
        self.nodes()
            .find(|a| a["role"] == "Alert")
            .expect("Fetch alert")["label"]
            .as_str()
            .expect("alert message")
    }

    fn focused(&self) -> &Value {
        let id = self.0["gpui_focus"].as_str().expect("focused control");
        &self.0["nodes"][id]["aria"]
    }

    fn repo_focus(&self, name: &str) {
        let focused = self.focused();
        assert_eq!(focused["role"], "Button");
        assert_eq!(focused["selected"], true, "{focused}");
        assert!(
            focused["label"].as_str().unwrap().starts_with(name),
            "{focused}"
        );
    }
}

pub(super) async fn run(flow: &mut Flow<'_>) {
    resize(flow, 800, 480).await;
    #[cfg(target_os = "macos")]
    activate();
    flow.pause(Duration::from_millis(200)).await;
    flow.draw();
    assert!(
        flow.with_window(|w, _| w.is_a11y_active()),
        "activate a screen reader before running this scenario"
    );
    let root = flow.with(|app, w, cx| {
        let repo = app.navigation.repo().unwrap().clone();
        let ix = app.sidebar_index(&repo, cx).unwrap();
        app.repositories_place.rows.of(ix, cx).focus(w, cx);
        repo
    });
    let tree = Tree::read(flow);
    tree.repo_focus("project, main, 1 changed path,");
    tree.node("Button", "Preview incoming commits, 0");
    tree.node("Button", "Preview outgoing commits, 0");
    tree.node("Button", "More repository actions");
    tree.node("MultilineTextInput", "Commit message");
    assert_eq!(tree.node("Button", "Changes")["selected"], true);
    assert_eq!(tree.node("Button", "History")["selected"], false);
    for (key, name) in [
        ("down", "libs/auth,"),
        ("down", "libs/core,"),
        ("up", "libs/auth,"),
        ("up", "project,"),
    ] {
        flow.press(key);
        Tree::read(flow).repo_focus(name);
    }
    flow.click_control(FIRST_TAB + Page::History as usize);
    flow.listed().await;
    let history = Tree::read(flow);
    assert_eq!(history.node("Button", "History")["selected"], true);
    assert_eq!(history.node("Button", "Changes")["selected"], false);
    flow.click_control(FIRST_TAB + Page::Changes as usize);
    flow.open_file(Path::new("long.txt"));
    flow.until("both hunks", |app| {
        app.navigation
            .tab()
            .file
            .as_ref()
            .is_some_and(|f| f.parts.len() == 2)
    })
    .await;
    assert_eq!(
        Tree::read(flow).node("Button", "Commit tools")["expanded"],
        false
    );
    flow.click_control(COMMIT_TOOLS);
    assert_eq!(
        Tree::read(flow).node("Button", "Hide tools")["expanded"],
        true
    );
    flow.with(|app, _, cx| app.close_file(cx));

    // Kegagalan Fetch lokal yang dapat diulang tanpa menghubungi hosting.
    git(
        &root,
        &["remote", "set-url", "origin", "../missing-remote.git"],
    );
    flow.slow_down(&["project ", " fetch "]);
    flow.with(|app, w, cx| app.act_here(Some(Action::Fetch), w, cx));
    let progress = flow.progress(&root).await;
    Tree::read(flow).node("Status", &progress);
    flow.idle().await;
    flow.slow_finished().await;
    let error = flow.with(|app, _, _| app.notice.as_ref().expect("failed Fetch").text.clone());
    assert!(!error.is_empty());
    let failed = Tree::read(flow);
    let first = error.lines().next().unwrap();
    let message = failed.alert();
    assert!(
        message.starts_with("project · ") && message.contains(first),
        "{message}"
    );
    assert!(!message.contains(&*error));
    assert_eq!(failed.node("Button", "Show details")["expanded"], false);
    assert!(
        !failed
            .nodes()
            .any(|a| a["role"] == "Status" && a["label"] == progress)
    );
    // Urutan relatif tetap sama meski ada tombol tambahan antar-platform.
    flow.with(|app, w, cx| {
        let ix = app.sidebar_index(&root, cx).unwrap();
        app.repositories_place.rows.of(ix, cx).focus(w, cx);
    });
    let mut order = [
        "Show failed operation in project",
        "Review fetch targets",
        "Fetch",
        "Pull",
        "Preview incoming commits, 0",
        "Sync",
        "More repository actions",
        "Changes",
        "History",
        "All Changes",
        "Show details",
    ]
    .into_iter()
    .peekable();
    for _ in 0..failed.nodes().count() {
        flow.press("tab");
        let view = Tree::read(flow);
        let label = view.focused()["label"].as_str().expect("named tab stop");
        assert!(!label.trim().is_empty());
        if order.next_if_eq(&label).is_some() && order.peek().is_none() {
            break;
        }
    }
    assert_eq!(order.next(), None, "missing or out-of-order tab stop");
    flow.press("enter");
    let expanded = Tree::read(flow);
    assert_eq!(expanded.focused()["label"], "Hide details");
    assert_eq!(expanded.focused()["expanded"], true);
    assert!(
        expanded
            .alert()
            .contains(&format!("project · fetch failed\n{error}")),
        "{}",
        expanded.alert()
    );
    flow.press("enter");
    let collapsed = Tree::read(flow);
    assert_eq!(collapsed.focused()["label"], "Show details");
    assert_eq!(collapsed.alert(), message);
    println!(
        "Verified control names, repository focus, selection, expansion, progress and failure"
    );
}
