//! Snapshot lokal selama operasi. Kunci terpisah dari JSON yang diganti atomik.
//! Proses lain hanya dapat mengambil snapshot setelah pemiliknya berhenti.
use super::{Gitok, Pending, Session, folders, storage};
use crate::app::{
    notice::{Kind, Notice},
    push_check::PushCheck,
    queue::Action,
};
use crate::i18n::{job_keys, operations, sessions as messages};
use gitok_core::{PushCheckpoint, Workspace};
use gpui_kit::{Context, Window};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, hash_map::DefaultHasher},
    fs::{self, File},
    hash::{Hash, Hasher},
    io,
    path::{Path, PathBuf},
};
use tempfile::TempDir;

const FILE: &str = "pending.json";

#[derive(Serialize, Deserialize, PartialEq)]
struct Snapshot {
    session: Session,
    jobs: Vec<String>,
    heads: HashMap<PathBuf, Option<String>>,
    #[serde(default)]
    pushes: HashMap<PathBuf, PushCheckpoint>,
}

struct Live {
    // Lepaskan kunci dahulu agar direktori juga bisa dihapus di Windows.
    _owner: File,
    directory: TempDir,
    saved: Snapshot,
}

#[derive(Default)]
pub(in crate::app) struct Recovery(Vec<Live>);

// Hanya untuk menyaring folder. Identitas proyek tetap diperiksa dari JSON.
fn prefix(root: &Path) -> String {
    let mut key = DefaultHasher::new();
    root.hash(&mut key);
    format!("run-{:016x}-", key.finish())
}

impl Live {
    fn start(folder: &Path, saved: Snapshot) -> io::Result<Self> {
        fs::create_dir_all(folder)?;
        let directory = tempfile::Builder::new()
            .prefix(&prefix(&saved.session.root))
            .tempdir_in(folder)?;
        let owner = File::create_new(directory.path().join("owner"))?;
        owner.lock()?;
        storage::write(directory.path(), FILE, &saved)?;
        Ok(Self {
            _owner: owner,
            directory,
            saved,
        })
    }
}

fn take(
    folder: &Path,
    root: &Path,
    workspace: Option<&crate::projects::SavedWorkspace>,
) -> io::Result<Option<Snapshot>> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let prefix = prefix(root);
    let mut candidates = Vec::new();
    let mut invalid = None;
    for entry in entries {
        let entry = entry?;
        if !entry.file_name().to_string_lossy().starts_with(&prefix) || !entry.file_type()?.is_dir()
        {
            continue;
        }
        let dir = entry.path();
        let Ok(owner) = File::options()
            .read(true)
            .write(true)
            .open(dir.join("owner"))
        else {
            continue;
        };
        if owner.try_lock().is_err() {
            continue;
        }
        let path = dir.join(FILE);
        let Ok(metadata) = path.symlink_metadata() else {
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        let saved: Snapshot = match serde_json::from_slice(&fs::read(&path)?) {
            Ok(snapshot) => snapshot,
            Err(error) => {
                owner.unlock()?;
                invalid = Some(io::Error::from(error));
                continue;
            }
        };
        if saved.session.root == root && saved.session.workspace.as_ref() == workspace {
            candidates.push((metadata.modified()?, dir, owner, saved));
        }
    }
    candidates.sort_by_key(|(time, ..)| *time);
    let Some((_, dir, owner, saved)) = candidates.pop() else {
        return invalid.map_or(Ok(None), Err);
    };
    fs::remove_file(dir.join(FILE))?;
    drop(owner);
    let _ = fs::remove_file(dir.join("owner"));
    let _ = fs::remove_dir(dir);
    Ok(Some(saved))
}

impl Gitok {
    pub(in crate::app) fn checkpoint_operations(&mut self, cx: &mut Context<Self>) {
        if self.operations.is_idle() {
            self.recovery.0.clear();
            return;
        }
        self.recovery.0.retain(|live| {
            self.operations
                .active()
                .any(|job| live.saved.heads.contains_key(&job.repo))
        });
        let Some(ws) = self.project.workspace() else {
            return;
        };
        let mut jobs = Vec::new();
        let mut pushes = HashMap::new();
        for job in self
            .operations
            .active()
            .filter(|job| ws.find(&job.repo).is_some())
        {
            jobs.push(format!("{} · {}", job.action.name(), job.repo.display()));
            let saved = match &job.action {
                Action::Push(target) => PushCheckpoint::capture(target),
                Action::SmartSync(plan, index) => plan.steps[*index]
                    .push_target()
                    .and_then(|target| PushCheckpoint::capture(&target)),
                _ => None,
            };
            if let Some(saved) = saved {
                pushes.insert(job.repo.clone(), saved);
            }
        }
        if jobs.is_empty() {
            return;
        }
        jobs.sort();
        let Ok(session) = self.capture_session(String::new(), cx) else {
            return;
        };
        let heads = ws
            .repos
            .iter()
            .map(|r| {
                (
                    r.path.clone(),
                    r.status().and_then(|s| s.branch.oid.clone()),
                )
            })
            .collect();
        let saved = Snapshot {
            session,
            jobs,
            heads,
            pushes,
        };
        let result = if let Some(live) = self.recovery.0.iter_mut().find(|item| {
            item.saved.session.root == saved.session.root
                && item.saved.session.workspace == saved.session.workspace
        }) {
            if live.saved == saved {
                return;
            }
            storage::write(live.directory.path(), FILE, &saved).map(|()| live.saved = saved)
        } else {
            let Some(folder) = folders::settings() else {
                return;
            };
            Live::start(&folder.join("recovery"), saved).map(|live| self.recovery.0.push(live))
        };
        if let Err(error) = result {
            self.notice = Some(messages::recovery_save_error(error).into());
        }
    }

    pub(in crate::app) fn recover_interrupted(
        &mut self,
        ws: &Workspace,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(folder) = folders::settings() else {
            return;
        };
        let mut saved = match take(
            &folder.join("recovery"),
            &ws.root().path,
            self.project.saved.as_ref(),
        ) {
            Ok(Some(saved)) => saved,
            Ok(None) => return,
            Err(error) => {
                self.notice = Some(messages::recovery_read_error(error).into());
                return;
            }
        };
        // HEAD bisa berpindah tanpa nama branch berubah.
        let mut changed = Vec::new();
        for (path, oid) in &saved.heads {
            if let Some(status) = ws.find(path).and_then(|r| r.status())
                && oid != &status.branch.oid
            {
                if let Some(layout) = saved.session.layouts.get_mut(path) {
                    layout.branch_changed();
                }
                changed.push(path.display().to_string());
            }
        }
        saved.session.busy = false;
        self.resume_session(
            Pending {
                session: saved.session,
                replace: HashMap::new(),
            },
            ws,
            window,
            cx,
        );
        changed.sort();
        let mut text = messages::interrupted(&saved.jobs, &changed);
        if let Some(note) = &self.notice {
            text.push('\n');
            text.push_str(&note.text);
        }
        let mut pushes = saved
            .pushes
            .into_iter()
            .filter(|(repo, _)| ws.find(repo).and_then(|node| node.status()).is_some())
            .collect::<Vec<_>>();
        if pushes.is_empty()
            && saved.jobs.iter().any(|job| {
                job.split_once(" · ")
                    .is_some_and(|(key, _)| key == job_keys::PUSH)
            })
        {
            text.push('\n');
            text.push_str(operations::PUSH_TARGET_UNKNOWN);
        }
        // Setiap repo tetap bisa diperiksa dari sidebar. Utamakan tab aktif.
        pushes.sort_by_key(|(path, _)| (self.navigation.repo() == Some(path), path.clone()));
        let mut notice: Notice = text.into();
        for (repo, checkpoint) in pushes {
            let check = PushCheck::interrupted(&repo, checkpoint);
            notice.kind = Kind::Operation {
                repo,
                step: job_keys::PUSH,
                diagnosis: None,
                expanded: false,
                review: None,
                push: Some(Box::new(check)),
            };
            self.project.problems.remember(&notice);
        }
        self.notice = Some(notice);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start(folder: &Path, root: &Path) -> Live {
        Live::start(
            folder,
            Snapshot {
                session: super::super::tests::sample(root, ""),
                jobs: vec!["commit".into()],
                pushes: HashMap::new(),
                heads: HashMap::from([(root.to_owned(), Some("abc".into()))]),
            },
        )
        .unwrap()
    }

    fn interrupt(live: Live) -> PathBuf {
        let path = live.directory.keep();
        // Tes lain dapat melakukan fork serentak dan mewarisi handle sementara.
        live._owner.unlock().unwrap();
        path
    }

    #[test]
    fn live_session_is_private_and_normal_completion_removes_the_snapshot() {
        let dir = tempfile::tempdir().unwrap();
        let root = Path::new("repo");
        let live = start(dir.path(), root);
        let folder = live.directory.path().to_owned();
        assert!(folder.join(FILE).exists());
        assert!(take(dir.path(), root, None).unwrap().is_none());
        drop(live);
        assert!(!folder.exists());
        assert!(take(dir.path(), root, None).unwrap().is_none());
    }

    #[test]
    fn only_the_matching_project_can_consume_an_interrupted_session_once() {
        let dir = tempfile::tempdir().unwrap();
        let root = Path::new("repo");
        interrupt(start(dir.path(), root));
        assert!(
            take(dir.path(), Path::new("other"), None)
                .unwrap()
                .is_none()
        );
        let saved = take(dir.path(), root, None).unwrap().unwrap();
        assert_eq!(saved.session.drafts[root], "draft");
        assert_eq!(saved.jobs, ["commit"]);
        assert!(take(dir.path(), root, None).unwrap().is_none());
    }

    #[test]
    fn legacy_push_without_destination_still_restores_drafts() {
        let dir = tempfile::tempdir().unwrap();
        let root = Path::new("repo");
        let file = interrupt(start(dir.path(), root)).join(FILE);
        let mut data: serde_json::Value =
            serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        data.as_object_mut().unwrap().remove("pushes");
        data["jobs"] = serde_json::json!(["push · repo"]);
        fs::write(file, serde_json::to_vec(&data).unwrap()).unwrap();
        let saved = take(dir.path(), root, None).unwrap().unwrap();
        assert!(saved.pushes.is_empty());
        assert_eq!(saved.session.drafts[root], "draft");
    }

    #[test]
    fn damaged_data_does_not_hide_a_valid_snapshot_or_get_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let root = Path::new("repo");
        let bad = interrupt(start(dir.path(), root)).join(FILE);
        fs::write(&bad, b"{").unwrap();
        interrupt(start(dir.path(), root));
        assert!(take(dir.path(), root, None).unwrap().is_some());
        assert!(take(dir.path(), root, None).is_err());
        assert_eq!(fs::read(bad).unwrap(), b"{");
    }
}
