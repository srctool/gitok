//! Team suggestions are data, never commands or local activation.
use crate::{environment, process};
use serde::Deserialize;
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

pub const KNOWN: &[&str] = &[
    "actionlint",
    "betterleaks",
    "difftastic",
    ABSORB,
    "git-cliff",
    FTP,
    "git-lfs",
    "git-sizer",
    "mergiraf",
];
pub const ACTIONLINT: &str = "actionlint";
const MANUAL: &str = "https://github.com/rhysd/actionlint/blob/main/docs/install.md";

#[derive(Deserialize)]
struct Recommendations {
    schema_version: u32,
    #[serde(default)]
    recommended_tools: Vec<String>,
}

pub fn recommendations(repo: &Path) -> Result<Vec<String>, String> {
    let path = repo.join("gitok.jsonc");
    let invalid = "Cannot read gitok.jsonc. Check its JSON, schema_version and recommended_tools.";
    match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Ok(meta) if meta.is_file() && meta.len() <= 65536 => {}
        _ => return Err(invalid.into()),
    }
    let mut bytes = fs::read(path).map_err(|_| invalid)?;
    strip_comments(&mut bytes).ok_or(invalid)?;
    let doc: Recommendations = serde_json::from_slice(&bytes).map_err(|_| invalid)?;
    if doc.schema_version != 1 {
        return Err("Unsupported gitok.jsonc schema version. Expected version 1.".into());
    }
    let mut tools = doc.recommended_tools;
    tools.retain(|s| KNOWN.contains(&s.as_str()));
    tools.sort();
    tools.dedup();
    Ok(tools)
}

// Replace comments with spaces, preserving strings (including escaped quotes)
// and token boundaries. Unclosed block comments are invalid JSONC.
fn strip_comments(data: &mut [u8]) -> Option<()> {
    let mut i = 0;
    let mut string = false;
    while i < data.len() {
        match data[i] {
            b'"' => string = !string,
            b'\\' if string => i += 1,
            b'/' if !string && data.get(i + 1) == Some(&b'/') => {
                let end = data[i..]
                    .iter()
                    .position(|c| matches!(*c, b'\n' | b'\r'))
                    .map_or(data.len(), |n| i + n);
                data[i..end].fill(b' ');
                i = end;
                continue;
            }
            b'/' if !string && data.get(i + 1) == Some(&b'*') => {
                let end = i + 4 + data[i + 2..].windows(2).position(|pair| pair == b"*/")?;
                data[i..end].fill(b' ');
                i = end;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    Some(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installed {
    pub path: PathBuf,
    pub version: String,
}

pub(crate) fn available(name: &str, repo: &Path) -> Option<PathBuf> {
    let path = environment::refreshed_path()
        .and_then(|p| environment::find_in_path(name, &p))
        .or_else(|| environment::find_program(name))?;
    let real = preview::host_path(&path)?;
    let root = repo.canonicalize().ok()?;
    (path.is_absolute() && !path.starts_with(repo) && !real.starts_with(root)).then_some(path)
}

pub(crate) fn run(
    program: &Path,
    args: &[&str],
    data: &[u8],
    timeout: u64,
) -> Result<std::process::Output, String> {
    let temp = temporary_directory().map_err(|e| e.to_string())?;
    let mut cmd = environment::program_command(program);
    cmd.args(args)
        .current_dir(temp.path())
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(std::process::Stdio::null());
    if let Some(path) = environment::path() {
        cmd.env("PATH", path);
    }
    environment::detach(&mut cmd);
    environment::own_group(&mut cmd);
    let ran = process::run(cmd, data, None, Some(Duration::from_secs(timeout)))
        .map_err(|e| e.to_string())?;
    if ran.timed_out {
        return Err("The tool timed out.".into());
    }
    Ok(ran.output)
}

pub(crate) mod cliff;
pub const CLIFF: &str = "git-cliff";
pub(crate) mod preview;
pub mod structural;
pub use preview::temporary_directory;
pub mod absorb;
pub mod deployment;
pub const FTP: &str = "git-ftp";
pub const ABSORB: &str = "git-absorb";
pub mod secrets;
pub const BETTERLEAKS: &str = "betterleaks";
pub const MERGIRAF: &str = "mergiraf";
pub const DIFFTASTIC: &str = "difftastic";
pub mod sizer;
pub const SIZER: &str = "git-sizer";
pub const LFS: &str = "git-lfs";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Actionlint,
    Lfs,
    Sizer,
    Cliff,
    Difftastic,
    Mergiraf,
    Betterleaks,
    Absorb,
    Ftp,
}

impl Tool {
    pub fn name(self) -> &'static str {
        match self {
            Self::Actionlint => ACTIONLINT,
            Self::Lfs => LFS,
            Self::Sizer => SIZER,
            Self::Cliff => CLIFF,
            Self::Difftastic => DIFFTASTIC,
            Self::Mergiraf => MERGIRAF,
            Self::Betterleaks => BETTERLEAKS,
            Self::Absorb => ABSORB,
            Self::Ftp => FTP,
        }
    }
    pub fn manual(self) -> &'static str {
        match self {
            Self::Actionlint => MANUAL,
            Self::Ftp => "https://github.com/git-ftp/git-ftp/blob/master/INSTALL.md",
            Self::Absorb => "https://github.com/tummychow/git-absorb#installation",
            Self::Lfs => "https://github.com/git-lfs/git-lfs/blob/main/INSTALLING.md",
            Self::Betterleaks => "https://github.com/betterleaks/betterleaks#installation",
            Self::Mergiraf => "https://mergiraf.org/installation.html",
            Self::Difftastic => "https://difftastic.wilfred.me.uk/installation.html",
            Self::Cliff => "https://git-cliff.org/docs/installation/",
            Self::Sizer => "https://github.com/github/git-sizer#getting-started",
        }
    }
    pub fn check(self, repo: &Path) -> Result<Option<Installed>, String> {
        let executable = if self == Self::Difftastic {
            "difft"
        } else {
            self.name()
        };
        let Some(path) = available(executable, repo) else {
            return Ok(None);
        };
        let flag = match self {
            Self::Actionlint => "-version",
            Self::Lfs => "version",
            Self::Sizer
            | Self::Cliff
            | Self::Difftastic
            | Self::Mergiraf
            | Self::Betterleaks
            | Self::Absorb
            | Self::Ftp => "--version",
        };
        let result = run(&path, &[flag], &[], 8)?;
        let version = String::from_utf8_lossy(&result.stdout)
            .lines()
            .next()
            .unwrap_or("")
            .trim()
            .to_string();
        if !result.status.success()
            || (self == Self::Ftp && !version.starts_with("git-ftp version "))
            || version.is_empty()
            || version.len() > 160
            || version.chars().any(char::is_control)
        {
            return Err(format!(
                "Could not identify {}. Check the installed executable.",
                self.name()
            ));
        }
        // A binary built with go install can omit the release number.
        let version = if self == Self::Sizer && version == "git-sizer build" {
            "git-sizer (version unavailable)".into()
        } else {
            version
        };
        Ok(Some(Installed { path, version }))
    }
}

#[cfg(target_os = "macos")]
const INSTALL: &[&str] = &["brew", "install", "actionlint"];
#[cfg(windows)]
const INSTALL: &[&str] = &[
    "winget",
    "install",
    "--id",
    "rhysd.actionlint",
    "--exact",
    "--source",
    "winget",
];
#[cfg(not(any(target_os = "macos", windows)))]
const INSTALL: &[&str] = &[
    "go",
    "install",
    "github.com/rhysd/actionlint/cmd/actionlint@latest",
];

#[cfg(windows)]
const LFS_INSTALL: &[&str] = &[
    "winget",
    "install",
    "--id",
    "GitHub.GitLFS",
    "--exact",
    "--source",
    "winget",
];
#[cfg(not(windows))]
const LFS_INSTALL: &[&str] = &["brew", "install", "git-lfs"];

#[cfg(target_os = "macos")]
const SIZER_INSTALL: &[&str] = &["brew", "install", "git-sizer"];
#[cfg(not(target_os = "macos"))]
const SIZER_INSTALL: &[&str] = &["go", "install", "github.com/github/git-sizer@v1.5.0"];

impl Tool {
    fn command(self) -> &'static [&'static str] {
        match self {
            Self::Actionlint => INSTALL,
            #[cfg(target_os = "macos")]
            Self::Ftp => &["brew", "install", "git-ftp"],
            #[cfg(not(target_os = "macos"))]
            Self::Ftp => &[],
            #[cfg(target_os = "macos")]
            Self::Absorb => &["brew", "install", "git-absorb"],
            #[cfg(not(target_os = "macos"))]
            Self::Absorb => &[
                "cargo",
                "install",
                "git-absorb",
                "--locked",
                "--version",
                "0.9.0",
            ],
            #[cfg(target_os = "macos")]
            Self::Betterleaks => &["brew", "install", "betterleaks"],
            #[cfg(not(target_os = "macos"))]
            Self::Betterleaks => &[
                "go",
                "install",
                "github.com/betterleaks/betterleaks/v2@v2.0.3",
            ],
            Self::Lfs => LFS_INSTALL,
            Self::Sizer => SIZER_INSTALL,
            #[cfg(target_os = "macos")]
            Self::Mergiraf => &["brew", "install", "mergiraf"],
            #[cfg(not(target_os = "macos"))]
            Self::Mergiraf => &[
                "cargo",
                "install",
                "mergiraf",
                "--locked",
                "--version",
                "0.20.0",
            ],
            #[cfg(target_os = "macos")]
            Self::Difftastic => &["brew", "install", "difftastic"],
            #[cfg(not(target_os = "macos"))]
            Self::Difftastic => &[
                "cargo",
                "install",
                "difftastic",
                "--locked",
                "--version",
                "0.72.0",
            ],
            #[cfg(target_os = "macos")]
            Self::Cliff => &["brew", "install", "git-cliff"],
            #[cfg(not(target_os = "macos"))]
            Self::Cliff => &[
                "cargo",
                "install",
                "git-cliff",
                "--locked",
                "--version",
                "2.14.2",
            ],
        }
    }
    pub fn installer(self) -> String {
        self.command().join(" ")
    }
    pub fn install(self, repo: &Path) -> Result<Option<Installed>, String> {
        let args = self.command();
        let Some(program) = args.first() else {
            return Err("Follow the manual installation guide and check again.".into());
        };
        let path = available(program, repo).ok_or_else(|| {
            format!(
                "{} is unavailable. Follow the manual installation guide.",
                args[0]
            )
        })?;
        if !run(&path, &args[1..], &[], 300)?.status.success() {
            return Err(
                "Installation failed. Follow the manual installation guide and check again.".into(),
            );
        }
        self.check(repo)
    }
}
