use super::{Message, text};
use crate::settings::CommitTemplate;
use regex::RegexBuilder;

fn list(raw: &str) -> impl Iterator<Item = &str> {
    raw.split(',').map(str::trim).filter(|s| !s.is_empty())
}

impl CommitTemplate {
    pub(super) fn kinds(&self) -> impl Iterator<Item = (&str, &str)> {
        list(&self.types).map(|part| {
            part.split_once(char::is_whitespace)
                .map(|(k, e)| (k, e.trim()))
                .unwrap_or((part, ""))
        })
    }
    pub(super) fn choices(&self) -> impl Iterator<Item = &str> {
        list(&self.scopes)
    }
    pub(super) fn shortcuts(&self) -> impl Iterator<Item = (&str, &str)> {
        self.aliases
            .lines()
            .filter_map(|line| line.split_once('='))
            .map(|(name, value)| (name.trim(), value.trim()))
    }
    pub(super) fn validate(&self) -> Result<(), &'static str> {
        let mut keys = std::collections::HashSet::new();
        if self.types.contains(['\n', '\r'])
            || self.kinds().next().is_none()
            || self.kinds().any(|(k, e)| {
                !keys.insert(k)
                    || !k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                    || e.contains(char::is_whitespace)
                    || (!e.is_empty() && e.is_ascii())
            })
        {
            return Err(text::BAD_TYPES);
        }
        keys.clear();
        if self.scopes.contains(['\n', '\r', '(', ')']) || self.choices().any(|s| !keys.insert(s)) {
            return Err(text::BAD_SCOPE);
        }
        keys.clear();
        if self
            .aliases
            .lines()
            .filter(|l| !l.trim().is_empty())
            .count()
            != self.shortcuts().count()
            || self.shortcuts().any(|(k, v)| {
                k.is_empty() || !keys.insert(k) || {
                    let m = self.parse(v);
                    m.summary == v
                        || m.summary.is_empty()
                        || self.check_scope(m.scope).is_err()
                        || m.compose().is_err()
                }
            })
        {
            return Err(text::BAD_ALIAS);
        }
        if !self.branch_pattern.is_empty()
            && (self.prefix.is_empty()
                || !self
                    .prefix
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"#_-".contains(&b))
                || self.pattern().is_none())
        {
            return Err(text::BAD_PATTERN);
        }
        Ok(())
    }
    fn pattern(&self) -> Option<regex::Regex> {
        RegexBuilder::new(&self.branch_pattern)
            .size_limit(256 * 1024)
            .build()
            .ok()
            .filter(|r| r.captures_len() == 2)
    }
    pub(super) fn ticket(&self, branch: &str) -> Option<String> {
        let captures = self.pattern()?.captures(branch)?;
        let n = captures.get(1)?.as_str();
        (n.bytes().all(|b| b.is_ascii_digit()) && n.parse::<u64>().is_ok_and(|x| x > 0))
            .then(|| format!("{}{n}", self.prefix))
    }
    pub(super) fn check_scope(&self, scope: &str) -> Result<(), &'static str> {
        if scope.is_empty() {
            return Ok(());
        }
        if (!self.multiple && scope.contains(','))
            || scope
                .split(',')
                .map(str::trim)
                .any(|s| s.is_empty() || (!self.custom && !self.choices().any(|v| v == s)))
        {
            return Err(text::BAD_SCOPE);
        }
        Ok(())
    }
    pub(super) fn toggle(&self, scope: &str, pick: &str) -> String {
        let mut items = list(scope).collect::<Vec<_>>();
        if items.contains(&pick) {
            items.retain(|s| *s != pick)
        } else {
            if !self.multiple {
                items.clear()
            }
            items.push(pick)
        }
        items.join(",")
    }
    pub(super) fn parse<'a>(&'a self, draft: &'a str) -> Message<'a> {
        let mut m = Message::parse_with(draft, self);
        if let Some((_, emoji)) = self.kinds().find(|(k, _)| *k == m.kind)
            && !emoji.is_empty()
            && let Some(rest) = m
                .summary
                .strip_prefix(emoji)
                .and_then(|s| s.strip_prefix(' '))
        {
            m.summary = rest;
        }
        m
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_custom_types_aliases_and_scopes() {
        let mut t = CommitTemplate {
            types: "ship 🚀, fix".into(),
            scopes: "api, web".into(),
            custom: false,
            aliases: "r = ship(api,web): release".into(),
            ..Default::default()
        };
        assert!(t.validate().is_ok());
        assert_eq!(t.parse("ship(api): 🚀 release").summary, "release");
        assert_eq!(t.toggle("api", "web"), "api,web");
        assert_eq!(t.toggle("api,web", "web"), "api");
        assert!(t.check_scope("external").is_err());
        t.multiple = false;
        assert_eq!(t.toggle("api", "web"), "web");
        assert!(t.check_scope("api,web").is_err());
        assert_eq!(t.validate(), Err(text::BAD_ALIAS));
        t.aliases = "broken = ship(".into();
        assert_eq!(t.validate(), Err(text::BAD_ALIAS));
        t.types = "fix, fix".into();
        assert_eq!(t.validate(), Err(text::BAD_TYPES));
    }

    #[test]
    fn branch_suggestions_require_one_numeric_capture() {
        let mut t = CommitTemplate {
            branch_pattern: "^feat/([0-9]+)-".into(),
            prefix: "PROJ-".into(),
            ..Default::default()
        };
        assert!(t.validate().is_ok());
        assert_eq!(t.ticket("feat/42-login").as_deref(), Some("PROJ-42"));
        assert_eq!(t.ticket("fix/42-login"), None);
        assert_eq!(t.ticket("feat/0-login"), None);
        for invalid in ["(", "feat", "(x)(y)"] {
            t.branch_pattern = invalid.into();
            assert_eq!(t.validate(), Err(text::BAD_PATTERN));
        }
    }
}
