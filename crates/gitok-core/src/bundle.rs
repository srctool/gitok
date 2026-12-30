//! Exchange history using only local files and Git plumbing. Never fetch from
//! a configured URL or change an existing branch, tag, index or checkout.
use crate::{GitError, WorktreeGuard, file_history::check_oid, git};
use std::{
    collections::HashSet,
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    name: String,
    oid: String,
}

fn error(message: impl ToString) -> GitError {
    GitError::Failed(message.to_string())
}
fn changed() -> GitError {
    error("The repository or reference changed. Review the bundle again.")
}

fn parse(raw: &[u8]) -> Result<Vec<Reference>, GitError> {
    let mut seen = HashSet::new();
    std::str::from_utf8(raw)
        .map_err(|_| error("This bundle contains an unreadable reference."))?
        .lines()
        .map(|line| {
            let (oid, name) = line.split_once(' ').ok_or_else(changed)?;
            check_oid(oid)?;
            if name.is_empty()
                || name.chars().any(|c| c.is_control() || c.is_whitespace())
                || !seen.insert(name)
            {
                return Err(error("The reference list is ambiguous."));
            }
            Ok(Reference {
                name: name.into(),
                oid: oid.into(),
            })
        })
        .collect()
}

fn heads(repo: &Path, file: &Path) -> Result<Vec<Reference>, GitError> {
    let raw = git::read_up_to(
        repo,
        [
            OsStr::new("bundle"),
            OsStr::new("list-heads"),
            file.as_os_str(),
        ],
        1024 * 1024,
        false,
    )?
    .ok_or_else(|| error("Too many references. Export a smaller bundle."))?;
    parse(&raw)
}

fn verify(repo: &Path, file: &Path) -> Result<(), GitError> {
    git::read(
        repo,
        [OsStr::new("bundle"), OsStr::new("verify"), file.as_os_str()],
    )
    .map(|_| ())
}

pub fn references(repo: &Path) -> Result<Vec<Reference>, GitError> {
    git::offline(|| {
        let raw = git::read(
            repo,
            [
                "for-each-ref",
                "--format=%(objectname) %(refname)",
                "refs/heads",
                "refs/tags",
            ],
        )?;
        parse(&raw)
    })
}

impl Reference {
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn oid(&self) -> &str {
        &self.oid
    }

    pub fn destination(&self) -> Option<String> {
        for prefix in ["refs/heads/", "refs/tags/"] {
            if let Some(name) = self.name.strip_prefix(prefix) {
                return Some(format!("{prefix}imported/{name}-{}", &self.oid[..12]));
            }
        }
        None
    }

    pub fn save(&self, repo: &Path, destination: &Path) -> Result<(), GitError> {
        git::offline(|| {
            if !references(repo)?.contains(self) {
                return Err(changed());
            }
            let tmp = git::export(
                repo,
                ["bundle", "create", "-q", "-", &self.name],
                destination,
            )?;
            // The ref could move between selection and Git resolving its name.
            if heads(repo, tmp.path())? != std::slice::from_ref(self) {
                return Err(changed());
            }
            verify(repo, tmp.path())?;
            tmp.persist_noclobber(destination)
                .map_err(|e| error(e.error))?;
            Ok(())
        })
    }
}

pub struct Bundle {
    root: PathBuf,
    guard: WorktreeGuard,
    snapshot: NamedTempFile,
    refs: Vec<Reference>,
    problem: Option<String>,
}

impl Bundle {
    pub fn review(repo: &Path, source: &Path) -> Result<Self, GitError> {
        git::offline(|| {
            let guard = WorktreeGuard::capture(repo).ok_or_else(changed)?;
            if !guard.matches(repo) {
                return Err(changed());
            }
            if !fs::metadata(source).is_ok_and(|m| m.is_file()) {
                return Err(error("Choose a bundle file."));
            }
            // Keep a private copy, including the pack. A replaced source file
            // must never change the object stream approved in the dialog.
            let mut snapshot = NamedTempFile::new().map_err(error)?;
            io::copy(
                &mut fs::File::open(source).map_err(error)?,
                snapshot.as_file_mut(),
            )
            .map_err(error)?;
            let refs = heads(repo, snapshot.path())?;
            if refs.is_empty() {
                return Err(error("This bundle has no references."));
            }
            let problem = verify(repo, snapshot.path()).err().map(|e| e.to_string());
            Ok(Self {
                root: repo.into(),
                guard,
                snapshot,
                refs,
                problem,
            })
        })
    }

    pub fn references(&self) -> &[Reference] {
        &self.refs
    }
    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    fn check(&self, repo: &Path, index: usize) -> Result<(&Reference, String), GitError> {
        if let Some(problem) = self.problem() {
            return Err(error(problem));
        }
        if repo != self.root || !self.guard.matches(repo) {
            return Err(changed());
        }
        let item = self.refs.get(index).ok_or_else(changed)?;
        let destination = item
            .destination()
            .ok_or_else(|| error("Choose a local branch or tag from the bundle."))?;
        git::read(repo, ["check-ref-format", &item.name])?;
        git::read(repo, ["check-ref-format", &destination])?;
        // Include unborn branches checked out in any linked worktree.
        let worktrees = git::read(repo, ["worktree", "list", "--porcelain", "-z"])?;
        let branch = format!("branch {destination}");
        if worktrees
            .split(|&b| b == 0)
            .any(|field| field == branch.as_bytes())
            || references(repo)?.iter().any(|r| r.name == destination)
        {
            return Err(error(
                "The import destination already exists or is checked out. Nothing was replaced.",
            ));
        }
        Ok((item, destination))
    }

    pub fn import(&self, repo: &Path, index: usize) -> Result<(), GitError> {
        git::offline(|| {
            self.check(repo, index)?;
            let file = self.snapshot.path();
            verify(repo, file)?;
            if heads(repo, file)? != self.refs {
                return Err(changed());
            }
            let mut args = vec![
                OsStr::new("-c"),
                OsStr::new("transfer.fsckObjects=true"),
                OsStr::new("bundle"),
                OsStr::new("unbundle"),
            ];
            args.push(file.as_os_str());
            git::write(repo, args, vec![])?;
            let (item, destination) = self.check(repo, index)?;
            // 'create' is atomic and fails even if a different process has
            // created the ref since the preflight. Never follow a symbolic ref.
            let request = format!("create {destination} {}\n", item.oid);
            git::write(
                repo,
                ["update-ref", "--no-deref", "--stdin"],
                request.into_bytes(),
            )
        })
    }
}
