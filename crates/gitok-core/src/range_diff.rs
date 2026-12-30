//! Compare two commit series, preserving Git's own patch matching.
use crate::{Comparison, GitError, compare, git};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Same,
    Changed,
    Added,
    Dropped,
}

pub struct Entry {
    pub kind: Kind,
    pub header: String,
    pub detail: String,
    before: Option<String>,
    after: Option<String>,
}

impl Entry {
    pub fn pair(&self) -> Option<(&str, &str)> {
        self.before.as_deref().zip(self.after.as_deref())
    }
}

pub struct Series {
    pub bounds: [String; 4],
    pub entries: Vec<Entry>,
}

fn error(message: &str) -> GitError {
    GitError::Failed(message.into())
}

impl Series {
    pub fn read(repo: &Path, revisions: [&str; 4]) -> Result<Self, GitError> {
        let [a, b, c, d] = revisions;
        let resolve = |rev| compare::resolve(repo, rev).map(|commit| commit.oid);
        let bounds = [resolve(a)?, resolve(b)?, resolve(c)?, resolve(d)?];
        let [a, b, c, d] = &bounds;
        let old = format!("{a}..{b}");
        let new = format!("{c}..{d}");
        // range-diff computes a cost matrix. Bound both axes before asking Git to match.
        for range in [&old, &new] {
            let ids = git::read(
                repo,
                ["rev-list", "--max-count=301", "--no-merges", range, "--"],
            )?;
            if ids.iter().filter(|&&b| b == b'\n').count() > 300 {
                return Err(error("Select at most 300 non-merge commits per series."));
            }
        }
        let raw = git::read_up_to(
            repo,
            [
                "-c",
                "core.abbrev=no",
                "-c",
                "color.ui=false",
                "range-diff",
                "--no-color",
                "--no-dual-color",
                "--no-ext-diff",
                "--no-textconv",
                &old,
                &new,
                "--",
            ],
            4 * 1024 * 1024,
            false,
        )?
        .ok_or_else(|| error("The comparison exceeds 4 MiB. Choose shorter series."))?;
        let mut entries = Vec::<Entry>::new();
        for line in String::from_utf8_lossy(&raw).lines() {
            if let Some(entry) = parse_header(line) {
                entries.push(entry);
            } else if let Some(entry) = entries.last_mut() {
                entry.detail.push_str(line);
                entry.detail.push('\n');
            } else if !line.trim().is_empty() {
                return Err(error("Could not read Git's range comparison."));
            }
        }
        if entries.is_empty() {
            return Err(error(
                "No non-merge commits to compare. Check the bases and tips.",
            ));
        }
        Ok(Self { bounds, entries })
    }

    pub fn compare(&self, repo: &Path, index: usize) -> Result<Comparison, GitError> {
        let (old, new) = self
            .entries
            .get(index)
            .and_then(Entry::pair)
            .ok_or_else(|| error("Select a matched pair of commits."))?;
        Comparison::read(repo, old, new)
    }
}

fn parse_header(line: &str) -> Option<Entry> {
    if line.starts_with("    ") {
        return None;
    }
    let mut tokens = line.split_ascii_whitespace();
    let side = |number: &str, hash: &str| {
        let number = number.strip_suffix(':')?;
        if number == "-" && hash.bytes().all(|b| b == b'-') {
            return Some(None);
        }
        number.parse::<usize>().ok()?;
        crate::file_history::check_oid(hash).ok()?;
        Some(Some(hash.to_owned()))
    };
    let before = side(tokens.next()?, tokens.next()?)?;
    let marker = tokens.next()?;
    let after = side(tokens.next()?, tokens.next()?)?;
    let kind = match (before.is_some(), marker, after.is_some()) {
        (true, "=", true) => Kind::Same,
        (true, "!", true) => Kind::Changed,
        (true, "<", false) => Kind::Dropped,
        (false, ">", true) => Kind::Added,
        _ => return None,
    };
    Some(Entry {
        kind,
        header: line.into(),
        detail: String::new(),
        before,
        after,
    })
}
