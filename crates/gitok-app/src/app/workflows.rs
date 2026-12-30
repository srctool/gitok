use super::{Gitok, compare::Range, diff::Source};
use crate::{
    components::button,
    i18n::{controls, workflows as text},
};
use gitok_core::{
    GraphFilter,
    git_tools::ACTIONLINT,
    workflows::{self, Report},
};
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, StatefulInteractiveElement as _, Styled as _, Task, WeakEntity, Window,
    component::{WindowExt as _, dialog::DialogId, h_flex, v_flex},
    div,
};
use std::{path::PathBuf, sync::Arc};

pub(super) struct Panel {
    owner: WeakEntity<Gitok>,
    session: Arc<()>,
    repo: PathBuf,
    approved: PathBuf,
    id: Option<DialogId>,
    task: Option<Task<()>>,
    pub(super) result: Option<Result<Report, String>>,
}

impl Gitok {
    pub(super) fn workflows(
        &self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Panel>> {
        if w.has_active_dialog(cx)
            || self.operations.is_closing()
            || !matches!(&self.navigation.tab().filter, Some(GraphFilter::Outgoing))
        {
            return None;
        }
        let repo = self.navigation.repo()?.clone();
        let approved = self.settings.tool(&repo, ACTIONLINT)?.to_owned();
        let target = self.selected_repo()?.status()?.branch.push_target()?;
        let owner = cx.weak_entity();
        let panel = cx.new(|cx: &mut Context<Panel>| {
            let path = repo.clone();
            let program = approved.clone();
            let task = cx.spawn(async move |this, cx| {
                let report = cx
                    .background_spawn(async move { workflows::check(&path, &target, &program) })
                    .await;
                let _ = this.update(cx, |p, cx| {
                    p.task = None;
                    p.result = Some(report);
                    cx.notify();
                });
            });
            Panel {
                owner,
                session: self.project.session.clone(),
                repo,
                approved,
                id: None,
                task: Some(task),
                result: None,
            }
        });
        let content = panel.clone();
        let id = w.open_dialog(cx, move |d, w, _| {
            d.title(text::TITLE)
                .width(w.viewport_size().width * 0.81)
                .centered()
                .child(content.clone())
        });
        panel.update(cx, |p, _| p.id = Some(id));
        Some(panel)
    }
}
impl Panel {
    fn active(&self, cx: &Context<Self>) -> Option<Entity<Gitok>> {
        let owner = self.owner.upgrade()?;
        let app = owner.read(cx);
        (Arc::ptr_eq(&app.project.session, &self.session)
            && app.navigation.repo() == Some(&self.repo)
            && app.settings.tool(&self.repo, ACTIONLINT) == Some(self.approved.as_path()))
        .then_some(owner)
    }
    pub(super) fn open(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Ok(report)) = &self.result else {
            return;
        };
        let Some(file) = report.files.get(i) else {
            return;
        };
        let Some(owner) = self.active(cx) else {
            return;
        };
        let Some(id) = self.id.take() else {
            return;
        };
        let pair = Arc::new(report.range.clone());
        w.close_dialog_by_id(id, cx);
        owner.update(cx, |app, cx| {
            app.open_comparison(
                Range {
                    pair: pair.clone(),
                    filter: Default::default(),
                },
                cx,
            );
            app.open_file(Source::Compare(pair), file.change.clone(), cx);
        });
    }
}

impl Render for Panel {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = v_flex()
            .text_sm()
            .gap_2()
            .child(self.repo.display().to_string())
            .child(text::HELP);
        if self.active(cx).is_none() {
            return body.child(text::MOVED);
        }
        let report = match &self.result {
            None => return body.child(controls::LOADING),
            Some(Err(e)) => return body.child(e.clone()),
            Some(Ok(report)) => report,
        };
        body = body.child(format!(
            "{}..{}",
            &report.range.before().oid[..10],
            &report.range.after().oid[..10]
        ));
        if report.files.is_empty() {
            return body.child(text::NONE);
        }
        let mut rows = v_flex()
            .id("workflow-report")
            .max_h(w.viewport_size().height * 0.45)
            .gap_2()
            .overflow_y_scroll();
        for (i, file) in report.files.iter().enumerate() {
            rows = rows.child(
                h_flex()
                    .gap_2()
                    .child(div().flex_1().child(file.change.path.display().to_string()))
                    .child(
                        button(("diff", i), text::OPEN, true, cx)
                            .on_click(cx.listener(move |p, _, w, cx| p.open(i, w, cx))),
                    ),
            );
            if file.findings.is_empty() {
                rows = rows.child(text::CLEAN);
            }
            for issue in &file.findings {
                rows = rows.child(format!(
                    "{}:{} · {} · {}",
                    issue.line, issue.column, issue.kind, issue.message
                ));
            }
        }
        body.child(rows)
    }
}
