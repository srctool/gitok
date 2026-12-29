//! Pencarian di baris yang benar-benar dimuat dari patch. Peta mini
//! mengelompokkan baris agar jumlah elemen tetap kecil untuk patch besar.
use super::*;
use crate::i18n::controls;
use gpui_kit::{
    Focusable as _, Subscription,
    component::{
        diff::DiffSpanHighlight,
        input::{Input, InputEvent, InputState},
    },
};

const LIMIT: usize = 1000;
const BANDS: usize = 80;

pub(super) struct Find {
    pub(in crate::app) input: Entity<InputState>,
    _events: Subscription,
    hits: Vec<DiffSpanHighlight>,
    current: usize,
    more: bool,
}

impl Find {
    pub(in crate::app) fn index(&self) -> (usize, usize) {
        (self.current, self.hits.len())
    }
    fn reveal(&self, view: &Entity<DiffState>, cx: &mut App) {
        if let Some(hit) = self.hits.get(self.current) {
            view.update(cx, |state, cx| {
                state.scroll_to_line(hit.position().clone(), cx)
            });
        }
    }

    pub(super) fn refresh(&mut self, view: &Entity<DiffState>, cx: &mut App) {
        self.hits.clear();
        self.current = 0;
        self.more = false;
        let query = self.input.read(cx).value();
        if query.is_empty() {
            return;
        }
        'files: for file in view.read(cx).files() {
            for (position, text) in file.source_lines() {
                for (start, _) in text.match_indices(query.as_str()) {
                    if self.hits.len() == LIMIT {
                        self.more = true;
                        break 'files;
                    }
                    self.hits.push(DiffSpanHighlight::new(
                        position.clone(),
                        start..start + query.len(),
                    ));
                }
            }
        }
        self.reveal(view, cx);
    }

    pub(super) fn highlights(&self) -> impl Iterator<Item = DiffSpanHighlight> + '_ {
        self.hits.iter().cloned().enumerate().map(|(i, hit)| {
            if i == self.current {
                hit.with_underline()
            } else {
                hit
            }
        })
    }
}

impl Gitok {
    pub(in crate::app) fn find_diff(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_covered() {
            return;
        }
        let Some(file) = self.navigation.file_mut() else {
            return;
        };
        if !matches!(file.shown, Some(Shown::Text(Ok(_)))) {
            return;
        }
        let find = file.find.get_or_insert_with(|| {
            let input =
                cx.new(|cx| InputState::new(window, cx).placeholder(controls::FIND_IN_DIFF));
            let events = cx.subscribe_in(&input, window, |app, field, event, _, cx| {
                let Some(file) = app.navigation.file_mut() else {
                    return;
                };
                let Some(find) = file.find.as_mut().filter(|f| f.input == *field) else {
                    return;
                };
                match event {
                    InputEvent::Change => find.refresh(&file.view, cx),
                    InputEvent::PressEnter { shift, .. } => app.step_match(!shift, cx),
                    _ => return,
                }
                cx.notify();
            });
            Find {
                input,
                _events: events,
                hits: vec![],
                current: 0,
                more: false,
            }
        });
        window.focus(&find.input.focus_handle(cx), cx);
        cx.notify();
    }

    pub(in crate::app) fn close_find(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self
            .navigation
            .file_mut()
            .and_then(|f| f.find.take())
            .is_some()
        {
            self.focus.focus(window, cx);
            cx.notify();
            return true;
        }
        false
    }

    fn step_match(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some(file) = self.navigation.file_mut() else {
            return;
        };
        let Some(find) = file.find.as_mut() else {
            return;
        };
        let n = find.hits.len();
        if n == 0 {
            return;
        }
        find.current = (find.current + if forward { 1 } else { n - 1 }) % n;
        find.reveal(&file.view, cx);
        cx.notify();
    }

    pub(super) fn find_bar(&self, find: &Find, cx: &Context<Self>) -> impl IntoElement {
        let (index, count) = find.index();
        h_flex()
            .flex_none()
            .flex_wrap()
            .gap_1()
            .px_3()
            .py_1()
            .child(div().w(px(185.)).child(Input::new(&find.input)))
            .child(format!(
                "{} / {count}{}",
                if count > 0 { index + 1 } else { 0 },
                if find.more { "+" } else { "" }
            ))
            .child(
                components::button("prev-match", controls::PREVIOUS, count > 0, cx)
                    .on_click(cx.listener(|app, _, _, cx| app.step_match(false, cx))),
            )
            .child(
                components::button("next-match", controls::NEXT, count > 0, cx)
                    .on_click(cx.listener(|app, _, _, cx| app.step_match(true, cx))),
            )
            .child(
                icon_button(
                    "close-find",
                    IconName::X,
                    crate::i18n::review::CLOSE_SEARCH,
                    cx,
                )
                .on_click(cx.listener(|app, _, window, cx| {
                    app.close_find(window, cx);
                })),
            )
    }
}

pub(super) struct Band {
    target: DiffLinePosition,
    added: bool,
    deleted: bool,
}

pub(super) fn overview(patch: &str, file: &DiffFile) -> Vec<Band> {
    let kinds = || {
        patch
            .lines()
            .skip_while(|l| !l.starts_with("@@ "))
            .filter_map(|l| {
                l.as_bytes()
                    .first()
                    .copied()
                    .filter(|b| matches!(b, b' ' | b'+' | b'-'))
            })
    };
    let group = kinds().count().div_ceil(BANDS).max(1);
    let mut bands = Vec::new();
    for (ix, ((pos, _), kind)) in file.source_lines().zip(kinds()).enumerate() {
        if ix % group == 0 {
            bands.push(Band {
                target: pos,
                added: false,
                deleted: false,
            });
        }
        let band = bands.last_mut().unwrap();
        band.added |= kind == b'+';
        band.deleted |= kind == b'-';
    }
    bands
}

impl OpenedFile {
    pub(super) fn minimap(&self, cx: &App) -> impl IntoElement {
        v_flex()
            .flex_none()
            .w(px(14.))
            .h_full()
            .bg(cx.theme().background)
            .children(self.bands.iter().enumerate().map(|(i, b)| {
                let color = match (b.added, b.deleted) {
                    (true, true) => cx.theme().warning,
                    (true, false) => cx.theme().success,
                    (false, true) => cx.theme().danger,
                    _ => cx.theme().border,
                };
                let target = b.target.clone();
                let view = self.view.clone();
                div()
                    .id(("diff-band", i))
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .bg(color)
                    .cursor_pointer()
                    .hover(|s| s.bg(cx.theme().primary))
                    .on_click(move |_, _, cx| {
                        view.update(cx, |state, cx| state.scroll_to_line(target.clone(), cx))
                    })
            }))
    }
}
