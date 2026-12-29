//! Tema pembaca diff. Jangan mengubah preferensi tampilan jendela atau
//! membuat ulang DiffState, yang menyimpan posisi dan seleksi pengguna.
use super::Gitok;
use crate::i18n::controls;
use crate::settings::Scheme;
use gpui_kit::{
    AnyElement, App, Bounds, Context, Element, ElementId, GlobalElementId, InspectorElementId,
    IntoElement, LayoutId, Pixels, WeakEntity, Window,
    component::{
        Theme, ThemeRegistry,
        button::Button,
        highlighter::HighlightTheme,
        menu::{DropdownMenu, PopupMenuItem},
    },
};
use std::sync::{Arc, LazyLock};

const OPTIONS: [(Scheme, &str); 5] = [
    (Scheme::System, crate::i18n::review::FOLLOW_APP),
    (Scheme::Light, crate::i18n::preferences::LIGHT),
    (Scheme::Dark, crate::i18n::preferences::DARK),
    (Scheme::Paper, crate::i18n::preferences::PAPER),
    (Scheme::Midnight, crate::i18n::preferences::MIDNIGHT),
];

impl Gitok {
    pub(super) fn choose_diff_theme(&mut self, scheme: Scheme, cx: &mut Context<Self>) {
        if let Err(reason) = self.settings.set_diff_theme(scheme) {
            self.notice = Some(reason.into());
        }
        cx.notify();
    }
}

pub(super) fn picker(owner: WeakEntity<Gitok>, scheme: Scheme) -> impl IntoElement {
    Button::new("diff-theme")
        .compact()
        .label(controls::DIFF_THEME)
        .dropdown_menu(move |mut menu, _, _| {
            for (value, name) in OPTIONS {
                let owner = owner.clone();
                menu = menu.item(PopupMenuItem::new(name).checked(scheme == value).on_click(
                    move |_, w, cx| {
                        let _ = owner.update(cx, |app, cx| app.choose_diff_theme(value, cx));
                        w.refresh();
                    },
                ));
            }
            menu
        })
}

pub(super) fn palette(scheme: Scheme, cx: &App) -> Theme {
    let mut result = Theme::global(cx).clone();
    let name = match scheme {
        Scheme::System => None,
        Scheme::Light => Some("Gitok Light"),
        Scheme::Dark => Some("Gitok Dark"),
        Scheme::Paper => Some("Gitok Paper"),
        Scheme::Midnight => Some("Gitok Midnight"),
    };
    if let Some(name) = name {
        result.apply_config(&ThemeRegistry::global(cx).themes()[name]);
        result.font_size = Theme::global(cx).font_size;
        result.mono_font_size = Theme::global(cx).mono_font_size;
    }
    result.highlight_theme = syntax(result.is_dark());
    result
}

// Teks juga harus terbaca di atas warna baris dan sorotan kata.
// Pertahankan bobot font agar lebar baris tidak berubah saat beralih tema.
fn syntax(dark: bool) -> Arc<HighlightTheme> {
    static PALETTES: LazyLock<[Arc<HighlightTheme>; 2]> = LazyLock::new(|| {
        [
            (
                HighlightTheme::default_light(),
                ["#491367", "#003058", "#00392d", "#582100", "#363443"],
            ),
            (
                HighlightTheme::default_dark(),
                ["#ffe2ff", "#d6f4ff", "#ceffe6", "#fff2c7", "#e0e4eb"],
            ),
        ]
        .map(
            |(mut palette, [keyword, function, string, number, comment])| {
                let style = |color: &str| {
                    serde_json::from_value(serde_json::json!({"color":color}))
                        .expect("valid syntax color")
                };
                let colors = &mut Arc::make_mut(&mut palette).style.syntax;
                colors.keyword = Some(style(keyword));
                colors.function = Some(style(function));
                colors.string = Some(style(string));
                colors.number = Some(style(number));
                colors.comment = Some(style(comment));
                colors.comment_doc = colors.comment;
                colors.boolean = colors.number;
                colors.constant = colors.number;
                colors.constructor = colors.function;
                colors.type_ = colors.function;
                colors.tag = colors.keyword;
                colors.property = colors.function;
                palette
            },
        )
    });
    PALETTES[usize::from(dark)].clone()
}

// gpui-component membaca warna pada tiga tahap, termasuk saat baris
// virtual dibuat. Pulihkan tema saat keluar dari tiap tahap, juga saat unwind.
struct Scoped<'a> {
    app: &'a mut App,
    alternate: &'a mut Theme,
}
impl Drop for Scoped<'_> {
    fn drop(&mut self) {
        std::mem::swap(Theme::global_mut(self.app), self.alternate);
    }
}

#[cfg(not(feature = "production"))]
thread_local! {
    pub(super) static PAINTED: std::cell::Cell<Option<gpui_kit::Hsla>>=const { std::cell::Cell::new(None) };
}

pub(super) struct Surface {
    child: AnyElement,
    theme: Box<Theme>,
}

pub(super) fn surface(child: impl IntoElement, scheme: Scheme, cx: &App) -> Surface {
    Surface {
        child: child.into_any_element(),
        theme: Box::new(palette(scheme, cx)),
    }
}

impl Surface {
    fn with_theme<T>(
        &mut self,
        cx: &mut App,
        render: impl FnOnce(&mut AnyElement, &mut App) -> T,
    ) -> T {
        let alternate = self.theme.as_mut();
        std::mem::swap(Theme::global_mut(cx), alternate);
        let guard = Scoped { app: cx, alternate };
        render(&mut self.child, guard.app)
    }
}

impl Element for Surface {
    type RequestLayoutState = ();
    type PrepaintState = ();
    fn id(&self) -> Option<ElementId> {
        None
    }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }
    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        w: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (
            self.with_theme(cx, |child, cx| child.request_layout(w, cx)),
            (),
        )
    }
    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        w: &mut Window,
        cx: &mut App,
    ) {
        self.with_theme(cx, |child, cx| {
            child.prepaint(w, cx);
        });
    }
    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        w: &mut Window,
        cx: &mut App,
    ) {
        self.with_theme(cx, |child, cx| {
            #[cfg(not(feature = "production"))]
            PAINTED.set(Some(Theme::global(cx).background));
            child.paint(w, cx);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::Hsla;

    fn luminance(color: Hsla) -> f32 {
        let rgb = color.to_rgb();
        let linear = |c: f32| {
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(rgb.r) + 0.7152 * linear(rgb.g) + 0.0722 * linear(rgb.b)
    }

    #[test]
    fn syntax_contrasts_with_added_removed_and_inline_backgrounds() {
        let themes: serde_json::Value =
            serde_json::from_str(include_str!("../../themes/gitok.json")).unwrap();
        for theme in themes["themes"].as_array().unwrap() {
            let palette = syntax(theme["mode"] == "dark");
            let color =
                |key: &str| serde_json::from_value::<Hsla>(theme["colors"][key].clone()).unwrap();
            let background = color("background");
            for key in ["success.background", "danger.background"] {
                let status = color(key);
                // Opasitas baris dan kata pada Diff gpui-component.
                let row = background.blend(status.opacity(0.12));
                let inline = row.blend(status.opacity(0.30));
                assert!(row != background && row != inline);
                for token in ["keyword", "string", "number", "function", "comment"] {
                    let text = luminance(palette.style.syntax.style(token).unwrap().color.unwrap());
                    for fill in [background, row, inline] {
                        let fill = luminance(fill);
                        let ratio = (text.max(fill) + 0.05) / (text.min(fill) + 0.05);
                        assert!(ratio >= 4.5, "{} {key} {token} {ratio}", theme["name"]);
                    }
                }
            }
        }
    }
}
