//! Skills, each in a folder of its own.
//!
//! See <https://geminicli.com/docs/cli/creating-skills>.

use std::collections::BTreeMap;

use keela_target::values::{block, entries, field, get, text};

use keela_target::{Block, Existing, Output, Value, frontmatter, is_inside, repository_in};

use crate::places::SKILLS;

const MAIN: &str = "SKILL.md";

pub const NO_FIELD: &str = "a setup has nothing for this field of a skill";

/// Gemini CLI goes past this folder, so a skill with such a name would not be there.
const SKIPPED: &str = "node_modules";

/// Folders in which Gemini CLI or another agent looks for more than the skill, when somebody works in there.
const LOADED: [&str; 4] = [".gemini", ".agents", ".claude", ".codex"];

pub fn write(skill: &Block) -> Result<Vec<Output>, String> {
    let Block { name, .. } = skill;
    let word = |name: &str| skill.field(name).and_then(|field| field.value.as_text());

    if name == SKIPPED {
        return Err(format!(
            "Gemini CLI does not look into folders called `{name}`, so it would never find the skill `{name}`. Give \
             it another name"
        ));
    }

    let fields = [
        ("name".to_owned(), text(name.as_str())),
        ("description".to_owned(), text(word("description").unwrap_or_default())),
    ];

    let main = frontmatter::write(&fields, word("instructions").unwrap_or_default());
    let mut outputs = vec![file(format!("{SKILLS}{name}/{MAIN}"), &main)];

    let files = skill.field("files").map(|field| entries(&field.value)).unwrap_or_default();

    if let Some(path) = repository_in(files.iter().map(|(path, _)| path.as_str())) {
        return Err(format!(
            "the skill `{name}` has a file `{path}` of a Git repository, and Git runs commands that one names, also \
             when somebody only looks at it. Take the repository out"
        ));
    }

    for (path, inner) in files {
        if path.eq_ignore_ascii_case(MAIN) {
            return Err(format!(
                "the skill `{name}` has a file `{path}`, and that is the skill itself. Write its text into \
                 `instructions`"
            ));
        }

        if let Some(why) = out_of_place(path) {
            return Err(format!(
                "the skill `{name}` has a file `{path}`, and {why}. Take it out, and give a skill in there to the setup"
            ));
        }

        outputs.push(file(format!("{SKILLS}{name}/{path}"), inner.as_text().unwrap_or_default()));
    }

    Ok(outputs)
}

/// Why a file of a skill would not be what it looks like: another skill, or a part of a folder that an agent loads.
fn out_of_place(path: &str) -> Option<String> {
    let mut parts = path.split(['/', '\\']);
    let is_skill = parts.next_back().is_some_and(|file| file.eq_ignore_ascii_case(MAIN));

    if is_skill {
        return Some("Gemini CLI finds no skill inside of another one".to_owned());
    }

    let is_in =
        |folder: &&str| path.split(['/', '\\']).any(|name| name.eq_ignore_ascii_case(folder));

    let folder = LOADED.into_iter().find(is_in)?;

    Some(format!("Gemini CLI or another agent loads a `{folder}` in there by itself"))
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
    if name == SKIPPED {
        return Err("Gemini CLI does not look into a folder with this name".to_owned());
    }

    for path in files.keys().filter(|path| **path != MAIN) {
        if let Some(why) = out_of_place(path) {
            return Err(format!("it has a file `{path}`, and {why}"));
        }
    }

    if let Some(path) = repository_in(files.keys().copied()) {
        return Err(format!(
            "it has `{path}` of a Git repository inside, and Git runs commands that one names, which a setup cannot \
             show"
        ));
    }

    let main = files.get(MAIN).ok_or("the folder has no `SKILL.md`")?;
    let document = frontmatter::read(&main.text, &[])?;
    let found = Value::Map(document.fields);
    let body = document.body.trim_matches('\n');

    let called = get(&found, "name").and_then(Value::as_text);

    if called.ok_or("it has no `name`, so Gemini CLI skips it")? != name {
        left.push((
            format!("{MAIN}, `name`"),
            "Gemini CLI calls it by this one, and in Keela, a skill has the name of its folder"
                .to_owned(),
        ));
    }

    let description = match get(&found, "description").map(Value::as_text) {
        Some(Some(description)) if !description.trim().is_empty() => description.trim_end(),
        _ => return Err("nothing says when to use it, so Gemini CLI skips it".to_owned()),
    };

    for (key, _) in entries(&found) {
        if !matches!(key.as_str(), "name" | "description") {
            left.push((format!("{MAIN}, `{key}`"), NO_FIELD.to_owned()));
        }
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
                "it comes with the skill, but not as a program, because it does not begin with `#!`"
                    .to_owned(),
            ));
        }

        others.push(((*path).to_owned(), text(file.text.as_str())));
    }

    let mut fields =
        vec![field("description", text(description)), field("instructions", text(body))];

    if !others.is_empty() {
        fields.push(field("files", Value::Map(others)));
    }

    Ok(block("skill", name, fields))
}
