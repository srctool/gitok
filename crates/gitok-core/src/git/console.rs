//! Ephemeral, per-action trace. Never copy argv, stdin, raw read results or
//! incomplete output lines into the console. Only Git opts into tracing.
use std::{
    cell::RefCell,
    collections::VecDeque,
    process::Command,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

const MAX_LINES: usize = 160;
const MAX_BYTES: usize = 32 * 1024;
const MAX_LINE: usize = 4096;

#[derive(Default)]
struct Buffer {
    lines: VecDeque<String>,
    bytes: usize,
    dropped: bool,
    generation: u64,
}

#[derive(Clone, Default)]
pub struct CommandLog(Arc<Mutex<Buffer>>);

thread_local! {
    static CURRENT:RefCell<Option<CommandLog>>=const{RefCell::new(None)};
}

impl CommandLog {
    /// Scope a synchronous user operation to this sink, even on pooled threads.
    pub fn capture<T>(&self, run: impl FnOnce() -> T) -> T {
        struct Restore(Option<CommandLog>);
        impl Drop for Restore {
            fn drop(&mut self) {
                CURRENT.set(self.0.take());
            }
        }
        let _restore = Restore(CURRENT.replace(Some(self.clone())));
        run()
    }

    fn buffer(&self) -> MutexGuard<'_, Buffer> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
    pub fn lines(&self) -> Vec<String> {
        let buffer = self.buffer();
        let mut lines = Vec::new();
        if buffer.dropped {
            lines.push("[older output omitted]".to_string());
        }
        lines.extend(buffer.lines.iter().cloned());
        lines
    }
    pub fn clear(&self) {
        let mut b = self.buffer();
        *b = Buffer {
            generation: b.generation.wrapping_add(1),
            ..Default::default()
        };
    }
    fn append(&self, line: String, generation: Option<u64>) {
        let mut b = self.buffer();
        if generation.is_some_and(|n| n != b.generation) {
            return;
        }
        b.bytes += line.len();
        b.lines.push_back(line);
        while b.lines.len() > MAX_LINES || b.bytes > MAX_BYTES {
            if let Some(old) = b.lines.pop_front() {
                b.bytes -= old.len();
                b.dropped = true;
            } else {
                break;
            }
        }
    }

    pub(crate) fn command(command: &Command) -> Option<Self> {
        let sink = CURRENT.with_borrow(Clone::clone)?;
        // Gitok builds --no-pager -C <repo> followed by options and verb.
        let mut args = command.get_args();
        if args.next()? != "--no-pager" || args.next()? != "-C" {
            return None;
        }
        args.next()?;
        let verb = loop {
            match args.next()?.to_str()? {
                "-c" => {
                    args.next()?;
                }
                option if option.starts_with('-') => continue,
                name => break name,
            }
        };
        if !verb.bytes().all(|b| b.is_ascii_lowercase() || b == b'-') || verb.len() > 40 {
            return None;
        }
        sink.append(format!("$ git {verb}"), None);
        // Read commands can return raw blobs, config values or commit text.
        if command
            .get_envs()
            .any(|(key, _)| key == "GIT_OPTIONAL_LOCKS")
        {
            return None;
        }
        matches!(
            verb,
            "add"
                | "apply"
                | "branch"
                | "checkout"
                | "cherry-pick"
                | "clone"
                | "commit"
                | "fetch"
                | "init"
                | "merge"
                | "mv"
                | "pull"
                | "push"
                | "rebase"
                | "remote"
                | "reset"
                | "restore"
                | "revert"
                | "rm"
                | "sparse-checkout"
                | "stash"
                | "submodule"
                | "switch"
                | "tag"
                | "update-index"
                | "update-ref"
                | "worktree"
        )
        .then_some(sink)
    }
}

/// A chunk can split an access token or even a UTF-8 character. Frame the
/// stream first, and discard an entire overlong line rather than its prefix.
pub(crate) struct Stream {
    log: CommandLog,
    label: &'static str,
    pending: Vec<u8>,
    generation: Option<u64>,
    omit: bool,
    private: bool,
}
impl Stream {
    pub(crate) fn new(log: CommandLog, label: &'static str) -> Self {
        Self {
            log,
            label,
            pending: vec![],
            generation: None,
            omit: false,
            private: false,
        }
    }
    pub(crate) fn feed(&mut self, chunk: &[u8]) {
        for part in chunk.split_inclusive(|c| matches!(c, b'\n' | b'\r')) {
            let end = matches!(part.last(), Some(b'\n' | b'\r'));
            let bytes = &part[..part.len() - usize::from(end)];
            if !bytes.is_empty() {
                if self.generation.is_none() {
                    self.generation = Some(self.log.buffer().generation);
                }
                self.omit |= self.pending.len() + bytes.len() > MAX_LINE || bytes.contains(&0);
                if !self.omit {
                    self.pending.extend_from_slice(bytes);
                }
            }
            if end {
                self.finish();
            }
        }
    }
    pub(crate) fn finish(&mut self) {
        let Some(generation) = self.generation.take() else {
            return;
        };
        let raw = String::from_utf8_lossy(&self.pending);
        let begins = raw.contains("-----BEGIN ") && raw.contains("PRIVATE KEY-----");
        let ends = raw.contains("-----END ") && raw.contains("PRIVATE KEY-----");
        self.private |= begins;
        let safe = if self.omit || self.private {
            "[hidden]".into()
        } else {
            let clean = raw
                .chars()
                .filter(|c| !c.is_control() || *c == '\t')
                .collect::<String>();
            // Strip color sequences before control characters so split
            // credentials are still recognized.
            let value = if raw.contains('\x1b') {
                super::diagnostics::redact(&raw)
            } else {
                clean
            };
            super::diagnostics::redact(
                &value
                    .chars()
                    .filter(|c| !c.is_control())
                    .collect::<String>(),
            )
        };
        if ends {
            self.private = false;
        }
        self.log
            .append(format!("{} │ {}", self.label, safe), Some(generation));
        self.pending.clear();
        self.omit = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunks_never_expose_incomplete_credentials_or_private_material() {
        let log = CommandLog::default();
        let mut err = Stream::new(log.clone(), "stderr");
        err.feed(b"fatal: https://alice:pass");
        assert!(log.lines().is_empty());
        err.feed(b"word@example.org/x\rghp_\x1b[32mabc123\n-----BEGIN PRIVATE KEY-----\nabc123\n-----END PRIVATE KEY-----\n");
        err.feed(b"token=abc");
        err.feed(b"123");
        err.finish();
        let lines = log.lines().join("\n");
        assert!(lines.contains("example.org/x"));
        for value in ["alice", "pass", "abc", "123"] {
            assert!(!lines.contains(value), "{lines}");
        }
    }

    #[test]
    fn clear_drops_partial_lines_and_retains_new_output_within_limits() {
        let log = CommandLog::default();
        let mut out = Stream::new(log.clone(), "stdout");
        out.feed(b"before\npartial");
        log.clear();
        out.feed(b" secret\nnew\n");
        assert_eq!(log.lines(), ["stdout │ new"]);
        out.feed(&[b'a'; MAX_LINE + 1]);
        out.feed(b"\n");
        assert_eq!(log.lines().last().unwrap(), "stdout │ [hidden]");
        for _ in 0..300 {
            out.feed(b"line\n");
        }
        assert_eq!(log.lines().len(), MAX_LINES + 1);
    }

    #[test]
    fn pooled_threads_do_not_leak_commands_between_actions() {
        let a = CommandLog::default();
        let b = CommandLog::default();
        a.capture(|| {
            CommandLog::command(
                super::super::command(".".as_ref()).args(["commit", "-m", "private"]),
            );
            b.capture(|| {
                assert!(
                    CommandLog::command(
                        super::super::reader(".".as_ref()).args(["show", "secret"])
                    )
                    .is_none()
                );
            });
        });
        CommandLog::command(super::super::command(".".as_ref()).arg("fetch"));
        assert_eq!(a.lines(), ["$ git commit"]);
        assert_eq!(b.lines(), ["$ git show"]);
    }
}
