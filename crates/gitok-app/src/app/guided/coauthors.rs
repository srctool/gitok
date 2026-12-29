use super::*;
use gpui_kit::component::input::Input;

pub(super) struct Form {
    name: Entity<InputState>,
    email: Entity<InputState>,
    warning: Option<&'static str>,
}

impl Form {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Guide>) -> Self {
        Self {
            name: cx.new(|cx| InputState::new(window, cx).placeholder(text::AUTHOR_NAME)),
            email: cx.new(|cx| InputState::new(window, cx).placeholder(text::AUTHOR_EMAIL)),
            warning: None,
        }
    }
}

fn append(footer: &str, name: &str, email: &str) -> Result<String, &'static str> {
    let name = name.trim();
    let email = email.trim();
    if name.is_empty()
        || [name, email]
            .iter()
            .any(|s| s.contains(['<', '>']) || s.chars().any(char::is_control))
        || email.chars().any(char::is_whitespace)
        || !email
            .split_once('@')
            .is_some_and(|(user, host)| !user.is_empty() && !host.is_empty() && !host.contains('@'))
    {
        return Err(text::BAD_AUTHOR);
    }
    for line in footer.lines() {
        if let Some((key, who)) = line.split_once(':')
            && key.trim().eq_ignore_ascii_case("Co-authored-by")
            && let Some((_, address)) = who.trim_end().trim_end_matches('>').rsplit_once('<')
            && address.trim().eq_ignore_ascii_case(email)
        {
            return Err(text::DUPLICATE_AUTHOR);
        }
    }
    Ok(
        format!("{}\nCo-authored-by: {name} <{email}>", footer.trim_end())
            .trim_start_matches('\n')
            .to_owned(),
    )
}

impl Guide {
    pub(in crate::app) fn add_author(
        &mut self,
        name: &str,
        email: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let result = append(&self.fields[4].read(cx).value(), name, email);
        self.authors.warning = result.as_ref().err().copied();
        if let Ok(value) = result {
            self.fields[4].update(cx, |input, cx| input.set_value(value, window, cx));
        }
        cx.notify();
    }
    pub(super) fn author_form(&self, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .gap_1()
            .child(
                h_flex()
                    .gap_1()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&self.authors.name)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&self.authors.email)),
                    )
                    .child(
                        button("add-author", text::ADD_AUTHOR, true, cx).on_click(cx.listener(
                            |guide, _, window, cx| {
                                let name = guide.authors.name.read(cx).value();
                                let email = guide.authors.email.read(cx).value();
                                guide.add_author(&name, &email, window, cx);
                                if guide.authors.warning.is_none() {
                                    for field in [&guide.authors.name, &guide.authors.email] {
                                        field.update(cx, |input, cx| {
                                            input.set_value("", window, cx)
                                        });
                                    }
                                }
                            },
                        )),
                    ),
            )
            .children(self.authors.warning)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn credits_are_unique_and_single_line() {
        let footer = append("Refs: #1", "Ada", "ada@example.org").unwrap();
        assert_eq!(
            append(&footer, "Other", "ADA@example.org"),
            Err(text::DUPLICATE_AUTHOR)
        );
        assert!(append("", "A\nFixes: #2", "a@b").is_err());
        assert!(append("", "Ada", "not email").is_err());
        assert_eq!(
            append(&footer, "Bob", "b@c").unwrap(),
            "Refs: #1\nCo-authored-by: Ada <ada@example.org>\nCo-authored-by: Bob <b@c>"
        );
    }
}
