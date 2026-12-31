//! Auto Commit: satu klik mengisi kotak pesan commit di repo ini.
//!
//! Hanya itu. Pengguna membaca pesannya, mengubahnya bila perlu, lalu menekan
//! Commit sendiri.

#[path = "auto_commit_refs.rs"]
mod references;
use crate::i18n::review as review_text;
use crate::i18n::{agents as messages, controls};
use std::path::{Path, PathBuf};

use gitok_core::{Agent, Cancel, GitError, Proposal, RepoStatus, Scope};
use gpui_kit::{
    AnyElement, App, Context, IntoElement, ParentElement as _, StatefulInteractiveElement as _,
    Styled as _, Window,
    component::{ActiveTheme as _, h_flex},
    div,
};

use super::{
    Gitok,
    notice::{Done, Place},
    queue::{Action, Job, Outcome},
};
use crate::{
    components::{button, hint, link},
    settings::{CommitFormat, CommitTemplate, MessageStyle},
    theme,
};

const CHANGED: &str = review_text::REPOSITORY_CHANGED;
const CANCELLED: &str = review_text::COMPOSE_CANCELLED;
const KEPT: &str = review_text::DRAFT_CHANGED;

/// Snapshot the repository's selection when the job is queued. Only the
/// language, basic format and global instructions are sent to the agent.
#[derive(Default)]
pub(super) struct AutoStyle {
    messages: MessageStyle,
    template: Option<CommitTemplate>,
    scanner: Option<PathBuf>,
}

/// Susun pesan untuk perubahan di `repo`. `scope` adalah cakupan yang dilihat
/// pengguna saat menekan tombolnya.
pub(super) fn compose(
    repo: &Path,
    scope: Scope,
    agent: Option<Agent>,
    options: &AutoStyle,
    cancel: &Cancel,
) -> Result<Outcome, GitError> {
    let proposal = match agent {
        None => Proposal::local(repo)?,
        Some(_) => Proposal::new(repo)?,
    };
    // Agent hanya boleh menerima perubahan yang disebutkan kepada pengguna.
    if proposal.scope() != scope {
        return Err(GitError::Failed(CHANGED.into()));
    }
    let style = &options.messages;
    let message = match agent {
        None => Ok(style.local(proposal.changes(), proposal.plain_message())),
        Some(agent) => {
            let details = match proposal.details(repo) {
                Ok(details) => details,
                Err(GitError::Failed(reason)) => return Ok(Outcome::NoMessage(reason)),
                Err(error) => return Err(error),
            };
            let prompt = style.prompt(&details);
            if let Some(scanner) = options.scanner.as_deref()
                && let Err(error) = gitok_core::git_tools::secrets::check_request(
                    repo,
                    scanner,
                    &Agent::message_request(&prompt),
                    cancel,
                )
            {
                return Ok(Outcome::NoMessage(error));
            }
            match agent.check_program(style.program(agent).as_deref(), cancel) {
                Ok(program) => agent
                    .write_message(&program, &prompt, cancel, Agent::TIMEOUT)
                    .map_err(|error| error.to_string()),
                Err(error) => Err(messages::unavailable(agent.name(), error)),
            }
        }
    };
    if cancel.is_requested() {
        return Err(GitError::Cancelled(CANCELLED));
    }
    Ok(match (message, &options.template) {
        (Ok(message), Some(template)) => match template.format_generated(&message) {
            Ok(formatted) => Outcome::Composed(formatted),
            Err(error) => Outcome::NoMessage(error.into()),
        },
        (Ok(message), None) => Outcome::Composed(message),
        // Tidak beralih ke pesan tanpa AI: itu keputusan pengguna.
        (Err(error), _) => Outcome::NoMessage(error),
    })
}

/// Yang disebut di pesannya, atau alasan belum bisa.
pub(super) fn coverage(status: &RepoStatus) -> &'static str {
    match Scope::of(status) {
        Ok(Scope::Staged) => review_text::COMPOSE_STAGED,
        Ok(Scope::Tracked) => review_text::COMPOSE_ALL,
        Err(reason) => reason,
    }
}

impl Gitok {
    /// Auto Commit di `repo` menurut keadaannya sekarang.
    pub(super) fn new_auto_commit(
        &self,
        repo: &Path,
        agent: Option<Agent>,
        cx: &App,
    ) -> Option<Action> {
        let status = self.project.workspace()?.find(repo)?.status()?;
        let template = self.settings.auto_template(repo).cloned();
        let mut messages = self.settings.messages().clone();
        if let Some(template) = &template {
            messages.conventional = template.format != CommitFormat::Plain;
        }
        Some(Action::Compose {
            // Bila tidak ada cakupannya, `rules` yang menolak dan menjelaskannya.
            scope: Scope::of(status).unwrap_or(Scope::Staged),
            agent,
            style: AutoStyle {
                messages,
                template,
                scanner: self
                    .settings
                    .tool(repo, gitok_core::git_tools::BETTERLEAKS)
                    .map(PathBuf::from),
            }
            .into(),
            replaces: self.drafts.message(repo, cx).to_string(),
        })
    }

    pub(super) fn auto_commit(
        &mut self,
        repo: PathBuf,
        agent: Option<Agent>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(action) = self.new_auto_commit(&repo, agent, cx) {
            self.act(repo, action, window, cx);
        }
    }

    /// Keterangan untuk baris pratinjau Auto Commit all.
    pub(super) fn compose_detail(&self, repo: &Path) -> String {
        let status = self
            .project
            .workspace()
            .and_then(|all| all.find(repo))
            .and_then(|repo| repo.status());
        let coverage = status.map_or(review_text::REPOSITORY_NOT_READY, coverage);
        messages::compose_detail(coverage, &self.writer())
    }

    /// Masukkan pesan dari `job` ke kotak pesan reponya, yang belum tentu
    /// sedang ditampilkan. Mengembalikan alasannya bila tidak jadi.
    pub(super) fn fill(
        &mut self,
        job: &Job,
        message: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<String> {
        let Action::Compose {
            scope, replaces, ..
        } = &job.action
        else {
            return None;
        };
        self.draft(&job.repo, window, cx);
        let Some(message) = references::regenerate(replaces, message) else {
            return Some(crate::i18n::guided::KEPT_REFERENCES.to_owned());
        };
        let is_filled = self.drafts.fill(&job.repo, replaces, &message, window, cx);
        if !is_filled {
            return Some(KEPT.to_owned());
        }
        // Hasil Auto Commit all dirangkum di slot sidebar-nya; kotak pesannya
        // tetap diisi.
        if job.is_batch {
            return None;
        }
        let next = match scope {
            Scope::Staged => review_text::REVIEW_THEN_COMMIT,
            Scope::Tracked => review_text::STAGE_THEN_COMMIT,
        };
        let text = messages::ready(next);
        let text = self.addressed(&job.repo, text);
        self.done = Some(Done::new(Place::Footer, text, cx));
        None
    }

    pub(super) fn render_auto_commit_button(
        &self,
        repo: &Path,
        status: &RepoStatus,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let agent = self.settings.agent();
        let blocked = self
            .new_auto_commit(repo, agent, cx)
            .and_then(|action| self.refusal_of(repo, &action));
        let button = button(
            "auto-commit",
            crate::i18n::navigation::AUTO_COMMIT,
            blocked.is_none(),
            cx,
        );
        if let Some(reason) = blocked {
            return hint(button, reason);
        }
        let repo = repo.to_owned();
        let tip = messages::compose_hint(coverage(status), &self.writer());
        hint(button, tip).on_click(cx.listener(move |this, _, window, cx| {
            this.auto_commit(repo.clone(), agent, window, cx);
        }))
    }

    /// Siapa yang menulis pesannya, dan apa yang dikirim ke sana.
    fn writer(&self) -> String {
        messages::writer(self.settings.agent().map(Agent::name))
    }

    /// Yang akan terjadi, terlihat sebelum tombolnya ditekan.
    pub(super) fn render_auto_commit_note(
        &self,
        repo: &Path,
        status: &RepoStatus,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let compact = self
            .navigation
            .tab()
            .file
            .as_ref()
            .is_some_and(|f| !f.commit_tools);
        let text = match Scope::of(status) {
            Ok(_) if compact && self.settings.agent().is_none() => {
                messages::compose_note(coverage(status), crate::i18n::preferences::NO_AI)
            }
            Ok(_) => messages::compose_note(coverage(status), &self.writer()),
            Err(reason) => messages::disabled(reason),
        };
        if compact {
            // Cakupan dan penerima tetap terlihat sebelum Auto Commit dijalankan.
            return div()
                .pt_1()
                .text_size(theme::SMALL)
                .text_color(cx.theme().muted_foreground)
                .child(text)
                .into_any_element();
        }
        let path = repo.to_owned();
        h_flex()
            .flex_wrap()
            .child(
                link("guided-message", crate::i18n::guided::TITLE, cx).on_click(cx.listener(
                    move |app, _, window, cx| {
                        app.guide(&path, window, cx);
                    },
                )),
            )
            .pt_1()
            .gap_2()
            .children(
                (!status.staged.is_empty() || !status.unstaged.is_empty()).then(|| {
                    link("changelists", controls::CHANGELISTS, cx).on_click(cx.listener(
                        |app, _, window, cx| {
                            app.open_lists(window, cx);
                        },
                    ))
                }),
            )
            .children((Scope::of(status) == Ok(Scope::Staged)).then(|| {
                link("group-staged", controls::GROUP_STAGED, cx)
                    .on_click(cx.listener(|this, _, window, cx| this.group_staged(window, cx)))
            }))
            .children(Scope::of(status).ok().map(|_| {
                let label = if self.settings.agent().is_some() {
                    review_text::CODE_REVIEW
                } else {
                    review_text::SET_UP_CODE_REVIEW
                };
                link("code-review", label, cx)
                    .on_click(cx.listener(|this, _, window, cx| this.code_review(window, cx)))
            }))
            .text_size(theme::SMALL)
            .text_color(cx.theme().muted_foreground)
            .child(div().min_w_0().truncate().child(text))
            .child(
                link("change-agent", controls::CHANGE, cx)
                    .on_click(cx.listener(|this, _, _, cx| this.open_settings(cx))),
            )
            .into_any_element()
    }
}
