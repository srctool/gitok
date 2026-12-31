//! Kabar untuk pengguna. Yang gagal tampil di bawah judul halaman. Yang berhasil
//! menggantikan keterangan prosesnya, di tempat yang sama.

use crate::i18n::controls;
use crate::i18n::operations as operations_text;
use std::{path::PathBuf, time::Duration};

use gpui_kit::{
    AnyElement, App, Context, InteractiveElement as _, IntoElement as _, ParentElement as _, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Task,
    assets::IconName,
    component::{ActiveTheme as _, Icon, Sizable as _, WindowExt as _, h_flex},
    div, px,
};

use super::{Gitok, chooser::project_name};
use crate::{
    components::{LiveRegion as _, button, hint, icon_button, message_with, outlined},
    motion::{Appear, Since},
};

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Kind {
    Problem,
    Conflicts(PathBuf),
    Operation {
        repo: PathBuf,
        step: &'static str,
        diagnosis: Option<std::sync::Arc<gitok_core::health::Diagnosis>>,
        expanded: bool,
        review: Option<PathBuf>,
        push: Option<Box<super::push_check::PushCheck>>,
    },
    /// Agent tidak memberi pesan untuk Auto Commit di repo ini. Pengguna yang
    /// memilih kelanjutannya.
    NoMessage(PathBuf),
}

/// Yang gagal. Hanya satu pada satu waktu, dan hilang begitu pengguna melakukan
/// hal lain.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Notice {
    pub(super) kind: Kind,
    pub(super) text: SharedString,
}

impl From<String> for Notice {
    fn from(problem: String) -> Self {
        Self {
            kind: Kind::Problem,
            text: problem.into(),
        }
    }
}

/// Push All atau Fetch All yang berhenti karena sebuah repo gagal. Berbeda
/// dari [`Notice`], ini tetap tampil di semua halaman sampai pengguna
/// menutupnya, mengulangi aksi massalnya, atau berhasil mengerjakan repo itu.
#[derive(Clone, Debug)]
pub(super) struct BatchFailure {
    pub(super) diagnosis: Option<std::sync::Arc<gitok_core::health::Diagnosis>>,
    pub(super) project: PathBuf,
    pub(super) repo: PathBuf,
    pub(super) text: SharedString,
    pub(super) batch: Batch,
    pub(super) expanded: bool,
    pub(super) push: Option<Box<super::push_check::PushCheck>>,
}

/// Aksi massal yang berhenti karena kegagalan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Batch {
    Push,
    Fetch,
    Compose,
}

/// Tempat keterangan proses yang digantikan oleh hasilnya.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Place {
    /// Kiri bawah halaman.
    Footer,
    /// Tombol Push All di sidebar.
    PushAll,
    /// Tombol Fetch All di sidebar.
    FetchAll,
    /// Tombol Auto Commit all di sidebar.
    ComposeAll,
}

/// Kabar singkat. Menggantinya juga membatalkan pengatur waktu yang lama.
pub(super) struct Done {
    pub(super) place: Place,
    pub(super) text: SharedString,
    since: Since,
    _expiry: Task<()>,
}

impl Done {
    pub(super) fn new(
        place: Place,
        text: impl Into<SharedString>,
        cx: &mut Context<Gitok>,
    ) -> Self {
        Self {
            place,
            text: text.into(),
            since: Since::now(cx),
            _expiry: cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_secs(4)).await;
                let _ = this.update(cx, |this, cx| {
                    this.done = None;
                    cx.notify();
                });
            }),
        }
    }
}

impl Gitok {
    /// Dipanggil saat pengguna melakukan hal lain.
    pub(super) fn clear_news(&mut self) {
        self.upstream_check = None;
        self.project.problem_trigger = None;
        self.notice = None;
        self.done = None;
    }

    pub(super) fn render_notices(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let failure = self.batch_failure.as_ref();
        let failure = failure.map(|failure| self.render_batch_failure(failure, cx));
        failure.into_iter().chain(self.render_notice(cx)).collect()
    }

    pub(super) fn conflict_banner(
        &self,
        path: &std::path::Path,
        explanation: Option<&str>,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let node = self.project.workspace()?.find(path)?;
        let status = node.status()?;
        let first = status.conflicts.first()?;
        let mut line =
            operations_text::unresolved(&node.name(), status.conflicts.len(), &first.path);
        if let Some(reason) = explanation {
            line.push('\n');
            line.push_str(reason);
        } else if let Some(gitok_core::health::Issue::Ongoing(op)) = status.active_issues().next() {
            line.push('\n');
            line.push_str(&op.next_step(true));
        }
        let repo = path.to_owned();
        let label = if first.is_submodule {
            operations_text::REVIEW_CONFLICT
        } else {
            crate::i18n::controls::RESOLVE
        };
        let action = button("first-conflict", label, self.git_ready(), cx).on_click(cx.listener(
            move |app, _, window, cx| {
                if !app.git_ready() || window.has_active_dialog(cx) {
                    return;
                }
                let Some(file) = app
                    .project
                    .workspace()
                    .and_then(|ws| ws.find(&repo))
                    .and_then(|node| node.status())
                    .and_then(|status| status.conflicts.first())
                    .cloned()
                else {
                    return;
                };
                app.select(repo.clone(), window, cx);
                app.show_page(super::navigation::Page::Changes, cx);
                app.notice = None;
                app.open_file(
                    super::diff::Source::Area(gitok_core::Area::Conflicts),
                    file,
                    cx,
                );
                app.resolve_file(window, cx);
            },
        ));
        #[cfg(not(feature = "production"))]
        let action = super::flows::measure(action, super::flows::RESOLVE_CONFLICT);
        Some(problem(
            "conflicts",
            gitok_core::redact_diagnostic(&line).into(),
            Some(action.into_any_element()),
            cx,
        ))
    }

    fn render_notice(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Notice { kind, text } = self.notice.clone()?;
        let choices = match kind {
            Kind::Conflicts(repo) => return self.conflict_banner(&repo, Some(&text), cx),
            Kind::NoMessage(repo) if self.project.contains(&repo) => Some(render_choices(repo, cx)),
            Kind::Operation {
                repo,
                step,
                diagnosis,
                expanded,
                review,
                push,
            } => {
                let name = repo.file_name().unwrap_or_default().to_string_lossy();
                let staged_first = step == crate::i18n::job_keys::COMMIT;
                let step = crate::i18n::jobs::label(step);
                let details = if push.as_ref().is_some_and(|check| check.recovered()) {
                    gitok_core::redact_diagnostic(&text)
                } else {
                    operation_details(&name, step, &text)
                };
                let summary = super::health::summary(diagnosis.as_deref(), push.as_deref());
                let shown = if expanded {
                    match summary {
                        Some(summary) => gitok_core::redact_diagnostic(
                            &operations_text::with_details(&summary, &details),
                        ),
                        None => details.clone(),
                    }
                } else {
                    operation_preview(&name, step, &text, summary.as_deref())
                };
                let toggle = if expanded {
                    operations_text::HIDE_DETAILS
                } else {
                    operations_text::SHOW_DETAILS
                };
                let mut actions = gpui_kit::component::v_flex().flex_none().gap_1().child(
                    outlined(button("toggle-error", toggle, true, cx), cx)
                        .aria_expanded(expanded)
                        .on_click(cx.listener(|app, _, _, cx| {
                            if let Some(Notice {
                                kind: Kind::Operation { expanded, .. },
                                ..
                            }) = &mut app.notice
                            {
                                *expanded = !*expanded;
                                cx.notify();
                            }
                        })),
                );
                if let Some(path) = review
                    && self.git_ready()
                    && self.project.contains(&repo)
                {
                    let source = repo.clone();
                    let review = button("review-local", controls::REVIEW_CHANGES, true, cx)
                        .on_click(cx.listener(move |app, _, window, cx| {
                            app.review_local_changes(&source, &path, staged_first, window, cx);
                        }));
                    #[cfg(not(feature = "production"))]
                    let review = super::flows::measure(review, super::flows::REVIEW_LOCAL);
                    actions = actions.child(review);
                }
                if self.project.problems.for_repo(&repo).next().is_some() {
                    let minimize =
                        outlined(button("minimize-error", controls::MINIMIZE, true, cx), cx)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.notice = None;
                                if let Some(trigger) = app.project.problem_trigger.take() {
                                    trigger.focus(window, cx);
                                }
                                cx.notify();
                            }));
                    #[cfg(not(feature = "production"))]
                    let minimize = super::flows::measure(minimize, 6);
                    actions = actions.child(minimize);
                }
                if expanded {
                    actions = actions.child(
                        outlined(button("copy-error", controls::COPY_DETAILS, true, cx), cx)
                            .on_click(move |_, _, cx| {
                                cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(
                                    details.clone(),
                                ))
                            }),
                    );
                }
                if self.git_ready() && self.project.contains(&repo) {
                    if let Some(check) = push {
                        let mut button = outlined(
                            button(
                                "check-remote",
                                controls::CHECK_REMOTE,
                                !check.checking(),
                                cx,
                            ),
                            cx,
                        );
                        if !check.checking() {
                            button = button.on_click(
                                cx.listener(|app, _, window, cx| app.check_remote(window, cx)),
                            );
                        }
                        #[cfg(not(feature = "production"))]
                        let button = super::flows::measure(button, super::flows::CHECK_REMOTE);
                        actions = actions.child(button);
                        if let Some(target) = check.target()
                            && target.push_config.tracking_ref().is_some()
                        {
                            let target = target.clone();
                            let source = repo.clone();
                            let compare = outlined(
                                crate::components::button(
                                    "compare-push",
                                    controls::COMPARE_LAST_FETCH,
                                    true,
                                    cx,
                                ),
                                cx,
                            )
                            .on_click(cx.listener(
                                move |app, _, window, cx| {
                                    if !app.git_ready()
                                        || !app.project.contains(&source)
                                        || window.has_active_dialog(cx)
                                    {
                                        return;
                                    }
                                    app.select(source.clone(), window, cx);
                                    app.compare_with(Some(target.clone()), window, cx);
                                },
                            ));
                            #[cfg(not(feature = "production"))]
                            let compare =
                                super::flows::measure(compare, super::flows::COMPARE_PUSH);
                            actions = actions.child(compare);
                        }
                        if expanded && self.navigation.repo() == Some(&repo) {
                            let choose = outlined(
                                crate::components::button(
                                    "choose-remote",
                                    controls::CHOOSE_ANOTHER_REMOTE,
                                    true,
                                    cx,
                                ),
                                cx,
                            )
                            .on_click(cx.listener(|app, _, _, cx| {
                                app.show_page(super::navigation::Page::Remotes, cx)
                            }));
                            actions = actions.child(choose);
                            if let Some(slug) = check.target().and_then(|t| t.push_config.github())
                            {
                                let url = format!("https://github.com/{slug}/fork");
                                actions = actions.child(
                                    outlined(
                                        crate::components::button(
                                            "fork-repo",
                                            controls::CREATE_FORK_ON_GITHUB,
                                            true,
                                            cx,
                                        ),
                                        cx,
                                    )
                                    .on_click(move |_, _, cx| cx.open_url(&url)),
                                );
                            }
                        }
                    } else {
                        actions = actions.child(
                            outlined(
                                button(
                                    "check-error",
                                    crate::i18n::navigation::CHECK_AGAIN,
                                    true,
                                    cx,
                                ),
                                cx,
                            )
                            .on_click(cx.listener(|app, _, window, cx| app.refresh(window, cx))),
                        );
                    }
                }
                return Some(problem(
                    "error",
                    gitok_core::redact_diagnostic(&shown).into(),
                    Some(actions.into_any_element()),
                    cx,
                ));
            }
            Kind::NoMessage(_) | Kind::Problem => None,
        };
        Some(problem("error", text, choices, cx))
    }

    fn render_batch_failure(&self, failure: &BatchFailure, cx: &mut Context<Self>) -> AnyElement {
        let repo = &failure.repo;
        let here = self.is_open_now(&failure.project);
        let show =
            (!here || self.navigation.repo() != Some(repo) || self.is_covered()).then(|| {
                let project = failure.project.clone();
                let repo = repo.clone();
                let name = if here {
                    self.repo_name(&repo)
                } else {
                    project_name(&project)
                };
                outlined(
                    button("show-failed", operations_text::show_repo(&name), true, cx),
                    cx,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.show_job(&project, &repo, window, cx);
                }))
            });
        let again = here.then(|| match failure.batch {
            Batch::Fetch => {
                let targets = self.fetch_all_targets();
                (!targets.is_empty()).then(|| {
                    let blocked = self.fetch_all_refusal(&targets);
                    let again = button(
                        "fetch-again",
                        controls::FETCH_ALL_AGAIN,
                        blocked.is_none(),
                        cx,
                    );
                    let again = outlined(again, cx);
                    let project = failure.project.clone();
                    match blocked {
                        None => again.on_click(cx.listener(move |this, _, window, cx| {
                            this.review_targets(&project, super::notice::Batch::Fetch, window, cx)
                        })),
                        Some((repo, reason)) => hint(
                            again,
                            operations_text::addressed(&self.repo_name(repo), reason),
                        ),
                    }
                })
            }
            Batch::Push => {
                let targets = self.push_all_targets();
                (!targets.is_empty()).then(|| {
                    let blocked = self.push_all_refusal(&targets);
                    let again = button(
                        "push-again",
                        controls::PUSH_ALL_AGAIN,
                        blocked.is_none(),
                        cx,
                    );
                    let again = outlined(again, cx);
                    let project = failure.project.clone();
                    match blocked {
                        None => again.on_click(cx.listener(move |this, _, window, cx| {
                            this.review_targets(&project, super::notice::Batch::Push, window, cx)
                        })),
                        Some((repo, reason)) => hint(
                            again,
                            operations_text::addressed(&self.repo_name(repo), reason),
                        ),
                    }
                })
            }
            Batch::Compose => (self
                .project
                .workspace()
                .is_some_and(|all| all.repos.len() > 1))
            .then(|| {
                outlined(
                    button("compose-again", controls::FILL_MESSAGES_AGAIN, true, cx),
                    cx,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.batch_failure = None;
                    this.edit_compose_all(window, cx);
                }))
            }),
        });
        let close = icon_button(
            "close-failure",
            IconName::X,
            crate::i18n::preferences::CLOSE,
            cx,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.batch_failure = None;
            cx.notify();
        }));
        let mut choices = gpui_kit::component::v_flex().flex_none().gap_1().child(
            h_flex()
                .gap(px(6.))
                .children(show)
                .children(again.flatten())
                .child(close),
        );
        let toggle = if failure.expanded {
            operations_text::HIDE_DETAILS
        } else {
            operations_text::SHOW_DETAILS
        };
        choices = choices.child(
            outlined(button("batch-details", toggle, true, cx), cx)
                .aria_expanded(failure.expanded)
                .on_click(cx.listener(|app, _, _, cx| {
                    if let Some(failure) = &mut app.batch_failure {
                        failure.expanded = !failure.expanded;
                        cx.notify();
                    }
                })),
        );
        let mut shown = if failure.expanded {
            let details = failure.text.clone();
            choices = choices.child(
                outlined(button("copy-batch", controls::COPY_DETAILS, true, cx), cx).on_click(
                    move |_, _, cx| {
                        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(
                            details.to_string(),
                        ))
                    },
                ),
            );
            failure.text.to_string()
        } else {
            failure.text.lines().next().unwrap_or_default().to_owned()
        };
        if let Some(summary) =
            super::health::summary(failure.diagnosis.as_deref(), failure.push.as_deref())
        {
            shown = operations_text::with_details(&shown, summary);
        }
        if here && self.git_ready() && self.project.contains(repo) {
            if let Some(check) = &failure.push {
                let mut remote = outlined(
                    button(
                        "batch-remote",
                        controls::CHECK_REMOTE,
                        !check.checking(),
                        cx,
                    ),
                    cx,
                );
                if !check.checking() {
                    remote = remote.on_click(
                        cx.listener(|app, _, window, cx| app.check_batch_remote(window, cx)),
                    );
                }
                choices = choices.child(remote);
            } else {
                choices = choices.child(
                    outlined(
                        button(
                            "batch-check",
                            crate::i18n::navigation::CHECK_AGAIN,
                            true,
                            cx,
                        ),
                        cx,
                    )
                    .on_click(cx.listener(|app, _, window, cx| app.refresh(window, cx))),
                );
            }
        }
        if !here {
            shown = operations_text::project_message(&project_name(&failure.project), &shown);
        }
        problem(
            "batch-failure",
            gitok_core::redact_diagnostic(&shown).into(),
            Some(choices.into_any_element()),
            cx,
        )
    }

    /// Hasil yang tampil di `place`, bila ada.
    pub(super) fn render_done(&self, place: Place, cx: &App) -> Option<AnyElement> {
        let done = self.done.as_ref().filter(|done| done.place == place)?;
        let text = &done.text;
        let line = operations_text::preview(text);
        let line = h_flex()
            .id("done")
            .live_message(Role::Status, text.clone())
            .gap_2()
            .child(
                Icon::new(IconName::Check)
                    .xsmall()
                    .flex_none()
                    .text_color(cx.theme().success),
            )
            .child(div().min_w_0().truncate().child(line));
        Some(Appear::result(done.since, hint(line, text.clone())).into_any_element())
    }
}

fn problem(
    id: &'static str,
    text: SharedString,
    choices: Option<AnyElement>,
    cx: &App,
) -> AnyElement {
    let icon = Icon::new(IconName::CircleAlert).xsmall();
    message_with(id, icon, text, cx.theme().danger, choices, cx)
}

/// Agent gagal menulis pesan untuk `repo`: ulangi, atau tanpa AI.
fn render_choices(repo: PathBuf, cx: &mut Context<Gitok>) -> AnyElement {
    let again = repo.clone();
    // Bergaris tepi, karena latar kotak pesannya sewarna dengan tombol.
    let again = outlined(button("try-again", controls::TRY_AGAIN, true, cx), cx).on_click(
        cx.listener(move |this, _, window, cx| {
            let agent = this.settings.agent();
            this.auto_commit(again.clone(), agent, window, cx);
        }),
    );
    let without = outlined(
        button("without-ai", controls::MESSAGE_WITHOUT_AI, true, cx),
        cx,
    )
    .on_click(cx.listener(move |this, _, window, cx| {
        this.auto_commit(repo.clone(), None, window, cx);
    }));
    h_flex()
        .flex_none()
        .gap(px(6.))
        .flex_wrap()
        .child(again)
        .child(without)
        .child(
            outlined(
                button("agent-settings", controls::AGENT_SETTINGS, true, cx),
                cx,
            )
            .on_click(cx.listener(|this, _, _, cx| this.agent_settings(cx))),
        )
        .into_any_element()
}

/// Tampilan lengkap dan clipboard menerima string yang sama.
fn operation_details(name: &str, step: &str, text: &str) -> String {
    gitok_core::redact_diagnostic(&operations_text::failure_details(name, step, text))
}

fn operation_preview(name: &str, step: &str, text: &str, summary: Option<&str>) -> String {
    let first = text.lines().next().unwrap_or_default();
    gitok_core::redact_diagnostic(&operations_text::failure_preview(
        name, step, first, summary,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_redacts_credentials_and_omits_later_lines() {
        for summary in [None, Some("Remote rejected the push")] {
            let preview = operation_preview(
                "東京",
                "push",
                "Accès refusé: https://me:dummy_password@example.invalid/repo\nother details",
                summary,
            );
            assert!(preview.contains("東京"));
            assert!(preview.contains("Accès refusé"));
            assert!(!preview.contains("dummy_password"));
            assert!(!preview.contains("other details"));
        }
    }

    #[test]
    fn clipboard_and_expanded_notice_share_only_redacted_details() {
        let message = "Accès refusé: https://me:dummy_password@example.invalid/repo\nTOKEN=dummy_token\n/home/dummy_user/repo/.git/index.lock";
        let details = operation_details("repo", "push", message);
        let clipboard = gpui_kit::ClipboardItem::new_string(details.clone());
        assert!(!details.contains("dummy_"));
        assert!(details.contains("repo · push failed"));
        assert!(details.contains("Accès refusé"));
        assert!(details.contains("index.lock"));
        assert_eq!(clipboard.text(), Some(details));
    }
}
