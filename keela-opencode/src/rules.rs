//! What a setup may do, as the rules of OpenCode.
//!
//! See <https://opencode.ai/docs/permissions>. The last rule that fits counts, in one list for everything. So the
//! rules of all setups become one list: first what happens otherwise, then the rules that somebody wrote as they are,
//! and then what is allowed, what is confirmed, and what is denied.

use keela_target::options::Own;
use keela_target::values::{block, field, get, list, part, text, texts};
use keela_target::{Block, Field, Refused, Scope, Value};

use crate::options::{OTHERWISE, RULES};

/// The permissions of a setup, and what each does.
const PERMISSIONS: [(&str, Effect); 3] =
    [("allow", Effect::Allow), ("confirm", Effect::Ask), ("deny", Effect::Deny)];

/// Where the list stands in a configuration, and in the file of an agent.
pub const KEY: &str = "permissions";

const FIELDS: [&str; 4] = ["read", "write", "run", "connect"];

const ALL: &str = "*";
const READ: &str = "read";
const EDIT: &str = "edit";
const SHELL: &str = "shell";
const FETCH: &str = "webfetch";
/// The folder that a path outside of the project is in. It is looked at before the path itself.
const OUTSIDE: &str = "external_directory";

/// More rules than anybody has. Each of them is compared with others.
const MOST_RULES: usize = 500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    Allow,
    Ask,
    Deny,
}

impl Effect {
    const EACH: [Self; 3] = [Self::Allow, Self::Ask, Self::Deny];

    fn word(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Ask => "ask",
            Self::Deny => "deny",
        }
    }

    fn of(word: &str) -> Option<Self> {
        Self::EACH.into_iter().find(|effect| effect.word() == word)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    pub effect: Effect,
    pub action: String,
    pub resource: String,
}

impl Rule {
    pub fn new(effect: Effect, action: &str, resource: &str) -> Self {
        Self { effect, action: action.to_owned(), resource: resource.to_owned() }
    }

    fn value(&self) -> Value {
        let entry = |name: &str, value: &str| (name.to_owned(), text(value));

        Value::Map(vec![
            entry("action", &self.action),
            entry("resource", &self.resource),
            entry("effect", self.effect.word()),
        ])
    }

    fn of(value: &Value) -> Option<Self> {
        let Value::Map(entries) = value else {
            return None;
        };

        let word = |name: &str| get(value, name).and_then(Value::as_text);

        let rule = Self::new(Effect::of(word("effect")?)?, word("action")?, word("resource")?);

        (entries.len() == 3).then_some(rule)
    }

    /// The rule as an option has it.
    fn line(&self) -> String {
        format!("{} {} {}", self.effect.word(), self.action, self.resource)
    }

    fn of_line(line: &str) -> Option<Self> {
        let (effect, rest) = line.split_once(' ')?;
        let (action, resource) = rest.split_once(' ')?;

        let is_plain = !action.is_empty()
            && !resource.is_empty()
            && !line.contains(|letter: char| letter.is_control())
            && !action.contains(char::is_whitespace);

        is_plain.then_some(Self::new(Effect::of(effect)?, action, resource))
    }
}

pub fn values(rules: &[Rule]) -> Value {
    Value::List(rules.iter().map(Rule::value).collect())
}

/// The rules in a file, or nothing when OpenCode would not take them, or an option cannot have one of them.
pub fn of_values(value: &Value) -> Option<Vec<Rule>> {
    let Value::List(items) = value else {
        return None;
    };

    let rules: Vec<_> = items.iter().map(Rule::of).collect::<Option<_>>()?;

    let is_known = |rule: &Rule| Rule::of_line(&rule.line()).as_ref() == Some(rule);

    (rules.len() <= MOST_RULES && rules.iter().all(is_known)).then_some(rules)
}

/// The rules of an option that has them as they are.
pub fn own(option: &Own, block: &Block) -> Result<Vec<Rule>, Refused> {
    let lines = option.of(block)?.and_then(texts).unwrap_or_default();

    let rule = |line: String| {
        Rule::of_line(&line).ok_or_else(|| {
            Refused::field(option.field(), format!(
                "{line:?} in `{}` of the {} `{}` is no rule. Write what it does, the action, and what it is \
                 about, as in \"ask shell git push *\"",
                option.name, block.kind, block.name
            ))
        })
    };

    lines.into_iter().map(rule).collect()
}

/// An option with rules as they are.
pub fn option(option: &Own, rules: &[Rule]) -> Option<Field> {
    (!rules.is_empty()).then(|| field(option.name, list(rules.iter().map(Rule::line))))
}

/// The one list of all setups.
pub fn write(setups: &[&Block]) -> Result<Vec<Rule>, Refused> {
    let mut first: Option<Rule> = None;
    let mut all = Vec::new();

    for setup in setups {
        let word = OTHERWISE.of(setup)?.and_then(Value::as_text);

        if let Some(effect) = word.and_then(Effect::of) {
            let rule = Rule::new(effect, ALL, ALL);

            if first.as_ref().is_some_and(|first| *first != rule) {
                let why = "two setups have another `otherwise`, and OpenCode has one for all of them. Keep one";

                return Err(Refused::field(OTHERWISE.field(), why).of(setup));
            }

            first = Some(rule);
        }

        all.extend(own(&RULES, setup).map_err(|refused| refused.of(setup))?);
    }

    for (permission, effect) in PERMISSIONS {
        let mut group = Vec::new();

        for setup in setups {
            let Some(block) = setup.field(permission).and_then(|field| field.value.as_block())
            else {
                continue;
            };

            for rule in shared(&setup.name, block, effect).map_err(|refused| refused.of(setup))? {
                if !group.contains(&rule) {
                    group.push(rule);
                }
            }
        }

        all.extend(group);
    }

    Ok(first.into_iter().chain(all).collect())
}

/// The rules for the fields of one permission.
fn shared(setup: &str, permission: &Block, effect: Effect) -> Result<Vec<Rule>, Refused> {
    let mut found = Vec::new();

    for field in FIELDS {
        for text in permission.words(field) {
            let rules = rules_for(effect, field, text).map_err(|why| {
                Refused::field(
                    format!("{}.{field}", permission.kind),
                    format!(
                        "`{field}` of `{}` in the setup `{setup}` cannot have {text:?}: {why}",
                        permission.kind
                    ),
                )
            })?;

            found.extend(rules);
        }
    }

    Ok(found)
}

fn rules_for(effect: Effect, field: &str, text: &str) -> Result<Vec<Rule>, String> {
    if text.trim() != text || text.is_empty() || text.contains(char::is_control) {
        return Err("it has to be one line without spaces around it".to_owned());
    }

    // Nothing takes their meaning away, so no rule can have them as they are.
    if text.contains(['*', '?']) {
        return Err(
            "`*` and `?` stand for other letters in a rule. Write the rule itself into the option `rules`"
                .to_owned(),
        );
    }

    let (action, found) = match field {
        // A command counts with whatever it gets. `git log *` also covers `git log` alone.
        "run" => (SHELL, vec![format!("{text} *")]),
        "connect" => (FETCH, addresses(effect, text)?),
        field => return paths(effect, if field == "read" { READ } else { EDIT }, text),
    };

    Ok(found.iter().map(|resource| Rule::new(effect, action, resource)).collect())
}

/// The addresses of a host. OpenCode compares them as the model wrote them.
fn addresses(effect: Effect, text: &str) -> Result<Vec<String>, String> {
    let (host, port) = match text.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (text, None),
    };

    let is_letter =
        |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"-.".contains(&byte);

    let is_port = |port: &str| !port.is_empty() && port.bytes().all(|byte| byte.is_ascii_digit());

    if host.is_empty() || !host.bytes().all(is_letter) || !port.is_none_or(is_port) {
        return Err(
            "a rule here takes the name of a host in small letters, and a port after a `:` where it has one"
                .to_owned(),
        );
    }

    // A limit counts for every way to get there, and what is allowed only for the safe one.
    let scheme = if effect == Effect::Allow { "https" } else { ALL };

    let mut found = vec![format!("{scheme}://{text}"), format!("{scheme}://{text}/*")];

    if effect != Effect::Allow && port.is_none() {
        found.push(format!("{scheme}://{text}:*"));
    }

    Ok(found)
}

/// A file, or a folder with everything in it.
///
/// OpenCode has a path in the project from there on, and any other one from the root on. A name alone counts in every
/// folder below for a limit, and `allow` gets only the one place.
fn paths(effect: Effect, action: &str, text: &str) -> Result<Vec<Rule>, String> {
    let path = text.replace('\\', "/");

    // OpenCode compares paths without any, so a limit with one could hold nothing back.
    if path.split('/').any(|name| name == "..") {
        return Err(
            "a rule cannot leave a folder with `..`. Write the whole path, or begin it with `~/`"
                .to_owned(),
        );
    }

    let mut path = path.as_str();

    while let Some(rest) = path.strip_prefix("./") {
        path = rest.trim_start_matches('/');
    }

    let rule = |action: &str, resource: &str| Rule::new(effect, action, resource);

    if matches!(path, "" | ".") {
        return Ok(vec![rule(action, ALL)]);
    }

    let short = path.trim_end_matches('/');

    if short.is_empty() || short.split('/').skip(1).any(|name| matches!(name, "" | ".")) {
        return Err("it is no path of a file or a folder".to_owned());
    }

    let inside = format!("{short}/*");
    let is_drive = short.as_bytes().get(1) == Some(&b':');
    let is_outside = short.starts_with(['/', '~']) || short.starts_with("$HOME") || is_drive;

    let mut found = vec![rule(action, short), rule(action, &inside)];

    if is_outside && effect == Effect::Allow {
        found.push(rule(OUTSIDE, &inside));
    }

    if !is_outside && !short.contains('/') && effect != Effect::Allow {
        found.push(rule(action, &format!("*/{short}")));
        found.push(rule(action, &format!("*/{inside}")));
    }

    Ok(found)
}

/// The fields of a setup for the rules in a file. As many as possible from the end become shared fields, and only when
/// they make the same rules again. All before them stay as they are.
pub fn read(rules: &[Rule]) -> (Vec<Field>, Vec<Field>) {
    let mut own = Vec::new();

    let otherwise = rules
        .first()
        .filter(|rule| rule.effect != Effect::Allow && rule.action == ALL && rule.resource == ALL);

    let rest = match otherwise {
        Some(rule) => {
            own.push(field(OTHERWISE.name, text(rule.effect.word())));
            &rules[1..]
        }

        None => rules,
    };

    let (at, shared) = (0..=rest.len())
        .find_map(|at| Some((at, fields(&rest[at..])?)))
        .expect("no rules are no fields");

    own.extend(option(&RULES, &rest[..at]));

    (shared, own)
}

/// The permissions that make exactly these rules.
fn fields(rules: &[Rule]) -> Option<Vec<Field>> {
    let mut left = rules;
    let mut found = Vec::new();

    for (permission, effect) in PERMISSIONS {
        let mut words: [(&str, Vec<String>); 4] = FIELDS.map(|field| (field, Vec::new()));

        for (name, values) in &mut words {
            while let Some(value) = left.first().and_then(|rule| candidate(effect, name, rule)) {
                let Some(rest) = rules_for(effect, name, &value)
                    .ok()
                    .and_then(|made| left.strip_prefix(made.as_slice()))
                else {
                    break;
                };

                values.push(value);
                left = rest;
            }
        }

        let words = words.into_iter().filter(|(_, values)| !values.is_empty());
        let words: Vec<_> = words.map(|(name, values)| field(name, list(values))).collect();

        found.extend(part(permission, words));
    }

    if !left.is_empty() {
        return None;
    }

    // The same thing twice would only be written once.
    let again = block("setup", "a", found.clone());
    let is_same = write(&[&again]).is_ok_and(|made| made == rules);

    is_same.then_some(found)
}

/// What could have become a rule. Whether it did is for others to say.
fn candidate(effect: Effect, field: &str, rule: &Rule) -> Option<String> {
    let action = match field {
        "read" => READ,
        "write" => EDIT,
        "run" => SHELL,
        _ => FETCH,
    };

    if rule.effect != effect || rule.action != action {
        return None;
    }

    let resource = rule.resource.as_str();

    match field {
        "run" => resource.strip_suffix(" *").map(str::to_owned),
        "connect" => resource.split_once("://").map(|(_, host)| host.to_owned()),
        _ if resource == ALL => Some(".".to_owned()),
        _ => Some(resource.to_owned()),
    }
}

/// The tools of OpenCode behind the words of Keela.
const TOOLS: [(&str, &[&str]); 6] = [
    ("read", &[READ]),
    ("search", &["glob", "grep"]),
    ("edit", &[EDIT]),
    ("run", &[SHELL]),
    ("fetch", &[FETCH]),
    ("web_search", &["websearch"]),
];

/// OpenCode asks before it reads one of these. A rule for everything would take that away. See
/// <https://opencode.ai/docs/permissions#defaults>.
const PRIVATE: [(Effect, &str); 3] =
    [(Effect::Ask, "*.env"), (Effect::Ask, "*.env.*"), (Effect::Allow, "*.env.example")];

/// What an agent gets that has only some tools.
#[derive(Debug, Default)]
pub struct Only {
    /// The words of Keela.
    pub tools: Vec<String>,
    pub skills: Vec<String>,
    pub servers: Vec<String>,
    pub agents: Vec<String>,
}

/// The rules of an agent that has only some tools. `shared` are those of the setups. They come before these for
/// OpenCode, so what they say about these tools has to be there once more.
pub fn only(skills: &str, scope: Scope, only: &Only, shared: &[Rule]) -> Vec<Rule> {
    let mut granted: Vec<(String, String)> = Vec::new();
    let mut grant = |action: &str, resource: &str| granted.push((action.into(), resource.into()));

    let of = |word: &str| TOOLS.iter().find(|(known, _)| *known == word).map(|(_, all)| *all);

    for action in only.tools.iter().filter_map(|word| of(word)).flatten() {
        grant(action, ALL);
    }

    for name in &only.skills {
        grant("skill", name);

        // Its files are in no project there.
        if scope == Scope::Home {
            grant(OUTSIDE, &format!("~/{skills}{name}/*"));
        }
    }

    for name in &only.agents {
        grant("subagent", name);
    }

    for name in &only.servers {
        grant(&format!("{name}_*"), ALL);
    }

    let mut rules = vec![Rule::new(Effect::Deny, ALL, ALL)];

    rules.extend(granted.iter().map(|(action, one)| Rule::new(Effect::Allow, action, one)));

    if only.tools.iter().any(|word| word == "read") {
        rules.extend(PRIVATE.map(|(effect, name)| Rule::new(effect, READ, name)));
    }

    rules.extend(shared.iter().flat_map(|rule| narrowed(rule, &granted)));
    rules
}

/// A rule for all, so that it gives an agent nothing that it does not have.
fn narrowed(rule: &Rule, granted: &[(String, String)]) -> Vec<Rule> {
    // What is denied stays so, whoever has it.
    if rule.effect == Effect::Deny {
        return vec![rule.clone()];
    }

    let mut found = Vec::new();

    // It can fit to a part of the tools of a server. Nobody can say that part, so none of it is left.
    if rule.effect == Effect::Ask && rule.action != ALL && rule.action.contains(['*', '?']) {
        found.push(Rule { effect: Effect::Deny, ..rule.clone() });
    }

    found.extend(granted.iter().filter_map(|(action, resource)| {
        let action = narrower(&rule.action, action)?;
        let resource = narrower(&rule.resource, resource)?;

        Some(Rule::new(rule.effect, action, resource))
    }));

    found
}

/// The one of two patterns that the other one covers.
fn narrower<'p>(one: &'p str, other: &'p str) -> Option<&'p str> {
    if fits(other, one) { Some(one) } else { fits(one, other).then_some(other) }
}

/// Whether a whole text fits to a pattern, in which `*` stands for any letters and `?` for one.
pub fn fits(pattern: &str, text: &str) -> bool {
    let pattern: Vec<_> = pattern.chars().collect();
    let mut reached = vec![false; pattern.len() + 1];

    // Before the first letter, only a `*` can already be behind.
    reached[0] = true;

    for (at, letter) in pattern.iter().enumerate() {
        reached[at + 1] = reached[at] && *letter == '*';
    }

    for letter in text.chars() {
        let mut next = vec![false; pattern.len() + 1];

        for (at, wanted) in pattern.iter().enumerate() {
            next[at + 1] = match wanted {
                '*' => next[at] || reached[at + 1],
                '?' => reached[at],
                wanted => reached[at] && *wanted == letter,
            };
        }

        reached = next;
    }

    reached[pattern.len()]
}

/// The tools of an agent, when its rules are exactly those that a setup would write for them.
///
/// `skills` and `servers` are those that a setup can give it.
pub fn read_only(
    folder: &str,
    scope: Scope,
    rules: &[Rule],
    shared: &[Rule],
    (skills, servers): (&[Block], &[Block]),
) -> Option<Only> {
    let mut found = Only::default();

    let is_one_of = |all: &[Block], name: &str| all.iter().any(|one| one.name == name);

    for Rule { action, resource, .. } in rules.iter().filter(|rule| rule.effect == Effect::Allow) {
        let word = TOOLS.iter().find(|(_, all)| all.contains(&action.as_str()));

        let (names, name) = if let Some((word, _)) = word.filter(|_| resource == ALL) {
            (&mut found.tools, *word)
        } else if action == "skill" && is_one_of(skills, resource) {
            (&mut found.skills, resource.as_str())
        } else if let Some(name) = action.strip_suffix("_*").filter(|name| is_one_of(servers, name))
        {
            (&mut found.servers, name)
        } else {
            continue;
        };

        if !names.iter().any(|known| known == name) {
            names.push(name.to_owned());
        }
    }

    (only(folder, scope, &found, shared) == rules).then_some(found)
}
