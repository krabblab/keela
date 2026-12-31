//! Checks what only shows once a setup is worked out, and compares it with what its targets have.

use std::collections::{HashMap, HashSet};

use crate::describe::{Description, OptionType};
use crate::install::OPTION;
use crate::names::{LONGEST_NAME, Together, is_inside, is_name, is_variable};
use crate::protocol::Scope;
use crate::reduce::{Gap, gap_in, said};
use crate::setup::{Block, Field, Part, Place, Value};

/// A mistake in a setup.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Finding {
    pub place: Place,
    pub message: String,
    pub help: String,
}

/// Something that does not reach a target, because the target has nothing like it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Omission {
    pub place: Place,
    /// The name of the target.
    pub target: String,
    /// Which part of the setup it is, such as ``the `hooks` of the agent `reviewer` ``.
    pub what: String,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Verified {
    pub mistakes: Vec<Finding>,
    pub omitted: Vec<Omission>,
}

/// Blocks inside of an agent or a setup that say what it may do.
pub const PERMISSIONS: [(&str, &str); 3] = [
    ("allow", "What it does without a question"),
    ("confirm", "What it does once somebody agrees"),
    ("deny", "What it never does"),
];

/// Checks everything that a file offers to others, each with everything inside of it.
pub fn verify(blocks: &[Block], targets: &[Description]) -> Verified {
    let mut verifier = Verifier { targets, others: targets, ..Verifier::default() };

    for block in blocks {
        verifier.look(block);
    }

    for block in blocks {
        let named = targets_of(block);

        for target in targets.iter().filter(|target| named.contains(&target.name.as_str())) {
            verifier.compare(block, target);
        }
    }

    verifier.found
}

/// Compares every block with one target, whether it names it or not. Of all the others that somebody has, it only wants to
/// know what their limits are.
pub fn verify_for(blocks: &[Block], target: &Description, others: &[Description]) -> Verified {
    let targets = std::slice::from_ref(target);

    Verifier { targets, others, ..Verifier::default() }.compared(blocks, target)
}

/// The same for what a plugin found on a machine. Its values become the names of secrets only after this.
pub(crate) fn verify_found(blocks: &[Block], target: &Description, most: usize) -> Verified {
    let targets = std::slice::from_ref(target);
    let most = Some(most);

    Verifier { targets, most, is_found: true, ..Verifier::default() }.compared(blocks, target)
}

/// Looks for what a target only has in the other scope. The blocks are those that it gets, without what it has nothing for.
///
/// Before that nobody knows where the setup goes, so it is no part of [`verify`].
pub fn misplaced(blocks: &[Block], target: &Description, scope: Scope) -> Vec<Finding> {
    let mut verifier = Verifier::default();

    for block in blocks {
        verifier.look_for_scope(block, target, scope);
    }

    verifier.found.mistakes
}

/// The targets that a block names. What is inside of it goes to the same ones.
pub fn targets_of(block: &Block) -> Vec<&str> {
    block.words("targets").collect()
}

#[derive(Default)]
struct Verifier<'b> {
    targets: &'b [Description],
    /// Those whose limits get lost when a block goes to another target.
    others: &'b [Description],
    most: Option<usize>,
    /// Whether a plugin found the blocks on a machine. A value can still stand where a setup has the name of a secret,
    /// and what the target itself lacks is a mistake.
    is_found: bool,
    /// The first block of each kind and name, in small letters, because some systems see one file.
    named: HashMap<(&'b str, String), &'b Block>,
    told: HashSet<(Place, String)>,
    left_out: HashSet<Omission>,
    found: Verified,
}

impl<'b> Verifier<'b> {
    fn compared(mut self, blocks: &'b [Block], target: &'b Description) -> Verified {
        for block in blocks {
            if self.has_enough() {
                break;
            }

            self.look(block);
            self.compare(block, target);
        }

        self.found
    }

    fn report(&mut self, place: Place, message: String, help: impl Into<String>) {
        if self.has_enough() {
            return;
        }

        if self.told.insert((place, message.clone())) {
            self.found.mistakes.push(Finding { place, message, help: help.into() });
        }
    }

    fn has_enough(&self) -> bool {
        self.most.is_some_and(|most| self.found.mistakes.len() >= most)
    }

    /// Looks for what is wrong with every target.
    fn look(&mut self, block: &'b Block) {
        let kind = block.kind.as_str();

        if !is_name(&block.name) {
            self.report(
                block.place,
                format!("{:?} cannot be the name of this {kind}", block.name),
                format!(
                    "Use up to {LONGEST_NAME} letters from a to z, digits, `-`, and `_`, because it \
                     becomes the name of a file"
                ),
            );
        }

        let small = block.name.to_ascii_lowercase();

        match self.named.get(&(kind, small.clone())) {
            Some(first) if !first.is_same(block) => self.report(
                block.place,
                format!("there is another {kind} with the name `{}`", first.name),
                "Give one of them another name. A changed copy gets one with `with { name = \"...\" }`",
            ),

            Some(_) => {}

            None => {
                self.named.insert((kind, small), block);
            }
        }

        match kind {
            "mcp" => self.look_at_server(block),
            "hook" => self.look_at_hook(block),
            "skill" => self.look_at_files(block),
            "channel" => self.look_at_channel(block),
            "schedule" => self.look_at_schedule(block),
            "setup" => self.look_at_answers(block),

            _ => {}
        }

        for field in &block.fields {
            match &field.value {
                Value::Block(inner) => self.look_at_options(block, inner),

                Value::List(_) => {
                    for inner in block.listed(&field.name) {
                        self.look(inner);
                    }
                }

                _ => {}
            }
        }
    }

    fn look_at_server(&mut self, block: &Block) {
        let is_local = block.field("run").is_some();

        if is_local == block.field("url").is_some() {
            let message = if is_local {
                format!("the server `{}` has both a command and an address", block.name)
            } else {
                format!("nothing says where the server `{}` is", block.name)
            };

            self.report(
                block.place,
                message,
                "Write `run = [...]` for one that starts here, or `url = \"...\"` for one elsewhere",
            );

            return;
        }

        let unused = if is_local { "headers" } else { "environment" };

        if let Some(field) = block.field(unused) {
            let (what, instead) = if is_local {
                ("a server that starts here gets no headers", "environment")
            } else {
                ("a server elsewhere gets no environment", "headers")
            };

            self.report(field.place, what.to_owned(), format!("Write `{instead} = ...`"));
        }

        if let Some(Field { value: Value::List(items), place, .. }) = block.field("run")
            && items
                .first()
                .and_then(Value::as_text)
                .is_none_or(|command| command.trim().is_empty())
        {
            self.report(
                *place,
                "this runs nothing".to_owned(),
                "Write the command first, and then what it gets, as in `run = [\"npx\", \"server\"]`",
            );
        }

        if let Some(field) = block.field("url")
            && !field.value.as_text().is_some_and(is_address)
        {
            self.report(
                field.place,
                "this is no address of a server".to_owned(),
                "Write it as in `\"https://example.com/mcp\"`",
            );
        }

        self.look_at_keys(block, "environment", is_variable, "of a variable, such as `API_TOKEN`");
        self.look_at_keys(block, "headers", is_header, "of a header, such as `Authorization`");
    }

    /// Checks the names in a map, and that no value begins a new line.
    fn look_at_keys(&mut self, block: &Block, name: &str, fits: fn(&str) -> bool, what: &str) {
        let Some(Field { value: Value::Map(entries), place, .. }) = block.field(name) else {
            return;
        };

        // The names of headers mean the same in large and small letters.
        let mut seen = HashSet::new();

        for (key, value) in entries {
            if !fits(key) {
                self.report(
                    *place,
                    format!("{key:?} is no name here"),
                    format!("Write the name {what}"),
                );
            }

            if name == "headers" && !seen.insert(key.to_ascii_lowercase()) {
                self.report(
                    *place,
                    format!("the header {key:?} is there twice"),
                    "Remove one of them. Large and small letters do not count",
                );
            }

            if name == "headers" && value.has_control() {
                self.report(
                    *place,
                    format!("the value of {key:?} has more than one line"),
                    "Write it in one line, because a header cannot have more",
                );
            }
        }
    }

    fn look_at_hook(&mut self, block: &Block) {
        let event = block.field("on").and_then(|field| field.value.as_text());

        if let Some(field) = block.field("tools")
            && !matches!(event, Some("before_tool" | "after_tool"))
        {
            self.report(
                field.place,
                "this hook does not run because of a tool, so it cannot choose one".to_owned(),
                "Remove `tools`, or write `on = before_tool` or `on = after_tool`",
            );
        }

        if let Some(field) = block.field("run")
            && field.value.as_text().is_none_or(|command| command.trim().is_empty())
        {
            self.report(
                field.place,
                "this runs nothing".to_owned(),
                "Write a command, as in `run = \"cargo fmt\"`",
            );
        }
    }

    /// Somebody has to be named, because some targets answer everybody otherwise.
    fn look_at_channel(&mut self, block: &Block) {
        if block.words("people").chain(block.words("groups")).next().is_none() {
            self.report(
                block.place,
                format!("the channel `{}` names nobody who can write to it", block.name),
                "Add `people = [\"...\"]` or `groups = [\"...\"]`, with their IDs there",
            );
        }

        for name in ["people", "groups"] {
            let Some(field) = block.field(name) else {
                continue;
            };

            for id in block.words(name).filter(|id| !is_id(id)) {
                self.report(
                    field.place,
                    format!("{id:?} is no ID in `{name}`"),
                    "Write each one by itself and without spaces. No sign stands for everybody",
                );
            }
        }

        let is_token = |value: &Value| match value {
            Value::Secret(parts) => matches!(parts.as_slice(), [Part::Secret(_)]),
            Value::Text(_) => self.is_found,
            _ => false,
        };

        if let Some(field) = block.field("token")
            && !is_token(&field.value)
        {
            self.report(
                field.place,
                "a token is a secret and nothing else".to_owned(),
                "Name the secret that holds all of it, as in `token = secret(\"CHAT_TOKEN\")`",
            );
        }
    }

    fn look_at_schedule(&mut self, block: &Block) {
        if let Some(field) = block.field("cron")
            && !field.value.as_text().is_some_and(is_cron)
        {
            self.report(
                field.place,
                "this is no time at which something can begin".to_owned(),
                "Write a minute, an hour, a day, a month, and a day of the week, as in `\"0 8 * * 1-5\"` for \
                 8:00 from Monday to Friday",
            );
        }

        if let Some(field) = block.field("timezone")
            && !field.value.as_text().is_some_and(is_zone)
        {
            self.report(
                field.place,
                "this cannot be the name of a time zone".to_owned(),
                "Write it as in `\"Europe/Rome\"` or `\"UTC\"`",
            );
        }

        self.look_at_receiver(block);
    }

    /// Checks that an answer goes only to somebody whom its channel names.
    fn look_at_receiver(&mut self, block: &Block) {
        let mut channels = block.listed("channels");

        let (channel, others) = (channels.next(), channels.count());

        let (Some(channel), Some(field), 0) = (channel, block.field("to"), others) else {
            if let Some(field) = block.field("to").or_else(|| block.field("channels")) {
                self.report(
                    field.place,
                    "an answer goes to one person or group on one channel".to_owned(),
                    "Write both, as in `channels = [family]` and `to = \"12345678\"`, or neither",
                );
            }

            return;
        };

        let to = field.value.as_text().unwrap_or_default();

        if !channel.words("people").chain(channel.words("groups")).any(|id| id == to) {
            self.report(
                field.place,
                format!("the channel `{}` does not name this one", channel.name),
                "Write one of its `people` or `groups`, because nobody else gets an answer there",
            );
        }
    }

    /// Checks that a schedule answers only where the setup is.
    fn look_at_answers(&mut self, setup: &Block) {
        let has = |name: &str| setup.listed("channels").any(|own| own.name == name);

        for schedule in setup.listed("schedules") {
            let Some(field) = schedule.field("channels") else {
                continue;
            };

            for channel in schedule.listed("channels").filter(|channel| !has(&channel.name)) {
                self.report(
                    field.place,
                    format!("the setup `{}` has no channel `{}`", setup.name, channel.name),
                    "Add it to the `channels` of the setup too",
                );
            }
        }
    }

    fn look_at_files(&mut self, block: &Block) {
        let Some(Field { value: Value::Map(files), place, .. }) = block.field("files") else {
            return;
        };

        let together = Together::new(files.iter().map(|(path, _)| path.as_str()));

        for (path, _) in files {
            if !is_inside(path) {
                self.report(
                    *place,
                    format!("{path:?} is no file inside of the skill"),
                    "Write a path of plain letters, digits, `-`, `_`, `.`, and spaces, with `/` \
                     between its parts, as in `\"scripts/check.sh\"`",
                );
            }

            if let Some(other) = together.clash(path) {
                self.report(
                    *place,
                    format!("{path:?} and {other:?} cannot both be there"),
                    "Give one of them another name. Large and small letters do not count, and a \
                     file cannot be a folder too",
                );
            }
        }
    }

    /// Checks the values that a target allows for its own fields.
    fn look_at_options(&mut self, around: &Block, inner: &Block) {
        let targets = self.targets;
        let target = targets.iter().find(|target| target.name == inner.kind);

        for option in target.into_iter().flat_map(|target| target.options_of(&around.kind)) {
            // A help text with all choices is long.
            if self.has_enough() {
                return;
            }

            if option.name == OPTION.name
                && let Some(field) = inner.field(&option.name)
                && let Some((message, help)) =
                    target.and_then(|target| target.mistake_in_version(field.value.as_text()?))
            {
                self.report(field.place, message, help);
            }

            let (Some(field), OptionType::Choice(choices)) =
                (inner.field(&option.name), &option.takes)
            else {
                continue;
            };

            let given = field.value.as_text().unwrap_or_default();

            if !choices.iter().any(|choice| choice == given) {
                self.report(
                    field.place,
                    format!("`{}` cannot be {given:?}", option.name),
                    format!("Write {}", either(choices.iter().map(|choice| format!("{choice:?}")))),
                );
            }
        }
    }

    fn look_for_scope(&mut self, block: &Block, target: &Description, scope: Scope) {
        let is_other = |only: Option<Scope>| only.is_some_and(|only| only != scope);

        let is_feature =
            |of: &str, name: &str| target.feature(of, name).is_some_and(|one| is_other(one.scope));

        let is_option = |name: &str| {
            let mut options = target.options.iter().filter(|option| option.of == block.kind);

            options.any(|option| option.name == name && is_other(option.scope))
        };

        for field in &block.fields {
            match &field.value {
                Value::Block(inner) if is_permission(&inner.kind) => {
                    let of = format!("{}.{}", block.kind, inner.kind);

                    for one in inner.fields.iter().filter(|one| is_feature(&of, &one.name)) {
                        let named = format!("{}.{}", inner.kind, one.name);

                        self.misplace(one, &named, target, scope);
                    }
                }

                Value::Block(inner) => {
                    for one in inner.fields.iter().filter(|one| is_option(&one.name)) {
                        self.misplace(one, &one.name, target, scope);
                    }
                }

                _ if is_feature(&block.kind, &field.name) => {
                    self.misplace(field, &field.name, target, scope);
                }

                _ => {
                    for inner in block.listed(&field.name) {
                        self.look_for_scope(inner, target, scope);
                    }
                }
            }
        }
    }

    fn misplace(&mut self, field: &Field, named: &str, target: &Description, scope: Scope) {
        let (here, help) = match scope {
            Scope::Project => ("a project", "Take it out, or apply the setup with `--home`"),
            Scope::Home => ("a home", "Take it out, or apply the setup without `--home`"),
        };

        self.report(field.place, format!("{} has no `{named}` for {here}", target.title), help);
    }

    /// Looks for what a target has nothing for.
    fn compare(&mut self, block: &'b Block, target: &'b Description) {
        if let Some(Gap { place, why }) = gap_in(block, target) {
            let what = format!("the {} `{}`, {why}", block.kind, block.name);

            self.miss(place, target, what + guard_note(block));

            return;
        }

        self.compare_limits(block, target);

        for field in block.fields.iter().filter(|field| field.name != "targets") {
            match &field.value {
                Value::Block(inner) if is_permission(&inner.kind) => {
                    let of = format!("{}.{}", block.kind, inner.kind);

                    for permission in &inner.fields {
                        self.compare_field(block, &of, permission, target);
                    }
                }

                // What is only for some target.
                Value::Block(_) => {}

                _ => {
                    if self.compare_field(block, &block.kind, field, target) {
                        for inner in block.listed(&field.name) {
                            self.compare_inner(block, inner, target);
                        }
                    }
                }
            }
        }
    }

    /// Somebody who moves a setup could trust a limit that only another target reads. One that is written for both is
    /// for them to compare.
    fn compare_limits(&mut self, block: &'b Block, target: &'b Description) {
        if target.limits_of(block).next().is_some() {
            return;
        }

        let Block { kind, name, .. } = block;
        let others = self.others;

        for other in others.iter().filter(|other| other.name != target.name) {
            for field in other.limits_of(block) {
                let what = format!(
                    "`{}.{}` of the {kind} `{name}`, which is a limit",
                    other.name, field.name
                );

                self.leave_out(field.place, target, what);
            }
        }
    }

    /// What is inside goes to the same targets, unless it says that it is not for them.
    fn compare_inner(&mut self, around: &Block, inner: &'b Block, target: &'b Description) {
        if let Some(field) = inner.field("targets")
            && !targets_of(inner).contains(&target.name.as_str())
        {
            let Block { kind, name, .. } = inner;

            self.report(
                field.place,
                format!(
                    "the {kind} `{name}` is not for {}, but `{}` is",
                    target.title, around.name
                ),
                format!("Add `{}` to its `targets`, or remove them", target.name),
            );
        }

        self.compare(inner, target);
    }

    /// Whether the target has something for a field.
    fn compare_field(
        &mut self,
        block: &Block,
        of: &str,
        field: &Field,
        target: &Description,
    ) -> bool {
        let named = match of.split_once('.') {
            Some((_, permission)) => format!("{permission}.{}", field.name),
            None => field.name.clone(),
        };

        let Some(feature) = target.feature(of, &field.name) else {
            if is_limit(of, field) {
                self.miss_limit(block, field, target, &named);
            } else {
                let guards = block.listed(&field.name).any(is_guard);
                let guards = if guards { " (one can stop a tool)" } else { "" };

                self.miss(field.place, target, part_of(block, &format!("`{named}`")) + guards);
            }

            return false;
        };

        let Some(known) = &feature.words else {
            return true;
        };

        let words = match &field.value {
            Value::List(items) => items.iter().filter_map(Value::as_text).collect(),
            Value::Text(word) => vec![word.as_str()],
            _ => Vec::new(),
        };

        let is_known = |word: &str| known.iter().any(|known| known == word);

        for word in words.iter().filter(|word| !is_known(word)) {
            if is_ban(of) {
                self.miss_limit(block, field, target, &named);
            } else {
                let part = format!("`{}` in `{named}`", said(word));

                self.miss(field.place, target, part_of(block, &part) + guard_note(block));
            }
        }

        true
    }

    /// Without a limit there is more access and not less, so nobody can leave one out.
    fn miss_limit(&mut self, block: &Block, field: &Field, target: &Description, named: &str) {
        self.report(
            field.place,
            format!("{} cannot hold this {} to `{named}`", target.title, block.kind),
            format!(
                "Without it more would be possible there, so Keela never leaves it out. Remove it, or \
                 take `{}` out of `targets`",
                target.name
            ),
        );
    }

    fn leave_out(&mut self, place: Place, target: &Description, what: String) {
        let omission = Omission { place, target: target.name.clone(), what };

        if self.left_out.insert(omission.clone()) {
            self.found.omitted.push(omission);
        }
    }

    /// Tells what a target has nothing for. A plugin that found such a thing on a machine is wrong about its own target.
    fn miss(&mut self, place: Place, target: &Description, what: String) {
        if self.is_found {
            let message = format!("{} has nothing for {what}", target.title);

            self.report(place, message, "Leave it out, and say why");
        } else {
            self.leave_out(place, target, what);
        }
    }
}

/// What somebody has to know when a hook goes, or a part of one.
fn guard_note(block: &Block) -> &'static str {
    if is_guard(block) { " (it can stop a tool)" } else { "" }
}

fn part_of(block: &Block, part: &str) -> String {
    format!("{part} of the {} `{}`", block.kind, block.name)
}

pub(crate) fn is_permission(kind: &str) -> bool {
    PERMISSIONS.iter().any(|(name, _)| *name == kind)
}

/// Whether a field takes something away, so that more is possible without it.
fn is_limit(of: &str, field: &Field) -> bool {
    let is_off = field.value == Value::Bool(false);

    match (of, field.name.as_str()) {
        (_, "tools") | ("channel", "people" | "groups") => true,
        ("channel", "mention") => !is_off,
        ("setup", "memory") => is_off,
        _ => is_ban(of),
    }
}

/// Whether each word of it takes something away, and not only the field as a whole.
fn is_ban(of: &str) -> bool {
    of.ends_with(".deny") || of.ends_with(".confirm")
}

/// Whether it is a hook that is asked before a tool runs, which can say no.
fn is_guard(block: &Block) -> bool {
    block.kind == "hook"
        && block.field("on").and_then(|field| field.value.as_text()) == Some("before_tool")
}

/// Whether it can be the ID of one person or one group. Some targets take a `*` for everybody, split a text at its
/// commas, or fill in what stands in braces.
fn is_id(id: &str) -> bool {
    !id.is_empty()
        && !id.contains(|c: char| c.is_whitespace() || c.is_control() || "*,${}".contains(c))
}

/// Whether it has five parts that say when, and some day on which that is.
fn is_cron(text: &str) -> bool {
    /// The most days of each month.
    const DAYS: [u32; 12] = [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];

    const LIMITS: [(u32, u32); 5] = [(0, 59), (0, 23), (1, 31), (1, 12), (0, 7)];

    let parts: Vec<_> = text.split(' ').collect();

    if parts.len() != LIMITS.len() {
        return false;
    }

    let times: Option<Vec<_>> =
        parts.iter().zip(LIMITS).map(|(part, limits)| times(part, limits)).collect();

    let Some([_, _, days, months, _]) = times.as_deref() else {
        return false;
    };

    // With a day of the week, that one counts too.
    parts[4] != "*"
        || months.iter().any(|month| days.iter().any(|day| *day <= DAYS[*month as usize - 1]))
}

/// The numbers that a part of it means.
fn times(part: &str, (first, last): (u32, u32)) -> Option<Vec<u32>> {
    let number = |text: &str| -> Option<u32> {
        let is_plain = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());

        is_plain.then(|| text.parse().ok()).flatten()
    };

    let mut all = Vec::new();

    for piece in part.split(',') {
        let (range, step) = match piece.split_once('/') {
            Some((range, step)) => (range, Some(number(step)?)),
            None => (piece, None),
        };

        let (from, to) = match range.split_once('-') {
            Some((from, to)) => (number(from)?, number(to)?),
            None if range == "*" => (first, last),
            // A step goes from some time to another, and one number is no such way.
            None if step.is_some() => return None,
            None => (number(range)?, number(range)?),
        };

        let step = step.unwrap_or(1);

        if from < first || to > last || from > to || !(1..=last).contains(&step) {
            return None;
        }

        all.extend((from..=to).step_by(step as usize));
    }

    Some(all)
}

fn is_zone(name: &str) -> bool {
    name.starts_with(|first: char| first.is_ascii_uppercase())
        && name.split('/').all(|part| {
            !part.is_empty()
                && part.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"_+-".contains(&byte))
        })
}

fn is_address(url: &str) -> bool {
    let host = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"));

    host.is_some_and(|host| host.starts_with(|first: char| first.is_alphanumeric() || first == '['))
        && !url.contains(|letter: char| letter.is_whitespace() || letter.is_control())
}

fn is_header(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte))
}

/// Joins words, as in `a, b or c`.
fn either(words: impl Iterator<Item = String>) -> String {
    let mut words: Vec<_> = words.collect();
    let last = words.pop().unwrap_or_default();

    if words.is_empty() { last } else { format!("{} or {last}", words.join(", ")) }
}
