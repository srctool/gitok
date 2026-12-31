//! Instalasi di samping program yang sedang berjalan. Jangan pernah mengganti
//! folder induk executable, yang bisa juga memuat repo dan data portable.
use super::{Package, Target, Version, download};
use crate::environment;
use std::{
    env, fs,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use tempfile::TempDir;

const PERMISSION: &str =
    "Gitok cannot write to its installation folder. Update it using the original installer.";
const INVALID: &str = "The package is incomplete or does not match this installation.";
const CHANGED: &str = "The installation changed during the download. Restart Gitok and try again.";
const REPLACE: &str =
    "Could not replace the application. Check folder permissions and close other copies of Gitok.";
const RESTORE: &str = "Could not restore all files. Keep Gitok open and recover the previous files from the .gitok-update folder beside the application.";
const NOTICES: [&str; 2] = ["LICENSE", "THIRD-PARTY-NOTICES.txt"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installation {
    target: Target,
    folder: PathBuf,
    program: PathBuf,
}

/// Metadata yang berubah membatalkan persetujuan sebelumnya, bahkan bila
/// nomor versi tetap sama. Pemanggil dapat memperbarui penanda tanpa mengunduh.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrepareError {
    ReleaseChanged(Option<Package>),
    Failed(&'static str),
}

impl From<&'static str> for PrepareError {
    fn from(message: &'static str) -> Self {
        Self::Failed(message)
    }
}

impl Installation {
    /// Jangan mengubah paket milik Flatpak, dpkg, RPM, atau build cargo.
    pub fn detect() -> Option<Self> {
        let exe = env::current_exe().ok()?;
        let parent = exe.parent()?;
        let (target, program) = match (env::consts::OS, env::consts::ARCH) {
            ("macos", "x86_64" | "aarch64") => {
                let bundle = parent.parent()?.parent()?;
                if !exe.ends_with("Gitok.app/Contents/MacOS/gitok") {
                    return None;
                }
                (Target::Mac, bundle.to_owned())
            }
            ("windows", "x86_64") if exe.ends_with("Gitok.exe") => {
                let target = if parent.join("portable").is_file() {
                    Target::Portable
                } else {
                    Target::Windows
                };
                (target, exe.clone())
            }
            ("linux", "x86_64") if env::var_os("FLATPAK_ID").is_none() => {
                if let Some(image) = env::var_os("APPIMAGE") {
                    let mount = PathBuf::from(env::var_os("APPDIR")?);
                    let image = PathBuf::from(image);
                    if exe != mount.join("usr/bin/gitok")
                        || !image.is_absolute()
                        || image.extension()? != "AppImage"
                        || !is_appimage(&image)
                    {
                        return None;
                    }
                    (Target::AppImage, image)
                } else if exe.ends_with("gitok")
                    && parent.join("local.gitok.desktop").is_file()
                    && parent.join("local.gitok.png").is_file()
                {
                    (Target::Linux, exe.clone())
                } else {
                    return None;
                }
            }
            _ => return None,
        };
        if program.is_symlink() {
            return None;
        }
        let folder = program.parent()?.to_owned();
        if matches!(target, Target::Windows | Target::Portable | Target::Linux)
            && !has_notices(&folder)
        {
            return None;
        }
        Some(Self {
            target,
            folder,
            program,
        })
    }

    pub fn target(&self) -> Target {
        self.target
    }

    fn executable(&self) -> PathBuf {
        if self.target == Target::Mac {
            self.program.join("Contents/MacOS/gitok")
        } else {
            self.program.clone()
        }
    }

    /// Berkas lama hanya boleh diganti jika berkas itu bagian paket Gitok.
    fn files(&self) -> Vec<PathBuf> {
        let mut files = match self.target {
            Target::Mac | Target::AppImage => Vec::new(),
            Target::Windows | Target::Portable => NOTICES.into_iter().map(PathBuf::from).collect(),
            Target::Linux => NOTICES
                .into_iter()
                .chain(["local.gitok.desktop", "local.gitok.png"])
                .map(PathBuf::from)
                .collect(),
        };
        files.push(self.program.file_name().unwrap().into());
        files
    }

    pub fn prepare(&self, package: Package, current: Version) -> Result<Prepared, &'static str> {
        self.prepare_confirmed(package, current)
            .map_err(|error| match error {
                PrepareError::ReleaseChanged(_) => "The release changed. Check for updates again.",
                PrepareError::Failed(message) => message,
            })
    }

    /// Periksa lagi paket yang disetujui sebelum meminta berkas rilis.
    pub fn prepare_confirmed(
        &self,
        package: Package,
        current: Version,
    ) -> Result<Prepared, PrepareError> {
        self.prepare_with(package, current, &download::fetch)
    }

    fn prepare_with(
        &self,
        package: Package,
        current: Version,
        transfer: &download::Fetch<'_>,
    ) -> Result<Prepared, PrepareError> {
        if package.target != self.target || package.version <= current {
            return Err(INVALID.into());
        }
        let latest = download::latest_with(current, self.target, transfer)?;
        if latest != Some(package) {
            return Err(PrepareError::ReleaseChanged(latest));
        }
        let stage = tempfile::Builder::new()
            .prefix(".gitok-update-")
            .tempdir_in(&self.folder)
            .map_err(|_| PERMISSION)?;
        // Salinan Gitok lain dapat mengganti paket ketika unduhan berlangsung.
        let prior = fingerprint(&self.executable())?;
        let archive = stage.path().join(package.target.name(package.version));
        package.download(&archive, transfer)?;
        let prepared = self.unpack(stage, &archive, package.version)?;
        if prior != prepared.prior {
            return Err(CHANGED.into());
        }
        Ok(prepared)
    }

    fn unpack(
        &self,
        stage: TempDir,
        archive: &Path,
        version: Version,
    ) -> Result<Prepared, &'static str> {
        let unpacked = stage.path().join("new");
        fs::create_dir(&unpacked).map_err(|_| PERMISSION)?;
        let mut source = unpacked.clone();
        if self.target == Target::AppImage {
            let image = unpacked.join(self.program.file_name().ok_or(INVALID)?);
            if !is_appimage(archive) {
                return Err(INVALID);
            }
            fs::rename(archive, &image).map_err(|_| PERMISSION)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&image, fs::Permissions::from_mode(0o755))
                    .map_err(|_| PERMISSION)?;
            }
        } else {
            let command = match self.target {
                Target::Mac => {
                    let mut ditto = Command::new("/usr/bin/ditto");
                    ditto.args(["-x", "-k"]).arg(archive).arg(&unpacked);
                    ditto
                }
                Target::Windows | Target::Portable => {
                    let root = PathBuf::from(env::var_os("SystemRoot").ok_or(INVALID)?);
                    if !root.is_absolute() {
                        return Err(INVALID);
                    }
                    let mut tar = Command::new(root.join("System32/tar.exe"));
                    tar.arg("-xf").arg(archive).arg("-C").arg(&unpacked);
                    tar
                }
                Target::Linux => {
                    source.push(format!("Gitok-{version}-linux-x86_64"));
                    let mut tar = Command::new("/usr/bin/tar");
                    tar.env_remove("TAR_OPTIONS")
                        .env_remove("GZIP")
                        .arg("-xzf")
                        .arg(archive)
                        .arg("-C")
                        .arg(&unpacked);
                    tar
                }
                Target::AppImage => unreachable!(),
            };
            check_command(command)?;
        }
        let candidate = Self {
            target: self.target,
            folder: source.clone(),
            program: source.join(self.program.file_name().ok_or(INVALID)?),
        };
        if source.is_symlink()
            || candidate.program.is_symlink()
            || !candidate.executable().is_file()
            || candidate.executable().is_symlink()
        {
            return Err(INVALID);
        }
        if self.target == Target::Mac {
            let mut codesign = Command::new("/usr/bin/codesign");
            codesign
                .args(["--verify", "--strict"])
                .arg(&candidate.program);
            check_command(codesign)?;
            for name in NOTICES {
                if !candidate
                    .program
                    .join("Contents/Resources")
                    .join(name)
                    .is_file()
                {
                    return Err(INVALID);
                }
            }
        }
        if matches!(
            self.target,
            Target::Windows | Target::Portable | Target::Linux
        ) && !has_notices(&source)
        {
            return Err(INVALID);
        }
        if (self.target == Target::Portable) != source.join("portable").is_file() {
            return Err(INVALID);
        }
        for file in self.files() {
            let path = source.join(file);
            if path.is_symlink() || (self.target != Target::Mac && !path.is_file()) {
                return Err(INVALID);
            }
        }
        let mut binary = fs::File::open(candidate.executable()).map_err(|_| INVALID)?;
        if !matches_architecture(&mut binary, self.target).unwrap_or(false) {
            return Err(INVALID);
        }
        drop(binary);
        let mut command = candidate.command();
        command.arg("--version");
        let result =
            crate::process::run(command, &[], None, Some(std::time::Duration::from_secs(20)))
                .map_err(|_| INVALID)?;
        if result.timed_out
            || !result.output.status.success()
            || String::from_utf8_lossy(&result.output.stdout).trim()
                != format!("Gitok {version} (local.gitok)")
        {
            return Err(INVALID);
        }
        Ok(Prepared {
            prior: fingerprint(&self.executable())?,
            install: self.clone(),
            source,
            stage,
        })
    }

    fn command(&self) -> Command {
        let mut command = Command::new(self.executable());
        command.current_dir(&self.folder).stdin(Stdio::null());
        if self.target == Target::AppImage {
            for name in ["APPIMAGE", "APPDIR", "ARGV0", "OWD", "LD_LIBRARY_PATH"] {
                command.env_remove(name);
            }
        }
        environment::detach(&mut command);
        environment::own_group(&mut command);
        command
    }
}

// Pastikan LICENSE di folder bersama bukan milik proyek lain.
fn has_notices(folder: &Path) -> bool {
    let Ok(mut notices) = fs::File::open(folder.join(NOTICES[1])) else {
        return false;
    };
    let mut prefix = [0; b"Gitok third-party notices".len()];
    notices.read_exact(&mut prefix).is_ok()
        && &prefix == b"Gitok third-party notices"
        && fs::read(folder.join(NOTICES[0]))
            .is_ok_and(|bytes| bytes == include_bytes!("../../../../LICENSE"))
}

fn is_appimage(path: &Path) -> bool {
    fs::File::open(path)
        .and_then(|mut file| matches_architecture(&mut file, Target::AppImage))
        .unwrap_or(false)
}

// Periksa format executable sebelum menjalankannya. Mac pengguna akhir
// tidak perlu menginstal Command Line Tools untuk memeriksa arsitektur.
fn matches_architecture(file: &mut (impl Read + Seek), target: Target) -> std::io::Result<bool> {
    let mut header = [0; 64];
    file.read_exact(&mut header)?;
    Ok(match target {
        Target::Mac => {
            // FAT_MAGIC, tepat dua fat_arch 20 byte, CPU_TYPE_X86_64 dan CPU_TYPE_ARM64.
            let mut cpus = [header[8..12].to_vec(), header[28..32].to_vec()];
            cpus.sort();
            header.starts_with(&[0xca, 0xfe, 0xba, 0xbe, 0, 0, 0, 2])
                && cpus == [[1, 0, 0, 7], [1, 0, 0, 12]]
        }
        Target::Windows | Target::Portable => {
            let offset = u32::from_le_bytes(header[60..64].try_into().unwrap());
            file.seek(SeekFrom::Start(offset.into()))?;
            let mut pe = [0; 6];
            file.read_exact(&mut pe)?;
            header.starts_with(b"MZ") && pe == *b"PE\0\0\x64\x86"
        }
        Target::Linux | Target::AppImage => {
            header.starts_with(b"\x7fELF\x02\x01")
                && header[18..20] == [62, 0]
                && (target != Target::AppImage || &header[8..11] == b"AI\x02")
        }
    })
}

fn check_command(mut command: Command) -> Result<(), &'static str> {
    environment::detach(&mut command);
    environment::own_group(&mut command);
    command.stdin(Stdio::null());
    let result = crate::process::run(command, &[], None, Some(std::time::Duration::from_secs(90)))
        .map_err(|_| "Could not start the system package verification tools.")?;
    if result.timed_out || !result.output.status.success() {
        return Err(INVALID);
    }
    Ok(())
}

fn fingerprint(path: &Path) -> Result<[u8; 32], &'static str> {
    use sha2::{Digest, Sha256};
    let mut file = fs::File::open(path).map_err(|_| CHANGED)?;
    let mut hash = Sha256::new();
    let mut buffer = [0; 65536];
    loop {
        let n = file.read(&mut buffer).map_err(|_| CHANGED)?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    Ok(hash.finalize().into())
}

pub struct Prepared {
    prior: [u8; 32],
    install: Installation,
    source: PathBuf,
    stage: TempDir,
}

impl Prepared {
    /// Jalankan hanya sesudah konfirmasi pengguna dan pemeriksaan pekerjaan aktif.
    pub fn install(self, project: Option<&Path>) -> Result<(), &'static str> {
        if Installation::detect().as_ref() != Some(&self.install)
            || fingerprint(&self.install.executable())? != self.prior
        {
            return Err(CHANGED);
        }
        let signal = self.stage.path().join("ready");
        self.replace(|install| {
            if install.target == Target::Mac {
                return restart_bundle(install, project, &signal);
            }
            restart(install, project)
        })
    }

    fn replace(
        self,
        restart: impl FnOnce(&Installation) -> Result<(), &'static str>,
    ) -> Result<(), &'static str> {
        let backup = self.stage.path().join("previous");
        fs::create_dir(&backup).map_err(|_| PERMISSION)?;
        let mut moved = Vec::new();
        let attempt = (|| {
            for name in self.install.files() {
                let active = self.install.folder.join(&name);
                let saved = backup.join(&name);
                if active.is_symlink() {
                    return Err(REPLACE);
                }
                let exists = active.try_exists().map_err(|_| REPLACE)?;
                if exists {
                    if active != self.install.program && !active.is_file() {
                        return Err(REPLACE);
                    }
                    fs::rename(&active, &saved).map_err(|_| REPLACE)?;
                }
                moved.push((name.clone(), exists));
                fs::rename(self.source.join(name), active).map_err(|_| REPLACE)?;
            }
            restart(&self.install)
        })();
        if attempt.is_err() {
            let mut restored = true;
            for (name, existed) in moved.into_iter().rev() {
                let active = self.install.folder.join(&name);
                if active.exists() && fs::rename(&active, self.source.join(&name)).is_err() {
                    restored = false;
                    continue;
                }
                if existed && fs::rename(backup.join(name), active).is_err() {
                    restored = false;
                }
            }
            if !restored {
                let _ = self.stage.keep();
                return Err(RESTORE);
            }
        }
        attempt
    }
}

const START_FAILED: &str =
    "The new version could not open a window. The previous version was restored.";
const READY: &str = "Gitok window ready";

/// LaunchServices mengaktifkan bundle baru. -n wajib karena Gitok lama
/// masih hidup dan harus tetap tersedia bila jendela baru gagal terbuka.
fn bundle_command(install: &Installation, signal: &Path) -> Command {
    let mut command = Command::new("/usr/bin/open");
    command
        .arg("-n")
        .arg("--stdout")
        .arg(signal)
        .arg(&install.program)
        .args(["--args", "--gitok-updated"]);
    command
}

fn restart_bundle(
    install: &Installation,
    project: Option<&Path>,
    signal: &Path,
) -> Result<(), &'static str> {
    use std::time::{Duration, Instant};
    let mut command = bundle_command(install, signal);
    if let Some(folder) = project.filter(|p| p.is_absolute() && p.is_dir()) {
        command.arg(folder);
    }
    check_command(command).map_err(|_| START_FAILED)?;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(30) {
        if ready_file(signal) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err(START_FAILED)
}

fn ready_file(signal: &Path) -> bool {
    let Ok(file) = fs::File::open(signal) else {
        return false;
    };
    let mut line = String::new();
    file.take(4096).read_to_string(&mut line).is_ok()
        && line.ends_with('\n')
        && line.lines().any(|s| s == READY)
}

/// Hanya anggap berhasil setelah versi baru membuka jendela. Jangan
/// menjalankan dua salinan setelah timeout.
fn restart(install: &Installation, project: Option<&Path>) -> Result<(), &'static str> {
    use std::{
        io::{BufRead, BufReader},
        sync::mpsc,
        thread,
        time::Duration,
    };
    let mut command = install.command();
    command
        .arg("--gitok-updated")
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if let Some(folder) = project.filter(|p| p.is_absolute() && p.is_dir()) {
        command.arg(folder);
    }
    let mut child = environment::hearing_signals(|| command.spawn()).map_err(|_| START_FAILED)?;
    let output = child.stdout.take().unwrap();
    let (sender, receiver) = mpsc::sync_channel(1);
    thread::spawn(move || {
        for line in BufReader::new(output.take(4096))
            .lines()
            .map_while(Result::ok)
        {
            if line == READY {
                let _ = sender.send(());
                break;
            }
        }
    });
    if receiver.recv_timeout(Duration::from_secs(30)).is_ok()
        && matches!(child.try_wait(), Ok(None))
    {
        return Ok(());
    }
    if !matches!(child.try_wait(), Ok(Some(_))) {
        let _ = child.kill();
        let _ = child.wait();
    }
    Err(START_FAILED)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(target: Target) -> (TempDir, Prepared) {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("installation with spaces");
        fs::create_dir(&folder).unwrap();
        let program = folder.join(match target {
            Target::Mac => "Gitok.app",
            Target::Windows | Target::Portable => "Gitok.exe",
            Target::Linux => "gitok",
            Target::AppImage => "Gitok.AppImage",
        });
        let install = Installation {
            target,
            folder,
            program,
        };
        let stage = tempfile::tempdir_in(&install.folder).unwrap();
        let source = stage.path().join("new");
        fs::create_dir(&source).unwrap();
        for (dir, contents) in [(&install.folder, b"old"), (&source, b"new")] {
            for name in install.files() {
                let mut path = dir.join(name);
                if target == Target::Mac {
                    fs::create_dir(&path).unwrap();
                    path.push("Contents/MacOS/gitok");
                    fs::create_dir_all(path.parent().unwrap()).unwrap();
                }
                fs::write(path, contents).unwrap();
            }
        }
        fs::create_dir(install.folder.join("data")).unwrap();
        fs::write(install.folder.join("data/settings.json"), "my preferences").unwrap();
        if target == Target::Portable {
            fs::write(install.folder.join("portable"), "").unwrap();
        }
        (
            root,
            Prepared {
                prior: fingerprint(&install.executable()).unwrap(),
                install,
                source,
                stage,
            },
        )
    }

    fn verify(install: &Installation, content: &str) {
        for name in install.files() {
            let mut file = install.folder.join(name);
            if install.target == Target::Mac {
                file.push("Contents/MacOS/gitok");
            }
            assert_eq!(fs::read_to_string(file).unwrap(), content);
        }
        assert_eq!(
            fs::read_to_string(install.folder.join("data/settings.json")).unwrap(),
            "my preferences"
        );
        if install.target == Target::Portable {
            assert!(install.folder.join("portable").is_file());
        }
    }

    #[test]
    fn launch_services_requires_an_independent_window_and_a_complete_signal() {
        let (_root, prepared) = fixture(Target::Mac);
        let signal = prepared.stage.path().join("ready");
        let command = bundle_command(&prepared.install, &signal);
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            [
                std::ffi::OsStr::new("-n"),
                std::ffi::OsStr::new("--stdout"),
                signal.as_os_str(),
                prepared.install.program.as_os_str(),
                std::ffi::OsStr::new("--args"),
                std::ffi::OsStr::new("--gitok-updated"),
            ]
        );
        assert!(!ready_file(&signal));
        for text in ["", "Gitok window ready", "Unexpected Gitok window ready\n"] {
            fs::write(&signal, text).unwrap();
            assert!(!ready_file(&signal));
        }
        fs::write(&signal, "Gitok window ready\n").unwrap();
        assert!(ready_file(&signal));
    }

    #[test]
    fn package_architecture_must_match_the_requested_platform() {
        use std::io::Cursor;
        let valid = |header: &[u8], target| {
            matches_architecture(&mut Cursor::new(header), target).unwrap_or(false)
        };
        let mut bytes = [0; 80];
        bytes[..6].copy_from_slice(b"\x7fELF\x02\x01");
        bytes[18] = 62;
        assert!(valid(&bytes, Target::Linux));
        assert!(!valid(&bytes, Target::AppImage));
        bytes[8..11].copy_from_slice(b"AI\x02");
        assert!(valid(&bytes, Target::AppImage));
        bytes[18] = 183;
        assert!(!valid(&bytes, Target::Linux));
        assert!(!valid(&bytes, Target::AppImage));
        let mut pe = [0; 80];
        pe[..2].copy_from_slice(b"MZ");
        pe[60] = 64;
        pe[64..70].copy_from_slice(b"PE\0\0\x64\x86");
        assert!(valid(&pe, Target::Portable));
        assert!(valid(&pe, Target::Windows));
        pe[68] = 0x4c;
        assert!(!valid(&pe, Target::Windows));
        let mut fat = [0; 64];
        fat[..12].copy_from_slice(&[0xca, 0xfe, 0xba, 0xbe, 0, 0, 0, 2, 1, 0, 0, 7]);
        fat[28..32].copy_from_slice(&[1, 0, 0, 12]);
        assert!(valid(&fat, Target::Mac));
        fat[31] = 7;
        assert!(!valid(&fat, Target::Mac));
        assert!(!valid(b"short", Target::Linux));
    }

    #[test]
    fn failed_restart_restores_every_file_including_notices() {
        for target in [
            Target::Mac,
            Target::Windows,
            Target::Portable,
            Target::Linux,
            Target::AppImage,
        ] {
            let (_root, prepared) = fixture(target);
            let install = prepared.install.clone();
            let result = prepared.replace(|new| {
                verify(new, "new");
                Err("could not open window")
            });
            assert_eq!(result, Err("could not open window"));
            verify(&install, "old");
        }
    }

    #[test]
    fn mid_install_failure_preserves_original_files() {
        let (_root, prepared) = fixture(Target::Linux);
        let install = prepared.install.clone();
        fs::remove_file(prepared.source.join("gitok")).unwrap();
        assert_eq!(
            prepared.replace(|_| panic!("never start a partial installation")),
            Err(REPLACE)
        );
        verify(&install, "old");
    }

    #[test]
    fn successful_portable_update_keeps_user_data_and_marker() {
        let (_root, prepared) = fixture(Target::Portable);
        let install = prepared.install.clone();
        prepared.replace(|_| Ok(())).unwrap();
        verify(&install, "new");
    }

    #[test]
    fn rollback_never_cleans_up_the_only_surviving_backup() {
        let (_root, prepared) = fixture(Target::Windows);
        let stage = prepared.stage.path().to_owned();
        let source = prepared.source.clone();
        let result = prepared.replace(|_| {
            fs::create_dir(source.join("Gitok.exe")).unwrap();
            Err("restart failed")
        });
        assert_eq!(result, Err(RESTORE));
        assert_eq!(fs::read(stage.join("previous/Gitok.exe")).unwrap(), b"old");
    }

    fn release_metadata(target: Target, version: Version, size: u64, digest: &str) -> String {
        let name = target.name(version);
        let url = format!("https://github.com/srctool/gitok/releases/download/v{version}/{name}");
        serde_json::json!({
            "tag_name": format!("v{version}"), "draft": false, "prerelease": false,
            "assets": [{"name": name, "state": "uploaded", "size": size,
                "browser_download_url": url, "digest": format!("sha256:{digest}")}]
        })
        .to_string()
    }

    #[test]
    fn stale_offer_never_requests_the_binary() {
        let (_root, prepared) = fixture(Target::Portable);
        let install = prepared.install;
        let current = "1.0.0".parse().unwrap();
        let version = "1.0.1".parse().unwrap();
        let initial = release_metadata(install.target, version, 3, &"aa".repeat(32));
        let changed = release_metadata(install.target, version, 3, &"bb".repeat(32));
        let offer = Package::select(initial.as_bytes(), current, install.target)
            .unwrap()
            .unwrap();
        let newer = release_metadata(
            install.target,
            "1.0.2".parse().unwrap(),
            3,
            &"cc".repeat(32),
        );
        let withdrawn = release_metadata(install.target, current, 3, &"dd".repeat(32));
        for metadata in [changed, newer, withdrawn] {
            let latest = Package::select(metadata.as_bytes(), current, install.target).unwrap();
            assert_ne!(latest, Some(offer));
            let result = install.prepare_with(offer, current, &|url, output, _, _| {
                assert!(url.ends_with("/releases/latest"));
                output.write_all(metadata.as_bytes()).unwrap();
                Ok(())
            });
            assert_eq!(result.err(), Some(PrepareError::ReleaseChanged(latest)));
            verify(&install, "old");
        }
        let offline = install.prepare_with(offer, current, &|_, _, _, _| Err("offline"));
        assert_eq!(offline.err(), Some(PrepareError::Failed("offline")));
        verify(&install, "old");
    }

    #[test]
    fn invalid_download_is_removed_before_installation() {
        let (_root, prepared) = fixture(Target::Linux);
        let install = prepared.install;
        let current = "1.0.0".parse().unwrap();
        let version = "1.0.1".parse().unwrap();
        let meta = release_metadata(install.target, version, 3, &"aa".repeat(32));
        let package = Package::select(meta.as_bytes(), current, install.target)
            .unwrap()
            .unwrap();
        for (bytes, error) in [
            (b"ab".as_slice(), "interrupted"),
            (b"abc", "SHA-256"),
            (b"abcd", "larger"),
        ] {
            let result = install.prepare_with(package, current, &|url, output, _, _| {
                if url.ends_with("/releases/latest") {
                    output.write_all(meta.as_bytes()).unwrap();
                } else {
                    assert_eq!(url, package.url());
                    output.write_all(bytes).unwrap();
                }
                Ok(())
            });
            assert!(matches!(result, Err(PrepareError::Failed(reason)) if reason.contains(error)));
            verify(&install, "old");
            assert!(!fs::read_dir(&install.folder).unwrap().any(|entry| {
                entry
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .starts_with(".gitok-update-")
            }));
        }
    }

    fn trusted_local_package() -> (TempDir, Prepared) {
        // Cargo menjalankan tes dari direktori crate. Runner dan panduan
        // rilis memberikan path relatif terhadap akar workspace.
        let requested = PathBuf::from(env::var_os("GITOK_TEST_ARCHIVE").expect("archive path"));
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(requested);
        let archive = path
            .canonicalize()
            .unwrap_or_else(|error| panic!("Cannot locate {}: {error}", path.display()));
        let version = env!("CARGO_PKG_VERSION").parse().unwrap();
        let target = [
            Target::Mac,
            Target::Windows,
            Target::Portable,
            Target::Linux,
            Target::AppImage,
        ]
        .into_iter()
        .find(|target| archive.file_name().unwrap() == target.name(version).as_str())
        .expect("expected a package matching this build");
        let (root, prepared) = fixture(target);
        let install = prepared.install;
        let name = target.name(version);
        let current = "0.0.0".parse().unwrap();
        let digest = fingerprint(&archive)
            .unwrap()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        let size = fs::metadata(&archive).unwrap().len();
        let url = format!("https://github.com/srctool/gitok/releases/download/v{version}/{name}");
        let metadata = release_metadata(target, version, size, &digest);
        let transfer = |request: &str, output: &mut dyn std::io::Write, limit: u64, _: &str| {
            if request == "https://api.github.com/repos/srctool/gitok/releases/latest" {
                output.write_all(metadata.as_bytes()).unwrap();
            } else {
                assert_eq!(request, url);
                assert_eq!(limit, size);
                std::io::copy(&mut fs::File::open(&archive).unwrap(), output).unwrap();
            }
            Ok(())
        };
        let package = download::latest_with(current, target, &transfer)
            .unwrap()
            .unwrap();
        let valid = install.prepare_with(package, current, &transfer).unwrap();
        (root, valid)
    }

    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "opens a window using a trusted local universal ZIP"]
    fn updated_bundle_opens_and_draws_in_an_isolated_home() {
        let (root, valid) = trusted_local_package();
        verify_updated_window(&root, valid);
    }

    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "downloads the latest public release and opens a signed macOS window"]
    fn published_update_downloads_and_restarts_in_an_isolated_home() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("Temporary Applications");
        let install = Installation {
            target: Target::Mac,
            program: folder.join("Gitok.app"),
            folder,
        };
        let previous = env::var_os("GITOK_TEST_PREVIOUS").expect("trusted older ZIP");
        let mut extract = Command::new("/usr/bin/ditto");
        extract
            .args(["-x", "-k"])
            .arg(previous)
            .arg(&install.folder);
        check_command(extract).unwrap();
        let info = Command::new("/usr/bin/plutil")
            .args(["-extract", "CFBundleShortVersionString", "raw", "-o", "-"])
            .arg(install.program.join("Contents/Info.plist"))
            .output()
            .unwrap();
        assert!(info.status.success());
        let current = std::str::from_utf8(&info.stdout)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let package = download::latest_package(current, Target::Mac)
            .unwrap()
            .expect("a newer public macOS release");
        // Sebelum updater menjalankan --version, cocokkan digest dengan ZIP
        // yang sudah diperiksa terpisah oleh penguji rilis.
        let trusted = PathBuf::from(env::var_os("GITOK_TEST_ARCHIVE").expect("trusted latest ZIP"));
        assert_eq!(
            trusted.file_name().unwrap(),
            Target::Mac.name(package.version()).as_str()
        );
        package.verify(fs::File::open(&trusted).unwrap()).unwrap();
        assert_eq!(
            download::latest_package(package.version(), Target::Mac).unwrap(),
            None
        );
        let prepared = install.prepare_confirmed(package, current).unwrap();
        let mut gatekeeper = Command::new("/usr/sbin/spctl");
        gatekeeper
            .args(["--assess", "--type", "execute"])
            .arg(prepared.source.join("Gitok.app"));
        check_command(gatekeeper).unwrap();
        let expected =
            fingerprint(&prepared.source.join("Gitok.app/Contents/MacOS/gitok")).unwrap();
        assert_ne!(expected, prepared.prior);
        // Uji pemulihan di folder instalasi yang sama sebelum restart nyata.
        let stage = tempfile::tempdir_in(&install.folder).unwrap();
        let rollback = install.unpack(stage, &trusted, package.version()).unwrap();
        assert_eq!(
            rollback.replace(|new| {
                assert_eq!(fingerprint(&new.executable())?, expected);
                Err(START_FAILED)
            }),
            Err(START_FAILED)
        );
        assert_eq!(fingerprint(&install.executable()).unwrap(), prepared.prior);
        verify_updated_window(&root, prepared);
        assert_eq!(fingerprint(&install.executable()).unwrap(), expected);
    }

    #[cfg(target_os = "macos")]
    fn verify_updated_window(root: &TempDir, valid: Prepared) {
        assert_eq!(valid.install.target, Target::Mac);
        let signal = root.path().join("window.log");
        let home = root.path().join("home");
        let repo = root.path().join("test project");
        let settings = home.join("Library/Application Support/local.gitok/settings.json");
        fs::create_dir_all(settings.parent().unwrap()).unwrap();
        let prefs = r#"{"schema_version":1,"diff_theme":"dark"}"#;
        fs::write(&settings, prefs).unwrap();
        assert!(
            Command::new("/usr/bin/git")
                .args(["init", "-q"])
                .arg(&repo)
                .env("HOME", &home)
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .status()
                .unwrap()
                .success()
        );
        valid
            .replace(|new| {
                let launch = bundle_command(new, &signal);
                let mut command = Command::new(launch.get_program());
                command
                    .args(["-W", "--env"])
                    .arg(format!("HOME={}", home.display()))
                    .args(["--env", "GIT_CONFIG_NOSYSTEM=1"])
                    .args(launch.get_args())
                    .arg("--check-window")
                    .arg(&repo);
                check_command(command)?;
                if !ready_file(&signal)
                    || !fs::read_to_string(&signal)
                        .unwrap()
                        .contains("Window drawn.")
                {
                    return Err(START_FAILED);
                }
                Ok(())
            })
            .unwrap();
        assert_eq!(fs::read_to_string(settings).unwrap(), prefs);
    }

    /// Jalankan hanya paket yang dibangun sendiri. Dua peluncuran pada instalasi
    /// yang sama menguji PATH sebelum dan setelah gh tersedia.
    #[test]
    #[ignore = "opens production windows from a trusted local package"]
    fn packaged_window_does_not_require_gh() {
        let (root, prepared) = trusted_local_package();
        prepared
            .replace(|install| {
                check_window_startup(&root, &install.executable());
                Ok(())
            })
            .unwrap();
    }

    #[test]
    #[ignore = "opens production windows from a trusted local installation"]
    fn installed_window_does_not_require_gh() {
        let binary =
            PathBuf::from(env::var_os("GITOK_TEST_INSTALLED_BIN").expect("installed Gitok"));
        assert!(binary.is_absolute() && binary.is_file());
        check_window_startup(&tempfile::tempdir().unwrap(), &binary);
    }

    fn check_window_startup(root: &TempDir, executable: &Path) {
        let home = root.path().join("isolated home");
        let repo = root.path().join("test project");
        let bin = root.path().join("optional tools");
        fs::create_dir(&home).unwrap();
        fs::create_dir(&bin).unwrap();
        let git = environment::find_program("git").unwrap();
        let configure = |cmd: &mut Command| {
            cmd.env("HOME", &home)
                .env("USERPROFILE", &home)
                .env("APPDATA", home.join("Roaming"))
                .env("LOCALAPPDATA", home.join("Local"))
                .env("XDG_CONFIG_HOME", home.join(".config"))
                .env("XDG_DATA_HOME", home.join(".local/share"))
                .env("XDG_CACHE_HOME", home.join(".cache"))
                .env("GIT_CONFIG_GLOBAL", home.join("gitconfig"))
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("TERM", "dumb")
                .env_remove("SHELL")
                .env_remove("GH_TOKEN")
                .env_remove("GITHUB_TOKEN");
        };
        let mut init = Command::new(&git);
        configure(&mut init);
        assert!(
            init.args(["init", "-q"])
                .arg(&repo)
                .status()
                .unwrap()
                .success()
        );
        #[cfg(unix)]
        std::os::unix::fs::symlink(&git, bin.join("git")).unwrap();
        // AppRun resolves its own directory before loading bundled libraries.
        #[cfg(target_os = "linux")]
        if executable.extension().is_some_and(|ext| ext == "AppImage") {
            for tool in ["dirname", "readlink"] {
                let source = environment::find_program(tool).unwrap();
                std::os::unix::fs::symlink(source, bin.join(tool)).unwrap();
            }
        }
        #[cfg(windows)]
        let path = env::join_paths([bin.as_path(), git.parent().unwrap()]).unwrap();
        #[cfg(not(windows))]
        let path = bin.as_os_str().to_owned();
        let called = home.join("gh-called");
        assert!(environment::find_in_path("gh", &path).is_none());
        for available in [false, true] {
            if available {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let gh = bin.join("gh");
                    fs::write(
                        &gh,
                        "#!/bin/sh\necho called > \"$HOME/gh-called\"\nexit 1\n",
                    )
                    .unwrap();
                    fs::set_permissions(gh, fs::Permissions::from_mode(0o755)).unwrap();
                }
                #[cfg(windows)]
                fs::write(
                    bin.join("gh.cmd"),
                    "@echo called > \"%HOME%\\gh-called\"\r\n@exit /b 1\r\n",
                )
                .unwrap();
            }
            assert_eq!(environment::find_in_path("gh", &path).is_some(), available);
            let mut app = Command::new(executable);
            configure(&mut app);
            app.env("PATH", &path).arg("--check-window").arg(&repo);
            environment::detach(&mut app);
            environment::own_group(&mut app);
            let result =
                crate::process::run(app, &[], None, Some(std::time::Duration::from_secs(90)))
                    .unwrap();
            assert!(
                !result.timed_out && result.output.status.success(),
                "window failed with gh={available}"
            );
            assert!(String::from_utf8_lossy(&result.output.stdout).contains("Window drawn."));
            assert!(!called.exists(), "startup unexpectedly called gh");
        }
    }

    #[test]
    #[ignore = "extracts and runs a trusted local package from the release build"]
    fn built_package_verifies_and_rolls_back() {
        let (_root, valid) = trusted_local_package();
        let install = valid.install.clone();
        let result = valid.replace(|updated| {
            assert!(updated.executable().is_file());
            Err("simulate failed restart")
        });
        assert_eq!(result, Err("simulate failed restart"));
        verify(&install, "old");
    }
}
