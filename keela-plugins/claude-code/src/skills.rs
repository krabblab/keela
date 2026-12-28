//! Skills, each in a folder of its own.
//!
//! See <https://code.claude.com/docs/en/skills>.

use std::collections::BTreeMap;

use keela_target::{
    Block, Existing, Output, Refused, Value, frontmatter, is_inside, repository_in,
};

use crate::describe::NAME;
use crate::options::{self, HINTS, SKILL};
use crate::places::SKILLS;
use crate::values::{block, entries, field, get, option, part, reason, text};

const MAIN: &str = "SKILL.md";

pub const NOTHING: &str = "a setup has nothing for this field of a skill";

/// Claude Code keeps the skills of a claude.ai account there, and reads no other one with this name.
pub const RESERVED: &str = "synced";

pub fn write(skill: &Block) -> Result<Vec<Output>, Refused> {
    let Block { name, .. } = skill;

    if name.eq_ignore_ascii_case(RESERVED) || name.eq_ignore_ascii_case("anthropic-skills") {
        return Err(Refused::from(format!(
            "Claude Code reads no skill with the name `{name}`. Give it another one"
        )));
    }

    let value =
        |name: &str| skill.field(name).map_or_else(|| text(""), |field| field.value.clone());

    let mut fields = vec![
        ("name".to_owned(), text(name.as_str())),
        ("description".to_owned(), value("description")),
    ];

    fields.extend(options::write(&SKILL, skill));

    let instructions = value("instructions");
    let instructions = instructions.as_text().unwrap_or_default();

    let main = frontmatter::write(&fields, instructions);

    // Keela shows every option before a setup is applied, and would show nothing about these commands.
    if let Some(command) = command_in(&main).filter(|_| option(skill, "shell").is_none()) {
        return Err(Refused::field(
            "instructions",
            format!(
                "the skill `{name}` runs a command as soon as it is read: `{}`. Say so with `shell = \"bash\"`, so \
                 that people see it before they apply the setup",
                reason(command)
            ),
        ));
    }

    let mut outputs = vec![file(format!("{SKILLS}{name}/{MAIN}"), &main)];

    let files = skill.field("files").map(|field| entries(&field.value)).unwrap_or_default();

    if let Some(path) = repository_in(files.iter().map(|(path, _)| path.as_str())) {
        return Err(Refused::field(
            "files",
            format!(
                "the skill `{name}` has a file `{path}` of a Git repository, and Git runs commands that one names, also \
                 when somebody only looks at it. Take the repository out"
            ),
        ));
    }

    for (path, inner) in files {
        if path.eq_ignore_ascii_case(MAIN) {
            return Err(Refused::field(
                "files",
                format!(
                    "the skill `{name}` has a file `{path}`, and that is the skill itself. Write its text into \
                     `instructions`"
                ),
            ));
        }

        if let Some(folder) = loaded_folder(path) {
            return Err(Refused::field(
                "files",
                format!(
                    "the skill `{name}` has a file `{path}`, and Claude Code loads what is in a `{folder}` by itself, \
                     with commands that nobody is asked about. Take it out, and give a skill in there to the setup"
                ),
            ));
        }

        outputs.push(file(format!("{SKILLS}{name}/{path}"), inner.as_text().unwrap_or_default()));
    }

    Ok(outputs)
}

/// The first command that Claude Code could run before anybody reads the text. See
/// <https://code.claude.com/docs/en/skills#inject-dynamic-context>.
///
/// Its marks count wherever they are. Where exactly Claude Code looks for them can change, and a command that
/// nobody was told about is worse than a question too many.
fn command_in(text: &str) -> Option<&str> {
    let inline = |(at, mark): (usize, &str)| {
        let rest = &text[at + mark.len()..];
        let (_, _) = rest.split_once('`')?;
        let command = rest.trim_start_matches('`');

        Some(command.split_once('`').map_or(command, |(command, _)| command))
    };

    let fenced = || {
        let (_, rest) = text.split_once("```!")?;

        rest.lines().map(str::trim).find(|line| !line.is_empty()).or(Some(""))
    };

    text.match_indices("!`").find_map(inline).or_else(fenced)
}

/// The folder in a path that Claude Code looks into by itself. With `.claude-plugin`, the skill is a whole
/// plugin, and in `.claude` there can be more skills. Nobody would hear about the commands in there. See
/// <https://code.claude.com/docs/en/skills>.
fn loaded_folder(path: &str) -> Option<&'static str> {
    let is_in =
        |folder: &&str| path.split(['/', '\\']).any(|name| name.eq_ignore_ascii_case(folder));

    [".claude-plugin", ".claude"].into_iter().find(is_in)
}

fn file(path: String, text: &str) -> Output {
    // A setup does not say which file is a program, and the first line of one does.
    Output::File { path, text: text.to_owned(), is_executable: text.starts_with("#!") }
}

/// Reads one skill from all files in its folder, each with its path in there.
pub fn read(
    name: &str,
    files: &BTreeMap<&str, &Existing>,
    left: &mut Vec<(String, String)>,
) -> Result<Block, String> {
    if let Some(folder) = files.keys().find_map(|path| loaded_folder(path)) {
        return Err(format!(
            "it has a `{folder}` inside, which Claude Code loads by itself, with commands that a setup cannot show"
        ));
    }

    if let Some(path) = repository_in(files.keys().copied()) {
        return Err(format!(
            "it has `{path}` of a Git repository inside, and Git runs commands that one names, which a setup cannot \
             show"
        ));
    }

    let main = files.get(MAIN).ok_or("the folder has no `SKILL.md`")?;
    let document = frontmatter::read(&main.text, &HINTS)?;
    let found = Value::Map(document.fields);
    let body = document.body.trim_matches('\n');

    if get(&found, "name").is_some_and(|other| other.as_text() != Some(name)) {
        left.push((
            format!("{MAIN}, `name`"),
            "in Keela, a skill has the name of its folder".to_owned(),
        ));
    }

    // Without one, Claude Code takes the first line.
    let description = match get(&found, "description").map(Value::as_text) {
        Some(Some(description)) => description.trim_end(),
        Some(None) => return Err("its `description` is no text".to_owned()),
        None => body.lines().find(|line| !line.trim().is_empty()).unwrap_or_default(),
    };

    if description.trim().is_empty() {
        return Err("nothing says when to use it".to_owned());
    }

    let mut odd = Vec::new();
    let mut own = options::read(&SKILL, &found, &mut odd);

    // This is what Claude Code takes by itself where it can.
    if command_in(&main.text).is_some() && !own.iter().any(|field| field.name == "shell") {
        own.push(field("shell", text("bash")));
    }

    // Without what holds the skill back, it could do more than before.
    if let Some(key) = odd
        .iter()
        .find(|key| matches!(key.as_str(), "disallowed-tools" | "disable-model-invocation"))
    {
        return Err(format!("its `{key}` is not what Claude Code takes there"));
    }

    if get(&found, "hooks").is_some() && get(&found, "allowed-tools").is_some() {
        return Err("it has `hooks`, which a setup has nothing for, and they can hold back its `allowed-tools`"
            .to_owned());
    }

    for (key, _) in entries(&found) {
        let is_known = matches!(key.as_str(), "name" | "description")
            || SKILL.iter().any(|own| own.key == key);

        if !is_known {
            let why = match key.as_str() {
                "hooks" => "they run commands, and a setup has hooks only beside its skills",
                _ => NOTHING,
            };

            left.push((format!("{MAIN}, `{key}`"), why.to_owned()));
        }
    }

    for key in odd {
        left.push((
            format!("{MAIN}, `{key}`"),
            "it is not what Claude Code takes there".to_owned(),
        ));
    }

    let mut others = Vec::new();

    for (path, file) in files.iter().filter(|(path, _)| **path != MAIN) {
        if !is_inside(path) {
            left.push(((*path).to_owned(), "no file of a setup can have this name".to_owned()));
            continue;
        }

        if file.is_executable && !file.text.starts_with("#!") {
            left.push((
                (*path).to_owned(),
                "it comes with the skill, but not as a program, because it does not begin with `#!`".to_owned(),
            ));
        }

        others.push(((*path).to_owned(), text(file.text.as_str())));
    }

    let mut fields =
        vec![field("description", text(description)), field("instructions", text(body))];

    if !others.is_empty() {
        fields.push(field("files", Value::Map(others)));
    }

    fields.extend(part(NAME, own));

    Ok(block("skill", name, fields))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_in_a_text_is_found_wherever_its_mark_is() {
        for (text, wanted) in [
            ("Now:\n!`git diff HEAD`\n", Some("git diff HEAD")),
            ("- It is !`date`.", Some("date")),
            ("```!\nnode --version\n```", Some("node --version")),
            ("**!`date`**", Some("date")),
            ("!`one\ntwo`", Some("one\ntwo")),
            ("> ```!\n> date\n> ```", Some("> date")),
            ("~~~\n   ```! x\n", Some("x")),
            ("!``date``", Some("date")),
            ("```!", Some("")),
            ("Stop!` it", None),
            ("```\n!x\n```", None),
        ] {
            assert_eq!(command_in(text), wanted, "{text}");
        }
    }
}
