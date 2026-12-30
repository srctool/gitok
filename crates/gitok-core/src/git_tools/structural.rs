//! Difftastic reports zero-based byte spans. Use only spans that agree with
//! the snapshot. A text fallback must never be presented as a syntax diff.
use crate::{Cancel, environment, process};
use serde::Deserialize;
use std::{collections::BTreeMap, ops::Range, path::Path, time::Duration};

pub struct Preview {
    pub language: String,
    pub rows: Vec<Line>,
}

pub struct Line {
    pub added: bool,
    pub number: usize,
    pub text: String,
    pub changes: Vec<Range<usize>>,
}

#[derive(Debug, PartialEq)]
pub enum Error {
    Missing,
    Unsupported,
    TooLarge,
    Timeout,
    Invalid,
}

#[derive(Deserialize)]
struct Report {
    language: String,
    status: String,
    #[serde(default)]
    chunks: Vec<Vec<Pair>>,
    #[serde(default)]
    aligned_lines: Vec<[Option<usize>; 2]>,
}
#[derive(Deserialize)]
struct Pair {
    lhs: Option<Side>,
    rhs: Option<Side>,
}
#[derive(Deserialize)]
struct Side {
    line_number: usize,
    changes: Vec<Span>,
}
#[derive(Deserialize)]
struct Span {
    start: usize,
    end: usize,
    content: String,
}

const LIMIT: usize = 512 * 1024;

fn decode(output: &[u8], files: [&str; 2]) -> Result<Preview, Error> {
    let report: Report = serde_json::from_slice(output).map_err(|_| Error::Invalid)?;
    let language = report.language;
    if language == "Text" || language.starts_with("Text (") || language == "Binary" {
        return Err(Error::Unsupported);
    }
    if language.trim().is_empty() || language.len() > 64 || language.chars().any(char::is_control) {
        return Err(Error::Invalid);
    }
    let mut rows = Vec::new();
    match report.status.as_str() {
        "unchanged" if report.chunks.is_empty() => return Ok(Preview { language, rows }),
        "changed" | "created" | "deleted" => (),
        _ => return Err(Error::Invalid),
    }
    let lines = files.map(|text| text.split('\n').collect::<Vec<_>>());
    let mut pending = BTreeMap::new();
    let mut spans = 0;
    for pair in report.chunks.into_iter().flatten() {
        for (index, side) in [pair.lhs, pair.rhs].into_iter().enumerate() {
            let Some(side) = side else { continue };
            if side.changes.is_empty() {
                continue;
            }
            let text = lines[index]
                .get(side.line_number)
                .ok_or(Error::Invalid)?
                .trim_end_matches('\r');
            if text.len() > 8192 || pending.len() >= 500 {
                return Err(Error::TooLarge);
            }
            let mut changes = Vec::new();
            let mut end = 0;
            for span in side.changes {
                spans += 1;
                if spans > 8000 {
                    return Err(Error::TooLarge);
                }
                let range = span.start..span.end;
                if span.start < end
                    || range.is_empty()
                    || text.get(range.clone()) != Some(&span.content)
                {
                    return Err(Error::Invalid);
                }
                end = span.end;
                changes.push(range);
            }
            let line = Line {
                added: index == 1,
                number: side.line_number + 1,
                text: text.to_owned(),
                changes,
            };
            if pending.insert((index, side.line_number), line).is_some() {
                return Err(Error::Invalid);
            }
        }
    }
    // Chunk order can differ from display order for inserted or moved lines.
    for aligned in report.aligned_lines {
        for (index, number) in aligned.into_iter().enumerate() {
            if let Some(number) = number
                && let Some(line) = pending.remove(&(index, number))
            {
                rows.push(line);
            }
        }
    }
    if !pending.is_empty() || rows.is_empty() {
        return Err(Error::Invalid);
    }
    Ok(Preview { language, rows })
}

/// Compare two private copies prepared by the external diff viewer.
pub fn compare(
    repo: &Path,
    approved: &Path,
    paths: [&Path; 2],
    cancel: &Cancel,
) -> Result<Preview, Error> {
    if cancel.is_requested() || super::available("difft", repo).as_deref() != Some(approved) {
        return Err(Error::Missing);
    }
    let read = |path: &Path| {
        let meta = path.symlink_metadata().map_err(|_| Error::Invalid)?;
        if !path.is_absolute() || !meta.is_file() {
            return Err(Error::Invalid);
        }
        if meta.len() > LIMIT as u64 {
            return Err(Error::TooLarge);
        }
        let text = std::fs::read_to_string(path).map_err(|_| Error::Unsupported)?;
        if text.contains('\0') {
            return Err(Error::Unsupported);
        }
        Ok(text)
    };
    let before = read(paths[0])?;
    let after = read(paths[1])?;
    let mut cmd = environment::program_command(approved);
    cmd.current_dir(paths[0].parent().ok_or(Error::Invalid)?)
        .env_clear();
    for key in ["PATH", "SystemRoot", "TEMP", "TMP", "TMPDIR"] {
        if let Some(value) = std::env::var_os(key) {
            cmd.env(key, value);
        }
    }
    cmd.env("DFT_UNSTABLE", "yes")
        .args([
            "--display=json",
            "--color=never",
            "--byte-limit=524288",
            "--",
        ])
        .args(paths);
    environment::detach(&mut cmd);
    environment::own_group(&mut cmd);
    let run = process::run(cmd, &[], Some(cancel), Some(Duration::from_secs(15)))
        .map_err(|_| Error::Invalid)?;
    if run.timed_out {
        return Err(Error::Timeout);
    }
    if !run.output.status.success() || cancel.is_requested() {
        return Err(Error::Invalid);
    }
    decode(&run.output.stdout, [&before, &after])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn checks_utf8_boundaries_changed_text_and_display_order() {
        let data = r#"{"language":"Rust","status":"changed","aligned_lines":[[0,0],[null,1]],"chunks":[[
          {"rhs":{"line_number":1,"changes":[{"start":0,"end":1,"content":";"}]}},
          {"lhs":{"line_number":0,"changes":[{"start":1,"end":3,"content":"é"}]}}
        ]]}"#;
        let parse = |s: &str| decode(s.as_bytes(), ["aé", "a\n;"]);
        let preview = parse(data).unwrap();
        assert_eq!(preview.rows.len(), 2);
        assert!(!preview.rows[0].added);
        assert_eq!(preview.rows[1].number, 2);
        for bad in [
            data.replace(":3,", ":2,"),
            data.replace("é", "à"),
            data.replace("null,1", "null,2"),
        ] {
            assert!(matches!(parse(&bad), Err(Error::Invalid)));
        }
    }

    #[test]
    fn configured_tool_detects_only_syntax_changes_and_rejects_binary_or_large_files() {
        let repo = tempfile::tempdir().unwrap();
        let path = repo.path();
        let left = path.join("before.rs");
        let right = path.join("after.rs");
        let cancel = Cancel::default();
        let run = |exe: &Path| compare(path, exe, [&left, &right], &cancel);
        assert!(matches!(run(&path.join("difft")), Err(Error::Missing)));
        let Some(installation) = super::super::Tool::Difftastic.check(path).unwrap() else {
            eprintln!("skipped  difft unavailable");
            return;
        };
        let program = installation.path;
        std::fs::write(&left, "fn f() { x(1); }\n").unwrap();
        std::fs::write(&right, "fn f(){x(1);}\n").unwrap();
        assert!(run(&program).unwrap().rows.is_empty());
        std::fs::write(&right, "fn f(){x(2);}\n").unwrap();
        let preview = run(&program).unwrap();
        assert_eq!(preview.language, "Rust");
        let values = preview
            .rows
            .iter()
            .map(|line| &line.text[line.changes[0].clone()])
            .collect::<Vec<_>>();
        assert_eq!(values, ["1", "2"]);
        std::fs::write(&right, [0, 1, 2]).unwrap();
        assert!(matches!(run(&program), Err(Error::Unsupported)));
        std::fs::write(&right, vec![b'x'; LIMIT + 1]).unwrap();
        assert!(matches!(run(&program), Err(Error::TooLarge)));
        cancel.request();
        assert!(run(&program).is_err());
    }

    #[test]
    fn ignores_text_fallback_even_if_there_are_no_changes() {
        for language in ["Text", "Text (exceeded DFT_BYTE_LIMIT)", "Binary"] {
            let data = format!(r#"{{"language":"{language}","status":"unchanged"}}"#);
            assert!(matches!(
                decode(data.as_bytes(), ["", ""]),
                Err(Error::Unsupported)
            ));
        }
    }
}
