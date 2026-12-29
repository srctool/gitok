//! Halaman Settings. Isinya disimpan oleh [`crate::settings`].

use std::{path::PathBuf, time::Duration};

use gitok_core::Agent;
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Div, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, PathPromptOptions, SharedString,
    StatefulInteractiveElement as _, Styled as _, Task, Window,
    component::{ActiveTheme as _, h_flex, v_flex},
    div,
    prelude::FluentBuilder as _,
    relative,
};

use super::{Gitok, notice::Notice, page::heading};
use crate::{
    components::{button, choice, group, hint},
    motion,
    platform::{
        programs::{Kind, Program},
        shortcuts,
    },
    settings::{AUTO_FETCH, Appearance, DiffTool, FontSize, Pull, Scheme},
    theme,
};

/// Halaman Settings yang sedang terbuka.
pub(super) struct Preferences {
    /// Agent yang terpasang; `None` selama masih dicari.
    pub(super) installed: Option<Vec<Agent>>,
    pub(super) agent_problem: Option<(Agent, String)>,
    pub(super) checking_agent: Option<(Agent, Task<()>)>,
    recovery: Option<Notice>,
    _search: Task<()>,
    checking_git: Option<Task<()>>,
}

pub(super) enum AgentChoice {
    Activate,
    Repair(Option<PathBuf>),
}

impl Gitok {
    pub(super) fn open_settings(&mut self, cx: &mut Context<Self>) {
        // Dicari lagi setiap kali dibuka, karena bisa baru saja dipasang.
        let search = cx.background_spawn(async {
            let found = Agent::ALL.into_iter();
            found.filter(|agent| agent.find().is_some()).collect()
        });
        self.look_for_programs(cx);
        self.close_chooser(cx);
        // Pilihan program Git dapat mengganti pesan Settings. Simpan operasi
        // yang terputus agar pengguna tetap dapat memeriksa tujuan Push.
        let recovery = self.notice.take().filter(|notice| {
            !self.git_ready() && matches!(notice.kind, super::notice::Kind::Operation { .. })
        });
        self.clear_news();
        self.preferences = Some(Preferences {
            recovery,
            installed: None,
            agent_problem: None,
            checking_agent: None,
            checking_git: None,

            _search: cx.spawn(async move |this, cx| {
                let installed: Vec<_> = search.await;
                let _ = this.update(cx, |this, cx| {
                    if let Some(preferences) = &mut this.preferences {
                        preferences.installed = Some(installed);
                        cx.notify();
                    }
                });
            }),
        });
        cx.notify();
    }

    pub(super) fn agent_settings(&mut self, cx: &mut Context<Self>) {
        self.open_settings(cx);
        if let Some(agent) = self.settings.agent() {
            self.choose_agent(Some(agent), cx);
        }
    }

    /// `false` bila memang tidak terbuka.
    pub(super) fn close_settings(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(preferences) = self.preferences.take() else {
            return false;
        };
        if !matches!(
            self.notice.as_ref().map(|n| &n.kind),
            Some(super::notice::Kind::Operation { .. })
        ) {
            self.clear_news();
            self.notice = preferences.recovery;
        }
        cx.notify();
        true
    }

    pub(super) fn choose_agent(&mut self, agent: Option<Agent>, cx: &mut Context<Self>) {
        if let Some(agent) = agent {
            self.check_agent(agent, AgentChoice::Activate, cx);
        } else {
            if let Some(prefs) = &mut self.preferences {
                prefs.checking_agent = None;
                prefs.agent_problem = None;
            }
            self.notice = self.settings.set_agent(None).err().map(Notice::from);
            cx.notify();
        }
    }

    fn choose_agent_program(&mut self, agent: Agent, cx: &mut Context<Self>) {
        let choice = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(format!("Choose the {} program", agent.name()).into()),
        });
        let Some(prefs) = &mut self.preferences else {
            return;
        };
        let task = cx.spawn(async move |this, cx| {
            let result = choice.await;
            let _ = this.update(cx, |this, cx| {
                let Some(prefs) = &mut this.preferences else {
                    return;
                };
                prefs.checking_agent = None;
                match result {
                    Ok(Ok(Some(mut paths))) => {
                        if let Some(path) = paths.pop() {
                            this.check_agent(agent, AgentChoice::Repair(Some(path)), cx);
                        }
                    }
                    Ok(Err(error)) => prefs.agent_problem = Some((agent, error.to_string())),
                    _ => (),
                }
                cx.notify();
            });
        });
        prefs.checking_agent = Some((agent, task));
        cx.notify();
    }

    // Mengganti pilihan atau menutup Settings membatalkan penerapan hasil lama.
    pub(super) fn check_agent(
        &mut self,
        agent: Agent,
        choice: AgentChoice,
        cx: &mut Context<Self>,
    ) {
        let Some(prefs) = &mut self.preferences else {
            return;
        };
        let path = match &choice {
            AgentChoice::Activate => self.settings.messages().program(agent),
            AgentChoice::Repair(path) => path.clone(),
        };
        self.notice = None;
        let check = cx.background_spawn(async move {
            agent.check_program(path.as_deref(), &gitok_core::Cancel::default())
        });
        let task = cx.spawn(async move |this, cx| {
            let result = check.await;
            let _ = this.update(cx, |this, cx| {
                let Some(prefs) = &mut this.preferences else {
                    return;
                };
                prefs.checking_agent = None;
                let saved = result.and_then(|_| match choice {
                    AgentChoice::Activate if this.settings.agent() == Some(agent) => Ok(()),
                    AgentChoice::Activate => this.settings.set_agent(Some(agent)),
                    AgentChoice::Repair(path) => {
                        let mut style = this.settings.messages().clone();
                        let text = match &path {
                            None => "",
                            Some(path) => {
                                path.to_str().ok_or("Choose a path with valid Unicode.")?
                            }
                        };
                        style.set_program(agent, text)?;
                        this.settings.set_messages(style)
                    }
                });
                if let Err(error) = saved {
                    prefs.agent_problem = Some((agent, error));
                } else {
                    if let Some(installed) = &mut prefs.installed
                        && !installed.contains(&agent)
                    {
                        installed.push(agent);
                    }
                    prefs.agent_problem = None;
                }
                cx.notify();
            });
        });
        prefs.checking_agent = Some((agent, task));
        cx.notify();
    }

    pub(super) fn reduce_motion(&mut self, always: bool, cx: &mut Context<Self>) {
        let saved = self.settings.set_reduce_motion(always);
        self.notice = saved.err().map(Notice::from);
        // Yang gagal disimpan tidak berlaku.
        motion::reduce(self.settings.reduces_motion(), cx);
        cx.notify();
    }

    pub(super) fn reopen_last(&mut self, reopens_last: bool, cx: &mut Context<Self>) {
        let saved = self.settings.set_reopen_last(reopens_last);
        self.notice = saved.err().map(Notice::from);
        cx.notify();
    }

    pub(super) fn choose_program(&mut self, kind: Kind, program: &Program, cx: &mut Context<Self>) {
        let saved = self.settings.set_program(kind, program.id);
        self.notice = saved.err().map(Notice::from);
        cx.notify();
    }

    pub(super) fn choose_pull(&mut self, pull: Pull, cx: &mut Context<Self>) {
        self.notice = self.settings.set_pull(pull).err().map(Notice::from);
        cx.notify();
    }

    pub(super) fn can_change_git(&self) -> bool {
        self.git_check.pending.is_none()
            && self.operations.is_idle()
            && !self.operations.is_closing()
            && !self.project.fetching.is_busy
    }

    fn apply_git_program(
        &mut self,
        program: gitok_core::GitProgram,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.can_change_git() {
            self.notice = Some("Wait for Git to finish and try again.".to_string().into());
        } else if let Err(error) = self.settings.set_git_program(Some(&program.path)) {
            self.notice = Some(error.into());
        } else {
            self.notice = None;
            self.git_verified(program, window, cx);
        }
        cx.notify();
    }

    pub(super) fn reset_git_program(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_change_git() {
            return;
        }
        if let Err(error) = self.settings.set_git_program(None) {
            self.notice = Some(error.into());
            cx.notify();
        } else {
            if let Some(prefs) = &mut self.preferences {
                prefs.checking_git = None;
            }
            self.notice = None;
            self.probe_git(true, window, cx);
        }
    }

    pub(super) fn choose_git_program(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let choice = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose the git program".into()),
        });
        self.check_git_program(
            async move {
                match choice.await {
                    Ok(Ok(Some(mut paths))) => Ok(paths.pop()),
                    Ok(Err(error)) => Err(error.to_string()),
                    _ => Ok(None),
                }
            },
            window,
            cx,
        );
    }

    /// Menutup Settings atau memilih PATH membatalkan penerapan hasil lama.
    pub(super) fn check_git_program(
        &mut self,
        choice: impl Future<Output = Result<Option<PathBuf>, String>> + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(preferences) = &mut self.preferences else {
            return;
        };
        preferences.checking_git = Some(cx.spawn_in(window, async move |this, cx| {
            let result = match choice.await {
                Ok(Some(program)) => {
                    cx.background_spawn(async move {
                        gitok_core::GitProgram::verify(program)
                            .map(Some)
                            .map_err(|error| error.to_string())
                    })
                    .await
                }
                Ok(None) => Ok(None),
                Err(error) => Err(error),
            };
            let _ = this.update_in(cx, |this, window, cx| {
                if let Some(preferences) = &mut this.preferences {
                    preferences.checking_git = None;
                    match result {
                        Ok(Some(program)) => this.apply_git_program(program, window, cx),
                        Ok(None) => (),
                        Err(error) => this.notice = Some(error.into()),
                    }
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    pub(super) fn choose_auto_fetch(
        &mut self,
        minutes: Option<u64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let saved = self.settings.set_auto_fetch(minutes);
        self.notice = saved.err().map(Notice::from);
        self.follow_auto_fetch(window, cx);
        cx.notify();
    }

    pub(super) fn render_settings(
        &self,
        preferences: &Preferences,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let page = v_flex()
            .size_full()
            .min_w_0()
            .child(
                heading("Settings").child(div().flex_1()).child(
                    hint(
                        button("close-settings", "Close", true, cx),
                        shortcuts::with_key("Back to the repository", &shortcuts::Back, cx),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.close_settings(cx);
                    })),
                ),
            )
            .children(self.render_notices(cx));
        let choices = v_flex()
            .id("settings")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .when(!self.git_ready(), |page| {
                page.child(section("Git", cx))
                    .child(self.render_git(preferences, cx))
            })
            .child(section("General", cx))
            .child(self.render_start(cx))
            .child(self.render_auto_fetch(cx))
            .when(self.git_ready(), |page| {
                page.child(section("Git", cx))
                    .child(self.render_git(preferences, cx))
            })
            .child(self.render_pull(cx))
            .child(section("Appearance", cx))
            .child(self.render_theme(cx))
            .child(self.render_font(cx))
            .child(self.render_motion(cx))
            .child(section("Open repositories in", cx))
            .children(Kind::ALL.map(|kind| self.render_programs(kind, cx)))
            .child(
                div()
                    .id("external-diff-settings")
                    .child(self.render_diff_tool(cx)),
            )
            .child(section("Auto Commit and code review", cx))
            .child(self.render_agents(preferences, cx))
            .child(
                h_flex().child(
                    button(
                        "message-options",
                        "Commit message preferences…",
                        preferences.checking_agent.is_none(),
                        cx,
                    )
                    .when(preferences.checking_agent.is_none(), |button| {
                        button.on_click(
                            cx.listener(|this, _, window, cx| this.message_options(window, cx)),
                        )
                    }),
                ),
            );
        page.child(choices).into_any_element()
    }

    fn render_agents(&self, preferences: &Preferences, cx: &mut Context<Self>) -> AnyElement {
        let chosen = self.settings.agent();
        let missing = |agent: Agent| {
            let installed = preferences.installed.as_ref();
            self.settings.messages().program(agent).is_none()
                && installed.is_some_and(|installed| !installed.contains(&agent))
        };
        let dim = cx.theme().muted_foreground;
        let choices = [None].into_iter().chain(Agent::ALL.map(Some));
        let choices = choices.map(|agent| {
            let label = agent.map_or("No AI", Agent::name);
            let is_missing = agent.is_some_and(missing);
            let is_chosen = agent == chosen;
            let choice = choice(label, is_chosen, cx)
                .when(is_missing && !is_chosen, |this| this.text_color(dim));
            let choice = if is_missing {
                hint(choice, "Not found on this computer")
            } else {
                choice
            };
            choice.on_click(cx.listener(move |this, _, _, cx| this.choose_agent(agent, cx)))
        });
        let choices = choices.collect::<Vec<_>>();
        let effect = match chosen {
            None => "Gitok lists the files that changed. Nothing is sent anywhere, and no other \
                     program is started."
                .to_owned(),
            Some(agent) => format!(
                "Auto Commit and code review send file names and diffs to {name} when requested, \
                 with the account and model you set up there. {name} only answers with text: it runs in \
                 an empty folder, without tools. Large diffs are shortened.",
                name = agent.name()
            ),
        };
        let absent = chosen
            .filter(|agent| missing(*agent))
            .map(|agent| (agent, "No executable found on PATH.".to_owned()));
        let problem = preferences.agent_problem.as_ref().or(absent.as_ref());
        let recovery = if let Some((agent, _)) = &preferences.checking_agent {
            Some(div().child(format!("Checking {}…", agent.name())))
        } else {
            problem.map(|&(agent, ref error)| {
                let guide = format!(
                    "Could not use {}. {error} Install the CLI from its official source and add its folder to PATH. \
                     Run `{} --help` in a terminal, then check again. You can also choose the program directly or select No AI.",
                    agent.name(), agent.id()
                );
                let actions = h_flex().flex_wrap().gap_1()
                    .child(button("retry-agent", "Check again", true, cx).on_click(
                        cx.listener(move |this, _, _, cx| this.choose_agent(Some(agent), cx))))
                    .child(button("choose-agent", "Choose program…", true, cx).on_click(
                        cx.listener(move |this, _, _, cx| this.choose_agent_program(agent, cx))))
                    .when(self.settings.messages().program(agent).is_some(), |row| {
                        row.child(button("agent-path", "Use PATH", true, cx).on_click(
                            cx.listener(move |this, _, _, cx| this.check_agent(agent, AgentChoice::Repair(None), cx))))
                    });
                v_flex().gap_1().child(warning(guide, cx)).child(actions)
            })
        };
        setting(
            "Agent",
            "Writes commit messages and reviews changes on request.",
            choices,
            effect,
            cx,
        )
        .children(recovery)
        .into_any_element()
    }

    fn render_start(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let chosen = self.settings.reopens_last();
        let choices = [("Last project", true), ("Project list", false)];
        let choices = choices.map(|(label, reopens_last)| {
            choice(label, reopens_last == chosen, cx).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.reopen_last(reopens_last, cx);
                },
            ))
        });
        let effect = match chosen {
            true => "Gitok opens the last project or workspace you used.",
            false => "Gitok shows your workspaces, favorites and recent projects.",
        };
        setting(
            "Start with",
            "What you see when Gitok starts.",
            choices,
            effect,
            cx,
        )
    }

    /// Hanya yang terpasang yang ditawarkan.
    fn render_programs(&self, kind: Kind, cx: &mut Context<Self>) -> AnyElement {
        let (title, description) = match kind {
            Kind::Terminal => ("Terminal", "For commands that Gitok does not have."),
            Kind::Editor => ("Editor", "For changing the files."),
        };
        let chosen = self.chosen_program(kind);
        let installed = self.outside.installed(kind).iter().copied();
        let choices = installed.map(|program| {
            let is_chosen = chosen.is_some_and(|chosen| chosen.id == program.id);
            choice(program.name, is_chosen, cx).on_click(cx.listener(move |this, _, _, cx| {
                this.choose_program(kind, program, cx);
            }))
        });
        let choices = choices.collect::<Vec<_>>();
        let effect = match chosen {
            Some(program) => format!("The button next to the name opens {}.", program.name),
            None => "None of the programs that Gitok knows was found on this computer.".into(),
        };
        setting(title, description, choices, effect, cx).into_any_element()
    }

    fn choose_diff_tool(&mut self, tool: Option<DiffTool>, cx: &mut Context<Self>) {
        self.notice = self.settings.set_diff_tool(tool).err().map(Notice::from);
        cx.notify();
    }

    fn pick_diff_tool(&mut self, cx: &mut Context<Self>) {
        let choice = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose a diff executable".into()),
        });
        cx.spawn(async move |this, cx| {
            let result = choice.await;
            let _ = this.update(cx, |this, cx| {
                if this.preferences.is_none() {
                    return;
                }
                match result {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.into_iter().next() {
                            this.choose_diff_tool(Some(DiffTool::Custom(path)), cx);
                        }
                    }
                    Ok(Err(error)) => {
                        this.notice = Some(Notice::from(error.to_string()));
                        cx.notify();
                    }
                    _ => (),
                }
            });
        })
        .detach();
    }

    fn render_diff_tool(&self, cx: &mut Context<Self>) -> Div {
        let selected = self.settings.diff_tool();
        let mut choices = [
            ("Off", None),
            ("Meld", Some(DiffTool::Meld)),
            ("KDiff3", Some(DiffTool::KDiff3)),
            ("VS Code", Some(DiffTool::VsCode)),
        ]
        .into_iter()
        .map(|(label, tool)| {
            choice(label, selected == tool.as_ref(), cx)
                .on_click(cx.listener(move |app, _, _, cx| app.choose_diff_tool(tool.clone(), cx)))
        })
        .collect::<Vec<_>>();
        choices.push(
            choice(
                "Choose executable…",
                matches!(selected, Some(DiffTool::Custom(_))),
                cx,
            )
            .on_click(cx.listener(|app, _, _, cx| app.pick_diff_tool(cx))),
        );
        let effect = match selected {
            Some(DiffTool::Custom(path)) => format!(
                "{} receives two temporary files, before then after.",
                path.display()
            ),
            Some(_) => {
                "Use External Diff in Full Screen to open temporary copies, before then after."
                    .into()
            }
            None => "Select a tool to compare temporary copies from Full Screen.".into(),
        };
        setting(
            "External Diff Tool",
            "Edits in the tool do not change your project.",
            choices,
            effect,
            cx,
        )
    }

    fn render_auto_fetch(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let chosen = self.settings.auto_fetch();
        let choices = [None].into_iter().chain(AUTO_FETCH.map(Some));
        let choices = choices.map(|minutes| {
            let is_chosen = minutes.map(|minutes| Duration::from_secs(minutes * 60)) == chosen;
            let label = minutes.map_or("Off".into(), |minutes| format!("{minutes} min"));
            choice(label, is_chosen, cx).on_click(cx.listener(move |this, _, window, cx| {
                this.choose_auto_fetch(minutes, window, cx);
            }))
        });
        let choices = choices.collect::<Vec<_>>();
        let effect = match chosen {
            None => "Remotes are only contacted when you ask for it.",
            Some(_) => {
                "Gitok contacts the remote of every repository in the open project. Your branches \
                 and files stay as they are. It never asks for a password: a remote that needs one \
                 is skipped."
            }
        };
        let problems = self.project.fetching.problems();
        let problem = problems.first().map(|(_, reason)| {
            let names = problems.iter().map(|(repo, _)| self.repo_name(repo));
            let names = names.collect::<Vec<_>>().join(", ");
            warning(format!("Not reached last time: {names}. {reason}"), cx)
        });
        setting(
            "Auto Fetch",
            "Checks for new commits while Gitok is open.",
            choices,
            effect,
            cx,
        )
        .children(problem)
    }

    pub(super) fn choose_appearance(
        &mut self,
        choice: Appearance,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.notice = self.settings.set_appearance(choice).err().map(Notice::from);
        theme::apply(self.settings.appearance(), window, cx);
        cx.notify();
    }

    fn render_theme(&self, cx: &mut Context<Self>) -> Div {
        let chosen = self.settings.appearance();
        let choices = [
            ("System", Scheme::System),
            ("Light", Scheme::Light),
            ("Dark", Scheme::Dark),
            ("Paper", Scheme::Paper),
            ("Midnight", Scheme::Midnight),
        ]
        .map(|(label, theme)| {
            choice(label, theme == chosen.theme, cx).on_click(cx.listener(
                move |this, _, window, cx| {
                    this.choose_appearance(Appearance { theme, ..chosen }, window, cx);
                },
            ))
        });
        setting(
            "Theme",
            "Choose the colors for Gitok.",
            choices,
            "System follows changes to your computer’s appearance.",
            cx,
        )
    }

    fn render_font(&self, cx: &mut Context<Self>) -> Div {
        let chosen = self.settings.appearance();
        let choices = [
            ("Small", FontSize::Small),
            ("Default", FontSize::Default),
            ("Large", FontSize::Large),
        ]
        .map(|(label, font)| {
            choice(label, font == chosen.font, cx).on_click(cx.listener(
                move |this, _, window, cx| {
                    this.choose_appearance(Appearance { font, ..chosen }, window, cx);
                },
            ))
        });
        setting(
            "Font size",
            "Adjust the text throughout Gitok.",
            choices,
            "The new size also applies to code in diffs.",
            cx,
        )
    }

    fn render_git(&self, preferences: &Preferences, cx: &mut Context<Self>) -> Div {
        let checking = preferences.checking_git.is_some();
        let enabled = self.can_change_git();
        let choose = button("choose-git", "Choose…", enabled && !checking, cx).when(
            enabled && !checking,
            |button| {
                button.on_click(
                    cx.listener(|this, _, window, cx| this.choose_git_program(window, cx)),
                )
            },
        );
        let reset = button("reset-git", "Use PATH", enabled, cx).when(enabled, |button| {
            button.on_click(cx.listener(|this, _, window, cx| this.reset_git_program(window, cx)))
        });
        let effect = match &self.git_check.verified {
            _ if checking || self.git_check.pending.is_some() => {
                "Checking the selected program…".into()
            }
            _ if !enabled => "Wait for Git to finish before changing the program.".into(),
            Some(git) => format!(
                "{} · {}{}",
                git.version,
                git.path.display(),
                if git.supports_switch {
                    ""
                } else {
                    " · Switch requires Git 2.23 or newer."
                }
            ),
            None => "Choose Git or check PATH again.".into(),
        };
        setting(
            "Git program",
            "Choose a trusted Git executable for all repositories. Gitok runs it with --version.",
            [h_flex().gap_1().child(choose).child(reset)],
            effect,
            cx,
        )
    }

    fn render_pull(&self, cx: &mut Context<Self>) -> Div {
        let chosen = self.settings.pull();
        let choices = [
            ("Follow git", Pull::Git),
            ("Merge", Pull::Merge),
            ("Rebase", Pull::Rebase),
            ("Fast-forward only", Pull::FastForward),
        ]
        .map(|(label, pull)| {
            choice(label, pull == chosen, cx)
                .on_click(cx.listener(move |this, _, _, cx| this.choose_pull(pull, cx)))
        });
        let effect = match chosen {
            Pull::Git => "Follow Git settings. If no strategy is configured, use merge.",
            Pull::Merge => "Fast-forward when possible and merge when histories diverge.",
            Pull::Rebase => "Your local commits are placed on top of the new ones.",
            Pull::FastForward => "Stops when both sides have new commits.",
        };
        setting(
            "When pulling",
            "How Pull and Sync integrate commits from the remote.",
            choices,
            effect,
            cx,
        )
    }

    fn render_motion(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let chosen = self.settings.reduces_motion();
        let choices = [("Follow system", false), ("Reduced", true)].map(|(label, always)| {
            choice(label, always == chosen, cx)
                .on_click(cx.listener(move |this, _, _, cx| this.reduce_motion(always, cx)))
        });
        let effect = if chosen {
            "Every change shows at once. Spinners stand still; the text next to them still says \
             what is running."
        } else if cx.reduce_motion() {
            "Your system asks for less motion, so every change shows at once."
        } else {
            "Changes fade in briefly. Gitok uses less motion when your system asks for it."
        };
        setting(
            "Motion",
            "How changes appear on the screen.",
            choices,
            effect,
            cx,
        )
    }
}

/// Judul beberapa pilihan yang berkaitan, sejajar dengan isinya.
fn section(title: &'static str, cx: &App) -> Div {
    group(title, cx).pl_6()
}

/// Yang perlu diperhatikan dari sebuah pilihan.
fn warning(text: String, cx: &App) -> Div {
    div()
        .text_size(theme::MEDIUM)
        .text_color(cx.theme().warning)
        .child(text)
}

/// Satu pilihan pengguna, dengan penjelasan akibatnya di bawah.
fn setting(
    title: &'static str,
    description: &'static str,
    choices: impl IntoIterator<Item = impl IntoElement>,
    effect: impl Into<SharedString>,
    cx: &App,
) -> Div {
    let dim = cx.theme().muted_foreground;
    let about = v_flex()
        .flex_1()
        .min_w_0()
        .child(div().font_weight(FontWeight::MEDIUM).child(title))
        .child(
            div()
                .text_size(theme::SMALL)
                .text_color(dim)
                .child(description),
        );
    v_flex()
        .px_6()
        .py_2()
        .gap_2()
        .text_sm()
        .child(
            h_flex().gap_3().child(about).child(
                h_flex()
                    .flex_none()
                    .max_w(relative(0.7))
                    .flex_wrap()
                    .justify_end()
                    .gap_1()
                    .children(choices),
            ),
        )
        .child(
            div()
                .text_size(theme::MEDIUM)
                .text_color(dim)
                .child(effect.into()),
        )
}
