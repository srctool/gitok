//! Antrean tindakan, dan aturan tentang mana yang boleh berjalan bersamaan.
//!
//! Sengaja tidak mengenal GPUI, supaya bisa diuji tanpa jendela.

pub(super) mod locks;

use crate::i18n::operations as operations_text;
use crate::i18n::progress as text;
use std::{
    collections::{HashMap, VecDeque},
    fmt,
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
    time::{Duration, Instant},
};

use gitok_core::{
    Agent, Branch, BranchEntry, Cancel, Change, GitError, Hunk, Merged, Ongoing, PullStrategy,
    Pulled, PushTarget, RemoteEntry, RepoNode, Restored, Revision, Scope, Stash, SyncPlan,
    SyncStep,
};

use super::auto_commit::compose;
use crate::platform::trash::SystemTrash;
use gitok_core::health::{CommandResult, Diagnosis, OperationContext};

#[derive(Clone)]
pub(super) enum Action {
    Clone(String),
    Init,
    Stage(Vec<Change>),
    Resolve(Arc<gitok_core::Conflict>, String),
    Unstage(Vec<Change>),
    /// Kembalikan ke versi yang di-stage atau di-commit.
    Discard(Vec<Change>),
    StageHunk(Change, Hunk),
    UnstageHunk(Change, Hunk),
    DiscardHunk(Change, Hunk),
    Commit {
        message: String,
        /// Operasi yang belum selesai saat pengguna menekan tombolnya.
        during: Option<Ongoing>,
    },
    Fixups(Arc<gitok_core::git_tools::absorb::Plan>),
    Grouped(Arc<gitok_core::CommitPlan>, Vec<gitok_core::CommitGroup>),
    Amend(Arc<Revision>, String),
    UndoCommit(Arc<Revision>),
    RebaseLayer(Arc<gitok_core::BranchStack>),
    Replay(
        Arc<gitok_core::Replay>,
        Vec<usize>,
        Vec<gitok_core::RebaseAction>,
    ),
    /// Auto Commit: susun pesan untuk kotak pesan di repo ini.
    Compose {
        scope: Scope,
        /// `None` berarti tanpa AI.
        agent: Option<Agent>,
        style: Arc<super::auto_commit::AutoStyle>,
        /// Isi kotaknya saat pengguna menekan tombolnya.
        replaces: String,
    },
    Fetch,
    /// Sync adalah pull yang dilanjutkan dengan push.
    Pull {
        branch: String,
        then_push: Option<gitok_core::PushConfig>,
        /// Cara menggabungkan commit remote; `None` berarti pengaturan git.
        strategy: Option<PullStrategy>,
    },
    Push(PushTarget),
    SmartSync(Arc<SyncPlan>, usize),
    WorkspaceBranch(
        Arc<gitok_core::BranchPlan>,
        Arc<OnceLock<Result<(), String>>>,
    ),
    Switch(BranchEntry),
    CheckoutCommit {
        from: Branch,
        oid: String,
    },
    CreateBranch(String),
    IssueBranch {
        name: String,
        base: Box<BranchEntry>,
        slug: String,
        number: u64,
    },
    RecoverBranch {
        oid: String,
        name: String,
    },
    /// Ganti nama branch lokal.
    RenameBranch {
        branch: BranchEntry,
        to: String,
    },
    /// Hapus branch lokal yang sudah tergabung.
    DeleteBranch(BranchEntry),
    Cleanup(Box<gitok_core::CleanupCandidate>),
    /// Gabungkan branch ke branch aktif.
    Merge {
        source: BranchEntry,
        /// Branch saat ini ketika diminta; dicek ulang sebelum menggabungkan.
        into: String,
        tips: [String; 2],
    },
    /// Ambil isi submodule untuk pertama kali.
    Initialize(RepoNode),
    /// Dikerjakan atas nama submodule-nya, yang berada di `path` dalam `parent`.
    UpdateSubmodule {
        parent: PathBuf,
        path: PathBuf,
    },
    PullWorktree(Arc<gitok_core::PullWorktree>),
    AddWorktree {
        path: PathBuf,
        branch: String,
    },
    RemoveWorktree(PathBuf),
    /// Pesannya boleh kosong.
    Stash(String),
    StashSelection(Change, Option<Hunk>),
    ApplyStash(Stash),
    PopStash(Stash),
    DropStash(Stash),
    /// Daftar dan alamat remote, yang disimpan di dalam `.git/config`.
    AddRemote {
        name: String,
        url: String,
    },
    SetRemoteUrl {
        remote: RemoteEntry,
        url: String,
    },
    RemoveRemote(RemoteEntry),
    Sparse(Arc<gitok_core::SparsePlan>),
    PushChoice(PushTarget, bool),
    Protection(String, bool),
    Lfs(Arc<gitok_core::lfs::Status>, gitok_core::lfs::Operation),
    ImportBundle(Arc<gitok_core::bundle::Bundle>, usize),
    ApplyPatch(Arc<gitok_core::patch::Review>),
    Ignore(Arc<gitok_core::IgnorePlan>),
    RestoreSnapshot(Arc<gitok_core::snapshots::Restore>),
    CreateTag(Arc<gitok_core::release::Release>),
    PublishTag(Arc<gitok_core::release::Release>, usize),
    RestoreLocal(Arc<gitok_core::local_history::Restore>),
}

/// Akhir dari tindakan yang tidak gagal.
pub(super) enum Outcome {
    Done,
    /// Beserta hash singkatnya, bila git bisa menyebutnya.
    Committed(Option<String>),
    Pulled(PushTarget),
    /// Pull atau merge berhenti di tengah; ini pesan commit untuk menyelesaikannya.
    PullConflicts(String),
    /// Hasil penggabungan branch yang diminta sendiri.
    Merge(Merged),
    StashConflicts,
    /// Pesan yang disusun Auto Commit.
    Composed(String),
    /// Agent tidak memberi pesan; isinya alasannya.
    NoMessage(String),
}

impl From<Pulled> for Outcome {
    fn from(pulled: Pulled) -> Self {
        match pulled {
            Pulled::Done(target) => Self::Pulled(target),
            Pulled::Conflicts { message } => Self::PullConflicts(message),
        }
    }
}

impl From<Merged> for Outcome {
    fn from(merged: Merged) -> Self {
        Self::Merge(merged)
    }
}

impl From<Restored> for Outcome {
    fn from(restored: Restored) -> Self {
        match restored {
            Restored::Done => Self::Done,
            Restored::Conflicts => Self::StashConflicts,
        }
    }
}

/// Golongan tindakan. Semua aturan hanya bergantung pada ini.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    /// Repo belum bisa dibuka sampai clone atau init selesai.
    Create,
    /// Stage, unstage, dan discard. Sebanyak apa pun boleh mengantre.
    Edit,
    /// Menyusun pesan untuk Auto Commit. Repo hanya dibaca.
    Compose,
    /// Menambah, mengubah, atau menghapus remote.
    Config,
    Commit,
    Rewrite,
    Replay,
    SmartSync,
    /// Memindahkan HEAD ke branch atau commit lain.
    Checkout,
    Initialize,
    Stash,
    DropStash,
    Pull,
    Fetch,
    Push,
    Worktree,
}

/// Tindakan di jalur yang sama dikerjakan satu per satu sesuai urutan klik,
/// karena git mengunci area stage selama menulis. Jalur dan repo yang berbeda
/// tidak saling menunggu, supaya push yang lambat tidak menahan stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Lane {
    /// Mengubah file atau area stage.
    Files,
    /// Menyusun pesan. Tidak menahan stage, walau agent-nya lama menjawab.
    Message,
    /// Hanya bertukar commit dengan remote.
    Remote,
    /// Membuat atau menghapus folder lain di luar repo ini.
    Worktrees,
}

pub(super) type LaneKey = (PathBuf, Lane);

impl Kind {
    fn lane(self) -> Lane {
        match self {
            Self::Fetch | Self::Push => Lane::Remote,
            Self::Worktree => Lane::Worktrees,
            Self::Compose => Lane::Message,
            Self::Create
            | Self::Config
            | Self::Edit
            | Self::Commit
            | Self::Replay
            | Self::Rewrite
            | Self::SmartSync
            | Self::Checkout
            | Self::Initialize
            | Self::Stash
            | Self::DropStash
            | Self::Pull => Lane::Files,
        }
    }

    fn uses_remote(self) -> bool {
        matches!(
            self,
            Self::Pull | Self::Fetch | Self::Push | Self::SmartSync
        )
    }

    /// HEAD menunjuk ke commit atau branch lain sesudahnya.
    fn moves_head(self) -> bool {
        matches!(
            self,
            Self::Commit
                | Self::Replay
                | Self::Rewrite
                | Self::SmartSync
                | Self::Checkout
                | Self::Initialize
                | Self::Pull
        )
    }

    /// `new` tidak boleh menyusul di repo yang sama selama `self` belum selesai.
    fn excludes(self, new: Self) -> bool {
        // Persetujuan berlaku hanya untuk HEAD, index, dan remote yang
        // ditinjau. Jangan mengantrekan operasi lain di sela-selanya.
        if matches!(
            self,
            Self::Replay | Self::Rewrite | Self::Create | Self::Config | Self::SmartSync
        ) {
            return true;
        }
        match new {
            Self::Replay | Self::Rewrite | Self::Create | Self::Config | Self::SmartSync => true,
            Self::Edit => false,
            // Yang dibaca harus sudah termasuk semua yang diminta sebelumnya.
            Self::Compose => matches!(self.lane(), Lane::Files | Lane::Message),
            // Pesan yang sedang disusun adalah untuk commit ini.
            Self::Commit if self == Self::Compose => true,
            Self::Commit | Self::Checkout | Self::Initialize => self.moves_head(),
            // Hasilnya akan tertinggal atau salah branch bila HEAD berpindah.
            Self::Pull | Self::Fetch | Self::Push => self.moves_head() || self.uses_remote(),
            Self::Stash | Self::DropStash => matches!(self, Self::Stash | Self::DropStash),
            Self::Worktree => self == Self::Worktree,
        }
    }

    /// Alasan yang lain harus menunggu.
    fn wait(self) -> &'static str {
        match self {
            Self::Create => operations_text::WAIT_CREATE,
            Self::Edit => operations_text::WAIT_EDIT,
            Self::Compose => operations_text::WAIT_COMPOSE,
            Self::SmartSync => operations_text::WAIT_SYNC,
            Self::Config => operations_text::WAIT_REMOTE,
            Self::Replay => operations_text::WAIT_HISTORY,
            Self::Rewrite => operations_text::WAIT_REWRITE,
            Self::Commit => operations_text::WAIT_COMMIT,
            Self::Checkout => operations_text::WAIT_CHECKOUT,
            Self::Initialize => operations_text::WAIT_SUBMODULE,
            Self::Stash | Self::DropStash => operations_text::WAIT_STASH,
            Self::Pull => operations_text::WAIT_PULL,
            Self::Fetch => operations_text::WAIT_FETCH,
            Self::Push => operations_text::WAIT_PUSH,
            Self::Worktree => operations_text::WAIT_WORKTREE,
        }
    }
}

const IS_CLOSING: &str = operations_text::QUITTING;
const IN_PUSH_ALL: &str = operations_text::WAIT_PUSH_ALL;
const IN_FETCH_ALL: &str = operations_text::WAIT_FETCH_ALL;
const OUTDATED: &str = operations_text::READING_WHAT_HAS_CHANGED;

impl Action {
    pub(super) fn kind(&self) -> Kind {
        match self {
            Self::Clone(_) | Self::Init => Kind::Create,
            Self::Resolve(..)
            | Self::RestoreLocal(_)
            | Self::RestoreSnapshot(_)
            | Self::ApplyPatch(_)
            | Self::Ignore(_)
            | Self::Stage(_)
            | Self::Unstage(_)
            | Self::Discard(_)
            | Self::StageHunk(..)
            | Self::UnstageHunk(..)
            | Self::DiscardHunk(..) => Kind::Edit,
            Self::Compose { .. } => Kind::Compose,
            Self::Fixups(_) | Self::Grouped(..) | Self::Commit { .. } => Kind::Commit,
            Self::RebaseLayer(_) | Self::Replay(..) => Kind::Replay,
            Self::Amend(..) | Self::UndoCommit(_) => Kind::Rewrite,
            Self::WorkspaceBranch(..)
            | Self::Switch(_)
            | Self::CheckoutCommit { .. }
            | Self::RecoverBranch { .. }
            | Self::CreateBranch(_)
            | Self::IssueBranch { .. }
            | Self::UpdateSubmodule { .. }
            | Self::RenameBranch { .. }
            | Self::Cleanup(_)
            | Self::DeleteBranch(_)
            | Self::Merge { .. } => Kind::Checkout,
            Self::Initialize(_) => Kind::Initialize,
            Self::StashSelection(..) | Self::Stash(_) | Self::ApplyStash(_) | Self::PopStash(_) => {
                Kind::Stash
            }
            Self::DropStash(_) => Kind::DropStash,
            Self::Pull { .. } => Kind::Pull,
            Self::Fetch => Kind::Fetch,
            Self::Push(_) | Self::PublishTag(..) => Kind::Push,
            Self::Lfs(..) => Kind::Config,
            Self::ImportBundle(..) => Kind::Config,
            Self::CreateTag(_) => Kind::Config,
            Self::SmartSync(..) => Kind::SmartSync,
            Self::PullWorktree(_) | Self::AddWorktree { .. } | Self::RemoveWorktree(_) => {
                Kind::Worktree
            }
            Self::Sparse(_)
            | Self::Protection(..)
            | Self::PushChoice(..)
            | Self::AddRemote { .. }
            | Self::SetRemoteUrl { .. }
            | Self::RemoveRemote(_) => Kind::Config,
        }
    }

    /// Bisa mengambil atau mengirim commit.
    pub(super) fn exchanges(&self) -> bool {
        self.kind().uses_remote()
            || matches!(
                self,
                Self::PullWorktree(_) | Self::UpdateSubmodule { .. } | Self::Clone(_)
            )
    }

    /// Amend dan Undo juga memerlukan status publikasi yang stabil selama
    /// pemeriksaan terakhir, walau tidak menghubungi remote.
    pub(super) fn blocks_auto_fetch(&self) -> bool {
        self.exchanges() || matches!(self.kind(), Kind::Replay | Kind::Rewrite | Kind::Config)
    }

    /// Menghentikan yang lain bisa meninggalkan file setengah jadi.
    fn can_cancel(&self) -> bool {
        let kind = self.kind();
        matches!(
            self,
            Self::PullWorktree(_) | Self::Clone(_) | Self::Grouped(..) | Self::Fixups(_)
        ) || kind.uses_remote()
            || kind == Kind::Compose
            || gitok_core::CAN_CANCEL_COMMIT && kind == Kind::Commit
    }

    fn run(&self, repo: &Path, cancel: &Cancel) -> Result<Outcome, GitError> {
        match self {
            Self::Clone(url) => gitok_core::clone_repository(url, repo, cancel),
            Self::Init => gitok_core::init_repository(repo),
            Self::Resolve(item, edited) => item.resolve(repo, edited),
            Self::Stage(changes) => gitok_core::stage(repo, changes),
            Self::Unstage(changes) => gitok_core::unstage(repo, changes),
            Self::Discard(changes) => gitok_core::discard(repo, changes, &SystemTrash),
            Self::StageHunk(change, hunk) => gitok_core::stage_hunk(repo, change, hunk),
            Self::UnstageHunk(change, hunk) => gitok_core::unstage_hunk(repo, change, hunk),
            Self::DiscardHunk(change, hunk) => gitok_core::discard_hunk(repo, change, hunk),
            Self::Amend(revision, message) => {
                return revision.amend(repo, message).map(Outcome::Committed);
            }
            Self::RebaseLayer(plan) => plan.rebase_next(repo),
            Self::Replay(plan, order, actions) => plan.run_actions(repo, order, actions),
            Self::UndoCommit(revision) => revision.undo(repo),
            Self::Fixups(plan) => {
                return Ok(Outcome::Committed(plan.commit(repo, cancel)?.pop()));
            }
            Self::Grouped(plan, groups) => {
                let hashes = plan.commit(repo, groups, cancel)?;
                return Ok(Outcome::Committed(Some(
                    hashes
                        .iter()
                        .map(|h| &h[..7])
                        .collect::<Vec<_>>()
                        .join(", "),
                )));
            }
            Self::Commit { message, during } => {
                let committed = gitok_core::commit_with_oid(repo, message, *during, cancel);
                return committed.map(Outcome::Committed);
            }
            Self::Compose {
                scope,
                agent,
                style,
                ..
            } => return compose(repo, *scope, *agent, style, cancel),
            Self::Fetch => gitok_core::fetch(repo, cancel),
            Self::Pull {
                branch,
                strategy,
                then_push,
            } => {
                let result = gitok_core::pull(repo, branch, *strategy, cancel)?;
                if let (Some(reviewed), Pulled::Done(target)) = (then_push, &result)
                    && *reviewed != target.push_config
                {
                    return Err(GitError::Failed(
                        operations_text::PUSH_AFTER_PULL_FAILED.into(),
                    ));
                }
                return Ok(Outcome::from(result));
            }
            Self::Push(target) => gitok_core::push(repo, target, cancel),
            Self::SmartSync(plan, index) => {
                if *index == 0 {
                    plan.verify(cancel)?;
                }
                gitok_core::run_submodule_sync(&plan.steps[*index], cancel).map(drop)
            }
            Self::WorkspaceBranch(plan, _) => {
                if plan.repo() != repo {
                    return Err(GitError::Failed(operations_text::REFRESH_FIRST.into()));
                }
                plan.run()
            }
            Self::Switch(branch) => gitok_core::switch(repo, branch),
            Self::CheckoutCommit { from, oid } => gitok_core::checkout_commit(repo, from, oid),
            Self::RecoverBranch { oid, name } => gitok_core::recover_branch(repo, oid, name),
            Self::CreateBranch(name) => gitok_core::create_branch(repo, name),
            Self::IssueBranch { name, base, .. } => {
                gitok_core::create_branch_from(repo, name, base)
            }
            Self::RenameBranch { branch, to } => gitok_core::rename_branch(repo, branch, to),
            Self::DeleteBranch(branch) => gitok_core::delete_branch(repo, branch),
            Self::Cleanup(row) => row.delete(repo),
            Self::Merge { source, into, tips } => {
                return gitok_core::merge_reviewed(repo, source, into, tips).map(Outcome::from);
            }
            Self::Initialize(submodule) => submodule.initialize(),
            Self::UpdateSubmodule { parent, path } => gitok_core::update_submodule(parent, path),
            Self::PullWorktree(plan) => plan.create(repo, cancel),
            Self::AddWorktree { path, branch } => gitok_core::add_worktree(repo, path, branch),
            Self::RemoveWorktree(path) => gitok_core::remove_worktree(repo, path),
            Self::Stash(message) => gitok_core::stash(repo, message),
            Self::StashSelection(change, hunk) => {
                gitok_core::stash_selection(repo, change, hunk.as_ref(), &SystemTrash)
            }
            Self::ApplyStash(stash) => {
                return gitok_core::apply_stash(repo, stash).map(Outcome::from);
            }
            Self::PopStash(stash) => return gitok_core::pop_stash(repo, stash).map(Outcome::from),
            Self::DropStash(stash) => gitok_core::drop_stash(repo, stash),
            Self::AddRemote { name, url } => gitok_core::add_remote(repo, name, url),
            Self::SetRemoteUrl { remote, url } => gitok_core::set_remote_url(repo, remote, url),
            Self::Sparse(plan) => plan.apply(repo),
            Self::RestoreLocal(plan) => plan.apply(repo),
            Self::RestoreSnapshot(plan) => plan.apply(repo),
            Self::CreateTag(plan) => plan.create(repo),
            Self::PublishTag(plan, i) => plan.publish(repo, *i, cancel),
            Self::Lfs(plan, op) => plan.apply(repo, op),
            Self::ImportBundle(plan, index) => plan.import(repo, *index),
            Self::ApplyPatch(plan) => plan.apply(repo),
            Self::Ignore(plan) => plan.apply(repo),
            Self::Protection(pattern, enabled) => {
                gitok_core::set_branch_protection(repo, pattern, *enabled)
            }
            Self::PushChoice(target, remember) => {
                gitok_core::set_push_choice(repo, target, *remember)
            }
            Self::RemoveRemote(remote) => gitok_core::remove_remote(repo, remote),
        }
        .map(|()| Outcome::Done)
    }

    /// Keterangan selama berjalan, misalnya "Committing".
    fn progress(&self) -> &'static str {
        match self {
            Self::Clone(_) => text::CLONING_REPOSITORY,
            Self::Init => text::INITIALIZING_REPOSITORY,
            Self::Resolve(..) => text::RESOLVING_CONFLICT,
            Self::Stage(_) | Self::StageHunk(..) => text::STAGING,
            Self::Unstage(_) | Self::UnstageHunk(..) => text::UNSTAGING,
            Self::Discard(_) | Self::DiscardHunk(..) => text::DISCARDING_CHANGES,
            Self::Compose { agent, .. } => match agent {
                None => text::WRITING_THE_MESSAGE,
                Some(Agent::Claude) => text::CLAUDE_IS_WRITING_THE_MESSAGE,
                Some(Agent::OpenCode) => text::OPENCODE_IS_WRITING_THE_MESSAGE,
                Some(Agent::Hermes) => text::HERMES_IS_WRITING_THE_MESSAGE,
            },
            Self::RebaseLayer(_) | Self::Replay(..) => text::UPDATING_HISTORY,
            Self::Grouped(..) => text::COMMITTING_GROUPS,
            Self::Fixups(_) => text::CREATING_FIXUPS,
            Self::Commit { .. } => text::COMMITTING,
            Self::Amend(..) => text::AMENDING_THE_LAST_COMMIT,
            Self::UndoCommit(_) => text::UNDOING_THE_LAST_COMMIT,
            Self::Fetch => text::FETCHING,
            Self::Pull { .. } => text::PULLING,
            Self::Push(_) => text::PUSHING,
            Self::SmartSync(plan, index) => match plan.steps[*index] {
                SyncStep::Pull { .. } => text::PULLING,
                SyncStep::CommitStaged { .. } => text::COMMITTING_STAGED_FILES,
                SyncStep::Push { .. } => text::PUSHING,
                SyncStep::CommitPointers { .. } => text::COMMITTING_SUBMODULE_POINTERS,
            },
            Self::WorkspaceBranch(plan, _) if plan.intent() == gitok_core::BranchIntent::Create => {
                text::CREATING_BRANCH
            }
            Self::WorkspaceBranch(..) | Self::Switch(_) => text::SWITCHING_BRANCH,
            Self::CheckoutCommit { .. } => text::CHECKING_OUT_COMMIT,
            Self::RecoverBranch { .. } => text::CREATING_RECOVERY_BRANCH,
            Self::CreateBranch(_) | Self::IssueBranch { .. } => text::CREATING_BRANCH,
            Self::RenameBranch { .. } => text::RENAMING_BRANCH,
            Self::DeleteBranch(_) | Self::Cleanup(_) => text::DELETING_BRANCH,
            Self::Merge { .. } => text::MERGING,
            Self::Initialize(_) => text::INITIALIZING,
            Self::UpdateSubmodule { .. } => text::UPDATING_SUBMODULE,
            Self::PullWorktree(_) | Self::AddWorktree { .. } => text::CREATING_WORKTREE,
            Self::RemoveWorktree(_) => text::REMOVING_WORKTREE,
            Self::Stash(_) | Self::StashSelection(..) => text::STASHING_CHANGES,
            Self::ApplyStash(_) | Self::PopStash(_) => text::BRINGING_CHANGES_BACK,
            Self::DropStash(_) => text::DELETING_STASH,
            Self::AddRemote { .. } => text::ADDING_REMOTE,
            Self::SetRemoteUrl { .. } => text::CHANGING_REMOTE,
            Self::Sparse(_) => crate::i18n::sparse::UPDATING,
            Self::RestoreLocal(_) => crate::i18n::local_history::PROGRESS,
            Self::RestoreSnapshot(_) => crate::i18n::snapshots::PROGRESS,
            Self::CreateTag(_) => crate::i18n::release::CREATING,
            Self::PublishTag(..) => crate::i18n::release::PUBLISHING,
            Self::Lfs(..) => crate::i18n::lfs::PROGRESS,
            Self::ImportBundle(..) => crate::i18n::bundle::PROGRESS,
            Self::ApplyPatch(_) => crate::i18n::patch::PROGRESS,
            Self::Ignore(_) => crate::i18n::ignore::PROGRESS,
            Self::Protection(..) => crate::i18n::protection::UPDATING,
            Self::PushChoice(..) => text::UPDATING_PUSH_DESTINATION,
            Self::RemoveRemote(_) => text::REMOVING_REMOTE,
        }
    }

    pub(super) fn label(&self) -> &'static str {
        crate::i18n::jobs::label(self.name())
    }

    /// Nama stabil untuk Activity, pemulihan sesi dan pencocokan notifikasi.
    pub(super) fn name(&self) -> &'static str {
        use crate::i18n::job_keys as key;
        match self {
            Self::Clone(_) => key::CLONE,
            Self::Init => key::INIT,
            Self::Resolve(..) => key::RESOLVE,
            Self::Stage(_) | Self::StageHunk(..) => key::STAGE,
            Self::Unstage(_) | Self::UnstageHunk(..) => key::UNSTAGE,
            Self::Discard(_) | Self::DiscardHunk(..) => key::DISCARD,
            Self::RebaseLayer(_) => gitok_core::Operation::Rebase.label(),
            Self::Replay(plan, ..) => plan.operation().label(),
            Self::Grouped(..) => key::GROUPED,
            Self::Fixups(_) => key::FIXUPS,
            Self::Commit { .. } => key::COMMIT,
            Self::Amend(..) => key::AMEND,
            Self::UndoCommit(_) => key::UNDO_COMMIT,
            Self::Compose { .. } => key::COMPOSE,
            Self::Fetch => key::FETCH,
            Self::Pull { .. } => key::PULL,
            Self::Push(_) => key::PUSH,
            Self::SmartSync(..) => key::SMART_SYNC,
            Self::WorkspaceBranch(plan, _) if plan.intent() == gitok_core::BranchIntent::Create => {
                key::CREATE_BRANCH
            }
            Self::WorkspaceBranch(..) | Self::Switch(_) => key::SWITCH,
            Self::CheckoutCommit { .. } => key::CHECKOUT_COMMIT,
            Self::RecoverBranch { .. } => key::RECOVER_BRANCH,
            Self::CreateBranch(_) | Self::IssueBranch { .. } => key::CREATE_BRANCH,
            Self::RenameBranch { .. } => key::RENAME_BRANCH,
            Self::DeleteBranch(_) | Self::Cleanup(_) => key::DELETE_BRANCH,
            Self::Merge { .. } => key::MERGE,
            Self::Initialize(_) => key::INITIALIZE,
            Self::UpdateSubmodule { .. } => key::UPDATE_SUBMODULE,
            Self::PullWorktree(_) | Self::AddWorktree { .. } => key::ADD_WORKTREE,
            Self::RemoveWorktree(_) => key::REMOVE_WORKTREE,
            Self::Stash(_) | Self::StashSelection(..) => key::STASH,
            Self::ApplyStash(_) => key::APPLY_STASH,
            Self::PopStash(_) => key::POP_STASH,
            Self::DropStash(_) => key::DROP_STASH,
            Self::AddRemote { .. } => key::ADD_REMOTE,
            Self::SetRemoteUrl { .. } => key::SET_REMOTE_URL,
            Self::Sparse(_) => key::SPARSE,
            Self::RestoreLocal(_) => key::RESTORE_LOCAL,
            Self::RestoreSnapshot(_) => key::RESTORE_SNAPSHOT,
            Self::CreateTag(_) => key::CREATE_TAG,
            Self::PublishTag(..) => key::PUBLISH_TAG,
            Self::Lfs(..) => key::LFS,
            Self::ImportBundle(..) => key::IMPORT_BUNDLE,
            Self::ApplyPatch(_) => key::APPLY_PATCH,
            Self::Ignore(_) => key::IGNORE,
            Self::Protection(..) => key::PROTECTION,
            Self::PushChoice(..) => key::PUSH_CHOICE,
            Self::RemoveRemote(_) => key::REMOVE_REMOTE,
        }
    }
}

/// Satu tindakan yang sudah diterima.
pub(super) struct Job {
    /// Akar proyek saat diminta. Jalur antrean tetap berdasarkan repo.
    pub(super) project: PathBuf,
    pub(super) repo: PathBuf,
    pub(super) action: Action,
    /// Saat pengguna memintanya, termasuk langkah-langkah sebelumnya.
    asked: Instant,
    /// Lanjutan dari pull yang diminta lewat Sync.
    is_sync: bool,
    /// Bagian dari Push All, Fetch All, atau Auto Commit all.
    pub(super) is_batch: bool,
    cancel: Cancel,
    started: OnceLock<Instant>,
    locks: OnceLock<Arc<locks::Locks>>,
    pub(super) deleted: OnceLock<gitok_core::Commit>,
    pub(super) review_path: OnceLock<PathBuf>,
    pub(super) rebased: OnceLock<[String; 4]>,
    pub(super) reviewed_identity: Option<Arc<String>>,
    reviewed_changes: Option<ReviewedChanges>,
    pub(super) session: Option<Arc<()>>,
    context: OnceLock<OperationContext>,
    diagnosis: OnceLock<Option<Arc<Diagnosis>>>,
    worktrees: Vec<(PathBuf, Option<Arc<gitok_core::WorktreeGuard>>)>,
}

/// Yang selesai sebelum ini tidak menampilkan keterangan proses, karena hanya
/// akan berkedip.
pub(super) const QUIET: Duration = Duration::from_millis(150);
/// Sebelum ini, lamanya belum perlu disebut.
const SLOW: Duration = Duration::from_secs(10);

struct ReviewedChanges {
    head: gitok_core::Head,
    oid: Option<String>,
    staged: Vec<Change>,
    previous: Option<Arc<OnceLock<Vec<Change>>>>,
    after: Option<Arc<OnceLock<Vec<Change>>>>,
}

impl Job {
    pub(super) fn capture_context(&self, status: &gitok_core::RepoStatus) {
        self.context.get_or_init(|| {
            let target = match &self.action {
                Action::Push(target) => Some(target.clone()),
                Action::SmartSync(plan, index) => plan.steps[*index].push_target(),
                _ => None,
            };
            OperationContext::capture(&self.repo, &status.branch, target.as_ref())
        });
    }

    pub(super) fn worktree(&self) -> Option<Arc<gitok_core::WorktreeGuard>> {
        self.worktrees
            .iter()
            .find(|(path, _)| path == &self.repo)?
            .1
            .clone()
    }

    pub(super) fn diagnosis(&self) -> Option<Arc<Diagnosis>> {
        self.diagnosis.get().cloned().flatten()
    }

    pub(super) fn stale_diagnosis(&self) -> bool {
        matches!(self.diagnosis.get(), Some(None))
    }

    // Changes dan All Changes harus meninjau index yang sama. Hanya
    // tindakan antrean yang berhasil boleh mengganti index yang disetujui.
    pub(super) fn review_changes(&mut self, status: &gitok_core::RepoStatus) {
        self.capture_context(status);
        let after = match self.action {
            Action::Commit { .. } | Action::CreateBranch(_) => None,
            Action::Stage(_)
            | Action::Unstage(_)
            | Action::StageHunk(..)
            | Action::UnstageHunk(..) => Some(Arc::new(OnceLock::new())),
            _ => return,
        };
        self.reviewed_changes = Some(ReviewedChanges {
            head: status.branch.head.clone(),
            oid: status.branch.oid.clone(),
            staged: status.staged.clone(),
            previous: None,
            after,
        });
    }

    pub(super) fn new(project: &Path, repo: PathBuf, action: Action) -> Self {
        let targets = match &action {
            Action::Clone(_) | Action::Init => vec![],
            Action::Initialize(node) => match &node.kind {
                gitok_core::RepoKind::Submodule { parent, .. } => vec![parent],
                gitok_core::RepoKind::Root => vec![&repo],
            },
            Action::UpdateSubmodule { parent, .. } if !repo.join(".git").exists() => vec![parent],
            Action::UpdateSubmodule { parent, .. } => vec![parent, &repo],
            _ => vec![&repo],
        };
        let worktrees = targets
            .into_iter()
            .map(|path| {
                (
                    path.clone(),
                    gitok_core::WorktreeGuard::capture(path).map(Arc::new),
                )
            })
            .collect();
        Self {
            project: project.to_owned(),
            repo,
            action,
            asked: Instant::now(),
            is_sync: false,
            is_batch: false,
            cancel: Cancel::default(),
            started: OnceLock::new(),
            locks: OnceLock::new(),
            deleted: OnceLock::new(),
            review_path: OnceLock::new(),
            rebased: OnceLock::new(),
            reviewed_identity: None,
            reviewed_changes: None,
            session: None,
            context: OnceLock::new(),
            diagnosis: OnceLock::new(),
            worktrees,
        }
    }

    /// Bagian pertama dari Push All, Fetch All, atau Auto Commit all.
    pub(super) fn batch(project: &Path, repo: PathBuf, action: Action) -> Self {
        Self {
            is_batch: true,
            ..Self::new(project, repo, action)
        }
    }

    /// Langkah berikutnya dari permintaan yang sama. Keterangan prosesnya
    /// berganti tanpa hilang dulu.
    fn followed_by(&self, repo: PathBuf, action: Action) -> Self {
        let mut next = Self::new(&self.project, repo, action);
        if self.repo == next.repo {
            next.worktrees.clone_from(&self.worktrees);
        }
        Self {
            session: self.session.clone(),
            asked: self.asked,
            locks: if matches!(
                self.action,
                Action::SmartSync(..)
                    | Action::Pull {
                        then_push: Some(_),
                        ..
                    }
            ) {
                self.locks.clone()
            } else {
                OnceLock::new()
            },
            is_batch: self.is_batch,
            ..next
        }
    }

    /// Sisa waktu sebelum keterangan prosesnya boleh muncul.
    pub(super) fn quiet_left(&self) -> Duration {
        QUIET.saturating_sub(self.asked.elapsed())
    }

    /// Kabar setelah berhasil, bila hasilnya tidak langsung terlihat di halaman.
    pub(super) fn success(&self, outcome: &Outcome) -> Option<String> {
        use crate::i18n::success;
        let text = match (&self.action, outcome) {
            (Action::Fixups(plan), Outcome::Committed(_)) => {
                crate::i18n::git_tools::created_fixups(plan.suggestions().len())
            }
            (_, Outcome::Committed(hash)) => {
                let hash = hash.as_deref().map(|hash| {
                    if matches!(self.action, Action::Commit { .. }) {
                        hash.get(..7).unwrap_or(hash)
                    } else {
                        hash
                    }
                });
                success::committed(matches!(self.action, Action::Amend(..)), hash)
            }
            (Action::RebaseLayer(_), Outcome::Done) => crate::i18n::stack::DONE.into(),
            (Action::Replay(..), Outcome::Done) if self.rebased.get().is_some() => {
                crate::i18n::range_diff::READY.into()
            }
            (Action::Replay(plan, ..), Outcome::Done) => {
                success::replay_finished(crate::i18n::replay::label(plan.operation()))
            }
            (Action::UndoCommit(revision), Outcome::Done) => success::undo(&revision.oid()[..7]),
            (Action::RecoverBranch { name, .. }, Outcome::Done) => success::recovered(name),
            (
                Action::CreateBranch(branch) | Action::IssueBranch { name: branch, .. },
                Outcome::Done,
            ) => success::created_branch(branch),
            (Action::WorkspaceBranch(plan, _), Outcome::Done) => match plan.intent() {
                gitok_core::BranchIntent::Create => success::created_branch(plan.destination()),
                gitok_core::BranchIntent::Switch => success::switched(plan.destination()),
            },
            (Action::Switch(branch), Outcome::Done) => success::switched(branch.local_name()),
            (Action::CheckoutCommit { oid, .. }, Outcome::Done) => success::detached(&oid[..7]),
            (Action::RenameBranch { branch, to }, Outcome::Done) => {
                success::renamed(&branch.name, to)
            }
            (Action::Cleanup(row), Outcome::Done) => success::deleted_branch(&row.branch.name),
            (Action::DeleteBranch(branch), Outcome::Done) => success::deleted_branch(&branch.name),
            (Action::Merge { source, into, .. }, Outcome::Merge(Merged::Committed)) => {
                success::merged(&source.name, into)
            }
            (Action::Merge { source, into, .. }, Outcome::Merge(Merged::FastForward)) => {
                success::fast_forward(&source.name, into)
            }
            (Action::Merge { source, .. }, Outcome::Merge(Merged::Unchanged)) => {
                success::already_merged(&source.name)
            }
            (Action::Stash(_) | Action::StashSelection(..), Outcome::Done) => {
                success::STASHED_CHANGES.into()
            }
            (Action::ApplyStash(_) | Action::PopStash(_), Outcome::Done) => {
                success::APPLIED_STASH.into()
            }
            (Action::DropStash(_), Outcome::Done) => success::DELETED_STASH.into(),
            (Action::Initialize(_), Outcome::Done) => success::INITIALIZED_SUBMODULE.into(),
            (Action::PullWorktree(plan), Outcome::Done) => success::created_worktree(plan.branch()),
            (Action::AddWorktree { branch, .. }, Outcome::Done) => {
                success::created_worktree(branch)
            }
            (Action::RemoveWorktree(_), Outcome::Done) => success::REMOVED_WORKTREE.into(),
            (Action::AddRemote { name, .. }, Outcome::Done) => success::added_remote(name),
            (Action::SetRemoteUrl { remote, .. }, Outcome::Done) => {
                success::changed_remote(&remote.name)
            }
            (Action::Sparse(_), Outcome::Done) => crate::i18n::sparse::DONE.into(),
            (Action::RestoreLocal(_), Outcome::Done) => crate::i18n::local_history::DONE.into(),
            (Action::RestoreSnapshot(_), Outcome::Done) => crate::i18n::snapshots::DONE.into(),
            (Action::CreateTag(plan), Outcome::Done) => crate::i18n::release::created(plan.name()),
            (Action::PublishTag(plan, _), Outcome::Done) => {
                crate::i18n::release::published(plan.name())
            }
            (Action::Lfs(_, op), Outcome::Done) => crate::i18n::lfs::done(op).into(),
            (Action::ImportBundle(bundle, index), Outcome::Done) => {
                crate::i18n::bundle::done(bundle, *index)
            }
            (Action::ApplyPatch(_), Outcome::Done) => crate::i18n::patch::DONE.into(),
            (Action::Ignore(_), Outcome::Done) => crate::i18n::ignore::DONE.into(),
            (Action::Protection(..), Outcome::Done) => crate::i18n::protection::UPDATED.into(),
            (Action::PushChoice(_, true), Outcome::Done) => success::SAVED_PUSH_DESTINATION.into(),
            (Action::PushChoice(_, false), Outcome::Done) => {
                success::RESTORED_GIT_PUSH_DEFAULTS.into()
            }
            (Action::RemoveRemote(remote), Outcome::Done) => success::removed_remote(&remote.name),
            (Action::Fetch, _) => success::FETCHED_FROM_THE_REMOTE.into(),
            (
                Action::Pull {
                    branch, then_push, ..
                },
                Outcome::Pulled(_),
            ) if then_push.is_none() => success::pulled(branch),
            (Action::Push(target), _) if self.is_sync => success::synced(&target.branch),
            (Action::Push(target), _) => success::pushed(&target.branch),
            _ => return None,
        };
        Some(text)
    }

    pub(super) fn run(&self) -> Result<Outcome, GitError> {
        let mut started = false;
        let result = self.run_checked(&mut started);
        if let Err(error) = &result
            && let Some(context) = self.context.get()
        {
            let phase = if started {
                CommandResult::Failed(error)
            } else {
                CommandResult::Blocked(error)
            };
            let completed = match &self.action {
                Action::SmartSync(_, index) => *index,
                _ => usize::from(self.is_sync),
            };
            let report = context.diagnose(phase, completed);
            // Git yang hilang tidak bisa membaca konfigurasi. Pertahankan
            // tujuan awal untuk Check remote setelah program dipulihkan.
            let valid = (matches!(error, GitError::NotInstalled | GitError::Unavailable(_))
                || context.is_current())
                && !report
                    .issues
                    .contains(&gitok_core::health::Issue::WorktreeChanged);
            let _ = self.diagnosis.set(valid.then(|| Arc::new(report)));
        }
        result
    }

    fn run_checked(&self, started: &mut bool) -> Result<Outcome, GitError> {
        if self.locks.get().is_none() {
            let locks = locks::reserve(self)?;
            let _ = self.locks.set(Arc::new(locks));
        }
        for (path, guard) in &self.worktrees {
            if let Some(guard) = guard
                && guard.try_matches(path)?
            {
                continue;
            }
            return Err(GitError::Failed(operations_text::changed_since_review(
                path,
            )));
        }
        if matches!(self.action, Action::Commit { .. }) && self.reviewed_changes.is_none() {
            return Err(GitError::Failed(operations_text::changed_since_review(
                &self.repo,
            )));
        }
        if let Some(review) = &self.reviewed_changes {
            let now = gitok_core::RepoStatus::read_at_root(&self.repo)?;
            if let Some(reason) = super::rules::blocked(&now, self.action.kind()) {
                return Err(GitError::Failed(reason.into()));
            }
            let expected = match &review.previous {
                Some(receipt) => receipt.get(),
                None => Some(&review.staged),
            };
            let same_files = match &self.action {
                Action::Stage(files) => files
                    .iter()
                    .all(|file| now.unstaged.contains(file) || now.conflicts.contains(file)),
                Action::Unstage(files) => files.iter().all(|file| now.staged.contains(file)),
                _ => true,
            };
            if now.branch.head != review.head
                || now.branch.oid != review.oid
                || expected != Some(&now.staged)
                || !same_files
            {
                if matches!(self.action, Action::Commit { .. })
                    && let Some(file) = now
                        .staged
                        .iter()
                        .find(|file| expected.is_none_or(|old| !old.contains(file)))
                        .or_else(|| now.staged.first())
                        .or_else(|| now.unstaged.first())
                {
                    let _ = self.review_path.set(file.path.clone());
                }
                return Err(GitError::Failed(operations_text::changed_since_review(
                    &self.repo,
                )));
            }
        }
        if let Some(reviewed) = &self.reviewed_identity
            && gitok_core::effective_identity(&self.repo).as_ref() != Some(reviewed.as_ref())
        {
            return Err(GitError::Failed(operations_text::IDENTITY_CHANGED.into()));
        }
        let deleted = match &self.action {
            Action::DeleteBranch(branch) => Some(branch),
            Action::Cleanup(row) => Some(&row.branch),
            _ => None,
        };
        if let Some(branch) = deleted {
            let tip = gitok_core::branch_tip(&self.repo, &branch.name)?;
            let _ = self.deleted.set(tip);
        }
        *started = true;
        let outcome = self.action.run(&self.repo, &self.cancel)?;
        if let Action::Replay(plan, ..) = &self.action
            && let Some(bounds) = plan.completed_range(&self.repo)
        {
            let _ = self.rebased.set(bounds);
        }
        if let Some(review) = &self.reviewed_changes
            && let Some(receipt) = &review.after
        {
            let now = gitok_core::RepoStatus::read_at_root(&self.repo)?;
            if now.branch.head != review.head || now.branch.oid != review.oid {
                return Err(GitError::Failed(operations_text::changed_since_review(
                    &self.repo,
                )));
            }
            let _ = receipt.set(now.staged);
        }
        Ok(outcome)
    }

    /// Selama sinkronisasi, repo pada langkah selanjutnya juga sudah dipesan.
    pub(super) fn covers(&self, repo: &Path) -> bool {
        match &self.action {
            Action::SmartSync(plan, _) => plan.repos().iter().any(|path| path == repo),
            _ => self.repo == repo,
        }
    }

    pub(super) fn can_cancel(&self) -> bool {
        self.action.can_cancel() && self.cancel.is_open()
    }

    pub(super) fn elapsed(&self) -> Duration {
        self.started.get().map(Instant::elapsed).unwrap_or_default()
    }

    /// Misalnya "Pushing... 1:05".
    pub(super) fn progress(&self) -> String {
        let elapsed = self.elapsed();
        self.progress_text((elapsed >= SLOW).then_some(elapsed.as_secs()))
    }

    /// Hindari pengumuman ulang setiap detik. Sidebar sudah membacakan
    /// repo dan giliran untuk operasi massal.
    pub(super) fn progress_announcement(&self) -> Option<String> {
        (!self.is_batch).then(|| self.progress_text(None))
    }

    fn progress_text(&self, seconds: Option<u64>) -> String {
        if self.cancel.is_requested() {
            text::CANCELLING.into()
        } else {
            crate::i18n::progress(self.action.progress(), seconds)
        }
    }
}

/// Bagaimana sebuah tindakan berakhir, sejauh yang penting bagi antrean.
pub(super) enum Ending {
    Done,
    /// Yang sekarang bisa dikirim, bila pull ini bagian dari Sync.
    Pulled(PushTarget),
    /// Gagal, dibatalkan, atau berhenti karena bentrok.
    Stopped,
}

impl From<&Result<Outcome, GitError>> for Ending {
    fn from(result: &Result<Outcome, GitError>) -> Self {
        match result {
            Ok(Outcome::Done | Outcome::Committed(_) | Outcome::Composed(_)) => Self::Done,
            Ok(Outcome::Merge(Merged::Conflicts { .. })) => Self::Stopped,
            Ok(Outcome::Merge(_)) => Self::Done,
            Ok(Outcome::Pulled(target)) => Self::Pulled(target.clone()),
            Ok(Outcome::PullConflicts(_) | Outcome::StashConflicts | Outcome::NoMessage(_))
            | Err(_) => Self::Stopped,
        }
    }
}

/// Urutan sebuah repo di dalam Push All, mulai dari 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Turn {
    pub(super) number: usize,
    pub(super) total: usize,
}

impl Turn {
    pub(super) fn is_last(self) -> bool {
        self.number == self.total
    }
}

impl fmt::Display for Turn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&crate::i18n::operations::turn(self.number, self.total))
    }
}

/// Yang berubah setelah sebuah tindakan selesai.
#[derive(Default)]
pub(super) struct Finished {
    /// Isi repo bisa sudah berubah, dan tidak ada lagi yang mengantre di
    /// jalurnya.
    pub(super) is_stale: bool,
    /// Langkah berikutnya, yang sudah termasuk dalam permintaan pengguna.
    pub(super) then: Option<Job>,
    /// Tidak jadi dikerjakan, karena mengandalkan yang baru saja gagal.
    pub(super) dropped: Vec<&'static str>,
    /// Urutannya, bila ini bagian dari Push All, Fetch All, atau Auto Commit all.
    pub(super) turn: Option<Turn>,
    /// Sisa Push All yang tidak jadi dikirim.
    pub(super) not_pushed: Vec<PathBuf>,
    /// Sisa Fetch All yang tidak jadi diambil.
    pub(super) not_fetched: Vec<PathBuf>,
    /// Sisa Auto Commit all yang tidak jadi diisi pesannya.
    pub(super) not_composed: Vec<PathBuf>,
}

/// Semua tindakan yang belum selesai.
#[derive(Default)]
pub(super) struct Operations {
    /// Yang terdepan sedang dikerjakan. Jalur yang kosong tidak disimpan.
    lanes: HashMap<LaneKey, VecDeque<Arc<Job>>>,
    /// Sisa Push All; yang terdepan sedang dikirim.
    push_all: VecDeque<(PathBuf, PushTarget)>,
    /// Jumlahnya saat Push All dimulai.
    push_all_total: usize,
    /// Jangan lanjutkan Push All setelah yang sedang dikirim ini.
    stops_push_all: bool,
    /// Sisa Fetch All; yang terdepan sedang diambil.
    fetch_all: VecDeque<PathBuf>,
    /// Jumlahnya saat Fetch All dimulai.
    fetch_all_total: usize,
    /// Jangan lanjutkan Fetch All setelah yang sedang diambil ini.
    stops_fetch_all: bool,
    /// Sisa Auto Commit all beserta tindakannya; yang terdepan sedang disusun.
    compose_all: VecDeque<(PathBuf, Action)>,
    /// Jumlahnya saat Auto Commit all dimulai.
    compose_all_total: usize,
    /// Jangan lanjutkan Auto Commit all setelah yang sedang disusun ini.
    stops_compose_all: bool,
    /// Repo yang commit-nya baru berubah, sedangkan isinya belum dibaca ulang.
    /// Yang terlihat pengguna masih keadaan sebelumnya.
    /// Beserta kapan tindakan terakhirnya selesai.
    outdated: HashMap<PathBuf, Instant>,
    is_closing: bool,
}

impl Operations {
    /// Alasan tindakan baru belum bisa diterima. Dipakai oleh tombol maupun
    /// saat menerima tindakannya, supaya keduanya tidak pernah berbeda.
    pub(super) fn refusal(&self, repo: &Path, new: Kind) -> Option<&'static str> {
        if self.is_closing {
            return Some(IS_CLOSING);
        }
        if new.uses_remote()
            || matches!(
                new,
                Kind::Replay | Kind::Rewrite | Kind::Create | Kind::Config
            )
        {
            if self.push_all.iter().any(|(waiting, _)| waiting == repo) {
                return Some(IN_PUSH_ALL);
            }
            if self.fetch_all.iter().any(|waiting| waiting == repo) {
                return Some(IN_FETCH_ALL);
            }
        }
        if new == Kind::SmartSync && self.compose_all.iter().any(|(waiting, _)| waiting == repo) {
            return Some(Kind::Compose.wait());
        }
        if new == Kind::Initialize && self.kinds(None).any(|kind| kind == Kind::Initialize) {
            // Semuanya menulis ke konfigurasi induk yang sama.
            return Some(Kind::Initialize.wait());
        }
        self.kinds(Some(repo))
            .find(|active| active.excludes(new))
            .map(Kind::wait)
            .or_else(|| self.is_outdated(repo, new).then_some(OUTDATED))
    }

    /// `new` akan memakai keadaan `repo` yang sudah tidak berlaku.
    pub(super) fn is_outdated(&self, repo: &Path, new: Kind) -> bool {
        let uses_it = new.moves_head() || matches!(new, Kind::Push | Kind::Compose | Kind::Config);
        uses_it && self.outdated.contains_key(repo)
    }

    /// Repo dalam proyek ini sudah dibaca ulang sejak `started`. `true` bila ada
    /// tindakan yang karenanya bisa dipakai lagi.
    pub(super) fn has_been_read(
        &mut self,
        started: Instant,
        contains: impl Fn(&Path) -> bool,
    ) -> bool {
        let count = self.outdated.len();
        self.outdated
            .retain(|repo, finished| *finished > started || !contains(repo));
        self.outdated.len() < count
    }

    /// Git sedang mengubah file atau area stage, atas permintaan Gitok.
    pub(super) fn is_changing_files(&self, contains: impl Fn(&Path) -> bool) -> bool {
        self.lanes
            .keys()
            .any(|(repo, lane)| *lane == Lane::Files && contains(repo))
    }

    fn kinds(&self, repo: Option<&Path>) -> impl Iterator<Item = Kind> {
        self.lanes
            .values()
            .flatten()
            .filter(move |job| repo.is_none_or(|repo| job.covers(repo)))
            .map(|job| job.action.kind())
    }

    /// Ada tindakan di `repo` yang perlu didahulukan oleh Auto Fetch.
    pub(super) fn blocks_auto_fetch(&self, repo: &Path) -> bool {
        self.lanes
            .values()
            .flatten()
            .any(|job| job.covers(repo) && job.action.blocks_auto_fetch())
    }

    pub(super) fn is_doing(&self, repo: &Path, kind: Kind) -> bool {
        self.kinds(Some(repo)).any(|active| active == kind)
    }

    /// Pesan yang ditulis pengguna di repo ini sedang di-commit.
    pub(super) fn is_using_draft(&self, repo: &Path) -> bool {
        let queue = self.lanes.get(&(repo.to_owned(), Lane::Files));
        let mut jobs = queue.into_iter().flatten();
        jobs.any(|job| {
            matches!(
                job.action,
                Action::Commit { .. } | Action::Grouped(..) | Action::Fixups(_)
            )
        })
    }

    /// Masukkan ke antrean tanpa memeriksa aturannya; itu tugas pemanggil.
    /// Mengembalikan jalurnya bila belum ada yang mengerjakannya.
    pub(super) fn enqueue(&mut self, mut job: Job) -> Option<LaneKey> {
        let lane = (job.repo.clone(), job.action.kind().lane());
        let queue = self.lanes.entry(lane.clone()).or_default();
        if let Some(review) = &mut job.reviewed_changes {
            review.previous = queue
                .iter()
                .rev()
                .filter_map(|prior| prior.reviewed_changes.as_ref())
                .find_map(|prior| prior.after.clone());
        }
        queue.push_back(Arc::new(job));
        (queue.len() == 1).then_some(lane)
    }

    /// Yang harus dikerjakan sekarang di jalur ini.
    pub(super) fn next(&self, lane: &LaneKey) -> Option<Arc<Job>> {
        let job = self.lanes.get(lane)?.front()?;
        job.started.get_or_init(Instant::now);
        Some(job.clone())
    }

    /// Catat akhir dari yang terdepan di jalur ini.
    pub(super) fn finish(&mut self, lane: &LaneKey, ending: Ending) -> Finished {
        let mut finished = Finished::default();
        let Some(queue) = self.lanes.get_mut(lane) else {
            return finished;
        };
        let Some(job) = queue.pop_front() else {
            return finished;
        };
        let has_stopped = matches!(ending, Ending::Stopped);
        if has_stopped {
            // Langkah berikutnya mengandalkan yang gagal ini: commit tanpa
            // file yang gagal di-stage lebih buruk daripada tidak commit.
            finished.dropped = queue
                .drain(..)
                .map(|job| {
                    if let Action::WorkspaceBranch(_, receipt) = &job.action {
                        let _ = receipt.set(Err(operations_text::CANCELLED_WHILE_WAITING.into()));
                    }
                    job.action.name()
                })
                .collect();
        }
        let kind = job.action.kind();
        if queue.is_empty() {
            self.lanes.remove(lane);
            // Menyusun pesan tidak mengubah apa pun. Bila gagal, bisa jadi
            // karena yang terlihat sudah tidak berlaku.
            finished.is_stale = kind != Kind::Compose || has_stopped;
        }
        if !has_stopped && (kind.moves_head() || matches!(kind, Kind::Push | Kind::Config)) {
            self.outdated.insert(job.repo.clone(), Instant::now());
        }
        match (&job.action, ending) {
            (Action::SmartSync(plan, index), _) => {
                let next = index + 1;
                if !has_stopped
                    && !job.cancel.is_requested()
                    && let Some(step) = plan.steps.get(next)
                {
                    finished.then = Some(job.followed_by(
                        step.repo().to_owned(),
                        Action::SmartSync(plan.clone(), next),
                    ));
                } else {
                    // Hook yang gagal bisa saja sudah mengubah repo.
                    let now = Instant::now();
                    for path in plan.repos() {
                        self.outdated.insert(path.clone(), now);
                    }
                }
            }
            (
                Action::Pull {
                    then_push: Some(_), ..
                },
                Ending::Pulled(target),
            ) => {
                finished.then = Some(Job {
                    is_sync: true,
                    ..job.followed_by(job.repo.clone(), Action::Push(target))
                });
            }
            (Action::Push(target), _)
                if self
                    .push_all
                    .front()
                    .is_some_and(|front| front == &(job.repo.clone(), target.clone())) =>
            {
                finished.turn = self.pushing_all().map(|(_, turn)| turn);
                self.push_all.pop_front();
                if has_stopped || self.stops_push_all {
                    // Sisanya bisa bergantung pada yang gagal ini.
                    let rest = self.push_all.drain(..).map(|(repo, _)| repo);
                    finished.not_pushed = rest.collect();
                }
                let next = self.next_push();
                finished.then = next.map(|(repo, action)| job.followed_by(repo, action));
            }
            (Action::Fetch, _) if self.fetch_all.front() == Some(&job.repo) => {
                finished.turn = self.fetching_all().map(|(_, turn)| turn);
                self.fetch_all.pop_front();
                if has_stopped || self.stops_fetch_all {
                    let rest = self.fetch_all.drain(..);
                    finished.not_fetched = rest.collect();
                }
                let next = self.next_fetch();
                finished.then = next.map(|(repo, action)| job.followed_by(repo, action));
            }
            (Action::Compose { .. }, _)
                if job.is_batch
                    && self
                        .compose_all
                        .front()
                        .is_some_and(|front| front.0 == job.repo) =>
            {
                // Gagal di satu repo tidak menghentikan repo lain: pekerjaannya
                // saling bebas.
                finished.turn = self.composing_all().map(|(_, turn)| turn);
                self.compose_all.pop_front();
                if self.stops_compose_all {
                    let rest = self.compose_all.drain(..);
                    finished.not_composed = rest.map(|(repo, _)| repo).collect();
                }
                let next = self.next_compose();
                finished.then = next.map(|(repo, action)| job.followed_by(repo, action));
            }
            _ => {}
        }
        if self.push_all.is_empty() {
            self.stops_push_all = false;
        }
        if self.fetch_all.is_empty() {
            self.stops_fetch_all = false;
        }
        if self.compose_all.is_empty() {
            self.stops_compose_all = false;
        }
        finished
    }

    fn next_push(&self) -> Option<(PathBuf, Action)> {
        let (repo, target) = self.push_all.front()?.clone();
        Some((repo, Action::Push(target)))
    }

    /// Kirim semuanya sesuai urutannya. Mengembalikan yang pertama.
    pub(super) fn push_all(
        &mut self,
        targets: Vec<(PathBuf, PushTarget)>,
    ) -> Option<(PathBuf, Action)> {
        if !self.push_all.is_empty() {
            return None;
        }
        self.push_all_total = targets.len();
        self.push_all = targets.into();
        self.next_push()
    }

    /// Repo yang sedang dikirim oleh Push All, dan urutannya.
    pub(super) fn pushing_all(&self) -> Option<(&Path, Turn)> {
        let (repo, _) = self.push_all.front()?;
        let total = self.push_all_total;
        let number = total + 1 - self.push_all.len();
        Some((repo, Turn { number, total }))
    }

    /// Yang menunggu giliran di belakangnya.
    pub(super) fn waiting_to_push(&self) -> impl Iterator<Item = &Path> {
        self.push_all.iter().skip(1).map(|(repo, _)| repo.as_path())
    }

    /// Push All sudah diminta berhenti, tetapi yang berjalan belum selesai.
    pub(super) fn is_stopping(&self) -> bool {
        self.stops_push_all
    }

    /// Hentikan Push All, termasuk yang sedang dikirim bila masih bisa.
    pub(super) fn stop_push_all(&mut self) {
        if let Some((repo, _)) = self.push_all.front() {
            let lane = (repo.clone(), Lane::Remote);
            self.stops_push_all = true;
            if let Some(job) = self.lanes.get(&lane).and_then(|queue| queue.front()) {
                job.cancel.request();
            }
        }
    }

    /// Ambil semuanya sesuai urutannya. Mengembalikan yang pertama.
    pub(super) fn start_fetch_all(&mut self, repos: Vec<PathBuf>) -> Option<(PathBuf, Action)> {
        if !self.fetch_all.is_empty() {
            return None;
        }
        self.fetch_all_total = repos.len();
        self.fetch_all = repos.into();
        self.next_fetch()
    }

    fn next_fetch(&self) -> Option<(PathBuf, Action)> {
        let repo = self.fetch_all.front()?.clone();
        Some((repo, Action::Fetch))
    }

    /// Repo yang sedang diambil oleh Fetch All, dan urutannya.
    pub(super) fn fetching_all(&self) -> Option<(&Path, Turn)> {
        let repo = self.fetch_all.front()?;
        let total = self.fetch_all_total;
        let number = total + 1 - self.fetch_all.len();
        Some((repo, Turn { number, total }))
    }

    /// Yang menunggu giliran di belakangnya.
    pub(super) fn waiting_to_fetch(&self) -> impl Iterator<Item = &Path> {
        self.fetch_all.iter().skip(1).map(PathBuf::as_path)
    }

    /// Fetch All sudah diminta berhenti, tetapi yang berjalan belum selesai.
    pub(super) fn is_stopping_fetch(&self) -> bool {
        self.stops_fetch_all
    }

    /// Hentikan Fetch All, termasuk yang sedang diambil bila masih bisa.
    pub(super) fn stop_fetch_all(&mut self) {
        if let Some(repo) = self.fetch_all.front() {
            let lane = (repo.clone(), Lane::Remote);
            self.stops_fetch_all = true;
            if let Some(job) = self.lanes.get(&lane).and_then(|queue| queue.front()) {
                job.cancel.request();
            }
        }
    }

    /// Susun pesannya satu per satu. Mengembalikan yang pertama.
    pub(super) fn start_compose_all(
        &mut self,
        requests: Vec<(PathBuf, Action)>,
    ) -> Option<(PathBuf, Action)> {
        if !self.compose_all.is_empty() {
            return None;
        }
        self.compose_all_total = requests.len();
        self.compose_all = requests.into();
        self.next_compose()
    }

    fn next_compose(&self) -> Option<(PathBuf, Action)> {
        self.compose_all.front().cloned()
    }

    /// Repo yang pesannya sedang disusun oleh Auto Commit all, dan urutannya.
    pub(super) fn composing_all(&self) -> Option<(&Path, Turn)> {
        let (repo, _) = self.compose_all.front()?;
        let total = self.compose_all_total;
        let number = total + 1 - self.compose_all.len();
        Some((repo, Turn { number, total }))
    }

    /// Yang menunggu giliran di belakangnya.
    pub(super) fn waiting_to_compose(&self) -> impl Iterator<Item = &Path> {
        self.compose_all
            .iter()
            .skip(1)
            .map(|(repo, _)| repo.as_path())
    }

    /// Auto Commit all sudah diminta berhenti, tetapi yang berjalan belum selesai.
    pub(super) fn is_stopping_compose(&self) -> bool {
        self.stops_compose_all
    }

    /// Hentikan Auto Commit all, termasuk yang sedang disusun bila masih bisa.
    pub(super) fn stop_compose_all(&mut self) {
        if let Some((repo, _)) = self.compose_all.front() {
            let lane = (repo.clone(), Lane::Message);
            self.stops_compose_all = true;
            if let Some(job) = self.lanes.get(&lane).and_then(|queue| queue.front()) {
                job.cancel.request();
            }
        }
    }

    /// Yang sedang berjalan di repo ini, dan jumlah yang menunggunya.
    fn current(&self, repo: &Path) -> Option<(&Job, usize)> {
        let lanes = [Lane::Files, Lane::Message, Lane::Remote, Lane::Worktrees];
        let jobs = lanes.map(|lane| {
            let queue = self.lanes.get(&(repo.to_owned(), lane))?;
            Some((&**queue.front()?, queue.len() - 1))
        });
        let mut jobs = jobs.into_iter().flatten().collect::<Vec<_>>();
        // Yang belum perlu diterangkan tidak menggantikan yang sudah.
        jobs.sort_by_key(|(job, _)| !job.quiet_left().is_zero());
        jobs.into_iter().next()
    }

    /// Seperti [`Self::current`], bila sudah cukup lama untuk diterangkan.
    pub(super) fn shown(&self, repo: &Path) -> Option<(&Job, usize)> {
        self.current(repo)
            .filter(|(job, _)| job.quiet_left().is_zero())
    }

    /// Batalkan yang sedang berjalan di repo ini bila masih bisa. Bila tidak,
    /// batalkan yang masih menunggu di belakangnya.
    pub(super) fn cancel(&mut self, repo: &Path) {
        let Some((job, waiting)) = self.current(repo) else {
            return;
        };
        if job.can_cancel() && job.cancel.request() {
            return;
        }
        let lane = (repo.to_owned(), job.action.kind().lane());
        if let Some(queue) = self.lanes.get_mut(&lane).filter(|_| waiting > 0) {
            queue.truncate(1);
        }
    }

    pub(super) fn is_idle(&self) -> bool {
        self.lanes.is_empty()
    }

    /// Ada yang cukup lama sehingga lamanya ditampilkan.
    pub(super) fn is_slow(&self) -> bool {
        self.active().any(|job| job.elapsed() >= SLOW)
    }

    /// Yang sedang dikerjakan di semua repo.
    pub(super) fn active(&self) -> impl Iterator<Item = &Job> {
        self.lanes
            .values()
            .filter_map(|queue| queue.front().map(|job| &**job))
    }

    /// Jumlah yang sudah diterima tetapi belum mulai.
    pub(super) fn waiting(&self) -> usize {
        let queued = self.lanes.values().map(|queue| queue.len() - 1);
        // Yang berjalan tidak dihitung: masing-masing ada di depan deque.
        let batches = [
            self.push_all.len(),
            self.fetch_all.len(),
            self.compose_all.len(),
        ]
        .map(|len| len.saturating_sub(1));
        let sync = self.active().map(|job| match &job.action {
            Action::SmartSync(plan, index) => plan.steps.len() - index - 1,
            _ => 0,
        });
        queued.sum::<usize>() + batches.iter().sum::<usize>() + sync.sum::<usize>()
    }

    /// Selesaikan yang sudah diterima, dan tolak yang baru.
    pub(super) fn close(&mut self) {
        self.is_closing = true;
    }

    pub(super) fn keep_open(&mut self) {
        self.is_closing = false;
    }

    pub(super) fn is_closing(&self) -> bool {
        self.is_closing
    }
}

#[cfg(test)]
mod tests;
