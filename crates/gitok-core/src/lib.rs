//! Logika git untuk Gitok, tanpa ketergantungan pada UI.
//!
//! Semua operasi memanggil `git` milik pengguna, sehingga SSH, credential
//! helper, hook, dan GPG berlaku sama seperti di terminal. Fungsi di sini
//! memblokir; panggil dari thread latar belakang.

mod agent;
mod branches;
mod cancel;
mod create;
mod diff;
mod discard;
mod discovery;
mod environment;
mod file_history;
mod git;
mod history;
mod hunk;
mod index;
mod ongoing;
mod paths;
mod process;
mod proposal;
mod remote;
mod revision;
mod search;
mod stash;
mod status;
mod submodule;
mod submodule_sync;
pub mod update;
mod versions;
mod watch;
mod workspace;
mod worktree;

pub use agent::{Agent, AgentError};
pub use branches::{
    BranchEntry, Merged, branches, checkout_commit, create_branch, delete_branch, merge,
    rename_branch, switch,
};
pub use cancel::Cancel;
pub use create::{clone_repository, init_repository, repository_url};
pub use diff::{Diff, commit_diff, diff};
pub use discard::{Trash, discard};
pub use discovery::{RepositoryScan, scan_repositories};
pub use environment::{
    CAN_CANCEL_COMMIT, find_program, launch, prepare as prepare_environment, program_command,
};
pub use file_history::{
    BlameLine, FileHistory, FileRevision, blame, commit_by_oid, committed_files, file_history,
};
pub use git::{GitError, git_version, set_git_program};
pub use history::{Commit, CommitDetails, Log, Ref, RefKind, details, graph_log, log};
pub use hunk::{Hunk, Span, discard_hunk, hunks, stage_hunk, unstage_hunk};
pub use index::{commit, stage, unstage};
pub use ongoing::Ongoing;
pub use proposal::{Proposal, Scope};
pub use remote::{
    PullStrategy, Pulled, PushTarget, RemoteEntry, add_remote, fetch, fetch_unasked, pull, push,
    remotes, remove_remote, set_remote_url,
};
pub use revision::Revision;
pub use search::{files, find_commits};
pub use stash::{
    Restored, Stash, apply_stash, drop_stash, pop_stash, stash, stash_details, stashes,
};
pub use status::{Area, Branch, Change, ChangeKind, Head, RepoStatus, Snapshot};
pub use submodule::update as update_submodule;
pub use submodule_sync::{
    PointerUpdate, SyncPlan, SyncReview, SyncStep, plan as plan_submodule_sync,
    run as run_submodule_sync,
};
pub use versions::{FileContent, commit_versions, versions};
pub use watch::{Changed, News, Watch};
pub use workspace::{Drift, RepoKind, RepoNode, RepoState, Workspace, repository_root};
pub use worktree::{Worktree, Worktrees, add_worktree, outermost, remove_worktree, worktrees};
