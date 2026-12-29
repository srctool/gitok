//! Workspace, proyek terakhir, dan favorit pengguna di `projects.json`.

use crate::i18n::settings as messages;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::storage;

const FILE: &str = "projects.json";
/// Selain favorit, yang lebih lama dari ini dilupakan.
const REMEMBERED: usize = 15;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Entry {
    pub(crate) path: PathBuf,
    #[serde(default)]
    pub(crate) is_favorite: bool,
    /// Milik versi Gitok lain. Disimpan kembali apa adanya.
    #[serde(flatten)]
    others: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct SavedWorkspace {
    pub(crate) name: String,
    pub(crate) roots: Vec<PathBuf>,
    #[serde(flatten)]
    others: Map<String, Value>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Content {
    /// Yang terakhir dibuka lebih dulu.
    projects: Vec<Entry>,
    workspaces: Vec<SavedWorkspace>,
    last_workspace: Option<String>,
    #[serde(flatten)]
    others: Map<String, Value>,
}

#[derive(Default)]
pub(crate) struct Projects {
    /// `None` bila tidak ada tempat untuk menyimpannya.
    folder: Option<PathBuf>,
    content: Content,
}

impl Projects {
    /// Baca dari `folder`. Bila isinya tidak bisa dipakai, daftarnya kosong, dan
    /// alasannya ikut dikembalikan.
    pub(crate) fn load(folder: Option<PathBuf>) -> (Self, Option<String>) {
        let read = folder.as_deref().map(|folder| {
            storage::read(folder, FILE).map_err(|error| {
                let file = folder.join(FILE);
                messages::read_projects(error, &file)
            })
        });
        let (content, problem) = match read.unwrap_or_else(|| Ok(Content::default())) {
            Ok(content) => (content, None),
            Err(problem) => (Content::default(), Some(problem)),
        };
        (Self { folder, content }, problem)
    }

    /// Yang terakhir dibuka lebih dulu.
    pub(crate) fn all(&self) -> &[Entry] {
        &self.content.projects
    }

    pub(crate) fn refresh_workspaces(&mut self) {
        let Some(folder) = self.folder.as_deref() else {
            return;
        };
        if let Ok(latest) = storage::read::<Content>(folder, FILE) {
            self.content.workspaces = latest.workspaces;
            self.content.last_workspace = latest.last_workspace;
        }
    }

    pub(crate) fn workspaces(&self) -> &[SavedWorkspace] {
        &self.content.workspaces
    }

    pub(crate) fn last_workspace(&self) -> Option<&SavedWorkspace> {
        let last = self.content.last_workspace.as_ref()?;
        self.workspaces()
            .iter()
            .find(|item| item.name == *last && !item.roots.is_empty())
    }

    /// Hanya ganti versi yang ditinjau pengguna. Jendela lain bisa saja
    /// menambah atau mengubah workspace selama dialognya terbuka.
    pub(crate) fn save_workspace(
        &mut self,
        previous: Option<&SavedWorkspace>,
        name: &str,
        roots: &[PathBuf],
    ) -> Result<SavedWorkspace, String> {
        let name = name.trim();
        if name.is_empty() || name.contains(char::is_control) {
            return Err(messages::WORKSPACE_NAME.into());
        }
        if roots.is_empty() || roots.iter().any(|path| !path.is_absolute()) {
            return Err(messages::CHOOSE_REPOSITORY.into());
        }
        let mut seen = std::collections::HashSet::new();
        let roots = roots
            .iter()
            .filter(|path| seen.insert(*path))
            .cloned()
            .collect();
        let saved = SavedWorkspace {
            name: name.into(),
            roots,
            others: previous.map(|item| item.others.clone()).unwrap_or_default(),
        };
        self.change(|content| {
            let workspaces = &mut content.workspaces;
            if let Some(original) = previous {
                let index = workspaces
                    .iter()
                    .position(|item| item == original)
                    .ok_or(messages::REOPEN_WORKSPACE)?;
                workspaces.remove(index);
            }
            let key = name.to_lowercase();
            if workspaces
                .iter()
                .any(|item| item.name.to_lowercase() == key)
            {
                return Err(messages::DUPLICATE_WORKSPACE.into());
            }
            workspaces.insert(0, saved.clone());
            content.last_workspace = Some(saved.name.clone());
            Ok(())
        })?;
        Ok(saved)
    }

    pub(crate) fn opened_workspace(&mut self, workspace: &SavedWorkspace) -> Result<(), String> {
        self.change(|content| {
            if !content.workspaces.contains(workspace) {
                return Err(messages::REOPEN_PROJECTS.into());
            }
            content.last_workspace = Some(workspace.name.clone());
            Ok(())
        })
    }

    /// Yang terakhir dibuka.
    pub(crate) fn last(&self) -> Option<&Path> {
        self.all().first().map(|entry| entry.path.as_path())
    }

    /// `path` baru saja dibuka, mungkin sebagai pengganti letak lamanya.
    /// Pengguna tidak memintanya, jadi kegagalan menyimpannya tidak disebut:
    /// daftarnya tetap berlaku sampai Gitok ditutup.
    pub(crate) fn opened(&mut self, path: &Path, replaces: Option<&Path>) {
        let change = |projects: &mut Vec<Entry>| {
            let is_same = |entry: &Entry| entry.path == path || Some(&*entry.path) == replaces;
            let known = projects.iter().filter(|entry| is_same(entry));
            let is_favorite = known.clone().any(|entry| entry.is_favorite);
            let others = known.map(|entry| entry.others.clone()).next();
            projects.retain(|entry| !is_same(entry));
            let entry = Entry {
                path: path.to_owned(),
                is_favorite,
                others: others.unwrap_or_default(),
            };
            projects.insert(0, entry);
            let mut others = 0;
            projects.retain(|entry| {
                others += usize::from(!entry.is_favorite);
                entry.is_favorite || others <= REMEMBERED
            });
        };
        if self
            .change(|content| {
                content.last_workspace = None;
                change(&mut content.projects);
                Ok(())
            })
            .is_err()
        {
            self.content.last_workspace = None;
            change(&mut self.content.projects);
        }
    }

    pub(crate) fn set_favorite(&mut self, path: &Path, is_favorite: bool) -> Result<(), String> {
        self.change(|content| {
            for entry in content
                .projects
                .iter_mut()
                .filter(|entry| entry.path == path)
            {
                entry.is_favorite = is_favorite;
            }
            Ok(())
        })
    }

    /// Hanya dari daftar; foldernya tidak disentuh.
    pub(crate) fn forget(&mut self, path: &Path) -> Result<(), String> {
        self.change(|content| {
            content.projects.retain(|entry| entry.path != path);
            Ok(())
        })
    }

    /// Yang gagal disimpan tidak berlaku.
    fn change(
        &mut self,
        change: impl FnOnce(&mut Content) -> Result<(), String>,
    ) -> Result<(), String> {
        let folder = self.folder.as_deref();
        let folder = folder.ok_or_else(|| messages::save_projects(messages::UNKNOWN_FOLDER))?;
        // Gitok yang lain bisa sudah mengubahnya sejak dibaca di sini.
        let mut content: Content = storage::read(folder, FILE).map_err(messages::save_projects)?;
        change(&mut content)?;
        storage::write(folder, FILE, &content).map_err(messages::save_projects)?;
        self.content = content;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn load(folder: &Path) -> Projects {
        let (projects, problem) = Projects::load(Some(folder.to_owned()));
        assert_eq!(problem, None);
        projects
    }

    /// Misalnya "a* b", dengan bintang untuk favorit.
    fn listed(projects: &Projects) -> String {
        let all = projects.all().iter().map(|entry| {
            let star = if entry.is_favorite { "*" } else { "" };
            format!("{}{star}", entry.path.display())
        });
        all.collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn the_latest_project_comes_first_next_time() {
        let temp = tempfile::TempDir::new().unwrap();
        let mut projects = load(temp.path());
        assert_eq!(projects.last(), None);
        for path in ["a", "b", "c", "a"] {
            projects.opened(path.as_ref(), None);
        }
        projects.set_favorite("b".as_ref(), true).unwrap();
        assert_eq!(listed(&projects), "a c b*");
        let mut again = load(temp.path());
        assert_eq!(listed(&again), "a c b*");
        assert_eq!(again.last(), Some("a".as_ref()));
        again.forget("a".as_ref()).unwrap();
        // Masih favorit setelah dibuka lagi.
        again.opened("b".as_ref(), None);
        assert_eq!(listed(&load(temp.path())), "b* c");
    }

    #[test]
    fn favorites_are_never_pushed_out() {
        let temp = tempfile::TempDir::new().unwrap();
        let mut projects = load(temp.path());
        projects.opened("favorite".as_ref(), None);
        projects.set_favorite("favorite".as_ref(), true).unwrap();
        for number in 0..REMEMBERED + 5 {
            projects.opened(number.to_string().as_ref(), None);
        }
        assert_eq!(projects.all().len(), REMEMBERED + 1);
        assert!(listed(&projects).ends_with(" 5 favorite*"));
    }

    #[test]
    fn a_moved_project_stays_a_favorite() {
        let temp = tempfile::TempDir::new().unwrap();
        let mut projects = load(temp.path());
        projects.opened("old".as_ref(), None);
        projects.set_favorite("old".as_ref(), true).unwrap();
        projects.opened("other".as_ref(), None);
        projects.opened("new".as_ref(), Some("old".as_ref()));
        assert_eq!(listed(&load(temp.path())), "new* other");
    }

    #[test]
    fn another_window_does_not_lose_its_projects() {
        let temp = tempfile::TempDir::new().unwrap();
        let (mut one, mut two) = (load(temp.path()), load(temp.path()));
        one.opened("a".as_ref(), None);
        two.opened("b".as_ref(), None);
        one.set_favorite("a".as_ref(), true).unwrap();
        assert_eq!(listed(&load(temp.path())), "b a*");
    }

    #[test]
    fn a_broken_file_is_explained_and_left_alone() {
        let temp = tempfile::TempDir::new().unwrap();
        let file = temp.path().join(FILE);
        for broken in ["", "{", r#"{"projects": [3]}"#] {
            fs::write(&file, broken).unwrap();
            let (mut projects, problem) = Projects::load(Some(temp.path().to_owned()));
            assert!(problem.unwrap().contains("could not be read"), "{broken}");
            projects.opened("a".as_ref(), None);
            assert_eq!(listed(&projects), "a", "still usable");
            assert!(projects.set_favorite("a".as_ref(), true).is_err());
            assert_eq!(listed(&projects), "a");
            assert_eq!(fs::read_to_string(&file).unwrap(), broken);
        }
    }

    #[test]
    fn what_another_version_wrote_is_kept() {
        let temp = tempfile::TempDir::new().unwrap();
        let file = temp.path().join(FILE);
        let text = r#"{"groups": 2, "projects": [{"path": "a", "color": "blue"}]}"#;
        fs::write(&file, text).unwrap();
        load(temp.path()).opened("a".as_ref(), None);
        let saved: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(saved["groups"], 2);
        assert_eq!(saved["projects"][0]["color"], "blue");
    }

    #[test]
    fn a_saved_workspace_reopens_with_its_new_name_and_distinct_members() {
        let temp = tempfile::tempdir().unwrap();
        let a = temp.path().join("first");
        let b = temp.path().join("second");
        let mut projects = load(temp.path());
        projects.opened(&a, None);
        projects.set_favorite(&a, true).unwrap();
        let original = projects
            .save_workspace(None, " Team ", &[a.clone(), b.clone(), a.clone()])
            .unwrap();
        assert_eq!(original.name, "Team");
        assert_eq!(original.roots, [a.clone(), b.clone()]);
        assert_eq!(load(temp.path()).last_workspace(), Some(&original));
        let renamed = projects
            .save_workspace(Some(&original), "Client", std::slice::from_ref(&b))
            .unwrap();
        let mut again = load(temp.path());
        assert_eq!(again.workspaces(), std::slice::from_ref(&renamed));
        assert!(again.all()[0].is_favorite);
        again.opened(&b, None);
        assert!(load(temp.path()).last_workspace().is_none());
        again.opened_workspace(&renamed).unwrap();
        assert_eq!(load(temp.path()).last_workspace(), Some(&renamed));
    }

    #[test]
    fn duplicate_empty_and_stale_workspace_edits_leave_the_file_alone() {
        let temp = tempfile::tempdir().unwrap();
        let roots = [temp.path().join("repo")];
        let mut projects = load(temp.path());
        let team = projects.save_workspace(None, "Team", &roots).unwrap();
        let mut other = load(temp.path());
        other.save_workspace(Some(&team), "Team A", &roots).unwrap();
        let file = temp.path().join(FILE);
        let before = fs::read(&file).unwrap();
        assert!(projects.save_workspace(None, " team A ", &roots).is_err());
        assert!(projects.save_workspace(None, " ", &roots).is_err());
        assert!(projects.save_workspace(None, "Empty", &[]).is_err());
        assert!(
            projects
                .save_workspace(Some(&team), "Team B", &roots)
                .is_err()
        );
        assert_eq!(fs::read(file).unwrap(), before);
    }
}
