use super::{BTreeMap, Deserialize, Path, PathBuf, Serialize, Settings};
use crate::i18n::profiles as text;

/// Profiles are expectations only. Git remains the authority for the
/// effective author and committer, including includeIf and worktree config.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Profiles {
    names: BTreeMap<String, String>,
    repos: BTreeMap<PathBuf, String>,
}

impl Profiles {
    pub(crate) fn active(&self, repo: &Path) -> Option<(&str, &str)> {
        let name = self.repos.get(repo)?;
        Some((name, self.names.get(name)?))
    }
    pub(crate) fn choices(&self) -> impl Iterator<Item = (&str, &str)> {
        self.names
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
    }
    pub(crate) fn assign(&mut self, repo: &Path, name: Option<&str>) -> Result<(), String> {
        if !repo.is_absolute() {
            return Err(text::INVALID.into());
        }
        if let Some(name) = name {
            if !self.names.contains_key(name) {
                return Err(text::INVALID.into());
            }
            self.repos.insert(repo.to_owned(), name.to_owned());
        } else {
            self.repos.remove(repo);
        }
        Ok(())
    }
    pub(crate) fn create(&mut self, repo: &Path, name: &str, identity: &str) -> Result<(), String> {
        let name = name.trim();
        if !repo.is_absolute()
            || name.is_empty()
            || name.chars().any(char::is_control)
            || identity.trim().is_empty()
            || identity.chars().any(char::is_control)
        {
            return Err(text::INVALID.into());
        }
        if self.names.keys().any(|k| k.eq_ignore_ascii_case(name)) {
            return Err(text::DUPLICATE.into());
        }
        self.names.insert(name.into(), identity.into());
        self.assign(repo, Some(name))
    }
    pub(crate) fn in_use(&self, name: &str) -> bool {
        self.repos.values().any(|n| n == name)
    }
    pub(crate) fn forget(&mut self, name: &str) -> Result<(), String> {
        if self.in_use(name) || self.names.remove(name).is_none() {
            return Err(text::IN_USE.into());
        }
        Ok(())
    }
}

impl Settings {
    pub(crate) fn profiles(&self) -> &Profiles {
        &self.content.profiles
    }
    pub(crate) fn save_profiles(
        &mut self,
        before: &Profiles,
        next: Profiles,
    ) -> Result<(), String> {
        if before != self.profiles() {
            return Err(text::CHANGED.into());
        }
        self.save(super::Content {
            profiles: next,
            ..self.content.clone()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn profile_previews_are_scoped_and_never_replace_an_existing_identity() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("work/app"), dir.path().join("personal/app"));
        let load = || Settings::load(Some(dir.path().into())).0;
        let mut settings = load();
        let before = settings.profiles().clone();
        let mut draft = before.clone();
        draft
            .create(&a, " Work ", "Work <work@example.invalid>")
            .unwrap();
        assert!(draft.create(&b, "work", "Other").is_err());
        assert!(draft.create(&b, " ", "Other").is_err());
        assert!(draft.assign(&b, Some("missing")).is_err());
        assert_eq!(load().profiles(), &before);
        settings.save_profiles(&before, draft.clone()).unwrap();
        assert!(settings.save_profiles(&before, before.clone()).is_err());
        let mut settings = load();
        assert_eq!(
            settings.profiles().active(&a),
            Some(("Work", "Work <work@example.invalid>"))
        );
        assert_eq!(settings.profiles().active(&b), None);
        let mut next = draft.clone();
        next.assign(&b, Some("Work")).unwrap();
        next.assign(&a, None).unwrap();
        assert!(next.forget("Work").is_err());
        next.assign(&b, None).unwrap();
        next.forget("Work").unwrap();
        settings.save_profiles(&draft, next).unwrap();
        assert_eq!(load().profiles(), &before);
    }
}
