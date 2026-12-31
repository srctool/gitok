//! Tab hanya menyimpan urutan repo dalam workspace. Layout dan draf tetap
//! mengikuti path, sedangkan pekerjaan Git tetap berada di antrean.
use crate::i18n::repositories as labels;
use std::path::{Path, PathBuf};

use gitok_core::Workspace;
use gpui_kit::{
    AnyElement, AppContext as _, Context, InteractiveElement as _, IntoElement as _,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, assets::IconName,
    component::h_flex,
};

use super::Gitok;
use crate::components::{choice, hint, icon_button};

#[derive(Default)]
pub(super) struct RepoTabs(pub(super) Vec<PathBuf>);

impl RepoTabs {
    pub(super) fn follow(&mut self, path: &Path) {
        if !self.0.is_empty() && !self.0.iter().any(|tab| tab == path) {
            self.0.push(path.to_owned());
        }
    }

    pub(super) fn retain(&mut self, workspace: &Workspace) {
        self.0.retain(|path| workspace.find(path).is_some());
        self.hide_single();
    }

    fn hide_single(&mut self) {
        if self.0.len() < 2 {
            self.0.clear();
        }
    }

    fn close(&mut self, path: &Path) -> Option<PathBuf> {
        let index = self.0.iter().position(|p| p == path)?;
        self.0.remove(index);
        let next = self.0.get(index).or_else(|| self.0.last()).cloned();
        self.hide_single();
        next
    }

    fn label(&self, path: &Path) -> String {
        // Gunakan akhiran terpendek yang membedakan repo bernama sama.
        for parent in path.ancestors().skip(1) {
            let suffix = path.strip_prefix(parent).unwrap();
            if !self.0.iter().any(|p| p != path && p.ends_with(suffix)) {
                return suffix.display().to_string();
            }
        }
        path.display().to_string()
    }
}

impl Gitok {
    // Setiap jendela menjalankan Gitok dengan antrean dan pemeriksaan
    // penutupan sendiri, sama dengan membuka folder dari terminal.
    pub(super) fn open_repo_window(&self, path: PathBuf, cx: &mut Context<Self>) {
        if self.operations.is_closing() {
            return;
        }
        cx.spawn(async move |app, cx| {
            let result = cx
                .background_spawn(async move {
                    let mut command = std::process::Command::new(std::env::current_exe()?);
                    command.arg(path).env("GITOK_SECONDARY_WINDOW", "1");
                    gitok_core::launch(command)
                })
                .await;
            if let Err(error) = result {
                let _ = app.update(cx, |app, cx| {
                    app.notice = Some(labels::new_window_error(error).into());
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(super) fn open_repo_tab(
        &mut self,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.project.contains(path) || self.operations.is_closing() {
            return;
        }
        let Some(current) = self.navigation.repo().cloned() else {
            return;
        };
        if current == path {
            return;
        }
        if self.navigation.tabs.0.is_empty() {
            self.navigation.tabs.0.push(current);
        }
        self.select(path.to_owned(), window, cx);
    }

    pub(super) fn close_repo_tab(
        &mut self,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(next) = self.navigation.tabs.close(path)
            && self.navigation.repo().is_some_and(|repo| repo == path)
        {
            self.select(next, window, cx);
        }
        cx.notify();
    }

    pub(super) fn render_repo_tabs(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let tabs = &self.navigation.tabs;
        if tabs.0.is_empty() {
            return None;
        }
        let mut bar = h_flex()
            .id("repository-tabs")
            .flex_none()
            .min_w_0()
            .overflow_x_scroll()
            .gap_2()
            .px_6()
            .pt_2();
        for (i, path) in tabs.0.iter().enumerate() {
            let active = self.navigation.repo() == Some(path);
            let label = tabs.label(path);
            let select = path.clone();
            let close = path.clone();
            let tab = hint(
                choice(label.clone(), active, cx),
                path.display().to_string(),
            )
            .id(("repo-tab", i))
            .on_click(
                cx.listener(move |app, _, window, cx| app.select(select.clone(), window, cx)),
            );
            let remove = icon_button(
                ("close-repo-tab", i),
                IconName::X,
                labels::close_tab(&label),
                cx,
            )
            .on_click(
                cx.listener(move |app, _, window, cx| app.close_repo_tab(&close, window, cx)),
            );
            #[cfg(not(feature = "production"))]
            let tab = if !active {
                super::flows::measure(tab, super::flows::OTHER_TAB)
            } else {
                tab
            };
            #[cfg(not(feature = "production"))]
            let remove = if active {
                super::flows::measure(remove, super::flows::CLOSE_TAB)
            } else {
                remove
            };
            bar = bar.child(h_flex().flex_none().child(tab).child(remove));
        }
        Some(bar.into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_names_and_closing_neighbours() {
        let mut tabs = RepoTabs(vec!["a/team/service".into()]);
        tabs.follow(Path::new("b/team/service"));
        tabs.follow(Path::new("other"));
        tabs.follow(Path::new("a/team/service"));
        assert_eq!(tabs.0.len(), 3);
        assert_ne!(tabs.label(&tabs.0[0]), tabs.label(&tabs.0[1]));
        assert_eq!(tabs.label(&tabs.0[2]), "other");
        assert_eq!(
            tabs.close(Path::new("b/team/service")),
            Some("other".into())
        );
        assert_eq!(
            tabs.close(Path::new("other")),
            Some("a/team/service".into())
        );
        assert!(tabs.0.is_empty());
    }
}
