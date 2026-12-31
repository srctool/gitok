//! Ikon sidebar setiap kanal serta ikon dan nomor versi executable Windows.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=CARGO_FEATURE_PRODUCTION");
    let production = env::var_os("CARGO_FEATURE_PRODUCTION").is_some();
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let icon = assets.join(if production {
        "icon.png"
    } else {
        "icon-dev.png"
    });
    println!("cargo:rerun-if-changed={}", icon.display());
    // Sidebar 24 pt pada layar 2×. Siapkan BGRA untuk GPUI sebelum aplikasi dibuka.
    let mut sidebar = image::open(&icon)
        .unwrap_or_else(|error| panic!("Cannot open {}: {error}", icon.display()))
        .resize_exact(48, 48, image::imageops::FilterType::Lanczos3)
        .into_rgba8();
    for pixel in sidebar.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    fs::write(out.join("sidebar.bgra"), sidebar.as_raw()).expect("write sidebar icon");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let name = if production { "Gitok" } else { "Gitok Dev" };
    let icon_name = if production {
        "icon.ico"
    } else {
        "icon-dev.ico"
    };
    let icon = assets.join(icon_name);
    println!("cargo:rerun-if-changed={}", icon.display());

    let version = env::var("CARGO_PKG_VERSION").expect("CARGO_PKG_VERSION");
    let file_version = file_version(&version);
    let copied_icon = out.join(icon_name);
    fs::copy(&icon, &copied_icon).unwrap_or_else(|error| {
        panic!("Could not copy {}: {error}", icon.display());
    });

    let rc = out.join("gitok.rc");
    fs::write(
        &rc,
        format!(
            r#"1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {file_version}
PRODUCTVERSION {file_version}
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904b0"
        BEGIN
            VALUE "FileDescription", "{name}"
            VALUE "FileVersion", "{version}"
            VALUE "InternalName", "gitok"
            VALUE "OriginalFilename", "gitok.exe"
            VALUE "ProductName", "{name}"
            VALUE "ProductVersion", "{version}"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x409, 1200
    END
END
"#,
            icon = icon_name,
        ),
    )
    .expect("Could not write gitok.rc");

    let res = out.join("gitok.res");
    let rc_exe = find_rc();
    let status = Command::new(&rc_exe)
        .current_dir(&out)
        .args(["/nologo", "/fo"])
        .arg(&res)
        .arg(&rc)
        .status()
        .unwrap_or_else(|error| panic!("Could not run {}: {error}", rc_exe.display()));
    if !status.success() {
        panic!("{} failed to compile Windows resources", rc_exe.display());
    }
    println!("cargo:rustc-link-arg-bins={}", res.display());
}

fn file_version(version: &str) -> String {
    let mut parts = version.split('.').map(|part| {
        part.parse::<u16>()
            .unwrap_or_else(|_| panic!("Version must be X.Y.Z, got {version}"))
    });
    let major = parts.next().expect("major");
    let minor = parts.next().expect("minor");
    let patch = parts.next().expect("patch");
    if parts.next().is_some() {
        panic!("Version must be X.Y.Z, got {version}");
    }
    format!("{major},{minor},{patch},0")
}

fn find_rc() -> PathBuf {
    if let Some(explicit) = env::var_os("RC") {
        return PathBuf::from(explicit);
    }
    if let Some(sdk) = env::var_os("WindowsSdkVerBinPath") {
        let candidate = PathBuf::from(sdk).join("x64").join("rc.exe");
        if candidate.is_file() {
            return candidate;
        }
    }
    for kits in [
        r"C:\Program Files (x86)\Windows Kits\10\bin",
        r"C:\Program Files\Windows Kits\10\bin",
    ] {
        if let Some(found) = latest_rc(Path::new(kits)) {
            return found;
        }
    }
    panic!(
        "rc.exe not found. Install the Windows SDK with Visual Studio Build Tools, or set RC to rc.exe."
    );
}

fn latest_rc(kits: &Path) -> Option<PathBuf> {
    let mut versions: Vec<_> = fs::read_dir(kits)
        .ok()?
        .filter_map(|entry| entry.ok())
        .collect();
    versions.sort_by_key(|entry| entry.file_name());
    versions.into_iter().rev().find_map(|entry| {
        let candidate = entry.path().join("x64").join("rc.exe");
        candidate.is_file().then_some(candidate)
    })
}
