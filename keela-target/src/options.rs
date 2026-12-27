//! Options that only one target has, each of which goes into one place of its files.
//!
//! A plugin lists its own ones. What one needs beside its value is for the plugin to write.

use crate::describe::{Limits, OptionField, OptionType};
use crate::protocol::Scope;
use crate::setup::{Block, Field, Value};
use crate::values::{field, get, option, texts};

/// What a file has and an option cannot have.
const NO_VALUE: &str = "a setup has no value like this one for it";

const FIX: &str = "Take it out, or apply the setup with `--home`";

const OFF: &str = "off";
const ON: &str = "on";

/// The target that has the options.
#[derive(Debug)]
pub struct Owner {
    /// What a setup calls it.
    pub name: &'static str,
    /// What people call it.
    pub title: &'static str,
}

/// An option, and where its value goes.
#[derive(Clone, Copy, Debug)]
pub struct Own {
    owner: &'static Owner,
    pub name: &'static str,
    /// The names that lead to it, with dots between them. Without any, the plugin writes it by itself.
    pub key: &'static str,
    takes: Takes,
    note: &'static str,
    /// A text that the target takes, when it refuses others.
    example: Option<&'static str>,
    /// Why only a person can have it, and no project.
    only_home: Option<&'static str>,
    /// Choices that no project can have, and the reason.
    ///
    /// Somebody who applies the setup of a project would choose for everyone else there, without them.
    risky: Option<(&'static [&'static str], &'static str)>,
    /// The values that keep the target from something. Without any word, each one does.
    limits: Option<&'static [&'static str]>,
}

#[derive(Clone, Copy, Debug)]
pub enum Takes {
    Bool,
    Int,
    Text,
    Choice(&'static [&'static str]),
    List,
    /// `off` or `on`, for a file that has `false` or `true`. Unlike a `Bool`, a project can be kept from one of
    /// both.
    Switch,
}

impl Own {
    pub const fn new(
        owner: &'static Owner,
        name: &'static str,
        key: &'static str,
        takes: Takes,
        note: &'static str,
    ) -> Self {
        Self {
            owner,
            name,
            key,
            takes,
            note,
            example: None,
            only_home: None,
            risky: None,
            limits: None,
        }
    }

    #[must_use]
    pub const fn example(mut self, text: &'static str) -> Self {
        self.example = Some(text);
        self
    }

    #[must_use]
    pub const fn only_home(mut self, why: &'static str) -> Self {
        self.only_home = Some(why);
        self
    }

    #[must_use]
    pub const fn risky(mut self, choices: &'static [&'static str], why: &'static str) -> Self {
        self.risky = Some((choices, why));
        self
    }

    /// Marks an option that keeps the target from something, whatever its value is.
    #[must_use]
    pub const fn limit(self) -> Self {
        self.limit_with(&[])
    }

    /// Marks the values that keep the target from something, by their first words.
    #[must_use]
    pub const fn limit_with(mut self, words: &'static [&'static str]) -> Self {
        self.limits = Some(words);
        self
    }

    pub fn describe(&self, of: &str) -> OptionField {
        let choice = |choices: &[&str]| {
            OptionType::Choice(choices.iter().map(ToString::to_string).collect())
        };

        let takes = match self.takes {
            Takes::Bool => OptionType::Bool,
            Takes::Int => OptionType::Int,
            Takes::Text => OptionType::Text,
            Takes::List => OptionType::TextList,
            Takes::Choice(choices) => choice(choices),
            // A sample has the first one, so it is one that a project can have.
            Takes::Switch if self.risky.is_some_and(|(risky, _)| risky.contains(&OFF)) => {
                choice(&[ON, OFF])
            }

            Takes::Switch => choice(&[OFF, ON]),
        };

        OptionField {
            of: of.to_owned(),
            name: self.name.to_owned(),
            takes,
            note: self.note.to_owned(),
            example: self.example.map(str::to_owned),
            scope: self.only_home.map(|_| Scope::Home),
            limits: self.limits.map(limits),
        }
    }

    /// The value that a block has for it, as the block says it.
    ///
    /// # Errors
    ///
    /// Fails for what only a person can choose.
    pub fn of<'b>(&self, scope: Scope, block: &'b Block) -> Result<Option<&'b Value>, String> {
        let Owner { name: target, title } = self.owner;

        let Some(value) = option(block, target, self.name) else {
            return Ok(None);
        };

        if let (Scope::Project, Some(why)) = (scope, self.only_home) {
            return Err(format!("no project can have `{}`, because {why}. {FIX}", self.name));
        }

        if let Some((choice, why)) = self.risk(scope, value) {
            return Err(format!(
                "no project can have `{} = {choice:?}`, because {why}. {FIX}",
                self.name
            ));
        }

        if is_below_zero(value) {
            return Err(format!(
                "`{}` is less than 0, and with that {title} cannot read its configuration. Give it another number",
                self.name
            ));
        }

        Ok(Some(value))
    }

    /// The option for what a file has.
    ///
    /// # Errors
    ///
    /// Says why there is none.
    pub fn read(&self, scope: Scope, value: &Value) -> Result<Field, String> {
        let value = match (self.takes, value) {
            (Takes::Bool, Value::Bool(_)) | (Takes::Text, Value::Text(_)) => Some(value.clone()),
            (Takes::Int, Value::Int(_)) if !is_below_zero(value) => Some(value.clone()),

            (Takes::Choice(choices), Value::Text(word)) => {
                choices.contains(&word.as_str()).then(|| value.clone())
            }

            (Takes::List, value) => texts(value).map(|_| value.clone()),

            (Takes::Switch, Value::Bool(is_on)) => {
                Some(Value::Text((if *is_on { ON } else { OFF }).to_owned()))
            }

            _ => None,
        };

        let value = value.ok_or(NO_VALUE)?;

        // It stays where it is, and whoever wants it chooses it for themselves.
        if let (Scope::Project, Some(why)) = (scope, self.only_home) {
            return Err(format!("no setup for a project can have it, because {why}"));
        }

        if let Some((choice, why)) = self.risk(scope, &value) {
            return Err(format!("no setup for a project can have {choice:?} there, because {why}"));
        }

        Ok(field(self.name, value))
    }

    /// The choice that this scope cannot have, and why.
    fn risk<'v>(&self, scope: Scope, value: &'v Value) -> Option<(&'v str, &'static str)> {
        let (choices, why) = self.risky.filter(|_| scope == Scope::Project)?;
        let choice = value.as_text().filter(|word| choices.contains(word))?;

        Some((choice, why))
    }

    /// The value as the file has it.
    fn written(&self, value: &Value) -> Value {
        match self.takes {
            Takes::Switch => Value::Bool(value.as_text() == Some(ON)),
            _ => value.clone(),
        }
    }
}

/// How a description says which values are limits. Without any word, each one is.
pub fn limits(words: &[&str]) -> Limits {
    if words.is_empty() {
        Limits::Any
    } else {
        Limits::Words(words.iter().map(ToString::to_string).collect())
    }
}

/// No number of an option is one of these, whatever it is for.
fn is_below_zero(value: &Value) -> bool {
    matches!(value, Value::Int(..0))
}

/// The settings for a file, each with the names that lead to it.
///
/// # Errors
///
/// Fails for what only a person can choose.
pub fn write(
    scope: Scope,
    all: &[Own],
    block: &Block,
) -> Result<Vec<(Vec<String>, Value)>, String> {
    let mut found = Vec::new();

    for own in all.iter().filter(|own| !own.key.is_empty()) {
        if let Some(value) = own.of(scope, block)? {
            found.push((own.key.split('.').map(str::to_owned).collect(), own.written(value)));
        }
    }

    Ok(found)
}

/// The options that a file sets. What none can have goes to `left`, by its key and with the reason.
pub fn read(
    scope: Scope,
    all: &[Own],
    entries: &Value,
    left: &mut Vec<(String, String)>,
) -> Vec<Field> {
    let mut fields = Vec::new();

    for own in all.iter().filter(|own| !own.key.is_empty()) {
        let found = own.key.split('.').try_fold(entries, |value, name| get(value, name));

        match found.map(|value| own.read(scope, value)) {
            Some(Ok(field)) => fields.push(field),
            Some(Err(why)) => left.push((own.key.to_owned(), why)),

            None => {}
        }
    }

    fields
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::values::{block, list, part, text};

    const DESK: Owner = Owner { name: "desk", title: "Desk" };

    const ALL: [Own; 4] = [
        Own::new(&DESK, "limit", "limits.most", Takes::Int, "How much"),
        Own::new(&DESK, "shell", "shell", Takes::Switch, "Whether it runs commands")
            .risky(&["on"], "commands would run there"),
        Own::new(&DESK, "level", "level", Takes::Choice(&["low", "high", "all"]), "How far")
            .risky(&["high", "all"], "it reaches too far"),
        Own::new(&DESK, "roots", "roots", Takes::List, "Where").only_home("it opens it"),
    ];

    fn setup(own: Vec<Field>) -> Block {
        block("setup", "a", part("desk", own).into_iter().collect())
    }

    #[test]
    fn an_option_goes_where_its_key_leads_and_comes_back() {
        let own = vec![
            field("limit", Value::Int(3)),
            field("shell", text("on")),
            field("level", text("all")),
            field("roots", list(["a".to_owned()])),
        ];

        let written = write(Scope::Home, &ALL, &setup(own.clone())).unwrap();
        let keys: Vec<_> = written.iter().map(|(key, _)| key.join(".")).collect();

        assert_eq!(keys, ["limits.most", "shell", "level", "roots"]);
        assert_eq!(written[1].1, Value::Bool(true));

        let file = Value::Map(vec![
            ("limits".to_owned(), Value::Map(vec![("most".to_owned(), Value::Int(3))])),
            ("shell".to_owned(), Value::Bool(true)),
            ("level".to_owned(), text("all")),
            ("roots".to_owned(), list(["a".to_owned()])),
        ]);

        let mut left = Vec::new();

        assert_eq!(read(Scope::Home, &ALL, &file, &mut left), own);
        assert_eq!(left, []);

        // In a project, only the limit is left.

        assert_eq!(read(Scope::Project, &ALL, &file, &mut left), own[..1]);

        let left: Vec<_> = left.iter().map(|(key, why)| format!("{key}: {why}")).collect();

        assert_eq!(
            left,
            [
                "shell: no setup for a project can have \"on\" there, because commands would run there",
                "level: no setup for a project can have \"all\" there, because it reaches too far",
                "roots: no setup for a project can have it, because it opens it",
            ]
        );
    }

    /// Keela tries a plugin with the first choice of each option, for a project, too.
    #[test]
    fn the_first_choice_of_a_switch_is_one_that_a_project_can_have() {
        let choices = |own: Own| match own.describe("setup").takes {
            OptionType::Choice(choices) => choices,
            other => panic!("{other:?}"),
        };

        let switch = Own::new(&DESK, "a", "a", Takes::Switch, "Whether");

        assert_eq!(choices(switch), ["off", "on"]);
        assert_eq!(choices(switch.risky(&["on"], "it opens it")), ["off", "on"]);
        assert_eq!(choices(switch.risky(&["off"], "it opens it")), ["on", "off"]);
    }

    #[test]
    fn a_project_is_refused_what_only_a_person_can_choose() {
        let refused = |scope, name: &str, value| {
            write(scope, &ALL, &setup(vec![field(name, value)])).unwrap_err()
        };

        assert_eq!(
            refused(Scope::Project, "level", text("high")),
            "no project can have `level = \"high\"`, because it reaches too far. Take it out, or apply the setup \
             with `--home`"
        );

        assert_eq!(
            refused(Scope::Project, "roots", list([])),
            "no project can have `roots`, because it opens it. Take it out, or apply the setup with `--home`"
        );

        assert_eq!(
            refused(Scope::Home, "limit", Value::Int(-1)),
            "`limit` is less than 0, and with that Desk cannot read its configuration. Give it another number"
        );

        let off = setup(vec![field("shell", text("off")), field("level", text("low"))]);

        assert_eq!(write(Scope::Project, &ALL, &off).unwrap()[0].1, Value::Bool(false));
    }

    #[test]
    fn a_value_of_another_kind_is_left() {
        for (own, value) in [
            (&ALL[0], Value::Int(-1)),
            (&ALL[0], text("3")),
            (&ALL[1], text("on")),
            (&ALL[2], text("other")),
            (&ALL[3], text("a")),
        ] {
            assert_eq!(own.read(Scope::Home, &value).unwrap_err(), NO_VALUE, "{}", own.name);
        }
    }
}
