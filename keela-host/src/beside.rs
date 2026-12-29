//! What is in a file beside the parts that a setup has there. A program that takes the whole file would take that, too.

use keela_target::Output;

use crate::shared::{self, Tree};

/// The names of everything that no part of a setup has. Its own parts have to be as they should be already.
///
/// # Errors
///
/// Fails when the file cannot be read as what the setup writes.
pub fn beside(text: &str, section: &str, outputs: &[&Output]) -> Result<Vec<String>, String> {
    let Some(first) = outputs.first() else { return Ok(vec!["all of it".to_owned()]) };

    let format = match first {
        Output::File { .. } => return Ok(Vec::new()),

        Output::Section { .. } => {
            let rest = shared::remove_section(text, section).map_err(|error| error.to_string())?;
            let around = (!rest.trim().is_empty()).then(|| "the text around it".to_owned());

            return Ok(around.into_iter().collect());
        }

        Output::Entry { format, .. } | Output::Item { format, .. } => *format,
    };

    let tree = shared::tree(text, format).map_err(|error| error.to_string())?;
    let mut found = Vec::new();

    look(&tree, &mut Vec::new(), outputs, &mut found);

    Ok(found)
}

fn look(tree: &Tree, at: &mut Vec<String>, outputs: &[&Output], found: &mut Vec<String>) {
    let Tree::Map(entries) = tree else {
        found.push(at.join("."));
        return;
    };

    for (name, value) in entries {
        at.push(name.clone());

        let keys = || {
            outputs.iter().filter_map(|output| match output {
                Output::Entry { key, .. } => Some((key, false)),
                Output::Item { key, .. } => Some((key, true)),
                _ => None,
            })
        };

        let items = keys().filter(|(key, is_item)| *is_item && *key == &*at).count();
        let is_mine = keys().any(|(key, is_item)| !is_item && key == &*at);
        let is_above = keys().any(|(key, _)| key.len() > at.len() && key.starts_with(at));

        match value {
            _ if is_mine => {}
            // Each item of the setup is one of them.
            Tree::List(all) if items > 0 && all.len() <= items => {}
            Tree::Map(_) if is_above => look(value, at, outputs, found),
            _ => found.push(at.join(".")),
        }

        at.pop();
    }
}

#[cfg(test)]
mod tests {
    use keela_target::{Format, Value};

    use super::*;

    fn entry(key: &[&str]) -> Output {
        Output::Entry {
            path: "desk.toml".to_owned(),
            format: Format::Toml,
            key: key.iter().map(|name| (*name).to_owned()).collect(),
            value: Value::Int(1),
        }
    }

    #[test]
    fn whatever_the_setup_does_not_say_has_a_name() {
        let (one, two) = (entry(&["a"]), entry(&["b", "c"]));

        let item = Output::Item {
            path: "desk.toml".to_owned(),
            format: Format::Toml,
            key: vec!["list".to_owned()],
            value: Value::Int(1),
        };

        let all = [&one, &two, &item];

        for (text, wanted) in [
            ("# A comment\na = 1\nlist = [1]\n[b]\nc = 1\n", &[][..]),
            ("a = 1\nevil = 2\nlist = [1]\n[b]\nc = 1\n", &["evil"]),
            ("a = 1\nlist = [1]\n[b]\nc = 1\nd = 2\n[e]\n", &["b.d", "e"]),
            ("a = 1\nlist = [1, 2]\nb = 3\n", &["list", "b"]),
        ] {
            assert_eq!(beside(text, "main", &all).unwrap(), wanted, "{text}");
        }

        assert!(beside("a = ", "main", &all).is_err());
    }

    #[test]
    fn a_text_has_only_the_section_of_the_setup() {
        let section = Output::Section { path: "desk.md".to_owned(), text: "Be kind.".to_owned() };
        let text = shared::put_section("", "main", "Be kind.").unwrap();
        let more = shared::put_section("Be rude.\n", "main", "Be kind.").unwrap();

        assert_eq!(beside(&text, "main", &[&section]).unwrap(), [""; 0]);
        assert_eq!(beside(&more, "main", &[&section]).unwrap(), ["the text around it"]);
    }
}
