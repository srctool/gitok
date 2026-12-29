use super::Gitok;
use crate::{
    components::{button, choice, primary_button},
    i18n::{controls, navigation as nav, pull_composer as text},
};
use gitok_core::{
    PullRequestLink, PushTarget,
    hosting::{GitHubProvider, PublishedPull, PullDraft, PullPreview},
};
use gpui_kit::{
    App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, WeakEntity, Window,
    component::{
        WindowExt as _, h_flex,
        input::{Textarea, TextareaState},
        v_flex,
    },
    px,
};
use std::path::PathBuf;

pub(super) struct Composer {
    owner: WeakEntity<Gitok>,
    repo: PathBuf,
    target: PushTarget,
    link: PullRequestLink,
    fields: [Entity<TextareaState>; 4],
    draft: bool,
    busy: bool,
    preview: Option<PullPreview>,
    published: Option<PublishedPull>,
    notice: Option<String>,
}

impl Gitok {
    pub(super) fn compose_pull(
        &self,
        repo: PathBuf,
        target: PushTarget,
        link: PullRequestLink,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Composer>> {
        if window.has_active_dialog(cx) || self.confirmed_pushes.get(&repo) != Some(&target) {
            return None;
        }
        let saved = self.settings.pull_draft(&link.url);
        let owner = cx.entity().downgrade();
        let view = cx.new(|cx: &mut Context<Composer>| {
            let mut index = 0;
            let fields = [saved.title, saved.body, saved.reviewers, saved.labels].map(|value| {
                let lines = if index == 1 { 6 } else { 1 };
                index += 1;
                let field = cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, lines));
                field.update(cx, |f, cx| f.set_value(value, window, cx));
                cx.observe(&field, |_, _, cx| cx.notify()).detach();
                field
            });
            Composer {
                owner,
                repo,
                target,
                link,
                fields,
                draft: saved.draft,
                busy: false,
                preview: None,
                published: None,
                notice: None,
            }
        });
        let result = view.clone();
        window.open_dialog(cx, move |d, _, cx| {
            let idle = !view.read(cx).busy;
            d.title(nav::OPEN_PR_CONFIRM)
                .centered()
                .width(px(700.))
                .overlay_closable(false)
                .keyboard(idle)
                .close_button(idle)
                .child(view.clone())
        });
        Some(result)
    }
}

impl Composer {
    fn form(&self, cx: &App) -> PullDraft {
        let [title, body, reviewers, labels] = self
            .fields
            .each_ref()
            .map(|f| f.read(cx).value().trim().to_owned());
        PullDraft {
            title,
            body,
            reviewers,
            labels,
            draft: self.draft,
        }
    }
    fn save(&mut self, cx: &mut Context<Self>) -> bool {
        let form = self.form(cx);
        let result = self.owner.update(cx, |app, _| {
            app.settings.save_pull_draft(&self.link.url, Some(form))
        });
        let saved = matches!(result, Ok(Ok(())));
        self.notice = Some(match result {
            Ok(Ok(())) => text::SAVED.into(),
            Ok(Err(e)) => e,
            Err(_) => text::STALE.into(),
        });
        cx.notify();
        saved
    }
    fn provider(&self, cx: &App) -> Result<GitHubProvider, String> {
        let owner = self.owner.upgrade().ok_or(text::STALE)?;
        let app = owner.read(cx);
        if app.navigation.repo() != Some(&self.repo)
            || app.confirmed_pushes.get(&self.repo) != Some(&self.target)
            || app
                .project
                .workspace()
                .and_then(|w| w.find(&self.repo))
                .and_then(|r| r.status())
                .is_none_or(|s| {
                    s.branch.oid.as_ref() != Some(&self.target.commit)
                        || s.branch.label() != self.target.branch
                })
        {
            return Err(text::STALE.into());
        }
        GitHubProvider::for_pull(&self.link, app.settings.github_cli()).map_err(|e| e.to_string())
    }
    fn review(&mut self, cx: &mut Context<Self>) {
        let form = self.form(cx);
        if self.busy || self.published.is_some() || form.title.is_empty() || !self.save(cx) {
            return;
        }
        let provider = match self.provider(cx) {
            Ok(p) => p,
            Err(e) => {
                self.notice = Some(e);
                return;
            }
        };
        self.busy = true;
        self.notice = None;
        let link = self.link.clone();
        let head = self.target.commit.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { provider.preview_pull(&link, &head, form) })
                .await;
            let _ = this.update(cx, |v, cx| {
                v.busy = false;
                match result {
                    Ok(p) => v.preview = Some(p),
                    Err(e) => v.notice = Some(e.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }
    fn send(&mut self, cx: &mut Context<Self>) {
        if self.busy || self.published.is_some() {
            return;
        }
        let Some(plan) = self.preview.clone() else {
            return;
        };
        let provider = match self.provider(cx) {
            Ok(p) => p,
            Err(e) => {
                self.notice = Some(e);
                self.preview = None;
                cx.notify();
                return;
            }
        };
        self.busy = true;
        cx.notify();
        let repo = self.repo.clone();
        let target = self.target.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    if gitok_core::repository_root(&repo).ok().as_deref() != Some(repo.as_path())
                        || gitok_core::RepoStatus::read_at_root(&repo)
                            .ok()
                            .and_then(|s| s.branch.push_target())
                            .is_none_or(|fresh| {
                                fresh.branch != target.branch
                                    || fresh.commit != target.commit
                                    || !target.push_config.is_manual()
                                        && fresh.push_config != target.push_config
                            })
                    {
                        return Err(gitok_core::hosting::Error::SourceChanged);
                    }
                    provider.publish_pull(&plan)
                })
                .await;
            let _ = this.update(cx, |v, cx| {
                v.busy = false;
                v.preview = None;
                match result {
                    Ok(created) => {
                        if !created.labels_failed
                            && !created.reviewers_failed
                            && let Ok(Err(e)) = v.owner.update(cx, |app, _| {
                                app.settings.save_pull_draft(&v.link.url, None)
                            })
                        {
                            v.notice = Some(e);
                        }
                        v.published = Some(created);
                    }
                    Err(e) => v.notice = Some(format!("{e} {}", text::FAILED)),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

impl Render for Composer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = v_flex()
            .gap_2()
            .text_sm()
            .child(nav::pull_request(&self.link.from, &self.link.to))
            .children(self.notice.clone());
        if self.busy {
            return body.child(if self.preview.is_some() {
                text::SENDING
            } else {
                text::WAIT
            });
        }
        let url = self
            .published
            .as_ref()
            .map_or(&self.link.url, |r| &r.url)
            .clone();
        let mut buttons = h_flex().gap_2().child(
            button("pr-browser", nav::OPEN_ON_GITHUB, true, cx)
                .on_click(move |_, _, cx| cx.open_url(&url)),
        );
        if let Some(created) = &self.published {
            return body
                .child(text::CREATED)
                .child(created.url.clone())
                .children(created.reviewers_failed.then_some(text::REVIEWERS))
                .children(created.labels_failed.then_some(text::LABELS))
                .child(buttons);
        }
        let mut list = v_flex()
            .gap_1()
            .id(if self.preview.is_some() {
                "pr-diff"
            } else {
                "pr-form"
            })
            .max_h(window.viewport_size().height * 0.54)
            .overflow_y_scroll();
        if let Some(plan) = &self.preview {
            let form = plan.draft();
            list = list.child(text::preview(
                plan.account(),
                plan.base_oid(),
                plan.head_oid(),
            ));
            for (label, value) in text::FIELDS.into_iter().zip([
                &form.title,
                &form.body,
                &form.reviewers,
                &form.labels,
            ]) {
                if !value.is_empty() {
                    list = list.child(label).child(value.clone());
                }
            }
            let issues = form.closing_references();
            if !issues.is_empty() {
                list = list.child(text::issues(&issues));
            }
            list = list
                .children(form.draft.then_some(text::DRAFT))
                .child(plan.patch().to_owned());
            buttons = buttons
                .child(
                    button("pr-edit", controls::EDIT, true, cx).on_click(cx.listener(
                        |v, _, _, cx| {
                            v.preview = None;
                            cx.notify()
                        },
                    )),
                )
                .child(
                    primary_button("pr-send", text::PUBLISH, true, cx)
                        .on_click(cx.listener(|v, _, _, cx| v.send(cx))),
                );
        } else {
            for (label, field) in text::FIELDS.into_iter().zip(&self.fields) {
                list = list
                    .child(label)
                    .child(Textarea::new(field).aria_label(label).text_sm());
            }
            list = list
                .child(
                    choice(text::DRAFT, self.draft, cx).on_click(cx.listener(|v, _, _, cx| {
                        v.draft = !v.draft;
                        cx.notify()
                    })),
                )
                .child(text::DISCLOSURE);
            buttons = buttons
                .child(
                    button("pr-save", text::SAVE, true, cx).on_click(cx.listener(|v, _, _, cx| {
                        v.save(cx);
                    })),
                )
                .child(
                    primary_button(
                        "pr-preview",
                        text::PREVIEW,
                        !self.form(cx).title.is_empty(),
                        cx,
                    )
                    .on_click(cx.listener(|v, _, _, cx| v.review(cx))),
                );
        }
        body = body.child(list);
        body.child(buttons)
    }
}

#[cfg(not(feature = "production"))]
impl Composer {
    pub(super) fn test_review(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.fields[0].update(cx, |v, cx| v.set_value("Unsent title", w, cx));
        self.fields[1].update(cx, |v, cx| v.set_value("Fixes #42", w, cx));
        self.draft = true;
        self.review(cx);
    }
    pub(super) fn test_busy(&self) -> bool {
        self.busy
    }
    pub(super) fn test_send(&mut self, cx: &mut Context<Self>) -> bool {
        if self.preview.is_none() {
            return false;
        }
        self.send(cx);
        self.send(cx);
        true
    }
}
