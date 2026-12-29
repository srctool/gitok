//! Seleksi baris memakai salinan diff yang ditinjau, bukan posisi pada diff baru.

use super::{Action, Gitok, Source};
use crate::components::{Focuses, button, hint, open_row, primary_button};
use crate::i18n::review as review_text;
use crate::i18n::{changes as messages, controls};
use gitok_core::{Area, Change, Hunk};
use gpui_kit::{
    AppContext as _, Context, Div, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, Stateful, StatefulInteractiveElement as _, Styled as _, WeakEntity, Window,
    component::{ActiveTheme as _, WindowExt as _, dialog::DialogId, h_flex, v_flex},
    div,
    prelude::FluentBuilder as _,
    px,
};
use std::path::PathBuf;

const PAGE: usize = 8;

#[derive(Clone, Copy)]
enum Control {
    Row(usize),
    Page(usize),
    Cancel,
    Apply,
    Stash,
}

struct Picker {
    owner: WeakEntity<Gitok>,
    dialog: Option<DialogId>,
    repo: PathBuf,
    change: Change,
    area: Area,
    hunk: Hunk,
    rows: Vec<String>,
    selected: Vec<bool>,
    reviewing_stash: bool,
    first: usize,
    focus: Focuses,
}

pub(super) fn open(app: &Gitok, ix: usize, window: &mut Window, cx: &mut Context<Gitok>) {
    if window.has_active_dialog(cx) {
        return;
    }
    let Some(repo) = app.navigation.repo().cloned() else {
        return;
    };
    let Some(file) = &app.navigation.tab().file else {
        return;
    };
    let Source::Area(area) = file.source else {
        return;
    };
    let hunk = file.parts[ix].hunk.clone();
    let (mut old, mut new) = (hunk.old.start, hunk.new.start);
    let mut rows: Vec<String> = Vec::new();
    let mut changed = false;
    for line in hunk.text.split_terminator('\n') {
        match line.as_bytes().first() {
            Some(b'-') => {
                rows.push(messages::source_line(old, line));
                old += 1;
            }
            Some(b'+') => {
                rows.push(messages::source_line(new, line));
                new += 1;
            }
            Some(b' ') => {
                old += 1;
                new += 1;
            }
            Some(b'\\') => {
                if changed && let Some(last) = rows.last_mut() {
                    last.push_str(messages::NO_FINAL_NEWLINE);
                }
            }
            _ => return,
        }
        changed = line.starts_with(['+', '-']);
    }
    if rows.is_empty() {
        return;
    }
    let owner = cx.entity().downgrade();
    let title = messages::select_lines(&file.change.path);
    let view = cx.new(|_| Picker {
        owner,
        dialog: None,
        repo,
        change: file.change.clone(),
        area,
        hunk,
        selected: vec![false; rows.len()],
        reviewing_stash: false,
        rows,
        first: 0,
        focus: Focuses::default(),
    });
    let content = view.clone();
    let id = window.open_dialog(cx, move |dialog, _, _| {
        dialog
            .width(px(660.))
            .centered()
            .close_button(false)
            .title(title.clone())
            .child(content.clone())
    });
    view.update(cx, |view, _| view.dialog = Some(id));
}

impl Picker {
    fn activate(&mut self, control: Control, window: &mut Window, cx: &mut Context<Self>) {
        match control {
            Control::Apply if self.reviewing_stash => {}
            Control::Apply => self.submit(false, window, cx),
            Control::Stash if !self.reviewing_stash => {
                self.reviewing_stash = true;
                cx.notify()
            }
            Control::Stash => self.submit(true, window, cx),
            Control::Cancel => self.close(window, cx),
            Control::Page(start) => self.page(start, window, cx),
            Control::Row(ix) => {
                self.reviewing_stash = false;
                self.selected[ix] = !self.selected[ix];
                cx.notify();
            }
        }
    }

    // Dialog menangani Enter sebagai konfirmasi kecuali kontrol mengambilnya.
    fn control(element: Stateful<Div>, control: Control, cx: &mut Context<Self>) -> Stateful<Div> {
        element
            .on_click(cx.listener(move |this, _, window, cx| this.activate(control, window, cx)))
            .capture_key_down(cx.listener(
                move |this, event: &gpui_kit::KeyDownEvent, window, cx| {
                    match event.keystroke.key.as_str() {
                        "enter" | "space" => this.activate(control, window, cx),
                        "up" | "down" => {
                            let Control::Row(ix) = control else { return };
                            let next = if event.keystroke.key == "up" {
                                ix.saturating_sub(1)
                            } else {
                                (ix + 1).min(this.rows.len() - 1)
                            };
                            this.first = next / PAGE * PAGE;
                            this.focus.of(next, cx).focus(window, cx);
                            cx.notify();
                        }
                        _ => return,
                    }
                    cx.stop_propagation();
                    window.prevent_default();
                },
            ))
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.dialog.take() {
            window.close_dialog_by_id(id, cx);
        }
    }

    fn submit(&mut self, stash: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_none() {
            return;
        }
        let Some(hunk) = self.hunk.select_lines(self.selected.clone()) else {
            return;
        };
        self.close(window, cx);
        let _ = self.owner.update(cx, |app, cx| {
            if stash {
                if self.area == Area::Unstaged && app.navigation.repo() == Some(&self.repo) {
                    app.act(
                        self.repo.clone(),
                        Action::StashSelection(self.change.clone(), Some(hunk)),
                        window,
                        cx,
                    );
                }
                return;
            }
            let action = if self.area == Area::Staged {
                Action::UnstageHunk(self.change.clone(), hunk)
            } else {
                Action::StageHunk(self.change.clone(), hunk)
            };
            app.act(self.repo.clone(), action, window, cx);
        });
    }

    fn page(&mut self, start: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.first = start;
        self.focus.of(start, cx).focus(window, cx);
        cx.notify();
    }
}

impl Render for Picker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let staged = self.area == Area::Staged;
        let count = self.selected.iter().filter(|v| **v).count();
        let verb = if staged {
            crate::i18n::navigation::UNSTAGE
        } else {
            crate::i18n::navigation::STAGE
        };
        let end = (self.first + PAGE).min(self.rows.len());
        let rows = (self.first..end)
            .map(|ix| {
                let picked = self.selected[ix];
                let commit = picked != staged;
                let target = if self.reviewing_stash && picked {
                    messages::IN_STASH
                } else if commit {
                    review_text::IN_COMMIT
                } else {
                    review_text::UNSTAGED
                };
                let color = if commit {
                    cx.theme().success
                } else {
                    cx.theme().muted_foreground
                };
                let line = self.rows[ix].replace('\r', "␍");
                let label = messages::line_label(&line, target);
                let row = hint(open_row(ix, picked, label.clone(), cx), label)
                    .track_focus(&self.focus.of(ix, cx))
                    .child(if picked { "☑" } else { "☐" })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_family(cx.theme().mono_font_family.clone())
                            .child(line),
                    )
                    .child(div().flex_none().text_color(color).child(target));
                let row = Self::control(row, Control::Row(ix), cx);
                #[cfg(not(feature = "production"))]
                let row = row.when(ix == 0, |row| {
                    super::super::flows::measure(row, super::super::flows::FIRST_LINE)
                });
                row
            })
            .collect::<Vec<_>>();
        let mut footer = h_flex().gap_2();
        if self.rows.len() > PAGE {
            let start = self.first;
            let previous = button("previous-lines", controls::PREVIOUS, start > 0, cx)
                .when(start > 0, |b| {
                    Self::control(b, Control::Page(start - PAGE), cx)
                });
            let next = button("next-lines", controls::NEXT, end < self.rows.len(), cx)
                .when(end < self.rows.len(), |b| {
                    Self::control(b, Control::Page(end), cx)
                });
            footer = footer
                .child(previous)
                .child(messages::line_range(start + 1, end, self.rows.len()))
                .child(next);
        }
        let cancel = Self::control(
            button("cancel-lines", crate::i18n::navigation::CANCEL, true, cx),
            Control::Cancel,
            cx,
        );
        let apply = primary_button(
            "apply-lines",
            crate::i18n::operations::run_selected(verb, count),
            count > 0 && !self.reviewing_stash,
            cx,
        )
        .when(count > 0 && !self.reviewing_stash, |b| {
            Self::control(b, Control::Apply, cx)
        });
        #[cfg(not(feature = "production"))]
        let apply = super::super::flows::measure(apply, super::super::flows::APPLY_LINES);
        footer = footer.child(div().flex_1()).child(cancel).child(apply);
        if self.area == Area::Unstaged {
            let stash = button(
                "stash-lines",
                if self.reviewing_stash {
                    messages::STASH_SELECTION
                } else {
                    messages::STASH_LINES
                },
                count > 0,
                cx,
            )
            .when(count > 0, |b| Self::control(b, Control::Stash, cx));
            #[cfg(not(feature = "production"))]
            let stash = super::super::flows::measure(stash, super::super::flows::STASH_LINES);
            footer = footer.child(stash);
        }
        let guide = if self.reviewing_stash {
            messages::stash_summary(&self.change.path, Some(count), false)
        } else {
            review_text::SELECT_CHANGES_HINT.to_owned()
        };
        v_flex()
            .gap_2()
            .text_sm()
            .child(guide)
            .children(rows)
            .child(footer)
    }
}
