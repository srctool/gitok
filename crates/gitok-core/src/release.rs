//! A local tag and a remote publication are separate reviewed operations.
//! The selected commit may be older than HEAD. Never infer or change HEAD.
use crate::{
    Cancel, Commit, GitError, RemoteEntry, WorktreeGuard, commit_by_oid, git, history, remotes,
};
use std::path::{Path, PathBuf};

const MAX_COMMITS: usize = 500;
fn failure(message: &str) -> GitError {
    GitError::Failed(message.into())
}
fn changed() -> GitError {
    failure("The repository, tag or destination changed. Review again.")
}

fn tag(repo: &Path, name: &str) -> Result<Option<String>, GitError> {
    if name.is_empty() || name.starts_with('-') || name.chars().any(char::is_control) {
        return Err(failure("Enter a valid tag name."));
    }
    let reference = format!("refs/tags/{name}");
    git::read(repo, ["check-ref-format", &reference])
        .map_err(|_| failure("Enter a valid tag name."))?;
    let raw = git::read(
        repo,
        [
            "for-each-ref",
            "--format=%(refname) %(objectname)",
            &reference,
        ],
    )?;
    for line in raw.split(|b| *b == b'\n') {
        if let Some(oid) = line
            .strip_prefix(reference.as_bytes())
            .and_then(|s| s.strip_prefix(b" "))
        {
            let oid = std::str::from_utf8(oid).map_err(|_| changed())?;
            crate::file_history::check_oid(oid)?;
            return Ok(Some(oid.into()));
        }
    }
    Ok(None)
}

fn peel(repo: &Path, object: &str) -> Result<String, GitError> {
    let raw = git::read(
        repo,
        ["rev-parse", "--verify", &format!("{object}^{{commit}}")],
    )
    .map_err(|_| failure("The tag must point to a commit."))?;
    let oid = std::str::from_utf8(&raw).map_err(|_| changed())?.trim();
    crate::file_history::check_oid(oid)?;
    Ok(oid.into())
}

pub struct Release {
    root: PathBuf,
    guard: WorktreeGuard,
    name: String,
    commit: Commit,
    base: Option<(String, String)>,
    object: Option<String>,
    notes: String,
    range: String,
    commits: Vec<String>,
    destinations: Vec<RemoteEntry>,
    pointers: Option<usize>,
}
impl Release {
    pub fn review(repo: &Path, oid: &str, name: &str, previous: &str) -> Result<Self, GitError> {
        let guard = WorktreeGuard::capture(repo).ok_or_else(changed)?;
        if !guard.matches(repo) {
            return Err(changed());
        }
        let commit = commit_by_oid(repo, oid)?;
        if commit.oid != oid {
            return Err(changed());
        }
        let name = name.trim();
        let object = tag(repo, name)?;
        if let Some(raw) = object.as_deref()
            && peel(repo, raw)? != oid
        {
            return Err(failure(
                "This tag already points to a different commit. Choose another name.",
            ));
        }
        let previous = previous.trim();
        let (base, range) = if previous.is_empty() {
            (None, oid.to_owned())
        } else {
            if previous == name {
                return Err(failure("Choose a different previous tag."));
            }
            let raw = tag(repo, previous)?.ok_or_else(|| failure("Previous tag not found."))?;
            let start = peel(repo, &raw)?;
            git::read(repo, ["merge-base", "--is-ancestor", &start, oid])
                .map_err(|_| failure("The previous tag is outside this commit's history."))?;
            (Some((previous.to_string(), raw)), format!("{start}..{oid}"))
        };
        let commits =
            history::commits(repo, &[&format!("--max-count={}", MAX_COMMITS + 1), &range])?;
        if commits.len() > MAX_COMMITS {
            return Err(failure(
                "More than 500 commits. Choose a more recent previous tag.",
            ));
        }
        let mut notes = format!("## {name}\n\n");
        for item in &commits {
            notes.push_str(&format!("- {} ({})\n", item.subject, item.short_oid()));
        }
        let destinations = if object.is_some() {
            remotes(repo)?
        } else {
            vec![]
        };
        Ok(Self {
            root: repo.to_owned(),
            guard,
            name: name.into(),
            commit,
            base,
            object,
            notes,
            range,
            commits: commits.into_iter().map(|c| c.oid).collect(),
            destinations,
            pointers: None,
        })
    }
    /// A workspace release pins each repository to its checked-out HEAD.
    /// Compare committed gitlinks with both staging and local checkouts.
    pub fn workspace(repo: &Path, name: &str, previous: &str) -> Result<Self, GitError> {
        let oid = peel(repo, "HEAD")?;
        let mut plan = Self::review(repo, &oid, name, previous)?;
        plan.pointers = Some(check_tree(repo, &oid, 0)?);
        Ok(plan)
    }
    pub fn pointer_count(&self) -> Option<usize> {
        self.pointers
    }
    pub fn destination(&self, index: usize) -> Option<&RemoteEntry> {
        self.destinations.get(index)
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn commit(&self) -> &Commit {
        &self.commit
    }
    pub fn previous(&self) -> Option<&str> {
        self.base.as_ref().map(|b| b.0.as_str())
    }
    pub fn notes(&self) -> &str {
        &self.notes
    }
    /// Only the reviewed commit set may contribute to the optional draft.
    pub fn cliff_draft(&self, approved: &Path) -> Result<String, GitError> {
        self.verify(&self.root)?;
        let body =
            crate::git_tools::cliff::generate(&self.root, approved, &self.range, &self.commits)
                .map_err(failure)?;
        self.verify(&self.root)?;
        Ok(format!("## {}\n\n{body}", self.name))
    }
    pub fn same_draft(&self, other: &Self) -> bool {
        self.root == other.root
            && self.name == other.name
            && self.range == other.range
            && self.previous() == other.previous()
            && self.commits == other.commits
    }
    pub fn tag_object(&self) -> Option<&str> {
        self.object.as_deref()
    }
    pub fn exists(&self) -> bool {
        self.object.is_some()
    }
    pub fn destinations(&self) -> impl Iterator<Item = String> + '_ {
        self.destinations.iter().map(|entry| {
            let url = entry.push.as_ref().unwrap_or(&entry.fetch);
            git::redact_diagnostic(&format!("{} · {}", entry.name, url))
        })
    }
    fn verify(&self, repo: &Path) -> Result<(), GitError> {
        if self.root != repo || !self.guard.matches(repo) || tag(repo, &self.name)? != self.object {
            return Err(changed());
        }
        if let Some((name, old)) = &self.base
            && tag(repo, name)?.as_ref() != Some(old)
        {
            return Err(changed());
        }
        if self.pointers.is_some() {
            check_tree(repo, &self.commit.oid, 0)?;
        }
        if commit_by_oid(repo, &self.commit.oid)?.oid != self.commit.oid {
            return Err(changed());
        }
        Ok(())
    }
    pub fn create(&self, repo: &Path) -> Result<(), GitError> {
        self.verify(repo)?;
        if self.exists() {
            return Err(failure("The tag already exists."));
        }
        git::write(repo, ["tag", "--", &self.name, &self.commit.oid], vec![])
    }
    pub fn publish(&self, repo: &Path, index: usize, cancel: &Cancel) -> Result<(), GitError> {
        self.verify(repo)?;
        let object = self.object.as_ref().ok_or_else(changed)?;
        let remote = self.destinations.get(index).ok_or_else(changed)?;
        let verify_destination = || -> Result<(), GitError> {
            if !remotes(repo)?.contains(remote)
                || remote.name.starts_with('-')
                || remote.name.contains(['\r', '\n'])
            {
                return Err(changed());
            }
            let raw = git::read(
                repo,
                ["remote", "get-url", "--push", "--all", "--", &remote.name],
            )?;
            let expected = remote.push.as_ref().unwrap_or(&remote.fetch);
            if expected.contains(['\r', '\n'])
                || raw.strip_suffix(b"\n") != Some(expected.as_bytes())
            {
                return Err(failure(
                    "Choose a remote with a single verified push address.",
                ));
            }
            Ok(())
        };
        verify_destination()?;
        // A previous push may have completed before a disconnect or restart.
        // Check the push endpoint only after the explicit publish request.
        if cancel.is_requested() {
            return Err(GitError::Cancelled("Tag publication cancelled."));
        }
        let reference = format!("refs/tags/{}", self.name);
        let advertised = git::remote_head(repo, &remote.name, remote.push.as_deref(), &reference)?
            .ok_or_else(|| {
                failure("Could not verify the remote tag. Check the destination and access, then review again.")
            })?;
        self.verify(repo)?;
        verify_destination()?;
        if !advertised.is_empty() {
            if advertised == format!("{object}\t{reference}\n").as_bytes() {
                return Ok(());
            }
            return Err(failure(
                "The remote tag already exists with another target. Nothing was pushed.",
            ));
        }
        // No force, mirror, automatic annotated tags, or submodule pushes.
        let mirror = format!("remote.{}.mirror=false", remote.name);
        let spec = format!("{object}:refs/tags/{}", self.name);
        git::write_until(
            repo,
            [
                "-c",
                &mirror,
                "push",
                "--no-follow-tags",
                "--recurse-submodules=no",
                "--",
                &remote.name,
                &spec,
            ],
            vec![],
            cancel,
            "Tag push stopped. Check the remote before retrying.",
        )
    }
}

fn check_tree(repo: &Path, expected: &str, depth: usize) -> Result<usize, GitError> {
    if depth > 32 || crate::repository_root(repo)? != repo || peel(repo, "HEAD")? != expected {
        return Err(failure(
            "HEAD changed or does not match the parent tag target. Review the workspace again.",
        ));
    }
    let tree = git::read(repo, ["ls-tree", "-rz", "--full-tree", expected])?;
    let index = git::read(repo, ["ls-files", "--stage", "-z"])?;
    let recorded = links(&tree, true)?;
    if recorded != links(&index, false)? {
        return Err(failure(
            "Staged submodule pointers differ from HEAD. Commit or unstage the pointers before release.",
        ));
    }
    let mut count = recorded.len();
    for (relative, oid) in recorded {
        let path = repo.join(&relative);
        if !path.join(".git").exists() || path.is_symlink() {
            return Err(GitError::Failed(format!(
                "Submodule {} is unavailable.",
                relative.display()
            )));
        }
        count += check_tree(&path, &oid, depth + 1)
            .map_err(|e| GitError::Failed(format!("{} · {e}", relative.display())))?;
    }
    Ok(count)
}

pub(crate) fn links(raw: &[u8], tree: bool) -> Result<Vec<(PathBuf, String)>, GitError> {
    let mut result = vec![];
    for record in raw.split(|b| *b == 0).filter(|s| s.starts_with(b"160000 ")) {
        let tab = record
            .iter()
            .position(|b| *b == b'\t')
            .ok_or_else(changed)?;
        let mut fields = record[..tab].split(|b| *b == b' ');
        let oid = if tree { fields.nth(2) } else { fields.nth(1) };
        if !tree && fields.next() != Some(b"0".as_slice()) {
            return Err(failure("Resolve submodule conflicts before release."));
        }
        let oid = std::str::from_utf8(oid.ok_or_else(changed)?).map_err(|_| changed())?;
        crate::file_history::check_oid(oid)?;
        let path = crate::paths::path_from_bytes(&record[tab + 1..]);
        if path.as_os_str().is_empty()
            || path
                .components()
                .any(|p| !matches!(p, std::path::Component::Normal(_)))
        {
            return Err(changed());
        }
        result.push((path, oid.to_owned()));
    }
    Ok(result)
}
