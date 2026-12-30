//! Restore one reviewed repository. Leave unrelated changes and branch tips alone.
use super::*;
use std::{fs, io::Write};

#[derive(PartialEq, Eq)]
pub struct Difference {
    pub path: PathBuf,
    pub staged: bool,
    pub working: bool,
    pub pointer: bool,
    pub deleted: bool,
    before: Option<String>,
    before_mode: bool,
    index: Index,
}

pub struct Restore {
    folder: PathBuf,
    guard: WorktreeGuard,
    snapshot: Arc<Snapshot>,
    index: usize,
    differences: Vec<Difference>,
}

fn changed(path: &Path) -> GitError {
    failure(format!(
        "{} changed or has local work. Preserve those changes before restoring.",
        path.display()
    ))
}

fn check_index(repo: &Path, path: &str) -> Result<(), GitError> {
    let flags = git::read(
        repo,
        ["--literal-pathspecs", "ls-files", "-v", "-z", "--", path],
    )?;
    if !flags.is_empty() && !flags.starts_with(b"H ") {
        return Err(changed(Path::new(path)));
    }
    git::read(
        repo,
        [
            "--literal-pathspecs",
            "diff",
            "--cached",
            "--quiet",
            "--no-ext-diff",
            "--no-renames",
            "--",
            path,
        ],
    )
    .map_err(|_| changed(Path::new(path)))?;
    Ok(())
}

fn compare_file(repo: &Path, file: &File) -> Result<Option<Difference>, GitError> {
    let path = &file.path;
    let before = local_history::read(repo, path)?;
    let name = path.to_str().ok_or_else(|| changed(path))?;
    let mode = executable(repo, path);
    let working = before != file.working || mode != file.executable;
    let index = index_file(repo, path)?;
    let staged = file.index != Index::Same && index != file.index;
    if !staged && !working {
        return Ok(None);
    }
    check_index(repo, name)?;
    if working {
        // Check the actual contents, including same-size edits hidden by stat caches.
        match (&index, &before) {
            (Index::Remove, None) => {}
            (
                Index::File {
                    mode: index_mode,
                    text,
                },
                Some(current),
            ) => {
                let clean = git::ask(repo, ["hash-object", "--stdin"], text.as_bytes())?;
                let actual = git::ask(
                    repo,
                    ["hash-object", "--stdin", &format!("--path={name}")],
                    current.as_bytes(),
                )?;
                if clean != actual || cfg!(unix) && mode != (index_mode == "100755") {
                    return Err(changed(path));
                }
            }
            _ => return Err(changed(path)),
        }
    }
    Ok(Some(Difference {
        path: path.clone(),
        staged,
        working,
        pointer: false,
        deleted: file.working.is_none(),
        before,
        before_mode: mode,
        index,
    }))
}

fn compare_links(repo: &Path, r: &Repository, out: &mut Vec<Difference>) -> Result<(), GitError> {
    let current = submodule::list(repo)?;
    for saved in &r.pointers {
        let path = &saved.path;
        let Some(link) = current.iter().find(|l| l.path == *path) else {
            return Err(changed(path));
        };
        if link.recorded == saved.staged {
            continue;
        }
        let name = path.to_str().ok_or_else(|| changed(path))?;
        check_index(repo, name)?;
        if !saved.staged.bytes().all(|c| c.is_ascii_hexdigit())
            || saved.staged.len() != link.recorded.len()
        {
            return Err(changed(path));
        }
        let child = repo.join(path);
        let state = RepoStatus::read_at_root(&child)?;
        if state.branch.oid != saved.checked_out
            || state.ongoing.is_some()
            || !state.conflicts.is_empty()
        {
            return Err(changed(path));
        }
        git::read(
            &child,
            ["cat-file", "-e", &format!("{}^{{commit}}", saved.staged)],
        )
        .map_err(|_| changed(path))?;
        out.push(Difference {
            path: path.clone(),
            staged: true,
            working: false,
            pointer: true,
            deleted: false,
            before: Some(link.recorded.clone()),
            before_mode: false,
            index: Index::Same,
        });
    }
    Ok(())
}

impl Restore {
    pub fn review(folder: &Path, snapshot: Arc<Snapshot>, index: usize) -> Result<Self, GitError> {
        let r = snapshot
            .repos
            .get(index)
            .ok_or_else(|| failure("Choose a repository."))?;
        if r.unavailable {
            return Err(failure("This repository was not captured."));
        }
        let repo = &r.path;
        let guard = WorktreeGuard::capture(repo).ok_or_else(|| changed(repo))?;
        let status = RepoStatus::read_at_root(repo)?;
        if branch(&status) != r.branch || status.branch.oid != r.head {
            return Err(failure(
                "Branch or HEAD differs from this snapshot. Return to the recorded revision first.",
            ));
        }
        if status.ongoing.is_some() || status.lock.is_some() || !status.conflicts.is_empty() {
            return Err(failure("Finish the current Git operation first."));
        }
        let mut differences = Vec::new();
        for file in &r.files {
            if let Some(diff) = compare_file(repo, file)? {
                differences.push(diff);
            }
        }
        compare_links(repo, r, &mut differences)?;
        Ok(Self {
            folder: folder.into(),
            guard,
            snapshot,
            index,
            differences,
        })
    }

    pub fn repo(&self) -> &Path {
        &self.snapshot.repos[self.index].path
    }
    pub fn differences(&self) -> &[Difference] {
        &self.differences
    }

    pub fn contents(&self, i: usize, staged: bool) -> Option<(&str, &str)> {
        let d = self.differences.get(i)?;
        let r = &self.snapshot.repos[self.index];
        let current = d.before.as_deref().unwrap_or_default();
        if d.pointer {
            return Some((
                current,
                &r.pointers.iter().find(|l| l.path == d.path)?.staged,
            ));
        }
        let file = r.files.iter().find(|f| f.path == d.path)?;
        if !staged {
            return Some((current, file.working.as_deref().unwrap_or_default()));
        }
        fn text(v: &Index) -> Option<&str> {
            match v {
                Index::File { text, .. } => Some(text.as_str()),
                _ => None,
            }
        }
        Some((
            text(&d.index).unwrap_or_default(),
            text(&file.index).unwrap_or_default(),
        ))
    }

    pub fn apply(&self, repo: &Path) -> Result<(), GitError> {
        if self.repo() != repo || !self.guard.matches(repo) {
            return Err(changed(repo));
        }
        let archive = Archive::open(&self.folder, &self.snapshot.roots)?;
        if !archive.data.snapshots.contains(self.snapshot.as_ref()) {
            return Err(failure("The snapshot has expired or been removed."));
        }
        let fresh = Self::review(&self.folder, self.snapshot.clone(), self.index)?;
        if fresh.differences != self.differences || self.guard != fresh.guard {
            return Err(changed(repo));
        }
        let r = &self.snapshot.repos[self.index];
        let mut input = Vec::new();
        let mut writes = Vec::new();
        for d in &self.differences {
            let name = d.path.to_str().ok_or_else(|| changed(&d.path))?;
            if d.pointer {
                let ptr = r
                    .pointers
                    .iter()
                    .find(|p| p.path == d.path)
                    .ok_or_else(|| changed(&d.path))?;
                write!(input, "160000 {}\t{name}\0", ptr.staged).map_err(failure)?;
                continue;
            }
            let file = r
                .files
                .iter()
                .find(|f| f.path == d.path)
                .ok_or_else(|| changed(&d.path))?;
            if d.staged {
                match &file.index {
                    Index::File { mode, text } if matches!(mode.as_str(), "100644" | "100755") => {
                        let hash =
                            git::ask(repo, ["hash-object", "-w", "--stdin"], text.as_bytes())?;
                        let hash = std::str::from_utf8(&hash).map_err(failure)?.trim();
                        write!(input, "{mode} {hash}\t{name}\0").map_err(failure)?;
                    }
                    Index::Remove => {
                        let len = r.head.as_ref().ok_or_else(|| changed(&d.path))?.len();
                        write!(input, "0 {}\t{name}\0", "0".repeat(len)).map_err(failure)?;
                    }
                    _ => return Err(changed(&d.path)),
                }
            }
            if d.working {
                writes.push((d, file));
            }
        }
        if !self.guard.same_directories(repo) {
            return Err(changed(repo));
        }
        let mut applied = 0;
        let result = (|| {
            for (d, file) in &writes {
                replace(repo, &d.path, &d.before, &file.working, file.executable)?;
                applied += 1;
            }
            if !input.is_empty() {
                git::write(repo, ["update-index", "-z", "--index-info"], input)?;
            }
            Ok(())
        })();
        if let Err(e) = result {
            let mut failed = Vec::new();
            for (d, file) in writes[..applied].iter().rev() {
                if replace(repo, &d.path, &file.working, &d.before, d.before_mode).is_err() {
                    failed.push(d.path.display().to_string());
                }
            }
            if !failed.is_empty() {
                return Err(failure(format!(
                    "{e}. Check partially restored files: {}",
                    failed.join(", ")
                )));
            }
            return Err(e);
        }
        Ok(())
    }
}

fn replace(
    repo: &Path,
    path: &Path,
    expected: &Option<String>,
    value: &Option<String>,
    exec: bool,
) -> Result<(), GitError> {
    if local_history::read(repo, path)? != *expected {
        return Err(changed(path));
    }
    let target = repo.join(path);
    let Some(text) = value else {
        return fs::remove_file(&target).map_err(failure);
    };
    let mut temp = tempfile::NamedTempFile::new_in(target.parent().ok_or_else(|| changed(path))?)
        .map_err(failure)?;
    temp.write_all(text.as_bytes()).map_err(failure)?;
    if expected.is_some() {
        let permissions = fs::symlink_metadata(&target)
            .map_err(failure)?
            .permissions();
        if permissions.readonly() {
            return Err(changed(path));
        }
        temp.as_file()
            .set_permissions(permissions)
            .map_err(failure)?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = temp
            .as_file()
            .metadata()
            .map_err(failure)?
            .permissions()
            .mode();
        let mode = if exec { mode | 0o100 } else { mode & !0o111 };
        temp.as_file()
            .set_permissions(fs::Permissions::from_mode(mode))
            .map_err(failure)?;
    }
    #[cfg(not(unix))]
    let _ = exec;
    if local_history::read(repo, path)? != *expected {
        return Err(changed(path));
    }
    if expected.is_some() {
        temp.persist(&target).map_err(failure)?;
    } else {
        temp.persist_noclobber(&target).map_err(failure)?;
    }
    Ok(())
}
