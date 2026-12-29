//! A Git stash whose first parent represents the file *after* taking out the
//! selection. Only the selected path is overlaid on HEAD. Never use the real
//! index for temporary staging, even if another file is already staged.
use crate::{
    Area, Change, ChangeKind, GitError, Hunk, RepoStatus, Trash, discard, git,
    index::{on_paths, path_list},
    ongoing,
    proposal::Index,
};
use std::path::Path;

fn oid(output: Vec<u8>) -> Result<String, GitError> {
    let id = String::from_utf8_lossy(&output).trim().to_owned();
    if !matches!(id.len(), 40 | 64) || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(GitError::Unexpected("Expected a Git object ID.".into()));
    }
    Ok(id)
}

fn stale() -> GitError {
    GitError::Failed("The selection changed. Refresh Changes and review it again.".into())
}

pub fn stash_selection(
    repo: &Path,
    change: &Change,
    part: Option<&Hunk>,
    trash: &impl Trash,
) -> Result<(), GitError> {
    ongoing::refuse(repo)?;
    let status = RepoStatus::read(repo)?;
    if !change.can_discard()
        || !matches!(
            change.kind,
            ChangeKind::Modified | ChangeKind::Deleted | ChangeKind::Untracked
        )
        || !status.conflicts.is_empty()
        || !status.changes(Area::Unstaged).contains(change)
        || (part.is_some() && change.kind != ChangeKind::Modified)
    {
        return Err(stale());
    }
    let head = status.branch.oid.as_deref().ok_or_else(stale)?;
    let path = change.path.to_str().ok_or_else(stale)?;
    let new = change.kind == ChangeKind::Untracked;
    if new
        && !repo
            .join(path)
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() || m.is_symlink())
    {
        return Err(stale());
    }
    let index = Index::copy(repo)?;
    let snapshot = index.tree(repo)?;
    let run = |args: &[&str]| index.run(repo, args, vec![]);
    let commit = |tree: &str, parents: &[&str], msg: &str| {
        let mut args = vec!["commit-tree", tree];
        for parent in parents {
            args.extend(["-p", *parent])
        }
        args.extend(["-m", msg]);
        oid(run(&args)?)
    };
    let patch = part.map(|h| h.reverse_patch(repo, change)).transpose()?;
    run(&["read-tree", head])?;
    let original = index.tree(repo)?;
    let mut base = original.clone();
    let mut work = original.clone();
    let mut untracked = None;
    let add = || index.run(repo, &on_paths(&["add", "-A"]), path_list([change])?);
    if new {
        run(&["read-tree", "--empty"])?;
        add()?;
        untracked = Some(commit(&index.tree(repo)?, &[], "untracked files")?);
    } else {
        let entry = git::read(
            repo,
            [
                "--literal-pathspecs",
                "ls-files",
                "--stage",
                "-z",
                "--",
                path,
            ],
        )?;
        if entry.is_empty() {
            return Err(stale());
        }
        index.run(repo, &["update-index", "-z", "--index-info"], entry)?;
        base = index.tree(repo)?;
        add()?;
        work = index.tree(repo)?;
        if let Some(patch) = &patch {
            index.run(
                repo,
                &[
                    "-c",
                    "apply.ignoreWhitespace=no",
                    "apply",
                    "--cached",
                    "--reverse",
                    "--whitespace=nowarn",
                    "-",
                ],
                patch.clone(),
            )?;
            base = index.tree(repo)?;
        }
        if base == work {
            return Err(stale());
        }
    }
    let parent = if base == original {
        head.to_owned()
    } else {
        commit(&base, &[head], "Gitok selection base")?
    };
    let staged = commit(&base, &[&parent], "index for Gitok selection")?;
    let mut parents = vec![parent.as_str(), staged.as_str()];
    parents.extend(untracked.as_deref());
    let message = format!(
        "On {}: Stash selected changes in {}",
        status.branch.label(),
        path
    );
    let stash = commit(&work, &parents, &message)?;
    let check = || {
        let now = RepoStatus::read(repo)?;
        if now.branch != status.branch
            || !now.unstaged.contains(change)
            || Index::copy(repo)?.tree(repo)? != snapshot
        {
            return Err(stale());
        }
        Ok(())
    };
    check()?;
    git::write(repo, ["stash", "store", "-m", &message, &stash], vec![])?;
    let remove = || {
        check()?;
        if let Some(patch) = patch {
            git::write(
                repo,
                [
                    "-c",
                    "apply.ignoreWhitespace=no",
                    "apply",
                    "--reverse",
                    "--whitespace=nowarn",
                    "-",
                ],
                patch,
            )
        } else {
            discard(repo, std::slice::from_ref(change), trash)
        }
    };
    remove().map_err(|e| {
        GitError::Failed(format!(
            "The stash was saved. Check the working tree before retrying. {e}"
        ))
    })
}

pub(crate) fn restore_remaining(repo: &Path, stash: &crate::Stash) -> Result<bool, GitError> {
    let [base, _] = stash.commit.parents.as_slice() else {
        return Ok(false);
    };
    if !stash
        .message
        .as_deref()
        .is_some_and(|m| m.starts_with("Stash selected changes in "))
    {
        return Ok(false);
    }
    let changes = crate::history::changes(repo, &stash.commit.range())?;
    let [change] = changes.as_slice() else {
        return Ok(false);
    };
    if change.kind != ChangeKind::Modified || change.is_submodule {
        return Ok(false);
    }
    let path = change.path.to_str().ok_or_else(stale)?;
    let index = Index::copy(repo)?;
    index.run(repo, &["read-tree", base], vec![])?;
    index.run(repo, &on_paths(&["add", "-A"]), path_list([change])?)?;
    if index.tree(repo)? != oid(git::read(repo, ["rev-parse", &format!("{base}^{{tree}}")])?)? {
        return Ok(false);
    }
    let patch = git::read(
        repo,
        [
            "--literal-pathspecs",
            "diff",
            "--no-ext-diff",
            "--no-textconv",
            "--binary",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            base,
            &stash.commit.oid,
            "--",
            path,
        ],
    )?;
    git::write(
        repo,
        [
            "-c",
            "apply.ignoreWhitespace=no",
            "apply",
            "--whitespace=nowarn",
            "-",
        ],
        patch,
    )?;
    Ok(true)
}
