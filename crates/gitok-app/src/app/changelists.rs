//! Daftar lokal menyimpan path relatif per repo dan branch, tanpa menyalin isi
//! file. Snapshot Git baru dibuat ketika pengguna membuka pratinjau commit.
use super::{Gitok, changes::describe, diff::Source, operations::typed, queue::Action};
use crate::i18n::review as review_text;
use crate::i18n::{changes as messages, controls};
use crate::{
    components::{button, choice, hint, primary_button},
    settings::Changelists,
};
use gitok_core::{Area, Branch, Change, CommitPlan, Head, RepoStatus};
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, StatefulInteractiveElement as _, Styled as _, WeakEntity, Window,
    component::{
        WindowExt as _,
        dialog::DialogId,
        h_flex,
        input::{Input, InputState},
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use std::{
    collections::{BTreeSet, HashSet},
    path::{Path, PathBuf},
};

pub(super) struct Selection {
    pub name: String,
    pub paths: BTreeSet<PathBuf>,
    pub branch: Branch,
}

pub(super) struct Lists {
    owner: WeakEntity<Gitok>,
    id: Option<DialogId>,
    data: Changelists,
    active: Option<String>,
    pub(super) name: Entity<InputState>,
    problem: Option<String>,
}

fn scope(branch: &Branch) -> String {
    match &branch.head {
        Head::Branch(name) => format!("refs/heads/{name}"),
        Head::Detached => format!("HEAD:{}", branch.oid.as_deref().unwrap_or_default()),
    }
}

impl Gitok {
    pub(super) fn open_lists(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Lists>> {
        if window.has_active_dialog(cx) || self.operations.is_closing() {
            return None;
        }
        let repo = self.selected_repo()?;
        let branch = &repo.status()?.branch;
        let title = messages::changelists(&repo.name(), &branch.label());
        let data = self.settings.changelists(&repo.path, &scope(branch));
        let owner = cx.entity();
        let name = cx.new(|cx| InputState::new(window, cx).placeholder(controls::NEW_LIST_NAME));
        let view = cx.new(|cx: &mut Context<Lists>| {
            cx.observe(&owner, |_, _, cx| cx.notify()).detach();
            Lists {
                owner: owner.downgrade(),
                id: None,
                active: data.lists.keys().next().cloned(),
                data,
                name,
                problem: None,
            }
        });
        let content = view.clone();
        let id = window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .title(title.clone())
                .centered()
                .width(px(640.))
                .child(content.clone())
        });
        view.update(cx, |v, _| v.id = Some(id));
        Some(view)
    }
}

impl Lists {
    fn status(&self, cx: &Context<Self>) -> Option<RepoStatus> {
        self.owner
            .read_with(cx, |app, _| {
                let repo = app.selected_repo()?;
                let status = repo.status()?;
                (repo.path == self.data.repo && scope(&status.branch) == self.data.branch)
                    .then(|| status.clone())
            })
            .ok()
            .flatten()
    }

    fn save(&mut self, data: Changelists, active: Option<String>, cx: &mut Context<Self>) {
        let Ok(result) = self
            .owner
            .update(cx, |app, _| app.settings.save_changelists(data.clone()))
        else {
            return;
        };
        self.problem = result.err();
        if self.problem.is_none() {
            self.data = data;
            self.active = active;
        }
        cx.notify();
    }

    pub(super) fn create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = typed(&self.name, cx);
        if name.is_empty() || self.data.lists.contains_key(&name) {
            self.problem = Some(review_text::LIST_NAME_REQUIRED.into());
            cx.notify();
            return;
        }
        let mut next = self.data.clone();
        next.lists.insert(name.clone(), BTreeSet::new());
        self.save(next, Some(name), cx);
        if self.problem.is_none() {
            self.name
                .update(cx, |state, cx| state.set_value("", window, cx));
        }
    }

    pub(super) fn select(&mut self, name: String, cx: &mut Context<Self>) {
        if self.data.lists.contains_key(&name) {
            self.active = Some(name);
            self.problem = None;
            cx.notify();
        }
    }

    fn delete(&mut self, cx: &mut Context<Self>) {
        let Some(active) = &self.active else { return };
        let mut next = self.data.clone();
        next.lists.remove(active);
        let first = next.lists.keys().next().cloned();
        self.save(next, first, cx);
    }

    pub(super) fn assign(&mut self, path: &Path, cx: &mut Context<Self>) {
        let Some(active) = &self.active else { return };
        let mut next = self.data.clone();
        let remove = next.lists[active].contains(path);
        for files in next.lists.values_mut() {
            files.remove(path);
        }
        if !remove {
            next.lists.get_mut(active).unwrap().insert(path.to_owned());
        }
        self.save(next, self.active.clone(), cx);
    }

    pub(super) fn suggest(&mut self, cx: &mut Context<Self>) {
        let Some(status) = self.status(cx) else {
            return;
        };
        let mut seen: HashSet<_> = self.data.lists.values().flatten().collect();
        let files: Vec<_> = status
            .staged
            .iter()
            .chain(&status.unstaged)
            .filter(|c| seen.insert(&c.path))
            .cloned()
            .collect();
        if files.is_empty() {
            self.problem = Some(review_text::NO_UNASSIGNED_CHANGES.into());
            cx.notify();
            return;
        }
        let mut next = self.data.clone();
        let mut first = None;
        for group in CommitPlan::suggest_groups(&files) {
            let mut name = group.message.clone();
            let mut number = 1;
            while next.lists.contains_key(&name) {
                number += 1;
                name = format!("{} ({number})", group.message);
            }
            first.get_or_insert(name.clone());
            next.lists.insert(
                name,
                group.files.iter().map(|&i| files[i].path.clone()).collect(),
            );
        }
        self.save(next, first, cx);
    }

    pub(super) fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.id.take() {
            window.close_dialog_by_id(id, cx);
        }
    }

    // File parsial hanya menyumbangkan versi index, jangan pernah menambahkan
    // sisa perubahan folder kerja saat pengguna menekan Stage list.
    fn selection(&self, status: &RepoStatus) -> Option<(Selection, Vec<Change>)> {
        let name = self.active.clone()?;
        let members = self.data.lists.get(&name)?;
        let mut paths: BTreeSet<_> = status
            .staged
            .iter()
            .filter(|c| members.contains(&c.path))
            .map(|c| c.path.clone())
            .collect();
        let unstaged = status
            .unstaged
            .iter()
            .filter(|c| members.contains(&c.path) && paths.insert(c.path.clone()))
            .cloned()
            .collect();
        Some((
            Selection {
                name,
                paths,
                branch: status.branch.clone(),
            },
            unstaged,
        ))
    }

    fn blocked(
        &self,
        status: &RepoStatus,
        pending: &[Change],
        cx: &Context<Self>,
    ) -> Option<&'static str> {
        if status.ongoing.is_some() || !status.conflicts.is_empty() {
            return Some(review_text::FINISH_OPERATION_FIRST);
        }
        if status.lock.is_some() {
            return Some(review_text::INDEX_LOCKED);
        }
        self.owner
            .read_with(cx, |app, _| {
                if app.project.is_reading()
                    || app
                        .operations
                        .is_doing(&self.data.repo, super::queue::Kind::Edit)
                {
                    return Some(review_text::UPDATING_CHANGES);
                }
                if pending.is_empty() {
                    app.refusal(&self.data.repo, super::queue::Kind::Commit)
                } else {
                    app.refusal_of(&self.data.repo, &Action::Stage(pending.to_vec()))
                }
            })
            .unwrap_or(Some(review_text::REPOSITORY_UNAVAILABLE))
    }

    pub(super) fn proceed(&mut self, stage: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(status) = self.status(cx) else {
            return;
        };
        let Some((list, unstaged)) = self.selection(&status) else {
            return;
        };
        if list.paths.is_empty()
            || stage == unstaged.is_empty()
            || self.blocked(&status, &unstaged, cx).is_some()
        {
            return;
        }
        if stage {
            let action = Action::Stage(unstaged);
            let _ = self.owner.update(cx, |app, cx| {
                app.enqueue_action(self.data.repo.clone(), action, Some(&status), window, cx);
            });
        } else {
            self.close(window, cx);
            let _ = self
                .owner
                .update(cx, |app, cx| app.review_groups(Some(list), window, cx));
        }
    }

    fn row(
        &self,
        ix: usize,
        change: &Change,
        area: Area,
        partial: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let path = change.path.clone();
        let owner = self
            .data
            .lists
            .iter()
            .find(|(_, set)| set.contains(&path))
            .map(|(name, _)| name);
        let selected = owner.is_some() && owner == self.active.as_ref();
        let action = if selected {
            review_text::REMOVE
        } else if owner.is_some() {
            review_text::MOVE_HERE
        } else {
            review_text::ADD
        };
        let state = if partial {
            review_text::PARTIAL_STAGED_ONLY
        } else if area == Area::Staged {
            crate::i18n::navigation::STAGED
        } else {
            review_text::UNSTAGED
        };
        let label = messages::membership(
            &describe(change),
            state,
            owner.map_or(review_text::UNASSIGNED, String::as_str),
        );
        let change = change.clone();
        h_flex()
            .gap_2()
            .child(hint(
                div()
                    .id(("list-path", ix))
                    .min_w_0()
                    .flex_1()
                    .truncate()
                    .child(label.clone()),
                label,
            ))
            .child(
                button(("list-diff", ix), review_text::DIFF, true, cx).on_click(cx.listener(
                    move |this, _, window, cx| {
                        if !this
                            .status(cx)
                            .is_some_and(|status| status.changes(area).contains(&change))
                        {
                            this.problem = Some(review_text::FILE_CHANGED.into());
                            cx.notify();
                            return;
                        }
                        this.close(window, cx);
                        let _ = this.owner.update(cx, |app, cx| {
                            app.show_page(super::navigation::Page::Changes, cx);
                            app.open_file(Source::Area(area), change.clone(), cx)
                        });
                    },
                )),
            )
            .child(
                button(("list-move", ix), action, self.active.is_some(), cx)
                    .when(self.active.is_some(), |b| {
                        b.on_click(cx.listener(move |this, _, _, cx| this.assign(&path, cx)))
                    }),
            )
    }
}

impl Render for Lists {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = v_flex()
            .id("changelist-files")
            .gap_2()
            .max_h(px(300.))
            .overflow_y_scroll();
        let mut stage = false;
        let mut enabled = false;
        if let Some(status) = self.status(cx) {
            let selection = self.selection(&status);
            let selected = selection.as_ref().map(|(list, _)| &list.paths);
            let staged: HashSet<_> = status.staged.iter().map(|c| &c.path).collect();
            let unstaged: HashSet<_> = status.unstaged.iter().map(|c| &c.path).collect();
            let entries = status
                .staged
                .iter()
                .map(|c| (c, Area::Staged, unstaged.contains(&c.path)))
                .chain(
                    status
                        .unstaged
                        .iter()
                        .filter(|c| !staged.contains(&c.path))
                        .map(|c| (c, Area::Unstaged, false)),
                );
            let (inside, outside): (Vec<_>, Vec<_>) = entries
                .enumerate()
                .partition(|(_, (c, _, _))| selected.is_some_and(|set| set.contains(&c.path)));
            if let Some((list, pending)) = selection {
                stage = !pending.is_empty();
                let reason = self.blocked(&status, &pending, cx);
                enabled = !inside.is_empty() && reason.is_none();
                body = body
                    .child(
                        div()
                            .truncate()
                            .child(messages::list_size(&list.name, inside.len())),
                    )
                    .children(reason);
                if inside.is_empty() {
                    body = body.child(controls::EMPTY_CHANGELIST);
                }
            }
            let rows = |(ix, (c, area, partial))| self.row(ix, c, area, partial, cx);
            body = body.children(inside.into_iter().map(rows));
            if !outside.is_empty() {
                body = body
                    .child(controls::OTHER_CHANGES)
                    .children(outside.into_iter().map(rows));
            }
        } else {
            body = body.child(controls::CHANGELIST_STALE);
        }
        v_flex()
            .gap_2()
            .text_sm()
            .child(
                h_flex()
                    .gap_2()
                    .child(div().flex_1().child(Input::new(&self.name)))
                    .child(
                        button("new-list", controls::CREATE, true, cx)
                            .on_click(cx.listener(|v, _, w, cx| v.create(w, cx))),
                    )
                    .child(
                        button("suggest-lists", controls::GROUP_UNASSIGNED, true, cx)
                            .on_click(cx.listener(|v, _, _, cx| v.suggest(cx))),
                    ),
            )
            .child(
                h_flex()
                    .id("changelist-names")
                    .gap_1()
                    .overflow_x_scroll()
                    .children(self.data.lists.keys().enumerate().map(|(ix, name)| {
                        let name = name.clone();
                        hint(
                            choice(name.clone(), self.active.as_ref() == Some(&name), cx)
                                .max_w(px(200.)),
                            name.clone(),
                        )
                        .id(("list-name", ix))
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.select(name.clone(), cx);
                        }))
                    })),
            )
            .child(controls::CHANGELIST_STAGING_HINT)
            .child(body)
            .children(self.problem.clone())
            .child(
                h_flex()
                    .gap_2()
                    .justify_end()
                    .when(self.active.is_some(), |row| {
                        row.child(
                            hint(
                                button("delete-list", controls::DELETE_LIST, true, cx),
                                review_text::KEEP_FILES_AND_STAGING,
                            )
                            .on_click(cx.listener(|v, _, _, cx| v.delete(cx))),
                        )
                    })
                    .child(
                        button("close-lists", crate::i18n::preferences::CLOSE, true, cx)
                            .on_click(cx.listener(|v, _, w, cx| v.close(w, cx))),
                    )
                    .child(
                        primary_button(
                            "review-list",
                            if stage {
                                review_text::STAGE_LIST
                            } else {
                                review_text::REVIEW_COMMIT
                            },
                            enabled,
                            cx,
                        )
                        .when(enabled, |b| {
                            b.on_click(cx.listener(move |v, _, w, cx| v.proceed(stage, w, cx)))
                        }),
                    ),
            )
    }
}
