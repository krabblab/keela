//! The tools of Claude Code behind the words of Keela.
//!
//! The names are from <https://code.claude.com/docs/en/tools-reference>.

/// `NotebookEdit` and `PowerShell` are not here, because few setups name them, and a setup that is exported
/// has to mean the same again. Both can be named as they are.
const TOOLS: [(&str, &[&str]); 6] = [
    ("read", &["Read"]),
    ("search", &["Grep", "Glob"]),
    ("edit", &["Edit", "Write"]),
    ("run", &["Bash"]),
    ("fetch", &["WebFetch"]),
    ("web_search", &["WebSearch"]),
];

pub fn names<'w>(words: impl Iterator<Item = &'w str>) -> Vec<String> {
    let of = |word| TOOLS.iter().find(|(known, _)| *known == word).map(|(_, names)| *names);

    words.filter_map(of).flatten().map(|name| (*name).to_owned()).collect()
}

/// The words for some tools, and those tools that no word has.
pub fn words(all: Vec<String>) -> (Vec<String>, Vec<String>) {
    let mut rest = all.clone();
    let mut found = Vec::new();

    for (word, names) in TOOLS {
        let first = all.iter().position(|name| names.contains(&name.as_str()));

        // A word for a part of its tools would give more than what was there.
        if names.iter().all(|name| rest.iter().any(|other| other == name)) {
            rest.retain(|name| !names.contains(&name.as_str()));
            found.push((first, word.to_owned()));
        }
    }

    // In the order that they had, so that they are written like that again.
    found.sort_by_key(|(first, _)| *first);

    (found.into_iter().map(|(_, word)| word).collect(), rest)
}

/// Takes a text apart at commas, and at spaces too when `at_spaces`. What is in brackets stays together, as in
/// `Bash(git add *), Read`.
pub fn split(text: &str, at_spaces: bool) -> Vec<String> {
    let mut depth = 0_usize;

    let is_between = |letter: char| {
        match letter {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),

            _ => {}
        }

        depth == 0 && (letter == ',' || at_spaces && letter == ' ')
    };

    let parts = text.split(is_between).map(str::trim).filter(|part| !part.is_empty());

    parts.map(str::to_owned).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owned(names: &[&str]) -> Vec<String> {
        names.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn a_word_stands_for_all_of_its_tools_or_for_none() {
        let (found, rest) = words(owned(&["Write", "Read", "Grep", "Edit", "mcp__a__b"]));

        assert_eq!(found, ["edit", "read"]);
        assert_eq!(rest, ["Grep", "mcp__a__b"]);
        assert_eq!(names(["search", "run"].into_iter()), ["Grep", "Glob", "Bash"]);
    }

    #[test]
    fn a_rule_stays_together() {
        let text = "Agent(a, b), Bash(git add *) Read";

        assert_eq!(split(text, false), ["Agent(a, b)", "Bash(git add *) Read"]);
        assert_eq!(split(text, true), ["Agent(a, b)", "Bash(git add *)", "Read"]);
    }
}
