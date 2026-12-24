//! Keeps the keys that an agent got out of whatever anybody reads.

use std::fmt;

/// How much of a key is looked for where a text was cut. Less than that says nothing, and is in many words.
const SHORTEST_PART: usize = 4;

/// The values of variables, each with the name of its variable.
#[derive(Clone, Default)]
pub(crate) struct Keys(Vec<Key>);

#[derive(Clone)]
struct Key {
    name: String,
    /// The value as it is, and as it stands inside of quotes.
    forms: Vec<String>,
}

/// Only names, because this can end in a message.
impl fmt::Debug for Keys {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.debug_list().entries(self.0.iter().map(|key| &key.name)).finish()
    }
}

impl Keys {
    pub fn new(values: impl IntoIterator<Item = (String, String)>) -> Self {
        let mut keys: Vec<_> =
            values.into_iter().map(|(name, value)| Key::new(name, value)).collect();

        // One can be the start of another one.
        keys.sort_by_key(|key| std::cmp::Reverse(key.forms[0].len()));

        Self(keys)
    }

    /// The variable whose value is in a text.
    pub fn in_text(&self, text: &str) -> Option<&str> {
        let has = |key: &&Key| key.forms.iter().any(|form| text.contains(form));

        self.0.iter().find(has).map(|key| &*key.name)
    }

    /// A text with the names of the variables in place of their values. Whoever shortens a text does it after this,
    /// because half a key is still too much.
    pub fn without(&self, text: &str) -> String {
        self.0.iter().fold(text.to_owned(), |text, key| {
            key.forms.iter().fold(text, |text, form| text.replace(form, &key.shown()))
        })
    }

    /// The same for a text whose end was cut off, perhaps in the middle of a key.
    pub fn without_at_end(&self, text: &str) -> String {
        // It can also be cut in the middle of a letter.
        let whole = text.trim_end_matches(char::REPLACEMENT_CHARACTER);

        let part = self.longest(|form| {
            let mut parts = form.char_indices().rev().map(|(at, _)| &form[..at]);

            whole
                .ends_with(form)
                .then_some(form)
                .or_else(|| parts.find(|part| whole.ends_with(part)))
        });

        match part {
            Some((key, length)) => self.without(&whole[..whole.len() - length]) + &key.shown(),
            None => self.without(text),
        }
    }

    /// The same for one whose start was cut off.
    pub fn without_at_start(&self, text: &str) -> String {
        let whole = text.trim_start_matches(char::REPLACEMENT_CHARACTER);

        let part = self.longest(|form| {
            let mut parts = form.char_indices().map(|(at, _)| &form[at..]);

            parts.find(|part| whole.starts_with(part))
        });

        match part {
            Some((key, length)) => key.shown() + &self.without(&whole[length..]),
            None => self.without(text),
        }
    }

    /// The key with the longest part that was found, and how long that is. A shorter one can be in a longer one.
    fn longest<'k>(
        &'k self,
        find: impl Fn(&'k str) -> Option<&'k str>,
    ) -> Option<(&'k Key, usize)> {
        let found = self.0.iter().flat_map(|key| key.forms.iter().map(move |form| (key, form)));

        found
            .filter_map(|(key, form)| Some((key, find(form)?.len())))
            .filter(|(_, length)| *length >= SHORTEST_PART)
            .max_by_key(|(_, length)| *length)
    }
}

impl Key {
    fn new(name: String, value: String) -> Self {
        let inside = |quoted: String| quoted[1..quoted.len() - 1].to_owned();

        let mut forms = vec![value];

        for form in [serde_json::json!(forms[0]).to_string(), format!("{:?}", forms[0])] {
            let form = inside(form);

            if !forms.contains(&form) {
                forms.push(form);
            }
        }

        Self { name, forms }
    }

    fn shown(&self) -> String {
        format!("the value of {}", self.name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys() -> Keys {
        let pairs =
            [("ONE", "sk-abcdefgh"), ("TWO", "sk-abcdefgh-more"), ("THREE", "a\"b\u{e9}\ncdef")];

        Keys::new(pairs.map(|(name, value)| (name.to_owned(), value.to_owned())))
    }

    #[test]
    fn no_key_is_left_in_a_text() {
        let keys = keys();

        for (text, wanted) in [
            ("no sk-abcdefgh!", "no the value of ONE!"),
            ("sk-abcdefgh-more", "the value of TWO"),
            (r#""a\"bé\ncdef""#, "\"the value of THREE\""),
            ("nothing", "nothing"),
        ] {
            assert_eq!(keys.without(text), wanted);
        }

        assert_eq!(keys.in_text("x sk-abcdefgh-more"), Some("TWO"));

        assert_eq!(keys.in_text("sk-abcd"), None);
        assert_eq!(format!("{keys:?}"), r#"["TWO", "ONE", "THREE"]"#);
    }

    #[test]
    fn a_text_that_was_cut_has_no_part_of_a_key() {
        let keys = keys();

        for (text, wanted) in [
            ("is sk-abcdef", "is the value of ONE"),
            ("sk-abcdefgh, sk-abcdefgh", "the value of ONE, the value of ONE"),
            ("is sk-abcdefgh-mor", "is the value of TWO"),
            ("is a\"b\u{fffd}", "is a\"b\u{fffd}"),
            ("is a\"b\u{e9}\u{fffd}", "is the value of THREE"),
            ("is sk-", "is sk-"),
        ] {
            assert_eq!(keys.without_at_end(text), wanted);
        }

        for (text, wanted) in [
            ("defgh is wrong", "the value of ONE is wrong"),
            ("\u{fffd}ore is wrong", "\u{fffd}ore is wrong"),
            ("more is wrong", "the value of TWO is wrong"),
        ] {
            assert_eq!(keys.without_at_start(text), wanted);
        }
    }
}
