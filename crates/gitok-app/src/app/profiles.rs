use super::{Gitok, operations::typed};
use crate::{
    components::{button, primary_button},
    i18n::{controls, profiles as text},
    settings::Profiles,
};
use gitok_core::WorktreeGuard;
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, StatefulInteractiveElement as _, Styled as _, Task, WeakEntity, Window,
    component::{
        WindowExt as _, h_flex,
        input::{Input, InputState},
        v_flex,
    },
    div,
};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

struct Member {
    path: PathBuf,
    identity: Option<String>,
    guard: Option<WorktreeGuard>,
}
struct Review {
    next: Profiles,
    details: String,
}
pub(super) enum Choice {
    Create,
    Use(String),
    Default,
    Forget(String),
}
pub(super) struct Panel {
    owner: WeakEntity<Gitok>,
    session: Arc<()>,
    scope: String,
    fallback: Option<String>,
    before: Profiles,
    repos: Vec<Member>,
    index: Option<usize>,
    name: Entity<InputState>,
    preview: Option<Review>,
    note: Option<String>,
    saving: Option<Task<()>>,
}

impl Gitok {
    pub(super) fn profiles(&self, w: &mut Window, cx: &mut Context<Self>) -> Option<Entity<Panel>> {
        if w.has_active_dialog(cx) || self.operations.is_closing() {
            return None;
        }
        let scope = self.settings_scope()?;
        let repos = self
            .project
            .workspace()?
            .repos
            .iter()
            .map(|r| Member {
                path: r.path.clone(),
                identity: r.status().and_then(|s| s.identity.as_deref().cloned()),
                guard: WorktreeGuard::capture(&r.path),
            })
            .collect();
        let name = cx.new(|cx| InputState::new(w, cx).placeholder(text::NAME));
        let owner = cx.weak_entity();
        let view = cx.new(|cx| {
            cx.observe(&name, |_, _, cx| cx.notify()).detach();
            Panel {
                owner,
                session: self.project.session.clone(),
                fallback: self.settings.expected_identity(&scope).map(String::from),
                scope,
                before: self.settings.profiles().clone(),
                repos,
                index: None,
                name,
                preview: None,
                note: None,
                saving: None,
            }
        });
        let content = view.clone();
        w.open_dialog(cx, move |d, w, _| {
            d.title(text::TITLE)
                .width(w.viewport_size().width * 0.8)
                .centered()
                .child(content.clone())
        });
        Some(view)
    }
}

impl Panel {
    fn current(&self, app: &Gitok) -> bool {
        Arc::ptr_eq(&self.session, &app.project.session)
            && app.settings_scope().as_ref() == Some(&self.scope)
            && app.settings.expected_identity(&self.scope) == self.fallback.as_deref()
            && app.settings.profiles() == &self.before
    }
    fn expected(&self, profiles: &Profiles, path: &Path) -> String {
        let (name, value) = profiles.active(path).unwrap_or((
            text::DEFAULT,
            self.fallback.as_deref().unwrap_or(text::NO_CHECK),
        ));
        text::expected(name, value)
    }
    pub(super) fn select(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        if self.saving.is_some() || i >= self.repos.len() {
            return;
        }
        self.index = Some(i);
        self.preview = None;
        self.note = None;
        self.name.update(cx, |field, cx| field.set_value("", w, cx));
        cx.notify();
    }
    fn plan(&self, choice: Choice, cx: &Context<Self>) -> Result<Review, String> {
        let repo = self
            .index
            .and_then(|i| self.repos.get(i))
            .ok_or(text::INVALID)?;
        let mut next = self.before.clone();
        let path = &repo.path;
        match choice {
            Choice::Create => next.create(
                path,
                &typed(&self.name, cx),
                repo.identity.as_deref().ok_or(text::INVALID)?,
            )?,
            Choice::Use(name) => next.assign(path, Some(&name))?,
            Choice::Default => next.assign(path, None)?,
            Choice::Forget(name) => {
                next.forget(&name)?;
                return Ok(Review {
                    next,
                    details: text::delete(&name),
                });
            }
        }
        let expected = next
            .active(path)
            .map(|(_, id)| id)
            .or(self.fallback.as_deref());
        let impact = match expected {
            None => text::NO_CHECK,
            Some(value) if Some(value) == repo.identity.as_deref() => text::MATCH,
            Some(_) => text::MISMATCH,
        };
        let details = format!(
            "{}\n{}",
            text::change(
                &self.expected(&self.before, path),
                &self.expected(&next, path)
            ),
            impact
        );
        Ok(Review { next, details })
    }
    pub(super) fn review(&mut self, choice: Choice, cx: &mut Context<Self>) {
        if self.saving.is_some() {
            return;
        }
        self.preview = None;
        self.note = None;
        match self.plan(choice, cx) {
            Ok(plan) => self.preview = Some(plan),
            Err(e) => self.note = Some(e),
        }
        cx.notify();
    }
    pub(super) fn save(&mut self, cx: &mut Context<Self>) {
        if self.saving.is_some() {
            return;
        }
        let Some(i) = self.index else { return };
        let Some(review) = self.preview.take() else {
            return;
        };
        let repo = &self.repos[i];
        let path = repo.path.clone();
        let identity = repo.identity.clone();
        let guard = WorktreeGuard::capture(&path);
        if guard.is_none() || guard != repo.guard {
            self.note = Some(text::CHANGED.into());
            cx.notify();
            return;
        }
        self.saving = Some(cx.spawn(async move |this, cx| {
            let ok = cx
                .background_spawn(async move {
                    guard.is_some_and(|g| {
                        g.matches(&path) && gitok_core::effective_identity(&path) == identity
                    })
                })
                .await;
            let _ = this.update(cx, |p, cx| {
                p.saving = None;
                let Some(owner) = p.owner.upgrade() else {
                    return;
                };
                let result = owner.update(cx, |app, cx| {
                    if !ok || !p.current(app) || !app.project.contains(&p.repos[i].path) {
                        return Err(text::CHANGED.to_string());
                    }
                    app.settings.save_profiles(&p.before, review.next.clone())?;
                    cx.notify();
                    Ok(())
                });
                match result {
                    Ok(()) => {
                        p.before = review.next;
                        p.index = None;
                        p.note = Some(text::SAVED.into());
                    }
                    Err(e) => p.note = Some(e),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
    #[cfg(not(feature = "production"))]
    pub(super) fn sample(&self, name: &str, w: &mut Window, cx: &mut Context<Self>) {
        self.name
            .update(cx, |f, cx| f.set_value(name.to_owned(), w, cx));
    }
    #[cfg(not(feature = "production"))]
    pub(super) fn done(&self) -> bool {
        self.saving.is_none()
    }
}

impl Render for Panel {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = v_flex()
            .gap_2()
            .text_sm()
            .child(text::HELP)
            .children(self.note.clone());
        if self.saving.is_some() {
            return body.child(controls::LOADING);
        }
        let mut list = v_flex()
            .id("profiles")
            .max_h(w.viewport_size().height * 0.48)
            .gap_2()
            .overflow_y_scroll();
        if let Some(i) = self.index {
            let r = &self.repos[i];
            body = body.child(r.path.display().to_string()).child(text::active(
                r.identity.as_deref().unwrap_or(text::UNAVAILABLE),
            ));
            let back =
                button("back", text::CANCEL, true, cx).on_click(cx.listener(|p, _, _, cx| {
                    if p.preview.take().is_none() {
                        p.index = None;
                    }
                    p.note = None;
                    cx.notify();
                }));
            if let Some(review) = &self.preview {
                return body
                    .child(text::REVIEW)
                    .child(review.details.clone())
                    .child(
                        h_flex().gap_2().child(back).child(
                            primary_button("save", text::SAVE, true, cx)
                                .on_click(cx.listener(|p, _, _, cx| p.save(cx))),
                        ),
                    );
            }
            body = body.child(self.expected(&self.before, &r.path)).child(
                h_flex()
                    .gap_2()
                    .child(div().flex_1().child(Input::new(&self.name)))
                    .child(
                        button(
                            "new",
                            text::CREATE,
                            r.identity.is_some() && !typed(&self.name, cx).is_empty(),
                            cx,
                        )
                        .on_click(cx.listener(|p, _, _, cx| p.review(Choice::Create, cx))),
                    ),
            );
            for (j, (name, value)) in self.before.choices().enumerate() {
                let use_name = name.to_owned();
                let mut line = h_flex()
                    .gap_2()
                    .child(div().flex_1().child(text::expected(name, value)));
                if !self.before.in_use(name) {
                    let remove = name.to_owned();
                    line = line.child(button(("forget", j), text::FORGET, true, cx).on_click(
                        cx.listener(move |p, _, _, cx| {
                            p.review(Choice::Forget(remove.clone()), cx)
                        }),
                    ));
                }
                let active = self.before.active(&r.path).is_some_and(|(n, _)| n == name);
                list = list.child(line.child(
                    button(("use", j), text::ASSIGN, !active, cx).on_click(
                        cx.listener(move |p, _, _, cx| p.review(Choice::Use(use_name.clone()), cx)),
                    ),
                ));
            }
            body.child(list).child(
                h_flex().gap_2().child(back).child(
                    button(
                        "default",
                        text::REMOVE,
                        self.before.active(&r.path).is_some(),
                        cx,
                    )
                    .on_click(cx.listener(|p, _, _, cx| p.review(Choice::Default, cx))),
                ),
            )
        } else {
            for (i, r) in self.repos.iter().enumerate() {
                list = list.child(
                    h_flex()
                        .gap_2()
                        .child(
                            v_flex()
                                .flex_1()
                                .child(r.path.display().to_string())
                                .child(text::active(
                                    r.identity.as_deref().unwrap_or(text::UNAVAILABLE),
                                ))
                                .child(self.expected(&self.before, &r.path)),
                        )
                        .child(
                            button(("change", i), text::CHANGE, r.guard.is_some(), cx)
                                .on_click(cx.listener(move |p, _, w, cx| p.select(i, w, cx))),
                        ),
                );
            }
            body.child(list)
        }
    }
}
