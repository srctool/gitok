use super::CommitTemplate;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CommitFormat {
    #[default]
    Conventional,
    Gitmoji,
    Plain,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum TemplateId {
    #[default]
    Czg,
    Gitmoji,
    Plain,
    Named(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct CommitTemplates {
    // Keep reading the original single-template fields as the czg preset.
    #[serde(flatten)]
    czg: CommitTemplate,
    gitmoji: CommitTemplate,
    plain: CommitTemplate,
    named: BTreeMap<String, CommitTemplate>,
    pub selected: TemplateId,
    pub use_for_auto_commit: bool,
}

impl Default for CommitTemplates {
    fn default() -> Self {
        Self {
            czg: CommitTemplate::default(),
            gitmoji: CommitTemplate {
                format: CommitFormat::Gitmoji,
                types: "feat ✨, fix 🐛, docs 📝, style 🎨, refactor ♻️, perf ⚡️, test ✅, build 📦, ci 👷, chore 🔧, revert ⏪".into(),
                ..Default::default()
            },
            plain: CommitTemplate {
                format: CommitFormat::Plain,
                ..Default::default()
            },
            named: BTreeMap::new(),
            selected: TemplateId::Czg,
            use_for_auto_commit: false,
        }
    }
}

impl CommitTemplates {
    pub fn ids(&self) -> impl Iterator<Item = TemplateId> + '_ {
        [TemplateId::Czg, TemplateId::Gitmoji, TemplateId::Plain]
            .into_iter()
            .chain(self.named.keys().cloned().map(TemplateId::Named))
    }

    pub fn current(&self) -> &CommitTemplate {
        match &self.selected {
            TemplateId::Czg => &self.czg,
            TemplateId::Gitmoji => &self.gitmoji,
            TemplateId::Plain => &self.plain,
            TemplateId::Named(name) => self.named.get(name).unwrap_or(&self.czg),
        }
    }

    pub fn update(&mut self, template: CommitTemplate) {
        match &self.selected {
            TemplateId::Czg => self.czg = template,
            TemplateId::Gitmoji => self.gitmoji = template,
            TemplateId::Plain => self.plain = template,
            TemplateId::Named(name) => {
                self.named.insert(name.clone(), template);
            }
        }
    }

    pub fn remove_selected(&mut self) {
        if let TemplateId::Named(name) = &self.selected {
            self.named.remove(name);
            self.selected = TemplateId::Czg;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{FILE, Settings};
    use std::{fs, path::Path};

    #[test]
    fn legacy_template_survives_saving_other_templates_and_reopening_the_repo() {
        let dir = tempfile::tempdir().unwrap();
        let repo = Path::new("project");
        let legacy = r##"{"schema_version":1,"templates":{"project":{"types":"ship 🚀, fix","scopes":"api","prefix":"PROJ-","custom":false}},"title_limits":{"project":60}}"##;
        fs::write(dir.path().join(FILE), legacy).unwrap();
        let load = || {
            let (settings, warning) = Settings::load(Some(dir.path().to_owned()));
            assert_eq!(warning, None);
            settings
        };
        let mut settings = load();
        let mut templates = settings.commit_templates(repo);
        let original = templates.current().clone();
        assert_eq!(templates.selected, TemplateId::Czg);
        assert_eq!(original.format, CommitFormat::Conventional);
        assert_eq!(original.types, "ship 🚀, fix");
        assert_eq!(original.scopes, "api");
        assert!(!original.custom);
        assert_eq!(settings.title_limit(repo), 60);
        assert_eq!(fs::read_to_string(dir.path().join(FILE)).unwrap(), legacy);

        templates.selected = TemplateId::Gitmoji;
        let mut release = templates.current().clone();
        assert_eq!(release.format, CommitFormat::Gitmoji);
        release.prefix = "REL-".into();
        templates.selected = TemplateId::Named("Release".into());
        templates.update(release);
        settings.save_guide(repo, 60, &templates).unwrap();

        let mut settings = load();
        let mut restored = settings.commit_templates(repo);
        assert_eq!(restored, templates);
        assert_eq!(restored.current().prefix, "REL-");
        assert_eq!(restored.gitmoji.prefix, "#");
        assert_eq!(
            settings.commit_templates(Path::new("other")),
            CommitTemplates::default()
        );
        restored.remove_selected();
        assert_eq!(restored.current(), &original);
        settings.save_guide(repo, 60, &restored).unwrap();
        assert_eq!(load().commit_templates(repo).ids().count(), 3);
    }
}
