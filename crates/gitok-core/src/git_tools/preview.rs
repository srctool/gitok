//! Local copies and isolated previews for tools that run on the host.
use std::{
    env,
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
    process::Command,
};

fn flatpak() -> bool {
    cfg!(target_os = "linux") && env::var_os("FLATPAK_ID").is_some()
}

/// Flatpak's /tmp is private to the sandbox. Use the app cache for files
/// passed to host programs, including Git for the conflict preview.
pub fn temporary_directory() -> io::Result<tempfile::TempDir> {
    let mut builder = tempfile::Builder::new();
    builder.prefix("gitok-preview-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    if !flatpak() {
        return builder.tempdir();
    }
    let cache = env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(|| io::Error::other("Flatpak cache unavailable."))?;
    fs::create_dir_all(&cache)?;
    builder.tempdir_in(cache)
}

pub(super) fn host_path(path: &Path) -> Option<PathBuf> {
    // /usr and executables symlinked from it can differ on the host.
    #[cfg(target_os = "linux")]
    if flatpak() {
        use std::os::unix::ffi::OsStrExt as _;
        let output = crate::environment::program_command("/usr/bin/realpath")
            .args(["-e", "-z", "--"])
            .arg(path)
            .output()
            .ok()?;
        let bytes = output.stdout.strip_suffix(&[0])?;
        let real = PathBuf::from(OsStr::from_bytes(bytes));
        return (output.status.success() && real.is_absolute() && !bytes.contains(&0))
            .then_some(real);
    }
    path.canonicalize().ok()
}

pub(crate) fn command(program: &Path, folder: &Path, flags: &[(&str, &str)]) -> Command {
    isolated(program, folder, flags, flatpak())
}

fn isolated(program: &Path, folder: &Path, flags: &[(&str, &str)], host: bool) -> Command {
    // Preserve the bus for flatpak-spawn. Only the preview process should
    // receive the clean environment, including its private HOME and caches.
    let mut cmd = if host {
        let mut wrapper = Command::new("flatpak-spawn");
        let mut dir = std::ffi::OsString::from("--directory=");
        dir.push(folder);
        wrapper
            .args(["--host", "--watch-bus", "--clear-env"])
            .arg(dir);
        wrapper
    } else {
        let mut direct = Command::new(program);
        direct.env_clear();
        for key in ["PATH", "SystemRoot", "WINDIR"] {
            if let Some(value) = env::var_os(key) {
                direct.env(key, value);
            }
        }
        direct
    };
    cmd.current_dir(folder);
    let mut set = |key: &str, value: &OsStr| {
        if host {
            let mut arg = std::ffi::OsString::from(format!("--env={key}="));
            arg.push(value);
            cmd.arg(arg);
        } else {
            cmd.env(key, value);
        }
    };
    for key in [
        "HOME",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
        "XDG_DATA_HOME",
        "XDG_CACHE_HOME",
        "XDG_CONFIG_HOME",
        "TEMP",
        "TMP",
        "TMPDIR",
    ] {
        set(key, folder.as_os_str());
    }
    for &(key, value) in flags {
        set(key, OsStr::new(value));
    }
    if host {
        cmd.arg("--").arg(program);
    }
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passes_private_paths_to_the_host_without_shell_parsing() {
        let path = Path::new("/home/user/gitok preview & samples");
        let tool = Path::new("/usr/bin/difft");
        let cmd = isolated(tool, path, &[("DFT_UNSTABLE", "yes")], true);
        let args: Vec<_> = cmd.get_args().collect();
        assert_eq!(cmd.get_program(), "flatpak-spawn");
        assert!(args.contains(&OsStr::new("--clear-env")));
        assert!(args.contains(&OsStr::new("--env=DFT_UNSTABLE=yes")));
        assert!(args.contains(&OsStr::new("--env=HOME=/home/user/gitok preview & samples")));
        assert!(args.contains(&OsStr::new(
            "--directory=/home/user/gitok preview & samples"
        )));
        assert!(args.ends_with(&[OsStr::new("--"), tool.as_os_str()]));
    }

    #[test]
    fn direct_previews_use_a_private_home_and_remove_copies() {
        let dir = temporary_directory().unwrap();
        let path = dir.path().to_owned();
        let cmd = isolated(Path::new("mergiraf"), &path, &[], false);
        assert_eq!(cmd.get_current_dir(), Some(path.as_path()));
        for key in ["HOME", "XDG_DATA_HOME", "TMPDIR"] {
            assert!(
                cmd.get_envs()
                    .any(|(k, v)| k == key && v == Some(path.as_os_str()))
            );
        }
        fs::write(path.join("base"), "copy").unwrap();
        drop(dir);
        assert!(!path.exists());
    }
}
