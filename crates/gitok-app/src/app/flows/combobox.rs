use super::*;
use crate::components::combobox;
use gpui_kit::{
    AppContext as _, IntoElement, ParentElement as _, Render, Styled as _,
    component::{dialog::DialogEntrance, v_flex},
    div,
};

struct Fields {
    selected: [usize; 2],
    count: usize,
    attempts: usize,
    reject: bool,
}

impl Render for Fields {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut form = v_flex().gap_2().text_size(px(18.));
        for (i, label) in ["Editor", "Terminal"].into_iter().enumerate() {
            let items = (0..self.count).map(|n| {
                let name =
                    format!("{label} {n} with a very long program name that must stay on one line");
                (n, name.into(), self.selected[i] == n)
            });
            let field = combobox(label, items, "Empty", cx, move |fields, n, _, cx| {
                fields.attempts += 1;
                if !fields.reject {
                    fields.selected[i] = n;
                }
                cx.notify();
            });
            form = form.child(measure(div().child(field), i));
        }
        form
    }
}

pub(super) async fn check(flow: &mut Flow<'_>) {
    let form = flow.with(|_, w, cx| {
        let form = cx.new(|_| Fields {
            selected: [0, 0],
            count: 45,
            attempts: 0,
            reject: false,
        });
        let content = form.clone();
        w.open_dialog(cx, move |d, _, _| {
            // Ukur pergeseran oleh daftar, tanpa gerak masuk dialog uji.
            d.centered()
                .entrance(DialogEntrance::None)
                .width(px(292.))
                .child(content.clone())
        });
        form
    });
    flow.draw();
    let read = |flow: &mut Flow<'_>| {
        flow.with_window(|_, cx| {
            let f = form.read(cx);
            (f.selected, f.attempts)
        })
    };
    let original = flow.control_center(1);
    flow.click_control(0);
    flow.pause(PAUSE).await;
    let opened = flow.control_center(1);
    flow.check(
        "a long list opens without displacing the next field",
        opened.is_some() && original == opened,
        format_args!("{original:?} -> {opened:?}"),
    );
    flow.press("down");
    flow.press("enter");
    flow.pause(PAUSE).await;
    let result = read(flow);
    flow.check(
        "click opens the list and keyboard confirms one option",
        result == ([1, 0], 1),
        format_args!("{result:?}"),
    );
    flow.press("space");
    flow.press("down");
    flow.press("escape");
    flow.pause(PAUSE).await;
    let result = read(flow);
    let active = flow.with_window(|w, cx| w.has_active_dialog(cx));
    flow.check(
        "Escape closes only the open list without applying a highlight",
        active && result == ([1, 0], 1),
        format_args!("{result:?}"),
    );
    if !active {
        return;
    }
    flow.press("enter");
    flow.press("down");
    flow.press("enter");
    flow.pause(PAUSE).await;
    let result = read(flow);
    flow.check(
        "Enter reopens at the committed option",
        result == ([2, 0], 2),
        format_args!("{result:?}"),
    );
    flow.press("tab");
    flow.press("space");
    flow.press("down");
    flow.press("enter");
    flow.pause(PAUSE).await;
    let result = read(flow);
    flow.check(
        "Tab moves to the next control and Space opens it",
        result == ([2, 1], 3),
        format_args!("{result:?}"),
    );
    flow.with_window(|_, cx| form.update(cx, |v, _| v.reject = true));
    flow.click_control(0);
    flow.press("up");
    flow.press("enter");
    flow.pause(PAUSE).await;
    flow.with_window(|_, cx| form.update(cx, |v, _| v.reject = false));
    flow.press("space");
    flow.press("up");
    flow.press("enter");
    flow.pause(PAUSE).await;
    let result = read(flow);
    flow.check(
        "rejected choice restores the previous value and cursor",
        result == ([1, 1], 5),
        format_args!("{result:?}"),
    );
    flow.click_control(1);
    flow.press("down");
    let point = flow.control_center(0).unwrap();
    flow.left_click(point.0 + 132., point.1);
    flow.pause(PAUSE).await;
    let result = read(flow);
    flow.check(
        "clicking outside cancels a highlighted option",
        result == ([1, 1], 5),
        format_args!("{result:?}"),
    );
    flow.click_control(0);
    for _ in 1..44 {
        flow.press("down");
    }
    flow.press("enter");
    flow.pause(PAUSE).await;
    let result = read(flow);
    flow.check(
        "keyboard can reach the last option beyond the visible menu",
        result == ([44, 1], 6),
        format_args!("{result:?}"),
    );
    flow.with_window(|_, cx| {
        form.update(cx, |v, cx| {
            v.count = 0;
            cx.notify();
        })
    });
    flow.click_control(0);
    flow.press("down");
    flow.press("enter");
    flow.pause(PAUSE).await;
    let result = read(flow);
    flow.check(
        "an empty picker cannot confirm an option",
        result == ([44, 1], 6),
        format_args!("{result:?}"),
    );
    flow.with_window(|w, cx| w.close_dialog(cx));
    let original = flow.with_window(|w, _| w.viewport_size());
    flow.with_window(|w, _| w.resize(gpui_kit::size(px(800.), px(500.))));
    let appearance = flow.with(|app, w, cx| {
        app.open_settings(cx);
        app.reopen_last(true, cx);
        let before = app.settings.appearance();
        app.choose_appearance(
            Appearance {
                font: FontSize::Large,
                ..before
            },
            w,
            cx,
        );
        before
    });
    flow.pause(Duration::from_millis(380)).await;
    flow.click_control(0);
    flow.pause(PAUSE).await;
    flow.press("down");
    flow.press("enter");
    flow.pause(PAUSE).await;
    let persisted = !crate::settings::Settings::load(crate::platform::folders::settings())
        .0
        .reopens_last();
    flow.with(|app, _, cx| {
        app.close_settings(cx);
    });
    flow.draw();
    flow.with(|app, _, cx| app.open_settings(cx));
    flow.pause(Duration::from_millis(300)).await;
    flow.click_control(0);
    flow.press("up");
    flow.press("enter");
    flow.pause(PAUSE).await;
    let restored = crate::settings::Settings::load(crate::platform::folders::settings())
        .0
        .reopens_last();
    flow.check(
        "Settings restores the persisted selection after reopening",
        persisted && restored,
        format_args!("{persisted}, {restored}"),
    );
    let kept = flow.with(|app, w, cx| {
        use crate::settings::DiffTool;
        app.settings.set_diff_tool(Some(DiffTool::Meld)).unwrap();
        app.apply_diff_selection(None, cx);
        let kept = app.settings.diff_tool() == Some(&DiffTool::Meld);
        app.choose_appearance(appearance, w, cx);
        app.close_settings(cx);
        kept
    });
    flow.check(
        "cancelling the executable chooser keeps the previous diff tool",
        kept,
        kept,
    );
    flow.with_window(|w, _| w.resize(original));
}
