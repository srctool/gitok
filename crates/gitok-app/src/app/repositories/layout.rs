//! Urutan sidebar sepenuhnya lokal. Operasi Git tetap memakai urutan Workspace.
use super::*;
use crate::i18n::controls;
use crate::i18n::operations as operations_text;
use crate::storage;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

const FILE: &str = "sidebar.json";

#[derive(Default, Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub(in crate::app) struct Layout {
    pub(super) pinned: Vec<PathBuf>,
    pub(in crate::app) folded: HashSet<PathBuf>,
    pub(super) groups: Vec<Group>,
    order: Vec<PathBuf>,
    pub(super) labels: HashMap<PathBuf, Label>,
}

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Debug)]
pub(in crate::app) enum Symbol {
    Star,
    Tag,
    Branch,
    Package,
}

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Debug)]
pub(in crate::app) enum Color {
    Blue,
    Green,
    Amber,
    Red,
}

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Debug)]
pub(in crate::app) struct Label(pub Symbol, pub Color);

impl Label {
    fn title(self) -> String {
        let symbol = match self.0 {
            Symbol::Star => labels::STAR,
            Symbol::Tag => labels::TAG,
            Symbol::Branch => labels::BRANCH,
            Symbol::Package => labels::PACKAGE,
        };
        let color = match self.1 {
            Color::Blue => labels::BLUE,
            Color::Green => labels::GREEN,
            Color::Amber => labels::AMBER,
            Color::Red => labels::RED,
        };
        labels::sidebar_label(color, symbol)
    }

    pub(super) fn icon(self, cx: &App) -> Icon {
        let theme = cx.theme();
        let icon = match self.0 {
            Symbol::Star => IconName::Star,
            Symbol::Tag => IconName::Tag,
            Symbol::Branch => IconName::GitBranch,
            Symbol::Package => IconName::Package,
        };
        let color = match self.1 {
            Color::Blue => theme.info,
            Color::Green => theme.success,
            Color::Amber => theme.warning,
            Color::Red => theme.danger,
        };
        Icon::new(icon).size(theme::ROW_ICON).text_color(color)
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub(super) struct Group {
    pub name: String,
    pub closed: bool,
    pub roots: Vec<PathBuf>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Row {
    Group(usize, Counts),
    Repo(usize),
    Pin(usize),
}

impl Row {
    pub(super) fn index(&self) -> Option<usize> {
        match self {
            Self::Group(..) => None,
            Self::Repo(i) | Self::Pin(i) => Some(*i),
        }
    }
}

#[derive(Clone, PartialEq)]
pub(super) enum Drag {
    Root(PathBuf),
    Group(String),
    Pin(PathBuf),
}

fn reorder<T: PartialEq>(items: &mut Vec<T>, from: &T, to: &T) {
    if let (Some(a), Some(b)) = (
        items.iter().position(|v| v == from),
        items.iter().position(|v| v == to),
    ) {
        let value = items.remove(a);
        items.insert(b, value);
    }
}

impl Layout {
    pub(in crate::app) fn load() -> Result<Self, String> {
        let Some(dir) = crate::platform::folders::settings() else {
            return Ok(Self::default());
        };
        storage::read(&dir, FILE).map_err(labels::sidebar_read_error)
    }

    fn save(&self, previous: &Self) -> Result<(), String> {
        let dir = crate::platform::folders::settings()
            .ok_or(operations_text::SETTINGS_FOLDER_UNAVAILABLE)?;
        if Self::load()? != *previous {
            return Err(operations_text::SIDEBAR_CHANGED.into());
        }
        storage::write(&dir, FILE, self).map_err(labels::sidebar_save_error)
    }

    pub(in crate::app) fn group_for(&self, root: &Path) -> Option<String> {
        self.groups
            .iter()
            .find(|g| g.roots.iter().any(|p| p == root))
            .map(|g| g.name.clone())
    }

    fn assign(&mut self, root: &Path, group: Option<&str>) {
        for g in &mut self.groups {
            g.roots.retain(|r| r != root);
            if Some(g.name.as_str()) == group {
                g.roots.push(root.to_owned());
            }
        }
        self.groups.retain(|g| !g.roots.is_empty());
    }

    pub(super) fn move_item(&mut self, from: &Drag, to: &Drag, repos: &[RepoSummary]) {
        match (from, to) {
            (Drag::Group(a), Drag::Group(b)) => {
                if let (Some(i), Some(j)) = (
                    self.groups.iter().position(|g| g.name == *a),
                    self.groups.iter().position(|g| g.name == *b),
                ) {
                    let value = self.groups.remove(i);
                    self.groups.insert(j, value);
                }
            }
            (Drag::Root(root), Drag::Group(name)) => self.assign(root, Some(name)),
            (Drag::Root(a), Drag::Root(b)) => {
                let group = self
                    .groups
                    .iter()
                    .find(|g| g.roots.contains(b))
                    .map(|g| g.name.clone());
                self.assign(a, group.as_deref());
                for repo in repos.iter().filter(|r| r.depth == 0) {
                    if !self.order.contains(&repo.path) {
                        self.order.push(repo.path.clone());
                    }
                }
                reorder(&mut self.order, a, b);
            }
            (Drag::Pin(a), Drag::Pin(b)) => reorder(&mut self.pinned, a, b),
            _ => {}
        }
    }

    pub(super) fn rows(&self, repos: &[RepoSummary], query: &str, filter: Filter) -> Vec<Row> {
        let filtered = filter != Filter::All || !query.is_empty();
        let matches = |r: &RepoSummary| {
            r.counts.matches(filter) && (query.is_empty() || r.name.to_lowercase().contains(query))
        };
        let mut rows = Vec::new();
        if !filtered {
            for path in &self.pinned {
                if let Some(i) = repos.iter().position(|r| r.path == *path) {
                    rows.push(Row::Pin(i));
                }
            }
        }
        let mut roots: Vec<_> = repos
            .iter()
            .enumerate()
            .filter_map(|(i, r)| (r.depth == 0).then_some(i))
            .collect();
        let mut ends = HashMap::new();
        for (a, b) in roots.iter().zip(roots.iter().skip(1)) {
            ends.insert(*a, *b);
        }
        let ranks: HashMap<_, _> = self.order.iter().enumerate().map(|(i, p)| (p, i)).collect();
        roots.sort_by_key(|&i| ranks.get(&repos[i].path).copied().unwrap_or(usize::MAX));
        let mut buckets = vec![Vec::new(); self.groups.len() + 1];
        for i in roots {
            let group = self
                .groups
                .iter()
                .position(|g| g.roots.contains(&repos[i].path))
                .unwrap_or(self.groups.len());
            buckets[group].push(i);
        }
        for (ix, roots) in buckets.into_iter().enumerate() {
            if roots.is_empty() {
                continue;
            }
            if let Some(group) = self.groups.get(ix).filter(|_| !filtered) {
                let mut totals = Counts::default();
                for &root in &roots {
                    totals.add(repos[root].group.unwrap_or(repos[root].counts));
                }
                rows.push(Row::Group(ix, totals));
                if group.closed {
                    continue;
                }
            }
            for root in roots {
                let end = if !filtered && self.folded.contains(&repos[root].path) {
                    root + 1
                } else {
                    ends.get(&root).copied().unwrap_or(repos.len())
                };
                rows.extend((root..end).filter(|&i| matches(&repos[i])).map(Row::Repo));
            }
        }
        rows
    }
}

impl Gitok {
    pub(in crate::app) fn target_groups(&self, targets: &[PathBuf]) -> Vec<(String, Vec<usize>)> {
        let Some(ws) = self.project.workspace() else {
            return vec![];
        };
        let mut groups = Vec::new();
        let pins = targets
            .iter()
            .enumerate()
            .filter_map(|(i, p)| self.is_pinned(p).then_some(i))
            .collect::<Vec<_>>();
        if !pins.is_empty() {
            groups.push((crate::i18n::review::FAVORITES.into(), pins));
        }
        for g in &self.sidebar.groups {
            let members = targets
                .iter()
                .enumerate()
                .filter_map(|(i, path)| {
                    let root = ws.root_for(path)?;
                    g.roots.iter().any(|r| r == root).then_some(i)
                })
                .collect::<Vec<_>>();
            if !members.is_empty() {
                groups.push((g.name.clone(), members));
            }
        }
        groups
    }

    pub(in crate::app) fn edit_sidebar(
        &mut self,
        change: impl FnOnce(&mut Layout),
        cx: &mut Context<Self>,
    ) {
        let mut next = self.sidebar.clone();
        change(&mut next);
        if next == self.sidebar {
            return;
        }
        match next.save(&self.sidebar) {
            Ok(()) => {
                self.sidebar = next;
                if let Some(view) = self.navigation.overview() {
                    view.invalidate();
                }
                self.repositories_place = Default::default();
            }
            Err(e) => self.notice = Some(e.into()),
        }
        cx.notify();
    }

    pub(in crate::app) fn is_pinned(&self, path: &Path) -> bool {
        self.sidebar.pinned.iter().any(|p| p == path)
    }

    pub(in crate::app) fn pin_repo(&mut self, path: &Path, cx: &mut Context<Self>) {
        self.edit_sidebar(
            |layout| {
                if layout.pinned.iter().any(|p| p == path) {
                    layout.pinned.retain(|p| p != path);
                } else {
                    layout.pinned.push(path.to_owned());
                }
            },
            cx,
        );
    }

    pub(in crate::app) fn group_repo(&mut self, root: &Path, name: &str, cx: &mut Context<Self>) {
        let name = name.trim();
        if name.is_empty() || name.chars().any(char::is_control) {
            return;
        }
        self.edit_sidebar(
            |layout| {
                if !layout.groups.iter().any(|g| g.name == name) {
                    layout.groups.push(Group {
                        name: name.into(),
                        closed: false,
                        roots: vec![],
                    });
                }
                layout.assign(root, Some(name));
            },
            cx,
        );
    }
}

impl Gitok {
    pub(in crate::app) fn label_repo(
        &mut self,
        path: &Path,
        label: Option<Label>,
        cx: &mut Context<Self>,
    ) {
        self.edit_sidebar(
            |layout| {
                if let Some(label) = label {
                    layout.labels.insert(path.to_owned(), label);
                } else {
                    layout.labels.remove(path);
                }
            },
            cx,
        )
    }

    pub(in crate::app) fn choose_label(
        &self,
        repo: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use gpui_kit::component::WindowExt as _;
        if window.has_active_dialog(cx) {
            return;
        }
        let owner = cx.entity().downgrade();
        let path = repo.to_owned();
        let current = self.sidebar.labels.get(repo).copied();
        window.open_dialog(cx, move |dialog, _, cx| {
            let choose = |label| {
                let owner = owner.clone();
                let path = path.clone();
                move |_: &gpui_kit::ClickEvent, window: &mut Window, cx: &mut App| {
                    let _ = owner.update(cx, |app, cx| app.label_repo(&path, label, cx));
                    window.close_dialog(cx);
                }
            };
            let mut grid = v_flex().gap_2();
            for color in [Color::Blue, Color::Green, Color::Amber, Color::Red] {
                let mut row = h_flex().gap_2();
                for symbol in [Symbol::Star, Symbol::Tag, Symbol::Branch, Symbol::Package] {
                    let label = Label(symbol, color);
                    let title = label.title();
                    row = row.child(hint(
                        ringed(h_flex().id(gpui_kit::SharedString::from(format!(
                            "{color:?} {symbol:?}"
                        ))))
                        .pressable(title.clone(), cx)
                        .aria_selected(current == Some(label))
                        .p_2()
                        .rounded_md()
                        .bg(if current == Some(label) {
                            cx.theme().secondary_active
                        } else {
                            cx.theme().secondary
                        })
                        .child(label.icon(cx))
                        .on_click(choose(Some(label))),
                        title,
                    ));
                }
                grid = grid.child(row);
            }
            dialog
                .title(controls::REPOSITORY_LABEL)
                .centered()
                .width(px(330.))
                .child(div().truncate().child(project_name(&path)))
                .child(grid)
                .child(
                    button("clear-label", controls::REMOVE_LABEL, true, cx).on_click(choose(None)),
                )
        });
    }

    pub(in crate::app) fn new_group(
        &mut self,
        repo: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use gpui_kit::{
            AppContext as _,
            component::{WindowExt as _, input::InputState},
        };
        let Some(root) = self
            .project
            .workspace()
            .and_then(|ws| ws.root_for(repo))
            .map(Path::to_owned)
        else {
            return;
        };
        if window.has_active_dialog(cx) {
            return;
        }
        let name = cx.new(|cx| InputState::new(window, cx).placeholder(controls::GROUP_NAME));
        let owner = cx.entity().downgrade();
        window.focus(&name.focus_handle(cx), cx);
        window.open_dialog(cx, move |dialog, _, cx| {
            let field = name.clone();
            let owner = owner.clone();
            let target = root.clone();
            dialog
                .title(controls::NEW_GROUP)
                .centered()
                .width(px(430.))
                .child(labels::group_description(&project_name(&root)))
                .child(Input::new(&name))
                .child(
                    button("save-group", controls::SAVE_GROUP, true, cx).on_click(
                        move |_, window, cx| {
                            let text = field.read(cx).value();
                            if !text.trim().is_empty() {
                                let _ = owner.update(cx, |app, cx| {
                                    app.group_repo(&target, &text, cx);
                                    app.clear_repo_filters(window, cx);
                                });
                                window.close_dialog(cx);
                            }
                        },
                    ),
                )
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidebar_label_keeps_the_stored_symbol_and_color_order() {
        let label = Label(Symbol::Branch, Color::Amber);
        assert_eq!(label.title(), "Amber Branch");
        assert_eq!(
            serde_json::json!(label),
            serde_json::json!(["Branch", "Amber"])
        );
    }

    fn repo(name: &str, depth: usize) -> RepoSummary {
        RepoSummary {
            path: name.into(),
            name: name.into(),
            description: String::new(),
            depth,
            branch: "main".into(),
            counts: Counts {
                changes: 1,
                ..Default::default()
            },
            group: None,
            state: SummaryState::Uninitialized,
        }
    }

    #[test]
    fn dragging_changes_only_display_order_and_pins_do_not_count_twice() {
        let repos = [repo("A", 0), repo("A/child", 1), repo("B", 0), repo("C", 0)];
        let mut layout = Layout {
            groups: vec![
                Group {
                    name: "one".into(),
                    closed: false,
                    roots: vec!["A".into()],
                },
                Group {
                    name: "two".into(),
                    closed: true,
                    roots: vec!["C".into()],
                },
            ],
            pinned: vec!["C".into()],
            ..Default::default()
        };
        let order = |layout: &Layout| {
            layout
                .rows(&repos, "", Filter::All)
                .iter()
                .filter_map(Row::index)
                .collect::<Vec<_>>()
        };
        assert_eq!(order(&layout), [3, 0, 1, 2]);
        layout.move_item(&Drag::Root("B".into()), &Drag::Group("one".into()), &repos);
        layout.move_item(&Drag::Root("B".into()), &Drag::Root("A".into()), &repos);
        layout.move_item(
            &Drag::Group("two".into()),
            &Drag::Group("one".into()),
            &repos,
        );
        let restored: Layout =
            serde_json::from_str(&serde_json::to_string(&layout).unwrap()).unwrap();
        assert_eq!(order(&restored), [3, 2, 0, 1]);
        assert!(matches!(
            restored.rows(&repos, "", Filter::All)[1],
            Row::Group(0, Counts { changes: 1, .. })
        ));
        assert_eq!(
            restored.rows(&repos, "c", Filter::Changed),
            [Row::Repo(3), Row::Repo(1)]
        );
        assert_eq!(repos[0].path, Path::new("A"));
    }
}
