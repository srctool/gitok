//! Logika git untuk Gitok, tanpa ketergantungan pada UI.
//!
//! Semua operasi memanggil `git` milik pengguna, sehingga SSH, credential
//! helper, hook, dan GPG berlaku sama seperti di terminal. Fungsi di sini
//! memblokir; panggil dari thread latar belakang.

mod agent;
mod agent_privacy;
mod agent_worktree;
pub mod archive;
pub mod bisect;
mod branch_plan;
pub mod bundle;
pub use branch_plan::{BranchIntent, BranchPlan};
mod branches;
mod cleanup;
pub use cleanup::{Cleanup, CleanupCandidate, set_branch_protection};
mod browse;
pub use browse::{TreeEntry, TreeKind, browse_blob, browse_diff, browse_tree};
mod cancel;
mod compare;
mod daily;
pub use daily::{daily_summary, rewrite_daily};
mod conflict;
mod create;
mod diff;
mod discard;
mod discovery;
mod environment;
mod file_history;
mod git;
pub use git::console::CommandLog;
pub use git::{Signature, SignatureProblem, verify_signature};
pub mod git_tools;
mod github;
mod grouping;
pub mod health;
mod history;
pub mod hosting;
mod recovery;
pub use recovery::{ReflogEntry, branch_tip, recover_branch, reflog};
mod hunk;
mod ignore;
pub use ignore::{IgnoreAction, IgnorePlan, IgnoreScope, IgnoreTarget};
mod index;
pub mod lfs;
pub mod local_history;
mod local_store;
mod ongoing;
pub mod patch;
mod paths;
mod process;
mod proposal;
pub mod range_diff;
pub mod release;
mod remote;
mod replay;
mod review;
mod revision;
mod search;
mod selective;
pub mod snapshots;
mod stash;
pub use selective::stash_selection;
mod status;
mod submodule;
mod submodule_sync;
pub mod update;
mod versions;
mod watch;
pub mod workflows;
mod workspace;
mod worktree;

pub use agent::{Agent, AgentError};
pub use agent_worktree::edit_worktree_file;
pub use branches::{
    BranchEntry, MergePreview, Merged, branches, checkout_commit, create_branch,
    create_branch_from, delete_branch, merge, merge_reviewed, preview_merge, rename_branch, switch,
};
pub use cancel::Cancel;
pub use compare::{ChangeFilter, Comparison, PointerComparison};
pub use conflict::{Conflict, RecordedResolution, Suggestion};
pub use create::{clone_repository, init_repository, repository_url};
pub use diff::{Diff, DiffContext, DiffOptions, commit_diff, diff};
pub use discard::{Trash, discard};
pub use discovery::{RepositoryScan, scan_repositories};
pub use environment::{
    CAN_CANCEL_COMMIT, find_program, launch, prepare as prepare_environment, program_command,
};
pub use file_history::{
    BlameLine, FileHistory, FileRevision, blame, commit_by_oid, committed_files, file_history,
};
pub use git::{GitError, GitProgram, git_version, probe_git, redact_diagnostic, set_git_program};
pub use grouping::{CommitGroup, CommitPlan};
pub use history::{Commit, CommitDetails, GraphFilter, Log, Ref, RefKind, details, graph_log, log};
pub use hunk::{Hunk, Span, discard_hunk, hunks, stage_hunk, unstage_hunk};
pub use index::{commit, commit_with_oid, stage, unstage};
pub use ongoing::Ongoing;
pub use proposal::{Proposal, Scope};
pub use remote::{
    PullRequestLink, PullStrategy, Pulled, PushCheckpoint, PushConfig, PushReceipt, PushTarget,
    RemoteEntry, add_remote, check_push, fetch, fetch_unasked, pull, push, remotes, remove_remote,
    set_push_choice, set_remote_url,
};
pub use replay::{Operation, RebaseAction, Replay};
pub use review::{Finding, Review, review, review_with_scanner};
pub use revision::Revision;
pub use search::{files, find_commits, matching_change, workspace_commits};
pub use stash::{
    Restored, Stash, apply_stash, drop_stash, pop_stash, stash, stash_details, stashes,
};
pub use status::{
    Area, Branch, Change, ChangeKind, Head, RepoStatus, Snapshot, UpstreamPresence,
    effective_identity, index_is_unlocked,
};
pub use submodule::update as update_submodule;
pub use submodule_sync::{
    PointerUpdate, SyncPlan, SyncReview, SyncStep, plan as plan_submodule_sync,
    plan_workspace_sync, run as run_submodule_sync,
};
pub use versions::{FileContent, commit_versions, reviewed_line, versions};
pub use watch::{Changed, News, Watch};
pub use workspace::{
    Drift, RepoKind, RepoNode, RepoState, Workspace, WorktreeGuard, repository_root,
};
pub use worktree::{
    PullWorktree, Worktree, Worktrees, add_worktree, outermost, remove_worktree, worktrees,
};

mod stack;
pub use stack::{BranchStack, StackLayer};
mod sparse;
pub use sparse::{SparseFolders, SparsePlan};
