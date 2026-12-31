//! Skenario semantik GPUI dari jendela Gitok Dev dan repo sementara.
use std::{path::Path, time::Duration};

use super::{
    super::{Action, COMMIT_TOOLS, FIRST_TAB, Page, git},
    Flow, resize,
};
use serde_json::Value;

#[cfg(target_os = "macos")]
mod macos;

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
        assert_eq!(focused["role"], "ListItem");
        assert_eq!(
            self.nodes()
                .filter(|a| a["role"] == "ListItem" && a["selected"] == true)
                .count(),
            1
        );
        #[cfg(target_os = "macos")]
        for row in self.nodes().filter(|a| a["role"] == "ListItem") {
            macos::check_repo(
                row["label"].as_str().unwrap(),
                row["selected"].as_bool().unwrap(),
            );
        }
        assert_eq!(focused["selected"], true, "{focused}");
        assert!(
            focused["label"].as_str().unwrap().starts_with(name),
            "{focused}"
        );
    }
}

#[cfg(target_os = "macos")]
fn check_toolbar_heights(flow: &mut Flow<'_>) {
    use super::{
        super::{FontSize, px},
        Appearance,
    };
    use crate::i18n::{controls, navigation};

    // Sisakan ruang yang cukup sempit agar menu repo tampil juga pada Small.
    let (original, width) = flow.with(|app, w, cx| {
        let width = app.panes.read(cx).sizes()[0];
        app.panes
            .update(cx, |panes, cx| panes.resize_panel(0, px(240.), w, cx));
        (app.settings.appearance(), width)
    });
    let native = flow.with_window(|w, _| w.scale_factor());
    for font in [FontSize::Small, FontSize::Default, FontSize::Large] {
        flow.with(|app, w, cx| app.choose_appearance(Appearance { font, ..original }, w, cx));
        for scale in [1., 1.25, 1.5, 2.] {
            flow.with_window(|w, _| w.set_scale_factor(scale));
            flow.draw();
            flow.draw();
            let expected = macos::height("Fetch");
            assert!(expected > 0.);
            for label in [
                "Pull",
                "Preview incoming commits, 0",
                "Sync",
                "All Changes",
                navigation::MORE_REPO_ACTIONS,
                "Full Screen",
                controls::DIFF_THEME,
                "Word Wrap",
            ] {
                let actual = macos::height(label);
                // Abaikan hanya galat konversi float GPUI ke koordinat AppKit.
                assert!(
                    (actual - expected).abs() < 0.001,
                    "{font:?} {scale}× {label} {actual}, Fetch {expected}"
                );
            }
            println!("Toolbar heights match at {font:?} {scale}×");
        }
    }
    flow.with(|app, w, cx| {
        w.set_scale_factor(native);
        app.choose_appearance(original, w, cx);
        app.panes
            .update(cx, |panes, cx| panes.resize_panel(0, width, w, cx));
    });
    flow.draw();
}

pub(super) async fn run(flow: &mut Flow<'_>) {
    resize(flow, 800, 480).await;
    #[cfg(target_os = "macos")]
    macos::activate();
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
    tree.node("List", "Repositories");
    tree.node("TabList", "Repository pages");
    tree.node("Tab", "All Changes");
    tree.repo_focus("project, main, 1 changed path,");
    tree.node("Button", "Preview incoming commits, 0");
    tree.node("Button", "Preview outgoing commits, 0");
    tree.node("Button", "More repository actions");
    tree.node("MultilineTextInput", "Commit message");
    assert_eq!(tree.node("Tab", "Changes")["selected"], true);
    assert_eq!(tree.node("Tab", "History")["selected"], false);
    for (key, name) in [
        ("down", "libs/auth,"),
        ("down", "libs/core,"),
        ("up", "libs/auth,"),
        ("up", "project,"),
    ] {
        flow.press(key);
        Tree::read(flow).repo_focus(name);
    }
    #[cfg(target_os = "macos")]
    {
        macos::check_tabs("Changes");
        macos::press("History");
        flow.until("History via AXPress", |app| {
            app.navigation.page() == Page::History
        })
        .await;
        macos::check_tabs("History");
    }
    #[cfg(not(target_os = "macos"))]
    flow.click_control(FIRST_TAB + Page::History as usize);
    flow.listed().await;
    let history = Tree::read(flow);
    assert_eq!(history.node("Tab", "History")["selected"], true);
    assert_eq!(history.node("Tab", "Changes")["selected"], false);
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
    #[cfg(target_os = "macos")]
    check_toolbar_heights(flow);
    flow.click_control(COMMIT_TOOLS);
    assert_eq!(
        Tree::read(flow).node("Button", "Hide tools")["expanded"],
        true
    );
    flow.with(|app, _, cx| app.close_file(cx));

    // Kegagalan Fetch lokal yang dapat diulang tanpa menghubungi hosting.
    let origin = git(&root, &["remote", "get-url", "origin"]);
    let focus = flow.with(|app, w, cx| {
        let ix = app.sidebar_index(&root, cx).unwrap();
        let handle = app.repositories_place.rows.of(ix, cx);
        handle.focus(w, cx);
        handle
    });
    git(
        &root,
        &["remote", "set-url", "origin", "../missing-remote.git"],
    );
    flow.slow_down(&["project ", " fetch "]);
    flow.with(|app, w, cx| app.act_here(Some(Action::Fetch), w, cx));
    let progress = flow.progress(&root).await;
    let fetching = Tree::read(flow);
    assert!(flow.with(|_, w, _| focus.is_focused(w)));
    assert_eq!(fetching.node("Status", &progress)["value"], progress);
    #[cfg(target_os = "macos")]
    macos::check_message(&progress, "AXApplicationStatus");
    flow.idle().await;
    flow.slow_finished().await;
    let error = flow.with(|app, _, _| app.notice.as_ref().expect("failed Fetch").text.clone());
    assert!(!error.is_empty());
    let failed = Tree::read(flow);
    assert!(flow.with(|_, w, _| focus.is_focused(w)));
    let first = error.lines().next().unwrap();
    let message = failed.alert();
    assert_eq!(failed.node("Alert", message)["value"], message);
    #[cfg(target_os = "macos")]
    macos::check_message(message, "AXApplicationAlert");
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
    // Pulihkan remote sementara. Status sukses harus menggantikan peringatan.
    git(&root, &["remote", "set-url", "origin", &origin]);
    flow.with(|app, w, cx| app.act_here(Some(Action::Fetch), w, cx));
    flow.idle().await;
    let recovered = Tree::read(flow);
    let done = "Fetched from the remote";
    assert_eq!(recovered.node("Status", done)["value"], done);
    assert!(!recovered.nodes().any(|a| a["role"] == "Alert"));
    #[cfg(target_os = "macos")]
    macos::check_message(done, "AXApplicationStatus");
    println!(
        "Verified names, focus, selection and Fetch announcements through failure and recovery"
    );
}
