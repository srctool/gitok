mod common;
use common::{git, repository, write};
use gitok_core::git_tools::recommendations;
use std::fs;

#[test]
fn recommendations_are_data_only_and_follow_the_checked_out_branch() {
    let config = br#"{
        "schema_version":1,
        "recommended_tools":["actionlint","bogus",/* ignore */"actionlint","git-lfs"],
        "url":"https://example.org/\"//not a comment",
        "install":"never run", // no command support
        "credentials":"ignored"
    }"#;
    let src = repository(&[("gitok.jsonc", config), ("settings.json", b"team data")]);
    let dir = tempfile::tempdir().unwrap();
    let clone = dir.path().join("copy");
    git(
        dir.path(),
        &["clone", "-q", src.path().to_str().unwrap(), "copy"],
    );
    assert_eq!(recommendations(&clone).unwrap(), ["actionlint", "git-lfs"]);
    git(&clone, &["switch", "-qc", "another"]);
    write(
        &clone,
        "gitok.jsonc",
        r#"{"schema_version":1,"recommended_tools":["difftastic"]}"#,
    );
    git(&clone, &["add", "gitok.jsonc"]);
    git(
        &clone,
        &[
            "-c",
            "user.name=test",
            "-c",
            "user.email=test@example.org",
            "commit",
            "-qm",
            "switch tools",
        ],
    );
    assert_eq!(recommendations(&clone).unwrap(), ["difftastic"]);
    git(&clone, &["switch", "-q", "main"]);
    assert_eq!(recommendations(&clone).unwrap(), ["actionlint", "git-lfs"]);
    assert_eq!(fs::read(clone.join("settings.json")).unwrap(), b"team data");
    assert_eq!(git(&clone, &["status", "--porcelain"]), "");
}

#[test]
fn absent_and_invalid_team_files_are_distinct() {
    let tmp = tempfile::tempdir().unwrap();
    assert!(recommendations(tmp.path()).unwrap().is_empty());
    for data in [
        "{",
        r#"{"schema_version":2}"#,
        r#"{"schema_version":1}/*"#,
        r#"{"schema_version":1,"recommended_tools":[null]}"#,
    ] {
        write(tmp.path(), "gitok.jsonc", data);
        assert!(recommendations(tmp.path()).is_err());
    }
}
