mod common;
use common::{git, repository, write};
use gitok_core::{
    git_tools::Tool,
    lfs::{Operation, Status},
};
use sha2::{Digest, Sha256};
use std::{fs, path::Path};

fn lfs(repo: &Path) -> Option<std::path::PathBuf> {
    let installed = Tool::Lfs.check(repo).unwrap()?;
    Some(installed.path)
}

#[test]
fn tracking_cannot_install_hooks_modify_filters_or_overwrite_new_attributes() {
    let tmp = repository(&[("readme", b"start")]);
    let repo = tmp.path();
    let Some(program) = lfs(repo) else {
        return;
    };
    git(repo, &["config", "core.hooksPath", "custom-hooks"]);
    git(repo, &["config", "filter.lfs.clean", "existing-filter"]);
    write(repo, "custom-hooks/pre-push", "user hook");
    let index = git(repo, &["write-tree"]);
    let view = Status::read(repo, &program).unwrap();
    let operation = Status::pattern("*.dat").unwrap();
    assert!(Status::pattern("--lockable").is_err());
    assert!(Status::pattern("../file").is_err());
    assert!(Status::pattern("a\nb").is_err());
    view.apply(repo, &operation).unwrap();
    let next = Status::read(repo, &program).unwrap();
    assert!(next.patterns.contains("*.dat"));
    assert!(
        fs::read_to_string(repo.join(".gitattributes"))
            .unwrap()
            .contains("filter=lfs")
    );
    assert_eq!(git(repo, &["write-tree"]), index);
    write(repo, ".gitattributes", "edited by user\n");
    assert!(next.apply(repo, &operation).is_err());
    assert_eq!(
        fs::read(repo.join(".gitattributes")).unwrap(),
        b"edited by user\n"
    );
    assert_eq!(
        git(repo, &["config", "--local", "filter.lfs.clean"]),
        "existing-filter"
    );
    assert_eq!(
        git(repo, &["config", "--local", "core.hooksPath"]),
        "custom-hooks"
    );
    assert_eq!(
        fs::read(repo.join("custom-hooks/pre-push")).unwrap(),
        b"user hook"
    );
    assert_eq!(fs::read_dir(repo.join("custom-hooks")).unwrap().count(), 1);
    assert!(!repo.join(".git/hooks/post-checkout").exists());
}

#[test]
fn fetch_downloads_exactly_the_reviewed_lfs_object_without_checkout() {
    let bytes = b"sample object";
    let hash = Sha256::digest(bytes)
        .iter()
        .fold(String::new(), |mut out, byte| {
            use std::fmt::Write as _;
            write!(out, "{byte:02x}").unwrap();
            out
        });
    let pointer = format!(
        "version https://git-lfs.github.com/spec/v1\noid sha256:{hash}\nsize {}\n",
        bytes.len()
    );
    let tmp = repository(&[("asset.dat", pointer.as_bytes())]);
    let repo = tmp.path();
    let Some(program) = lfs(repo) else {
        return;
    };
    let bare = tempfile::tempdir().unwrap();
    git(bare.path(), &["init", "--bare", "-q"]);
    let relative = format!("lfs/objects/{}/{}/{}", &hash[..2], &hash[2..4], hash);
    write(bare.path(), &relative, bytes);
    git(
        repo,
        &["remote", "add", "origin", bare.path().to_str().unwrap()],
    );
    let plan = Status::read(repo, &program).unwrap();
    assert_eq!(plan.files[0].name, "asset.dat");
    assert!(!plan.files[0].downloaded);
    assert!(!repo.join(".git").join(&relative).exists());
    plan.apply(repo, &Operation::Fetch(0)).unwrap();
    assert_eq!(fs::read(repo.join(".git").join(relative)).unwrap(), bytes);
    assert_eq!(
        fs::read(repo.join("asset.dat")).unwrap(),
        pointer.as_bytes()
    );
    assert!(Status::read(repo, &program).unwrap().files[0].downloaded);
    assert!(!repo.join(".git/hooks/pre-push").exists());
    git(repo, &["remote", "remove", "origin"]);
    assert!(plan.apply(repo, &Operation::Fetch(0)).is_err());
}
