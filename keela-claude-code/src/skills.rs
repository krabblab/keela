//! Skills, each in a folder of its own.
//!
//! See <https://code.claude.com/docs/en/skills>.

use std::collections::BTreeMap;

use keela_target::{Block, Existing, Output, Value, is_inside};

use crate::describe::NAME;
use crate::frontmatter;
use crate::options::{self, SKILL};
use crate::places::SKILLS;
use crate::values::{block, entries, field, get, option, part, reason, text};

const MAIN: &str = "SKILL.md";

/// Claude Code keeps the skills of a claude.ai account there, and reads no other one with this name.
pub const RESERVED: &str = "synced";

pub fn write(skill: &Block) -> Result<Vec<Output>, String> {
    let Block { name, .. } = skill;

    if name.eq_ignore_ascii_case(RESERVED) || name.eq_ignore_ascii_case("anthropic-skills") {
        return Err(format!(
            "Claude Code reads no skill with the name `{name}`. Give it another one"
        ));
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

    // Keela shows every option before a setup is applied, and would show nothing about these commands.
    if let Some(command) = command_in(instructions).filter(|_| option(skill, "shell").is_none()) {
        return Err(format!(
            "the skill `{name}` runs a command as soon as it is read: `{}`. Say so with `shell = \"bash\"`, so \
             that people see it before they apply the setup",
            reason(command)
        ));
    }

    let main = frontmatter::write(&fields, instructions);

    let mut outputs = vec![file(format!("{SKILLS}{name}/{MAIN}"), &main)];

    for (path, inner) in skill.field("files").map(|field| entries(&field.value)).unwrap_or_default()
    {
        if path.eq_ignore_ascii_case(MAIN) {
            return Err(format!(
                "the skill `{name}` has a file `{path}`, and that is the skill itself. Write its text into \
                 `instructions`"
            ));
        }

        outputs.push(file(format!("{SKILLS}{name}/{path}"), inner.as_text().unwrap_or_default()));
    }

    Ok(outputs)
}

/// The first command that Claude Code runs before anybody reads the text. See
/// <https://code.claude.com/docs/en/skills#inject-dynamic-context>.
fn command_in(text: &str) -> Option<&str> {
    let lines = || text.lines().map(str::trim_start);

    let fenced = || {
        let mut rest = lines().skip_while(|line| !line.starts_with("```!"));

        rest.next().map(|opening| rest.next().unwrap_or(opening))
    };

    let inline = |line| {
        let mut found = str::match_indices(line, "!`");

        found.find_map(|(at, mark)| {
            let is_alone = line[..at].is_empty() || line[..at].ends_with(char::is_whitespace);
            let (command, _) = line[at + mark.len()..].split_once('`')?;

            is_alone.then_some(command)
        })
    };

    lines().find_map(inline).or_else(fenced)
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
    let main = files.get(MAIN).ok_or("the folder has no `SKILL.md`")?;
    let document = frontmatter::read(&main.text)?;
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
    if command_in(body).is_some() && !own.iter().any(|field| field.name == "shell") {
        own.push(field("shell", text("bash")));
    }

    for (key, _) in entries(&found) {
        let is_known = matches!(key.as_str(), "name" | "description")
            || SKILL.iter().any(|own| own.key == key);

        if !is_known {
            left.push((
                format!("{MAIN}, `{key}`"),
                "a setup has nothing for this field of a skill".to_owned(),
            ));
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
    fn a_command_in_a_text_is_found_where_claude_code_runs_it() {
        for (text, wanted) in [
            ("Now:\n!`git diff HEAD`\n", Some("git diff HEAD")),
            ("- It is !`date`.", Some("date")),
            ("```!\nnode --version\n```", Some("node --version")),
            ("KEY=!`date`", None),
            ("Say `hello!` to `them`", None),
            ("```\n!x\n```", None),
        ] {
            assert_eq!(command_in(text), wanted, "{text}");
        }
    }
}
