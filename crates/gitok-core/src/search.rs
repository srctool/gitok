//! Bahan pencarian di satu repo. Semua path tetap dalam bentuk aslinya.

use std::path::{Path, PathBuf};

use crate::{
    git::{self, GitError},
    history::{Commit, commits},
    paths::path_from_bytes,
};

/// File dalam index dan file baru yang tidak diabaikan Git. Sebuah konflik
/// bisa mencatat path yang sama beberapa kali.
pub fn files(repo: &Path) -> Result<Vec<PathBuf>, GitError> {
    let bytes = git::read(
        repo,
        [
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ],
    )?;
    let mut paths = bytes
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
        .map(path_from_bytes)
        .collect::<Vec<_>>();
    paths.sort_unstable();
    paths.dedup();
    Ok(paths)
}

/// A workspace member can be an empty submodule directory. Git would
/// otherwise silently walk up and return commits from its parent.
pub fn workspace_commits(repo: &Path, query: &str, limit: usize) -> Result<Vec<Commit>, GitError> {
    let root = crate::repository_root(repo)?;
    if !same_file::is_same_file(repo, root).unwrap_or(false) {
        return Err(GitError::NotARepository(repo.to_owned()));
    }
    let query = query.trim();
    if let Some(issue) = query.strip_prefix('#')
        && !issue.is_empty()
        && issue.bytes().all(|b| b.is_ascii_digit())
    {
        // Do not let #42 also match #420. Only ASCII digits enter this pattern.
        return commits(
            repo,
            &[
                &format!("--max-count={limit}"),
                "--extended-regexp",
                &format!("--grep=#{issue}([^0-9]|$)"),
                "HEAD",
            ],
        );
    }
    find_commits(repo, query, limit)
}

/// Paling banyak `limit` commit dari riwayat HEAD. Cari teks biasa di seluruh
/// pesan, juga awalan hash mulai empat digit. HEAD harus punya commit.
pub fn find_commits(repo: &Path, query: &str, limit: usize) -> Result<Vec<Commit>, GitError> {
    let query = query.trim();
    if let Some(filters) = Filters::parse(query)? {
        return filters.search(repo, limit);
    }
    let count = format!("--max-count={limit}");
    if query.is_empty() {
        return commits(repo, &[&count, "HEAD"]);
    }
    let mut found = Vec::new();
    if (4..=64).contains(&query.len()) && query.bytes().all(|b| b.is_ascii_hexdigit()) {
        // Hanya hash dari Git yang menjadi argumen revisi. Masukan pengguna
        // tidak pernah ditafsirkan sebagai nama branch, opsi, atau rentang.
        let prefix = query.to_ascii_lowercase();
        let ids = git::read(repo, ["rev-list", "HEAD", "--"])?;
        let ids = String::from_utf8_lossy(&ids);
        let matches = ids.lines().filter(|id| id.starts_with(&prefix)).take(limit);
        let selection = ["--no-walk=unsorted"]
            .into_iter()
            .chain(matches)
            .collect::<Vec<_>>();
        if selection.len() > 1 {
            found = commits(repo, &selection)?;
        }
    }
    if found.len() < limit {
        let pattern = format!("--grep={query}");
        let matches = commits(
            repo,
            &[
                &count,
                "--fixed-strings",
                "--regexp-ignore-case",
                &pattern,
                "HEAD",
            ],
        )?;
        for commit in matches {
            if !found.iter().any(|other| other.oid == commit.oid) {
                found.push(commit);
                if found.len() == limit {
                    break;
                }
            }
        }
    }
    Ok(found)
}

#[derive(Default)]
struct Filters {
    args: Vec<String>,
    path: Option<String>,
    branch: Option<String>,
    pick: Option<String>,
}

fn invalid() -> GitError {
    GitError::Failed("Check the filters. Use author:, since:YYYY-MM-DD, until:YYYY-MM-DD, branch:, path:, -Stext or -Gpattern. Quote values containing spaces.".into())
}

impl Filters {
    fn parse(query: &str) -> Result<Option<Self>, GitError> {
        let keywords = [
            "author:", "since:", "until:", "branch:", "path:", "-S", "-G",
        ];
        if !query
            .split_whitespace()
            .any(|token| keywords.iter().any(|key| token.starts_with(key)))
        {
            return Ok(None);
        }
        let mut out = Self::default();
        let mut message = vec![];
        let mut rest = query;
        while !rest.trim_start().is_empty() {
            rest = rest.trim_start();
            let Some(key) = keywords.iter().find(|key| rest.starts_with(**key)) else {
                let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
                message.push(&rest[..end]);
                rest = &rest[end..];
                continue;
            };
            rest = &rest[key.len()..];
            if key.starts_with('-') {
                rest = rest.trim_start()
            }
            let value = if let Some(raw) = rest.strip_prefix('"') {
                let (word, tail) = raw.split_once('"').ok_or_else(invalid)?;
                rest = tail;
                word
            } else {
                let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
                let word = &rest[..end];
                rest = &rest[end..];
                word
            };
            if value.is_empty() || value.contains(['\0', '\n', '\r']) {
                return Err(invalid());
            }
            match *key {
                "author:" => out.args.push(format!("--author={value}")),
                "since:" | "until:" => {
                    let day = value.parse::<jiff::civil::Date>().map_err(|_| invalid())?;
                    if *key == "since:" {
                        out.args.push(format!("--since-as-filter={day} 00:00:00"))
                    } else {
                        out.args.push(format!("--until={day} 23:59:59"))
                    }
                }
                "branch:" if out.branch.is_none() => out.branch = Some(value.to_owned()),
                "path:" if out.path.is_none() => out.path = Some(value.to_owned()),
                "-S" | "-G" if out.pick.is_none() => out.pick = Some(format!("{key}{value}")),
                _ => return Err(invalid()),
            }
        }
        if !message.is_empty() {
            out.args.push(format!("--grep={}", message.join(" ")))
        }
        Ok(Some(out))
    }

    fn search(mut self, repo: &Path, limit: usize) -> Result<Vec<Commit>, GitError> {
        self.args
            .extend([format!("--max-count={limit}"), "--fixed-strings".into()]);
        if let Some(pick) = self.pick {
            self.args.push(pick)
        } else {
            self.args.push("--regexp-ignore-case".into())
        }
        let revision = if let Some(branch) = self.branch {
            let mut id = None;
            for namespace in ["heads", "remotes"] {
                let name = format!("refs/{namespace}/{branch}");
                git::read(repo, ["check-ref-format", &name]).map_err(|_| invalid())?;
                if let Ok(bytes) = git::read(repo, ["show-ref", "--verify", "--hash", &name]) {
                    id = Some(String::from_utf8_lossy(&bytes).trim().to_owned());
                    break;
                }
            }
            id.ok_or_else(|| GitError::Failed("No matching local or remote branch.".into()))?
        } else {
            "HEAD".to_owned()
        };
        self.args.push(revision);
        let args = self.args.iter().map(String::as_str).collect::<Vec<_>>();
        crate::history::commits_at(repo, &args, self.path.as_deref())
    }
}

/// Resolve a matching file only when opening a result, avoiding one process per row.
pub fn matching_change(
    repo: &Path,
    query: &str,
    commit: &Commit,
    details: &crate::CommitDetails,
) -> Result<Option<crate::Change>, GitError> {
    let Some(filters) = Filters::parse(query)? else {
        return Ok(None);
    };
    if filters.pick.is_none() && filters.path.is_none() {
        return Ok(None);
    }
    let mut args = vec![
        "--literal-pathspecs",
        "diff-tree",
        "--no-commit-id",
        "--root",
        "-r",
        "--name-only",
        "-z",
        "--no-ext-diff",
        "--no-textconv",
    ];
    args.extend(filters.pick.as_deref());
    args.extend(commit.range());
    args.push("--");
    args.extend(filters.path.as_deref());
    let paths = git::read(repo, args)?;
    for path in paths
        .split(|b| *b == 0)
        .filter(|p| !p.is_empty())
        .map(path_from_bytes)
    {
        if let Some(change) = details
            .changes
            .iter()
            .find(|c| c.path == path || c.original.as_ref() == Some(&path))
        {
            return Ok(Some(change.clone()));
        }
    }
    Ok(None)
}
