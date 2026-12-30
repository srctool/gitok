//! One controlled value. A rejected save must restore the persisted selection,
//! while arrow navigation must leave the user's highlight alone.
use gpui_kit::{
    App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, RenderOnce,
    SharedString, Styled as _, Window,
    component::{
        IndexPath,
        searchable_list::SearchableListItem,
        select::{Select, SelectEvent, SelectState},
    },
    div, px, relative,
};

#[derive(Clone, PartialEq)]
struct Item {
    index: usize,
    label: SharedString,
}

impl SearchableListItem for Item {
    type Value = usize;
    fn title(&self) -> SharedString {
        self.label.clone()
    }
    fn value(&self) -> &usize {
        &self.index
    }
}

type Choose = Box<dyn Fn(usize, &mut Window, &mut App)>;

struct State {
    control: Entity<SelectState<Vec<Item>>>,
    items: Vec<Item>,
    choose: Choose,
}

#[derive(IntoElement)]
struct ComboBox {
    label: &'static str,
    items: Vec<Item>,
    active: Option<usize>,
    empty: &'static str,
    choose: Choose,
}

pub(crate) fn combobox<V: 'static, T: Clone + 'static>(
    label: &'static str,
    choices: impl IntoIterator<Item = (T, SharedString, bool)>,
    empty: &'static str,
    cx: &Context<V>,
    choose: impl Fn(&mut V, T, &mut Window, &mut Context<V>) + 'static,
) -> impl IntoElement {
    let owner = cx.entity().downgrade();
    let mut values = Vec::new();
    let mut items = Vec::new();
    let mut active = None;
    for (index, (value, label, selected)) in choices.into_iter().enumerate() {
        if selected {
            active = Some(index);
        }
        items.push(Item { index, label });
        values.push(value);
    }
    ComboBox {
        label,
        items,
        active,
        empty,
        choose: Box::new(move |index, window, cx| {
            if let Some(value) = values.get(index) {
                let _ = owner.update(cx, |view, cx| {
                    choose(view, value.clone(), window, cx);
                    // Reconcile action-only choices, including a cancelled file picker.
                    cx.notify();
                });
            }
        }),
    }
}

impl RenderOnce for ComboBox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let selected = self.active.map(IndexPath::new);
        let state = window.use_keyed_state(self.label, cx, |w, cx: &mut Context<State>| {
            let control = cx
                .new(|cx| SelectState::new(self.items.clone(), selected, w, cx).searchable(false));
            cx.subscribe_in(&control, w, |s, _, event, w, cx| {
                if let SelectEvent::Confirm(Some(index)) = event {
                    (s.choose)(*index, w, cx);
                }
            })
            .detach();
            State {
                control,
                items: self.items.clone(),
                choose: Box::new(|_, _, _| {}),
            }
        });
        let disabled = self.items.is_empty();
        let control = state.update(cx, |state, cx| {
            state.choose = self.choose;
            let changed = state.items != self.items;
            if changed || state.control.read(cx).selected_value().copied() != self.active {
                state.control.update(cx, |control, cx| {
                    if changed {
                        control.set_items(self.items.clone(), window, cx);
                        state.items = self.items;
                    }
                    control.set_selected_index(selected, window, cx);
                });
            }
            state.control.clone()
        });
        div()
            .w(px(220.))
            .max_w(relative(1.))
            .h(px(34.))
            .min_w_0()
            .child(
                Select::new(&control)
                    .id(self.label)
                    .accessibility_label(self.label)
                    .placeholder(self.empty)
                    .disabled(disabled)
                    .menu_max_h(px(240.)),
            )
    }
}
