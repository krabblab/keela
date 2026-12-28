//! Skills, each in a folder of its own.
//!
//! See <https://learn.chatgpt.com/docs/build-skills>.

use std::collections::BTreeMap;

use keela_target::values::{block, entries, field, get, part, text};

use keela_target::{
    Block, Existing, Field, Output, Refused, Scope, Value, frontmatter, is_inside, repository_in,
};

use crate::describe::NAME;
use crate::options::{self, IMPLICIT};
use crate::places::SKILLS;

const MAIN: &str = "SKILL.md";

pub const NOTHING: &str = "a setup has nothing for this part of a skill";
pub const NO_FIELD: &str = "a setup has nothing for this field of a skill";

/// Who can use the skill, how it looks, and the servers that Codex offers to install for it.
const ABOUT: &str = "agents/openai.yaml";

/// Folders in which Codex or another agent looks for more than the skill. See
/// <https://github.com/openai/codex/blob/main/codex-rs/ext/skills/src/loader/discovery.rs>.
const LOADED: [&str; 5] = [".codex-plugin", ".claude-plugin", ".codex", ".agents", ".claude"];

pub fn write(skill: &Block) -> Result<Vec<Output>, Refused> {
    let Block { name, .. } = skill;
    let word = |name: &str| skill.field(name).and_then(|field| field.value.as_text());

    let fields = [
        ("name".to_owned(), text(name.as_str())),
        ("description".to_owned(), text(word("description").unwrap_or_default())),
    ];

    let main = frontmatter::write(&fields, word("instructions").unwrap_or_default());
    let mut outputs = vec![file(format!("{SKILLS}{name}/{MAIN}"), &main)];

    if let Some(Value::Bool(yes)) = IMPLICIT.of(skill)? {
        let about = format!("policy:\n  {}: {yes}\n", IMPLICIT.name);

        outputs.push(file(format!("{SKILLS}{name}/{ABOUT}"), &about));
    }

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

        if path.eq_ignore_ascii_case(ABOUT) {
            return Err(Refused::field(
                "files",
                format!(
                    "the skill `{name}` has a file `{path}`, which can make Codex install servers. Take it out, use \
                     the option `{}`, and give the servers to the setup",
                    IMPLICIT.name
                ),
            ));
        }

        if let Some(what) = loaded(path) {
            return Err(Refused::field(
                "files",
                format!(
                    "the skill `{name}` has a file `{path}`, and Codex or another agent loads a `{what}` in there by \
                     itself. Take it out, and give a skill in there to the setup"
                ),
            ));
        }

        outputs.push(file(format!("{SKILLS}{name}/{path}"), inner.as_text().unwrap_or_default()));
    }

    Ok(outputs)
}

/// What an agent finds in a path by itself: another skill, or a folder with more than that.
fn loaded(path: &str) -> Option<&'static str> {
    let mut parts = path.split(['/', '\\']);
    let is_skill = parts.next_back().is_some_and(|file| file.eq_ignore_ascii_case(MAIN));

    if is_skill {
        return Some(MAIN);
    }

    let is_in =
        |folder: &&str| path.split(['/', '\\']).any(|name| name.eq_ignore_ascii_case(folder));

    LOADED.into_iter().find(is_in)
}

fn file(path: String, text: &str) -> Output {
    // A setup does not say which file is a program, and the first line of one does.
    Output::File { path, text: text.to_owned(), is_executable: text.starts_with("#!") }
}

/// Reads one skill from all files in its folder, each with its path in there.
pub fn read(
    scope: Scope,
    name: &str,
    files: &BTreeMap<&str, &Existing>,
    left: &mut Vec<(String, String)>,
) -> Result<Block, String> {
    if let Some(what) = files.keys().filter(|path| **path != MAIN).find_map(|path| loaded(path)) {
        return Err(format!(
            "it has a `{what}` inside, which Codex or another agent loads by itself, and a setup cannot show that"
        ));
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

    if get(&found, "name").is_some_and(|other| other.as_text() != Some(name)) {
        left.push((
            format!("{MAIN}, `name`"),
            "in Keela, a skill has the name of its folder".to_owned(),
        ));
    }

    let description = match get(&found, "description").map(Value::as_text) {
        Some(Some(description)) if !description.trim().is_empty() => description.trim_end(),
        _ => return Err("nothing says when to use it, so Codex refuses it".to_owned()),
    };

    for (key, _) in entries(&found) {
        if !matches!(key.as_str(), "name" | "description") {
            left.push((format!("{MAIN}, `{key}`"), NO_FIELD.to_owned()));
        }
    }

    let mut own = Vec::new();
    let mut others = Vec::new();

    for (path, file) in files.iter().filter(|(path, _)| **path != MAIN) {
        if path.eq_ignore_ascii_case(ABOUT) {
            // Some disks do not tell them apart, and on the others Codex reads only this one.
            if *path != ABOUT && files.contains_key(ABOUT) {
                left.push(((*path).to_owned(), format!("Codex reads `{ABOUT}` instead")));
                continue;
            }

            own = about(scope, &file.text, left)?;
            continue;
        }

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

    fields.extend(part(NAME, own));

    Ok(block("skill", name, fields))
}

/// What the file beside a skill says about who can use it. Everything else in there is named.
fn about(scope: Scope, file: &str, left: &mut Vec<(String, String)>) -> Result<Vec<Field>, String> {
    let odd = || format!("nobody can read in its `{ABOUT}` who can use it");

    // The same YAML as at the top of a skill.
    let document = frontmatter::read(&format!("---\n{file}\n---\n"), &[]).map_err(|_| odd())?;
    let found = Value::Map(document.fields);

    let mut skipped = Vec::new();
    let own = options::read(scope, &[IMPLICIT], &found, &mut skipped);

    // Without this, Codex could use a skill that only people should start.
    if !skipped.is_empty() || !document.body.trim().is_empty() {
        return Err(odd());
    }

    for (key, value) in entries(&found) {
        let why = if key == "dependencies" {
            "Codex offers to install the servers in there. Give them to the setup"
        } else {
            NOTHING
        };

        let is_known = |inner: &str| (key.as_str(), inner) == ("policy", IMPLICIT.name);

        match value {
            Value::Map(inner) => left.extend(
                inner
                    .iter()
                    .filter(|(inner, _)| !is_known(inner))
                    .map(|(inner, _)| (format!("{ABOUT}, `{key}.{inner}`"), why.to_owned())),
            ),

            _ if key == "policy" => return Err(odd()),
            _ => left.push((format!("{ABOUT}, `{key}`"), why.to_owned())),
        }
    }

    Ok(own)
}
