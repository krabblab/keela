//! Skills as most agents have them: a folder for each, with a `SKILL.md` and other files. See
//! <https://agentskills.io/specification>.

use std::collections::BTreeMap;

use crate::protocol::{Existing, Output};
use crate::refusal::Refused;
use crate::setup::{Block, Field, Value};
use crate::values::{block, entries, field, get, text};
use crate::{frontmatter, is_inside, repository_in};

const MAIN: &str = "SKILL.md";

/// Why a field at the top of a skill is left out.
pub const NO_FIELD: &str = "a setup has nothing for this field of a skill";

/// How one target finds its skills.
#[derive(Debug)]
pub struct Skills<'s> {
    /// What people call the target.
    pub title: &'s str,
    /// The folder with one for each skill, with a `/` at the end.
    pub folder: &'s str,
    /// Whether it goes by the name in the file, also when the folder has another one.
    pub goes_by_field: bool,
    /// The names of folders that it never looks into.
    pub skipped: &'s [&'s str],
    /// Folders in which it or another agent looks for more than the skill, when somebody works in there.
    pub loaded: &'s [&'s str],
}

impl Skills<'_> {
    /// The files of a skill. `more` stands at the top of it, after its name and its description.
    ///
    /// # Errors
    ///
    /// Fails for a skill that the target would not find, and for a file that would do more than a skill does.
    pub fn write(&self, skill: &Block, more: Vec<(String, Value)>) -> Result<Vec<Output>, Refused> {
        let Self { title, folder, .. } = self;
        let Block { name, .. } = skill;
        let word = |name: &str| skill.field(name).and_then(|field| field.value.as_text());

        if self.skipped.contains(&name.as_str()) {
            return Err(Refused::from(format!(
                "{title} does not look into folders called `{name}`, so it would never find the skill `{name}`. Give \
                 it another name"
            )));
        }

        let mut fields = vec![
            ("name".to_owned(), text(name.as_str())),
            ("description".to_owned(), text(word("description").unwrap_or_default())),
        ];

        fields.extend(more);

        let main = frontmatter::write(&fields, word("instructions").unwrap_or_default());
        let mut outputs = vec![file(format!("{folder}{name}/{MAIN}"), &main)];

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

            if let Some(why) = self.out_of_place(path) {
                return Err(Refused::field(
                    "files",
                    format!(
                        "the skill `{name}` has a file `{path}`, and {why}. Take it out, and give a skill in there to the \
                         setup"
                    ),
                ));
            }

            outputs
                .push(file(format!("{folder}{name}/{path}"), inner.as_text().unwrap_or_default()));
        }

        Ok(outputs)
    }

    /// Why a file of a skill would not be what it looks like: another skill, or a part of a folder that an agent loads.
    fn out_of_place(&self, path: &str) -> Option<String> {
        let Self { title, .. } = self;

        let mut parts = path.split(['/', '\\']);
        let is_skill = parts.next_back().is_some_and(|file| file.eq_ignore_ascii_case(MAIN));

        if is_skill {
            return Some(format!("{title} finds no skill inside of another one"));
        }

        let is_in =
            |folder: &&&str| path.split(['/', '\\']).any(|name| name.eq_ignore_ascii_case(folder));

        let folder = self.loaded.iter().find(is_in)?;

        Some(format!("{title} or another agent loads a `{folder}` in there by itself"))
    }

    /// Reads one skill from all files in its folder, each with its path in there. `own` gets what stands at the top, and
    /// gives the fields that only this target has for the keys `known`.
    ///
    /// # Errors
    ///
    /// Says why there is no such skill in a setup.
    pub fn read(
        &self,
        name: &str,
        files: &BTreeMap<&str, &Existing>,
        known: &[&str],
        own: impl FnOnce(&Value) -> Result<Vec<Field>, String>,
        left: &mut Vec<(String, String)>,
    ) -> Result<Block, String> {
        if self.skipped.contains(&name) {
            return Err(format!("{} does not look into a folder with this name", self.title));
        }

        let is_group =
            !files.contains_key(MAIN) && files.keys().any(|path| path.ends_with("/SKILL.md"));

        if is_group {
            return Err("it is a folder with several skills, and each skill of a setup has one of its own. Move them out \
                        of it, and export again"
                .to_owned());
        }

        for path in files.keys().filter(|path| **path != MAIN) {
            if let Some(why) = self.out_of_place(path) {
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

        let own = own(&found)?;

        if get(&found, "name").is_some_and(|other| other.as_text() != Some(name)) {
            let why = "in Keela, a skill has the name of its folder";

            let why = if self.goes_by_field {
                format!("{} calls it by this one, and {why}", self.title)
            } else {
                why.to_owned()
            };

            left.push((format!("{MAIN}, `name`"), why));
        }

        let description = match get(&found, "description").map(Value::as_text) {
            Some(Some(description)) if !description.trim().is_empty() => description.trim_end(),
            _ => return Err(format!("nothing says when to use it, so {} skips it", self.title)),
        };

        for (key, _) in entries(&found) {
            if !matches!(key.as_str(), "name" | "description") && !known.contains(&key.as_str()) {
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

        fields.extend(own);

        Ok(block("skill", name, fields))
    }
}

fn file(path: String, text: &str) -> Output {
    // A setup does not say which file is a program, and the first line of one does.
    Output::File { path, text: text.to_owned(), is_executable: text.starts_with("#!") }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DESK: Skills = Skills {
        title: "Desk",
        folder: ".desk/skills/",
        goes_by_field: true,
        skipped: &["node_modules"],
        loaded: &[".desk"],
    };

    fn skill(name: &str, path: &str) -> Block {
        let files = Value::Map(vec![(path.to_owned(), text("#!/bin/sh\n"))]);

        block("skill", name, vec![field("description", text("a")), field("files", files)])
    }

    #[test]
    fn a_skill_is_a_folder_with_its_files() {
        let more = vec![("mine".to_owned(), Value::Bool(true))];
        let outputs = DESK.write(&skill("a", "b/c.sh"), more).unwrap();

        let [Output::File { path, text, .. }, Output::File { path: other, is_executable, .. }] =
            &outputs[..]
        else {
            panic!("{outputs:?}");
        };

        assert_eq!(path, ".desk/skills/a/SKILL.md");
        assert_eq!(text, "---\nname: a\ndescription: a\nmine: true\n---\n");
        assert_eq!(other, ".desk/skills/a/b/c.sh");
        assert!(is_executable);
    }

    #[test]
    fn a_skill_that_nobody_finds_or_that_does_more_is_refused() {
        for (name, path, wanted) in [
            ("node_modules", "a", "Desk does not look into folders called `node_modules`"),
            ("a", "skill.md", "that is the skill itself"),
            ("a", "b/SKILL.md", "Desk finds no skill inside of another one"),
            ("a", ".Desk/x", "Desk or another agent loads a `.desk` in there by itself"),
        ] {
            let why = DESK.write(&skill(name, path), Vec::new()).unwrap_err().to_string();

            assert!(why.contains(wanted), "{why}");
        }
    }
}
