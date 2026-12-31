//! Halaman Settings. Isinya disimpan oleh [`crate::settings`].

use crate::i18n::preferences as text;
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
    components::{button, combobox, group, hint},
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
            prompt: Some(text::choose_agent_program(agent.name()).into()),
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
                            Some(path) => path.to_str().ok_or(text::INVALID_PATH)?,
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
            self.notice = Some(text::GIT_BUSY.to_string().into());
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
            prompt: Some(text::CHOOSE_GIT_PROGRAM.into()),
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
                heading(crate::i18n::navigation::SETTINGS)
                    .child(div().flex_1())
                    .child(
                        hint(
                            button("close-settings", text::CLOSE, true, cx),
                            shortcuts::with_key(text::BACK_TO_THE_REPOSITORY, &shortcuts::Back, cx),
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
                page.child(section(text::GIT, cx))
                    .child(self.render_git(preferences, cx))
            })
            .child(section(text::GENERAL, cx))
            .child(self.render_start(cx))
            .child(self.render_auto_fetch(cx))
            .when(self.git_ready(), |page| {
                page.child(section(text::GIT, cx))
                    .child(self.render_git(preferences, cx))
            })
            .child(self.render_pull(cx))
            .child(section(crate::i18n::git_tools::TITLE, cx))
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        button(
                            "git-tools",
                            crate::i18n::git_tools::MANAGE,
                            self.navigation.repo().is_some(),
                            cx,
                        )
                        .on_click(cx.listener(|app, _, w, cx| {
                            app.git_tools(w, cx);
                        })),
                    )
                    .child(crate::i18n::git_tools::SCOPE),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        button(
                            "deployment-profiles",
                            crate::i18n::git_tools::PROFILES,
                            self.navigation.repo().is_some(),
                            cx,
                        )
                        .on_click(cx.listener(|app, _, w, cx| {
                            app.edit_destinations(w, cx);
                        })),
                    )
                    .when(self.can_preview_deployment(), |row| {
                        row.child(
                            button(
                                "preview-deployment",
                                crate::i18n::git_tools::PREVIEW_DEPLOYMENT,
                                true,
                                cx,
                            )
                            .on_click(cx.listener(|app, _, w, cx| {
                                app.preview_deployment(w, cx);
                            })),
                        )
                    }),
            )
            .child(section(text::APPEARANCE, cx))
            .child(self.render_theme(cx))
            .child(self.render_font(cx))
            .child(self.render_motion(cx))
            .child(section(text::OPEN_REPOSITORIES_IN, cx))
            .children(Kind::ALL.map(|kind| self.render_programs(kind, cx)))
            .child(
                div()
                    .id("external-diff-settings")
                    .child(self.render_diff_tool(cx)),
            )
            .child(section(text::AGENT_SECTION, cx))
            .child(self.render_agents(preferences, cx))
            .child(
                h_flex().child(
                    button(
                        "message-options",
                        text::MESSAGE_PREFERENCES,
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
        let choices = [None].into_iter().chain(Agent::ALL.map(Some)).map(|agent| {
            let label = agent.map_or(text::NO_AI, Agent::name);
            let display = if agent.is_some_and(missing) {
                text::unavailable_agent(label).into()
            } else {
                label.into()
            };
            (agent, display, agent == chosen)
        });
        let selector = combobox(
            text::AGENT,
            choices,
            text::NO_AI,
            cx,
            |app, agent, _, cx| app.choose_agent(agent, cx),
        );
        let effect = match chosen {
            None => text::LOCAL_ONLY.to_owned(),
            Some(agent) => text::agent_disclosure(agent.name()),
        };
        let absent = chosen
            .filter(|agent| missing(*agent))
            .map(|agent| (agent, text::NO_EXECUTABLE.to_owned()));
        let problem = preferences.agent_problem.as_ref().or(absent.as_ref());
        let recovery = if let Some((agent, _)) = &preferences.checking_agent {
            Some(div().child(text::checking_agent(agent.name())))
        } else {
            problem.map(|&(agent, ref error)| {
                let guide = text::agent_recovery(agent.name(), agent.id(), error);
                let actions = h_flex()
                    .flex_wrap()
                    .gap_1()
                    .child(
                        button(
                            "retry-agent",
                            crate::i18n::navigation::CHECK_AGAIN,
                            true,
                            cx,
                        )
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.choose_agent(Some(agent), cx)),
                        ),
                    )
                    .child(
                        button("choose-agent", text::CHOOSE_PROGRAM, true, cx).on_click(
                            cx.listener(move |this, _, _, cx| this.choose_agent_program(agent, cx)),
                        ),
                    )
                    .when(self.settings.messages().program(agent).is_some(), |row| {
                        row.child(
                            button("agent-path", crate::i18n::navigation::USE_PATH, true, cx)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.check_agent(agent, AgentChoice::Repair(None), cx)
                                })),
                        )
                    });
                v_flex().gap_1().child(warning(guide, cx)).child(actions)
            })
        };
        setting(text::AGENT, text::AGENT_HELP, [selector], effect, cx)
            .children(recovery)
            .into_any_element()
    }

    fn render_start(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let chosen = self.settings.reopens_last();
        let choices = [(text::LAST_PROJECT, true), (text::PROJECT_LIST, false)];
        let selector = combobox(
            text::START_WITH,
            choices.map(|(label, value)| (value, label.into(), value == chosen)),
            text::PROJECT_LIST,
            cx,
            |app, value, _, cx| app.reopen_last(value, cx),
        );
        #[cfg(not(feature = "production"))]
        let selector = super::flows::measure(div().child(selector), 0);
        let effect = match chosen {
            true => text::START_LAST_DESCRIPTION,
            false => text::START_LIST_DESCRIPTION,
        };
        setting(text::START_WITH, text::START_HELP, [selector], effect, cx)
    }

    /// Hanya yang terpasang yang ditawarkan.
    fn render_programs(&self, kind: Kind, cx: &mut Context<Self>) -> AnyElement {
        let (title, description) = match kind {
            Kind::Terminal => (text::TERMINAL, text::TERMINAL_HELP),
            Kind::Editor => (text::EDITOR, text::EDITOR_HELP),
        };
        let chosen = self.chosen_program(kind);
        let installed = self.outside.installed(kind).iter().copied();
        let selector = combobox(
            title,
            installed.map(|program| {
                (
                    program,
                    program.name.into(),
                    chosen.is_some_and(|p| p.id == program.id),
                )
            }),
            text::NOT_INSTALLED,
            cx,
            move |app, program, _, cx| app.choose_program(kind, program, cx),
        );
        let effect = match chosen {
            Some(program) => text::opens_program(program.name),
            None => text::NO_PROGRAM.into(),
        };
        setting(title, description, [selector], effect, cx).into_any_element()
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
            prompt: Some(text::CHOOSE_DIFF_PROGRAM.into()),
        });
        cx.spawn(async move |this, cx| {
            let result = choice.await;
            let _ = this.update(cx, |this, cx| {
                if this.preferences.is_none() {
                    return;
                }
                match result {
                    Ok(Ok(paths)) => this.apply_diff_selection(paths, cx),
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

    pub(super) fn apply_diff_selection(
        &mut self,
        paths: Option<Vec<PathBuf>>,
        cx: &mut Context<Self>,
    ) {
        if let Some(path) = paths.into_iter().flatten().next() {
            self.choose_diff_tool(Some(DiffTool::Custom(path)), cx);
        }
        cx.notify();
    }

    fn render_diff_tool(&self, cx: &mut Context<Self>) -> Div {
        let selected = self.settings.diff_tool();
        let choices = [
            (text::OFF, Some(None)),
            ("Meld", Some(Some(DiffTool::Meld))),
            ("KDiff3", Some(Some(DiffTool::KDiff3))),
            ("VS Code", Some(Some(DiffTool::VsCode))),
            (text::CHOOSE_EXECUTABLE, None),
        ]
        .map(|(label, tool)| {
            let active = match &tool {
                Some(tool) => selected == tool.as_ref(),
                None => matches!(selected, Some(DiffTool::Custom(_))),
            };
            (tool, label.into(), active)
        });
        let selector = combobox(
            text::EXTERNAL_DIFF_TOOL,
            choices,
            text::OFF,
            cx,
            |app, tool, _, cx| match tool {
                Some(tool) => app.choose_diff_tool(tool, cx),
                None => app.pick_diff_tool(cx),
            },
        );
        let effect = match selected {
            Some(DiffTool::Custom(path)) => text::custom_diff(path),
            Some(_) => text::DIFF_ENABLED.into(),
            None => text::DIFF_DISABLED.into(),
        };
        setting(
            text::EXTERNAL_DIFF_TOOL,
            text::DIFF_HELP,
            [selector],
            effect,
            cx,
        )
    }

    fn render_auto_fetch(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let chosen = self.settings.auto_fetch();
        let choices = [None].into_iter().chain(AUTO_FETCH.map(Some));
        let choices = choices.map(|minutes| {
            let is_chosen = minutes.map(|minutes| Duration::from_secs(minutes * 60)) == chosen;
            let label = minutes.map_or(text::OFF.into(), text::minutes);
            (minutes, label.into(), is_chosen)
        });
        let selector = combobox(
            text::AUTO_FETCH,
            choices,
            text::OFF,
            cx,
            Self::choose_auto_fetch,
        );
        let effect = match chosen {
            None => text::FETCH_DISABLED,
            Some(_) => text::FETCH_ENABLED,
        };
        let problems = self.project.fetching.problems();
        let problem = problems.first().map(|(_, reason)| {
            let names = problems.iter().map(|(repo, _)| self.repo_name(repo));
            let names = names.collect::<Vec<_>>().join(", ");
            warning(text::fetch_failed(&names, reason), cx)
        });
        setting(text::AUTO_FETCH, text::FETCH_HELP, [selector], effect, cx).children(problem)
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
            (text::SYSTEM, Scheme::System),
            (text::LIGHT, Scheme::Light),
            (text::DARK, Scheme::Dark),
            (text::PAPER, Scheme::Paper),
            (text::MIDNIGHT, Scheme::Midnight),
        ]
        .map(|(label, value)| (value, label.into(), value == chosen.theme));
        let selector = combobox(
            text::THEME,
            choices,
            text::SYSTEM,
            cx,
            |app, theme, w, cx| {
                app.choose_appearance(
                    Appearance {
                        theme,
                        ..app.settings.appearance()
                    },
                    w,
                    cx,
                );
            },
        );
        setting(
            text::THEME,
            text::THEME_HELP,
            [selector],
            text::SYSTEM_THEME_HELP,
            cx,
        )
    }

    fn render_font(&self, cx: &mut Context<Self>) -> Div {
        let chosen = self.settings.appearance();
        let choices = [
            (text::SMALL, FontSize::Small),
            (text::DEFAULT, FontSize::Default),
            (text::LARGE, FontSize::Large),
        ]
        .map(|(label, value)| (value, label.into(), value == chosen.font));
        let selector = combobox(
            text::FONT_SIZE,
            choices,
            text::DEFAULT,
            cx,
            |app, font, w, cx| {
                app.choose_appearance(
                    Appearance {
                        font,
                        ..app.settings.appearance()
                    },
                    w,
                    cx,
                );
            },
        );
        setting(
            text::FONT_SIZE,
            text::FONT_HELP,
            [selector],
            text::FONT_EFFECT,
            cx,
        )
    }

    fn render_git(&self, preferences: &Preferences, cx: &mut Context<Self>) -> Div {
        let checking = preferences.checking_git.is_some();
        let enabled = self.can_change_git();
        let choose = button("choose-git", text::CHOOSE, enabled && !checking, cx).when(
            enabled && !checking,
            |button| {
                button.on_click(
                    cx.listener(|this, _, window, cx| this.choose_git_program(window, cx)),
                )
            },
        );
        let reset = button("reset-git", crate::i18n::navigation::USE_PATH, enabled, cx).when(
            enabled,
            |button| {
                button
                    .on_click(cx.listener(|this, _, window, cx| this.reset_git_program(window, cx)))
            },
        );
        let effect = match &self.git_check.verified {
            _ if checking || self.git_check.pending.is_some() => text::CHECKING_GIT.into(),
            _ if !enabled => text::WAIT_FOR_GIT.into(),
            Some(git) => text::git_program(&git.version, &git.path),
            None => text::NO_GIT_SELECTED.into(),
        };
        setting(
            text::GIT_PROGRAM,
            text::GIT_HELP,
            [h_flex().gap_1().child(choose).child(reset)],
            effect,
            cx,
        )
    }

    fn render_pull(&self, cx: &mut Context<Self>) -> Div {
        let chosen = self.settings.pull();
        let choices = [
            (text::FOLLOW_GIT, Pull::Git),
            (text::MERGE, Pull::Merge),
            (text::REBASE, Pull::Rebase),
            (text::FAST_FORWARD_ONLY, Pull::FastForward),
        ]
        .map(|(label, value)| (value, label.into(), value == chosen));
        let selector = combobox(
            text::WHEN_PULLING,
            choices,
            text::FOLLOW_GIT,
            cx,
            |app, value, _, cx| app.choose_pull(value, cx),
        );
        let effect = match chosen {
            Pull::Git => text::PULL_DEFAULT,
            Pull::Merge => text::PULL_MERGE,
            Pull::Rebase => text::PULL_REBASE,
            Pull::FastForward => text::PULL_FF_ONLY,
        };
        setting(text::WHEN_PULLING, text::PULL_HELP, [selector], effect, cx)
    }

    fn render_motion(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let chosen = self.settings.reduces_motion();
        let choices = [(text::FOLLOW_SYSTEM, false), (text::REDUCED, true)]
            .map(|(label, value)| (value, label.into(), value == chosen));
        let selector = combobox(
            text::MOTION,
            choices,
            text::FOLLOW_SYSTEM,
            cx,
            |app, value, _, cx| app.reduce_motion(value, cx),
        );
        let effect = if chosen {
            text::MOTION_REDUCED
        } else if cx.reduce_motion() {
            text::MOTION_SYSTEM
        } else {
            text::MOTION_ANIMATED
        };
        setting(text::MOTION, text::MOTION_HELP, [selector], effect, cx)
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
