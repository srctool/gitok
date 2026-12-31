//! Klik kanan dan Shift+F10 membuka menu yang sama, terikat pada objek
//! ketika menu dibuka. Jangan memakai indeks baris setelah refresh.
use super::{Gitok, diff::Source, navigation::Page, queue::Action};
use crate::i18n::review as review_text;
use gitok_core::{Area, BranchEntry, Change, Commit};
use gpui_kit::{
    App, ClipboardItem, Context, WeakEntity, Window,
    component::menu::{PopupMenu, PopupMenuItem},
};
use std::path::PathBuf;

pub(super) enum Target {
    Repo(PathBuf),
    Branch(BranchEntry, Option<String>),
    Commit(Commit),
    File(Source, Change),
}

pub(super) fn copy(label: &'static str, text: String) -> PopupMenuItem {
    PopupMenuItem::new(label)
        .on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(text.clone())))
}

// Tersedia juga saat belum ada repo yang bisa dipilih.
pub(super) fn add_repository(owner: &WeakEntity<Gitok>) -> PopupMenuItem {
    let owner = owner.clone();
    PopupMenuItem::new(crate::i18n::controls::ADD_REPOSITORY).on_click(move |_, window, cx| {
        let _ = owner.update(cx, |app, cx| app.add_repository(window, cx));
    })
}

pub(super) fn item(
    owner: &WeakEntity<Gitok>,
    cx: &App,
    label: impl Into<gpui_kit::SharedString>,
    run: impl Fn(&mut Gitok, &mut Window, &mut Context<Gitok>) + 'static,
) -> PopupMenuItem {
    let owner = owner.clone();
    let repo = owner
        .read_with(cx, |app, _| app.navigation.repo().cloned())
        .ok()
        .flatten();
    PopupMenuItem::new(label).on_click(move |_, window, cx| {
        let _ = owner.update(cx, |app, cx| {
            if repo.is_some()
                && app.navigation.repo() == repo.as_ref()
                && !app.operations.is_closing()
            {
                run(app, window, cx);
            }
        });
    })
}

impl Target {
    pub(super) fn menu(
        self,
        owner: &WeakEntity<Gitok>,
    ) -> impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static {
        let owner = owner.clone();
        move |menu, _, cx| match &self {
            Self::Repo(path) => {
                let mut menu = menu;
                if owner
                    .read_with(cx, |app, _| app.navigation.repo() != Some(path))
                    .unwrap_or(false)
                {
                    let target = path.clone();
                    menu = menu.item(item(
                        &owner,
                        cx,
                        review_text::OPEN_IN_NEW_TAB,
                        move |app, window, cx| {
                            app.open_repo_tab(&target, window, cx);
                        },
                    ));
                }
                let target = path.clone();
                menu = menu.item(item(
                    &owner,
                    cx,
                    review_text::OPEN_IN_NEW_WINDOW,
                    move |app, _, cx| {
                        if app.project.contains(&target) {
                            app.open_repo_window(target.clone(), cx);
                        }
                    },
                ));
                if owner
                    .read_with(cx, |app, _| app.is_open_now(path))
                    .unwrap_or(false)
                {
                    let target = path.clone();
                    menu = menu.item(item(
                        &owner,
                        cx,
                        crate::i18n::controls::CLOSE_REPOSITORY,
                        move |app, window, cx| app.close_repository(&target, window, cx),
                    ));
                }
                for page in [Page::Changes, Page::History, Page::Branches] {
                    let path = path.clone();
                    menu = menu.item(item(&owner, cx, page.title(), move |app, window, cx| {
                        if app
                            .project
                            .workspace()
                            .and_then(|w| w.find(&path))
                            .is_some()
                        {
                            app.select(path.clone(), window, cx);
                            app.show_page(page, cx);
                        }
                    }));
                }
                if let Ok(Some(changes_label)) = owner.read_with(cx, |app, _| {
                    app.settings.hosting_source(path)?;
                    Some(if app.settings.github_source(path).is_some() {
                        review_text::PULL_REQUESTS
                    } else {
                        crate::i18n::hosting::MERGE_REQUESTS
                    })
                }) {
                    for (label, changes) in [(review_text::ISSUES, false), (changes_label, true)] {
                        let repo = path.clone();
                        menu = menu.item(item(&owner, cx, label, move |app, window, cx| {
                            if app.project.contains(&repo) {
                                app.select(repo.clone(), window, cx);
                                app.open_hosting(changes, window, cx);
                            }
                        }));
                    }
                }
                let target = path.clone();
                menu = menu.item(item(
                    &owner,
                    cx,
                    review_text::WATCH_FOLDER,
                    move |app, _, cx| app.choose_watch(&target, cx),
                ));
                let target = path.clone();
                let pinned = owner
                    .read_with(cx, |app, _| app.is_pinned(path))
                    .unwrap_or(false);
                menu = menu.item(item(
                    &owner,
                    cx,
                    if pinned {
                        review_text::UNPIN
                    } else {
                        review_text::PIN_TO_FAVORITES
                    },
                    move |app, _, cx| app.pin_repo(&target, cx),
                ));
                let target = path.clone();
                menu = menu.item(item(
                    &owner,
                    cx,
                    review_text::REPOSITORY_LABEL,
                    move |app, window, cx| app.choose_label(&target, window, cx),
                ));
                let target = path.clone();
                menu.item(item(
                    &owner,
                    cx,
                    crate::i18n::controls::NEW_GROUP_MENU,
                    move |app, window, cx| app.new_group(&target, window, cx),
                ))
                .item(add_repository(&owner))
                .item(copy(
                    review_text::COPY_REPOSITORY_PATH,
                    path.display().to_string(),
                ))
            }
            Self::Branch(branch, into) => {
                let mut menu = menu.item(copy(review_text::COPY_BRANCH_NAME, branch.name.clone()));
                if !branch.is_current && branch.worktree.is_none() {
                    let target = branch.clone();
                    menu = menu.item(item(
                        &owner,
                        cx,
                        crate::i18n::controls::SWITCH,
                        move |app, window, cx| {
                            app.act_here(Some(Action::Switch(target.clone())), window, cx);
                        },
                    ));
                }
                if !branch.is_current
                    && let Some(into) = into.clone()
                {
                    let source = branch.clone();
                    menu = menu.item(item(
                        &owner,
                        cx,
                        review_text::MERGE_INTO_CURRENT_BRANCH,
                        move |app, window, cx| {
                            app.preview_merge(source.clone(), into.clone(), window, cx);
                        },
                    ));
                }
                menu
            }
            Self::Commit(commit) => {
                let target = commit.clone();
                let oid = commit.oid.clone();
                let mut menu = menu
                    .item(item(
                        &owner,
                        cx,
                        review_text::OPEN_COMMIT,
                        move |app, _, cx| app.open_details(target.clone(), None, cx),
                    ))
                    .item(copy(review_text::COPY_COMMIT_ID, commit.oid.clone()))
                    .item(item(
                        &owner,
                        cx,
                        crate::i18n::signature::VERIFY,
                        move |app, _, cx| app.verify_signature(&oid, cx),
                    ));
                for reference in &commit.refs {
                    for filter in [
                        gitok_core::GraphFilter::Solo(reference.clone()),
                        gitok_core::GraphFilter::Hide(reference.clone()),
                    ] {
                        menu = menu.item(item(
                            &owner,
                            cx,
                            super::history::filter_title(&filter),
                            move |app, _, cx| app.filter_graph(Some(filter.clone()), cx),
                        ));
                    }
                }
                menu
            }
            Self::File(source, change) => {
                let (origin, target) = (source.clone(), change.clone());
                let mut menu = menu.item(item(
                    &owner,
                    cx,
                    review_text::OPEN_DIFF,
                    move |app, _, cx| app.open_file(origin.clone(), target.clone(), cx),
                ));
                if let Source::Area(area) = source {
                    // Keep Stage/Unstage immediately after Open Diff for keyboard users.
                    let (area, target) = (*area, change.clone());
                    let label = match area {
                        Area::Staged => crate::i18n::navigation::UNSTAGE,
                        Area::Unstaged => crate::i18n::navigation::STAGE,
                        Area::Conflicts => crate::i18n::navigation::MARK_AS_RESOLVED,
                    };
                    menu = menu.item(item(&owner, cx, label, move |app, window, cx| {
                        app.toggle_staging_for_file(area, &target, window, cx);
                    }));
                    if !change.is_submodule && area != Area::Conflicts {
                        let path = change.path.clone();
                        menu = menu.item(item(
                            &owner,
                            cx,
                            crate::i18n::local_history::TITLE,
                            move |app, w, cx| {
                                app.local_history(Some(path.clone()), w, cx);
                            },
                        ));
                    }
                    if area != Area::Conflicts
                        && !change.is_submodule
                        && change.original.is_none()
                        && matches!(
                            change.kind,
                            gitok_core::ChangeKind::Untracked
                                | gitok_core::ChangeKind::Modified
                                | gitok_core::ChangeKind::Added
                        )
                    {
                        let path = change.path.clone();
                        menu = menu.item(item(
                            &owner,
                            cx,
                            crate::i18n::ignore::TITLE,
                            move |app, w, cx| {
                                app.ignore_file(&path, w, cx);
                            },
                        ));
                    }
                    if area == Area::Unstaged
                        && change.can_discard()
                        && matches!(
                            change.kind,
                            gitok_core::ChangeKind::Untracked
                                | gitok_core::ChangeKind::Modified
                                | gitok_core::ChangeKind::Deleted
                        )
                    {
                        let target = change.clone();
                        menu = menu.item(item(
                            &owner,
                            cx,
                            crate::i18n::changes::STASH_FILE,
                            move |app, window, cx| app.confirm_stash(&target, None, window, cx),
                        ));
                    }
                }
                menu.item(copy(
                    review_text::COPY_FILE_PATH,
                    change.path.display().to_string(),
                ))
            }
        }
    }
}
