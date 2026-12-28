//! Auto Commit: satu klik mengisi kotak pesan commit di repo ini.
//!
//! Hanya itu. Pengguna membaca pesannya, mengubahnya bila perlu, lalu menekan
//! Commit sendiri.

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
    theme,
};

const CHANGED: &str = "This repository has changed since it was shown. Check the changes, then \
                       try again.";
const CANCELLED: &str = "Auto Commit was cancelled. The message box is as it was.";
const KEPT: &str = "The message box was changed in the meantime, so your text was kept. Choose \
                    Auto Commit again to replace it.";

/// Susun pesan untuk perubahan di `repo`. `scope` adalah cakupan yang dilihat
/// pengguna saat menekan tombolnya.
pub(super) fn compose(
    repo: &Path,
    scope: Scope,
    agent: Option<Agent>,
    style: &crate::settings::MessageStyle,
    cancel: &Cancel,
) -> Result<Outcome, GitError> {
    let proposal = Proposal::new(repo)?;
    // Agent hanya boleh menerima perubahan yang disebutkan kepada pengguna.
    if proposal.scope() != scope {
        return Err(GitError::Failed(CHANGED.into()));
    }
    let message = match agent {
        None => Ok(style.local(proposal.changes(), proposal.plain_message())),
        Some(agent) => match agent.check_program(style.program(agent).as_deref(), cancel) {
            Ok(program) => agent
                .write_message(
                    &program,
                    &style.prompt(&proposal.details(repo)?),
                    cancel,
                    Agent::TIMEOUT,
                )
                .map_err(|error| error.to_string()),
            Err(error) => Err(format!("{} is unavailable. {error}", agent.name())),
        },
    };
    if cancel.is_requested() {
        return Err(GitError::Cancelled(CANCELLED));
    }
    Ok(match message {
        Ok(message) => Outcome::Composed(message),
        // Tidak beralih ke pesan tanpa AI: itu keputusan pengguna.
        Err(error) => Outcome::NoMessage(error),
    })
}

/// Yang disebut di pesannya, atau alasan belum bisa.
pub(super) fn coverage(status: &RepoStatus) -> &'static str {
    match Scope::of(status) {
        Ok(Scope::Staged) => "Auto Commit describes only what is staged",
        Ok(Scope::Tracked) => "Auto Commit describes every change except new files",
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
        Some(Action::Compose {
            // Bila tidak ada cakupannya, `rules` yang menolak dan menjelaskannya.
            scope: Scope::of(status).unwrap_or(Scope::Staged),
            agent,
            style: self.settings.messages().clone().into(),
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
        let coverage = status.map_or("This repository is not ready", coverage);
        format!("{coverage}. {}", self.writer())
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
        let is_filled = self.drafts.fill(&job.repo, replaces, message, window, cx);
        if !is_filled {
            return Some(KEPT.to_owned());
        }
        // Hasil Auto Commit all dirangkum di slot sidebar-nya; kotak pesannya
        // tetap diisi.
        if job.is_batch {
            return None;
        }
        let next = match scope {
            Scope::Staged => "Check it, then commit",
            Scope::Tracked => "Stage the changes, then commit",
        };
        let text = format!("The message is ready. {next}");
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
        let button = button("auto-commit", "Auto Commit", blocked.is_none(), cx);
        if let Some(reason) = blocked {
            return hint(button, reason);
        }
        let repo = repo.to_owned();
        let tip = format!(
            "{}. {}. It replaces what is in the message box. Nothing is committed until you \
             choose Commit.",
            coverage(status),
            self.writer()
        );
        hint(button, tip).on_click(cx.listener(move |this, _, window, cx| {
            this.auto_commit(repo.clone(), agent, window, cx);
        }))
    }

    /// Siapa yang menulis pesannya, dan apa yang dikirim ke sana.
    fn writer(&self) -> String {
        match self.settings.agent() {
            None => "The message is written without AI".into(),
            Some(agent) => format!(
                "The diff is sent to {}, which writes the message",
                agent.name()
            ),
        }
    }

    /// Yang akan terjadi, terlihat sebelum tombolnya ditekan.
    pub(super) fn render_auto_commit_note(
        &self,
        status: &RepoStatus,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let text = match Scope::of(status) {
            Ok(_) => format!("{}  ·  {}", coverage(status), self.writer()),
            Err(reason) => format!("Auto Commit is off. {reason}"),
        };
        h_flex()
            .pt_1()
            .gap_2()
            .children(
                (!status.staged.is_empty() || !status.unstaged.is_empty()).then(|| {
                    link("changelists", "Changelists…", cx).on_click(cx.listener(
                        |app, _, window, cx| {
                            app.open_lists(window, cx);
                        },
                    ))
                }),
            )
            .children((Scope::of(status) == Ok(Scope::Staged)).then(|| {
                link("group-staged", "Group staged…", cx)
                    .on_click(cx.listener(|this, _, window, cx| this.group_staged(window, cx)))
            }))
            .children(Scope::of(status).ok().map(|_| {
                let label = if self.settings.agent().is_some() {
                    "Code review…"
                } else {
                    "Set up code review…"
                };
                link("code-review", label, cx)
                    .on_click(cx.listener(|this, _, window, cx| this.code_review(window, cx)))
            }))
            .text_size(theme::SMALL)
            .text_color(cx.theme().muted_foreground)
            .child(div().min_w_0().truncate().child(text))
            .child(
                link("change-agent", "Change", cx)
                    .on_click(cx.listener(|this, _, _, cx| this.open_settings(cx))),
            )
            .into_any_element()
    }
}
