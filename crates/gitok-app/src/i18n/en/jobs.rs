//! Nama operasi di berkas pemulihan dan Activity tetap memakai kunci aslinya.
use crate::i18n::job_keys as key;
use gitok_core::Operation;

pub(crate) fn label(name: &str) -> &str {
    match name {
        key::CLONE => "clone repository",
        key::INIT => "initialize repository",
        key::CREATE_TAG => "create local tag",
        key::PUBLISH_TAG => "publish tag",
        key::RESOLVE => "resolve conflict",
        key::STAGE => "stage",
        key::UNSTAGE => "unstage",
        key::DISCARD => "discard",
        key::FIXUPS => "create fixup commits",
        key::GROUPED => "commit groups",
        key::COMMIT => "commit",
        key::AMEND => "amend the last commit",
        key::UNDO_COMMIT => "undo the last commit",
        key::COMPOSE => "auto commit",
        key::FETCH => "fetch",
        key::PULL => "pull",
        key::PUSH => "push",
        key::SMART_SYNC => "sync submodules",
        key::SWITCH => "switch branch",
        key::CHECKOUT_COMMIT => "check out commit",
        key::RECOVER_BRANCH => "create recovery branch",
        key::CREATE_BRANCH => "create branch",
        key::RENAME_BRANCH => "rename branch",
        key::DELETE_BRANCH => "delete branch",
        key::MERGE => "merge",
        key::INITIALIZE => "initialize submodule",
        key::UPDATE_SUBMODULE => "update submodule",
        key::ADD_WORKTREE => "create worktree",
        key::REMOVE_WORKTREE => "remove worktree",
        key::STASH => "stash",
        key::APPLY_STASH => "apply stash",
        key::POP_STASH => "pop stash",
        key::DROP_STASH => "delete stash",
        key::ADD_REMOTE => "add remote",
        key::SET_REMOTE_URL => "change remote",
        key::SPARSE => "update sparse checkout",
        key::RESTORE_LOCAL => "restore local version",
        key::RESTORE_SNAPSHOT => "restore snapshot",
        key::LFS => "Git LFS",
        key::IMPORT_BUNDLE => "import bundle",
        key::APPLY_PATCH => "apply patch",
        key::IGNORE => "ignore file",
        key::PROTECTION => "update branch protection",
        key::PUSH_CHOICE => "update push destination",
        key::REMOVE_REMOTE => "remove remote",
        "Cherry-pick" => super::replay::label(Operation::CherryPick),
        "Revert" => super::replay::label(Operation::Revert),
        "Interactive rebase" => super::replay::label(Operation::Rebase),
        "Continue" => super::replay::label(Operation::Continue),
        "Abort" => super::replay::label(Operation::Abort),
        // Berkas pemulihan dari versi lain bisa berisi operasi yang belum dikenal.
        other => other,
    }
}

#[test]
fn history_keys_use_the_same_labels_as_the_preview() {
    for op in [
        Operation::CherryPick,
        Operation::Revert,
        Operation::Rebase,
        Operation::Continue,
        Operation::Abort,
    ] {
        assert_eq!(label(op.label()), super::replay::label(op));
    }
}
