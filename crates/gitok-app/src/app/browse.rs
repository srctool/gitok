use crate::components::button;
use crate::i18n::review as review_text;
use crate::i18n::{controls, history as messages};
use gitok_core::{TreeEntry, TreeKind, browse_blob, browse_diff, browse_tree};
use gpui_kit::{
    AppContext as _, Context, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Task, Window,
    component::{ActiveTheme as _, WindowExt as _, h_flex, v_flex},
    div, px,
};
use std::path::PathBuf;

pub(super) struct Browser {
    repo: PathBuf,
    commit: String,
    folders: Vec<TreeEntry>,
    file: Option<TreeEntry>,
    diff: bool,
    entries: Vec<TreeEntry>,
    pub(super) text: Option<String>,
    pub(super) task: Option<Task<()>>,
}

pub(super) fn open(
    repo: PathBuf,
    commit: String,
    window: &mut Window,
    cx: &mut Context<super::Gitok>,
) -> Option<gpui_kit::Entity<Browser>> {
    if window.has_active_dialog(cx) {
        return None;
    }
    let title = messages::browse_commit(&commit);
    let view = cx.new(|cx| {
        let mut browser = Browser {
            repo,
            commit,
            folders: vec![],
            file: None,
            diff: false,
            entries: vec![],
            text: None,
            task: None,
        };
        browser.load(window, cx);
        browser
    });
    let content = view.clone();
    window.open_dialog(cx, move |d, _, _| {
        d.title(title.clone())
            .width(px(760.))
            .centered()
            .child(content.clone())
    });
    Some(view)
}

impl Browser {
    pub(super) fn select(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self.entries.get(i).cloned() else {
            return;
        };
        match entry.kind {
            TreeKind::Folder => self.folders.push(entry),
            TreeKind::File => self.file = Some(entry),
            TreeKind::Submodule => return,
        }
        self.load(w, cx);
    }
    pub(super) fn toggle(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.task.is_none() && self.file.is_some() {
            self.diff = !self.diff;
            self.load(w, cx);
        }
    }

    fn path(&self) -> PathBuf {
        self.folders
            .iter()
            .chain(&self.file)
            .map(|e| &e.name)
            .collect()
    }

    fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let repo = self.repo.clone();
        let commit = self.commit.clone();
        let oid = self
            .file
            .as_ref()
            .or(self.folders.last())
            .map_or_else(|| commit.clone(), |e| e.oid.clone());
        let path = self.path();
        let file = self.file.is_some();
        let diff = self.diff;
        self.entries.clear();
        self.text = None;
        self.task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    if !file {
                        return browse_tree(&repo, &oid).map(|entries| (entries, None));
                    }
                    let content = if diff {
                        browse_diff(&repo, &commit, &path)
                    } else {
                        browse_blob(&repo, &oid)
                    };
                    content.map(|text| {
                        let text = if !text.is_empty() {
                            text
                        } else if diff {
                            review_text::NO_TRACKED_CHANGES.into()
                        } else {
                            review_text::EMPTY_FILE.into()
                        };
                        (vec![], Some(text))
                    })
                })
                .await;
            let _ = this.update_in(cx, |v, _, cx| {
                v.task = None;
                match result {
                    Ok((entries, text)) => {
                        v.entries = entries;
                        v.text = text;
                    }
                    Err(e) => v.text = Some(e.to_string()),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
}

impl Render for Browser {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let idle = self.task.is_none();
        let mut bar = h_flex().gap_2();
        if self.file.is_some() || !self.folders.is_empty() {
            bar = bar.child(
                button("up-tree", controls::BACK, idle, cx).on_click(cx.listener(|v, _, w, cx| {
                    if v.task.is_some() {
                        return;
                    }
                    if v.file.take().is_none() {
                        v.folders.pop();
                    }
                    v.diff = false;
                    v.load(w, cx);
                })),
            );
        }
        if self.file.is_some() {
            bar = bar.child(
                button(
                    "tree-diff",
                    if self.diff {
                        review_text::SHOW_FILE
                    } else {
                        review_text::DIFF_WITH_WORKING_TREE
                    },
                    idle,
                    cx,
                )
                .on_click(cx.listener(|v, _, w, cx| {
                    v.toggle(w, cx);
                })),
            );
        }
        let mut body = v_flex()
            .id("tree-content")
            .gap_1()
            .h(px(380.))
            .overflow_y_scroll();
        if !idle {
            body = body.child(controls::LOADING);
        } else if let Some(text) = &self.text {
            body = body.child(
                div()
                    .flex_none()
                    .font_family(cx.theme().mono_font_family.clone())
                    .child(text.clone()),
            );
        } else if self.entries.is_empty() {
            body = body.child(controls::EMPTY_FOLDER);
        } else {
            for (i, entry) in self.entries.iter().enumerate() {
                let name = entry.name.display();
                let label = match entry.kind {
                    TreeKind::Folder => format!("{name}/"),
                    TreeKind::File => name.to_string(),
                    TreeKind::Submodule => messages::tree_submodule(&entry.name, &entry.oid),
                };
                body = body.child(
                    button(
                        ("tree-entry", i),
                        label,
                        entry.kind != TreeKind::Submodule,
                        cx,
                    )
                    .flex_none()
                    .justify_start()
                    .on_click(cx.listener(move |v, _, w, cx| {
                        v.select(i, w, cx);
                    })),
                );
            }
        }
        v_flex()
            .gap_2()
            .child(bar)
            .child(format!("/{}", self.path().display()))
            .child(body)
    }
}
