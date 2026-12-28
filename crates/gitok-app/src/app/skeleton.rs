//! Satu permintaan gambar ulang setelah ambang tunggu. Melepas Pending
//! saat hasil tiba atau tampilan ditutup ikut membatalkan timer.
use super::{Gitok, operations::redraw_after, queue::QUIET};
use gpui_kit::{
    AnyElement, App, Context, IntoElement, ParentElement as _, Styled as _, Task,
    component::{ActiveTheme as _, h_flex, v_flex},
    div, px, relative,
};
use std::time::Instant;

#[derive(Default)]
pub(super) struct Pending(Option<(Instant, Task<()>)>);

impl Pending {
    pub(super) fn start(cx: &mut Context<Gitok>) -> Self {
        Self(Some((Instant::now(), redraw_after(QUIET, cx))))
    }
    pub(super) fn finish(&mut self) {
        self.0 = None;
    }
    pub(super) fn visible(&self) -> bool {
        self.0
            .as_ref()
            .is_some_and(|(since, _)| since.elapsed() >= QUIET)
    }
    pub(super) fn render(&self, shape: Shape, cx: &App) -> AnyElement {
        if self.visible() {
            shape.render(cx)
        } else {
            div().into_any_element()
        }
    }
}

pub(super) enum Shape {
    Project,
    List,
    Code,
}

impl Shape {
    pub(super) fn render(&self, cx: &App) -> AnyElement {
        let color = cx.theme().muted_foreground.opacity(0.14);
        let bar = |width: f32, height: f32| {
            div()
                .w(relative(width))
                .h(px(height))
                .rounded_sm()
                .bg(color)
        };
        let mut body = v_flex().size_full().overflow_hidden().px_6().py_2();
        if matches!(self, Self::Project) {
            body = body.child(div().flex_none().pb_4().child(bar(0.55, 22.)));
        }
        let code = matches!(self, Self::Code);
        let widths = [0.44, 0.68, 0.50, 0.76, 0.37, 0.59];
        body.children((0..if code { 20 } else { 9 }).map(|i| {
            let width = widths[i % widths.len()];
            let mut text = v_flex().flex_1().min_w_0().gap_1().child(bar(width, 9.));
            if !code {
                text = text.child(bar(width * 0.6, 6.));
            }
            h_flex()
                .flex_none()
                .h(px(if code { 21. } else { 44. }))
                .gap_3()
                .child(
                    div()
                        .w(px(if code { 24. } else { 14. }))
                        .h(px(if code { 8. } else { 14. }))
                        .rounded_sm()
                        .bg(color),
                )
                .child(text)
        }))
        .into_any_element()
    }
}
