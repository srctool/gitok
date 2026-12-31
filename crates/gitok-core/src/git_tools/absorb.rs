//! git-absorb creates its commits in a disposable repository. The real branch
//! only receives the reviewed trees through Gitok's normal commit checks.
use super::{ABSORB, available, preview, temporary_directory};
use crate::{
    Branch, Cancel, CommitPlan, GitError, Head, environment, git, process, proposal::Index,
};
use std::{collections::BTreeSet, fs, path::Path, time::Duration};

const LIMIT: usize = 4 * 1024 * 1024;
const INVALID: &str = "Cannot verify the suggested fixups. Review staged changes and try again.";
const STALE: &str = "The branch, staged files or local commit range changed. Preview fixups again.";

fn fail(message: &str) -> GitError {
    GitError::Failed(message.into())
}

fn text(repo: &Path, args: &[&str]) -> Result<String, GitError> {
    String::from_utf8(git::read(repo, args)?)
        .map(|value| value.trim_end_matches(['\n', '\r']).to_owned())
        .map_err(|_| fail(INVALID))
}

fn check(cancel: &Cancel) -> Result<(), GitError> {
    if cancel.is_requested() {
        Err(fail("Fixup cancelled."))
    } else {
        Ok(())
    }
}

pub struct Edit {
    pub path: String,
    pub start: usize,
    pub removed: usize,
    pub added: usize,
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Hunk {
    path: String,
    start: usize,
    removed: usize,
    added: usize,
    lines: Vec<u8>,
}

fn range(value: &[u8]) -> Result<(usize, usize), GitError> {
    let s = std::str::from_utf8(value).map_err(|_| fail(INVALID))?;
    let (start, count) = s.split_once(',').unwrap_or((s, "1"));
    Ok((
        start.parse().map_err(|_| fail(INVALID))?,
        count.parse().map_err(|_| fail(INVALID))?,
    ))
}

// Compare cumulative suggestions against the original staged hunks. The old
// coordinates stay fixed even when a prior fixup shifts the new line numbers.
fn hunks(dir: &Path, head: &str, tree: &str, proposed: bool) -> Result<BTreeSet<Hunk>, GitError> {
    let flags = [
        "diff",
        "--no-color",
        "--no-ext-diff",
        "--no-textconv",
        "--no-renames",
        "--ignore-submodules=all",
        "--diff-filter=M",
    ];
    let names = git::read_up_to(
        dir,
        flags
            .into_iter()
            .chain(["--name-only", "-z", head, tree, "--"]),
        LIMIT,
        false,
    )?
    .ok_or_else(|| fail(INVALID))?;
    let mut paths = names.split(|b| *b == 0);
    let raw = git::read_up_to(
        dir,
        flags.into_iter().chain(["--unified=0", head, tree, "--"]),
        LIMIT,
        false,
    )?
    .ok_or_else(|| fail("Staged edits exceed 4 MiB. Stage fewer changes."))?;
    let mut output = BTreeSet::new();
    let mut file = None;
    let mut current: Option<Hunk> = None;
    for line in raw.split_inclusive(|b| *b == b'\n') {
        if line.starts_with(b"diff --git ") || line.starts_with(b"@@ ") {
            if let Some(hunk) = current.take() {
                output.insert(hunk);
            }
            if line.starts_with(b"diff --git ") {
                file = Some(
                    std::str::from_utf8(paths.next().ok_or_else(|| fail(INVALID))?)
                        .map_err(|_| fail(INVALID))?,
                );
            } else {
                let mut fields = line.split(|b| *b == b' ');
                let (start, removed) = range(
                    fields
                        .nth(1)
                        .and_then(|v| v.strip_prefix(b"-"))
                        .ok_or_else(|| fail(INVALID))?,
                )?;
                let (_, added) = range(
                    fields
                        .next()
                        .and_then(|v| v.strip_prefix(b"+"))
                        .ok_or_else(|| fail(INVALID))?,
                )?;
                current = Some(Hunk {
                    path: file.ok_or_else(|| fail(INVALID))?.into(),
                    start,
                    removed,
                    added,
                    lines: vec![],
                });
            }
        } else if let Some(hunk) = current.as_mut() {
            hunk.lines.extend_from_slice(line);
        } else if proposed && (line.starts_with(b"Binary files ") || line.starts_with(b"old mode "))
        {
            return Err(fail(INVALID));
        }
    }
    if let Some(hunk) = current {
        output.insert(hunk);
    }
    Ok(output)
}

pub struct Suggestion {
    pub target: String,
    pub subject: String,
    pub edits: Vec<Edit>,
    tree: String,
    patch: Vec<u8>,
}

pub struct Plan {
    repo: std::path::PathBuf,
    staged: CommitPlan,
    head: String,
    range: Range,
    suggestions: Vec<Suggestion>,
    remaining: usize,
}

#[derive(PartialEq)]
struct Range {
    commits: Vec<String>,
    base: Option<String>,
}

impl Range {
    // Stop at a merge or published history, even without a configured upstream.
    // git-absorb checks authorship in the temporary repository.
    fn read(repo: &Path, head: &str) -> Result<Self, GitError> {
        let history = text(
            repo,
            &[
                "rev-list",
                "--first-parent",
                "--parents",
                "--max-count=10",
                head,
                "--not",
                "--remotes",
                "--",
            ],
        )?;
        let mut commits = Vec::new();
        let mut base = None;
        for line in history.lines() {
            let mut fields = line.split_whitespace();
            let oid = fields.next().ok_or_else(|| fail(INVALID))?;
            let parent = fields.next();
            if fields.next().is_some() {
                break;
            }
            commits.push(oid.to_owned());
            base = parent.map(str::to_owned);
        }
        if commits.is_empty() {
            return Err(fail(
                "No local commits after the last merge or remote branch tip.",
            ));
        }
        Ok(Self { commits, base })
    }
}

fn snapshot(repo: &Path, dir: &Path, head: &str, staged: &str) -> Result<(), GitError> {
    let objects = text(
        repo,
        &[
            "rev-parse",
            "--path-format=absolute",
            "--git-path",
            "objects",
        ],
    )?;
    if !Path::new(&objects).is_absolute() || objects.contains(['\n', '\r']) || head.len() != 40 {
        return Err(fail(
            "git-absorb needs a local SHA-1 repository with a supported object path.",
        ));
    }
    // Borrow immutable objects only. No source refs, hooks, index, config or working files.
    git::read(
        dir,
        [
            "-c",
            "core.hooksPath=.git/no-hooks",
            "init",
            "--quiet",
            "--template=",
            "--object-format=sha1",
            "-b",
            "preview",
        ],
    )?;
    fs::write(
        dir.join(".git/objects/info/alternates"),
        format!("{objects}\n"),
    )
    .map_err(|_| fail(INVALID))?;
    git::read(
        dir,
        ["config", "--local", "core.hooksPath", ".git/no-hooks"],
    )?;
    git::read(dir, ["config", "--local", "core.fsmonitor", "false"])?;
    for key in ["user.name", "user.email"] {
        let value = text(repo, &["config", "--get", key])
            .map_err(|_| fail("Configure your Git name and email first."))?;
        git::read(dir, ["config", "--local", key, &value])?;
    }
    git::read(
        dir,
        ["config", "--local", "absorb.fixupTargetAlwaysSHA", "true"],
    )?;
    git::read(dir, ["update-ref", "refs/heads/preview", head])?;
    git::read(dir, ["read-tree", staged])?;
    Ok(())
}

fn generate(dir: &Path, tool: &Path, range: &Range, cancel: &Cancel) -> Result<(), GitError> {
    let mut cmd = preview::command(
        tool,
        dir,
        &[("GIT_CONFIG_NOSYSTEM", "1"), ("GIT_TERMINAL_PROMPT", "0")],
    );
    cmd.arg("--one-fixup-per-commit");
    if let Some(base) = &range.base {
        cmd.arg("--base").arg(base);
    }
    environment::detach(&mut cmd);
    environment::own_group(&mut cmd);
    let result = process::run(cmd, &[], Some(cancel), Some(Duration::from_secs(60)))
        .map_err(|_| fail("Could not run git-absorb. Check Git Tools."))?;
    check(cancel)?;
    if result.timed_out || !result.output.status.success() {
        return Err(fail(
            "git-absorb could not prepare fixups. Check the tool version and local commit authors.",
        ));
    }
    Ok(())
}

impl Plan {
    pub fn preview(repo: &Path, tool: &Path, cancel: &Cancel) -> Result<Self, GitError> {
        git::offline(|| Self::prepare(repo, tool, cancel))
    }

    fn prepare(repo: &Path, tool: &Path, cancel: &Cancel) -> Result<Self, GitError> {
        check(cancel)?;
        if available(ABSORB, repo).as_deref() != Some(tool) {
            return Err(fail("git-absorb is missing or moved. Check Git Tools."));
        }
        let branch = Branch::read(repo)?;
        if !matches!(branch.head, Head::Branch(_)) {
            return Err(fail("Switch to a branch before creating fixups."));
        }
        let head = branch
            .oid
            .ok_or_else(|| fail("Make a commit before suggesting fixups."))?;
        let staged = CommitPlan::new(repo)?;
        staged.check(repo, Some(&head))?;
        let range = Range::read(repo, &head)?;
        let temporary = temporary_directory().map_err(|_| fail(INVALID))?;
        let dir = temporary.path();
        snapshot(repo, dir, &head, staged.staged_tree())?;
        check(cancel)?;
        let staged_hunks = hunks(dir, &head, staged.staged_tree(), false)?;
        generate(dir, tool, &range, cancel)?;
        let mut accepted = BTreeSet::new();
        let mut previous = head.clone();
        let mut suggestions = Vec::new();
        let mut budget = LIMIT;
        let log = text(
            dir,
            &[
                "log",
                "--no-show-signature",
                "--no-notes",
                "--reverse",
                "--max-count=11",
                "--format=%H %T %P %s",
                &format!("{head}..HEAD"),
                "--",
            ],
        )?;
        for line in log.lines() {
            check(cancel)?;
            let mut fields = line.split_whitespace();
            let (Some(oid), Some(tree), Some(parent), Some("fixup!"), Some(target), None) = (
                fields.next(),
                fields.next(),
                fields.next(),
                fields.next(),
                fields.next(),
                fields.next(),
            ) else {
                return Err(fail(INVALID));
            };
            if parent != previous
                || !range.commits.iter().any(|c| c == target)
                || suggestions.iter().any(|s: &Suggestion| s.target == target)
            {
                return Err(fail(INVALID));
            }
            let subject = text(
                repo,
                &[
                    "log",
                    "-1",
                    "--no-show-signature",
                    "--no-notes",
                    "--format=%s",
                    target,
                    "--",
                ],
            )?;
            let patch = git::read_up_to(
                dir,
                [
                    "diff",
                    "--no-color",
                    "--no-ext-diff",
                    "--no-textconv",
                    "--no-renames",
                    "--full-index",
                    "--src-prefix=a/",
                    "--dst-prefix=b/",
                    parent,
                    oid,
                    "--",
                ],
                budget,
                false,
            )?
            .ok_or_else(|| fail("Fixup patches exceed 4 MiB. Stage fewer changes."))?;
            budget -= patch.len();
            let cumulative = hunks(dir, &head, oid, true)?;
            if !accepted.is_subset(&cumulative)
                || !cumulative.is_subset(&staged_hunks)
                || !git::read(
                    dir,
                    ["diff", "--no-renames", "--summary", parent, oid, "--"],
                )?
                .is_empty()
            {
                return Err(fail(INVALID));
            }
            let edits = cumulative
                .difference(&accepted)
                .map(|h| Edit {
                    path: h.path.clone(),
                    start: h.start,
                    removed: h.removed,
                    added: h.added,
                })
                .collect::<Vec<_>>();
            if edits.is_empty() {
                return Err(fail(INVALID));
            }
            accepted = cumulative;
            suggestions.push(Suggestion {
                target: target.to_owned(),
                subject,
                edits,
                tree: tree.to_owned(),
                patch,
            });
            previous = oid.to_owned();
        }
        if previous != text(dir, &["rev-parse", "HEAD"])?
            || text(dir, &["write-tree"])? != staged.staged_tree()
        {
            return Err(fail(INVALID));
        }
        let remaining = git::read(
            dir,
            [
                "diff",
                "--cached",
                "--no-renames",
                "--name-only",
                "-z",
                "--",
            ],
        )?
        .iter()
        .filter(|&&b| b == 0)
        .count();
        let plan = Self {
            repo: repo.to_owned(),
            staged,
            head,
            range,
            suggestions,
            remaining,
        };
        plan.verify(repo)?;
        check(cancel)?;
        Ok(plan)
    }

    fn verify(&self, repo: &Path) -> Result<(), GitError> {
        if repo != self.repo || Range::read(repo, &self.head)? != self.range {
            return Err(fail(STALE));
        }
        self.staged.check(repo, Some(&self.head))
    }

    pub fn suggestions(&self) -> &[Suggestion] {
        &self.suggestions
    }
    pub fn oldest_target(&self) -> Option<&str> {
        self.range
            .commits
            .iter()
            .rev()
            .find(|&id| self.suggestions.iter().any(|s| &s.target == id))
            .map(String::as_str)
    }

    pub fn remaining(&self) -> usize {
        self.remaining
    }

    pub fn commit(&self, repo: &Path, cancel: &Cancel) -> Result<Vec<String>, GitError> {
        check(cancel)?;
        self.verify(repo)?;
        if self.suggestions.is_empty() {
            return Err(fail("No matching staged changes."));
        }
        // Recreate every tree from patches in a private index before writing
        // the first commit. Never import refs or commits from the tool.
        let index = Index::copy(repo)?;
        index.run(repo, &["read-tree", &self.head], vec![])?;
        for item in &self.suggestions {
            check(cancel)?;
            index
                .run(
                    repo,
                    &[
                        "-c",
                        "apply.ignoreWhitespace=no",
                        "apply",
                        "--cached",
                        "--whitespace=nowarn",
                        "-",
                    ],
                    item.patch.clone(),
                )
                .map_err(|_| fail(INVALID))?;
            if index.tree(repo)? != item.tree {
                return Err(fail(INVALID));
            }
        }
        let mut completed = Vec::new();
        for item in &self.suggestions {
            let head = completed.last().unwrap_or(&self.head);
            let message = format!("fixup! {}", item.target);
            match self
                .staged
                .commit_one(repo, Some(head), &item.tree, &message, cancel)
            {
                Ok(oid) => completed.push(oid),
                Err(e) if completed.is_empty() => return Err(e),
                Err(e) => {
                    return Err(fail(&format!(
                        "Created {} fixup(s). Review History and remaining staged changes. {e}",
                        completed.len()
                    )));
                }
            }
        }
        Ok(completed)
    }
}
