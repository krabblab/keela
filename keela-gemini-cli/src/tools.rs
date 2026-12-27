//! The tools of Gemini CLI behind the words of Keela.
//!
//! The names are from <https://geminicli.com/docs/reference/tools>.

const TOOLS: [(&str, &[&str]); 6] = [
    ("read", &["read_file", "read_many_files", "list_directory"]),
    ("search", &["grep_search", "glob"]),
    ("edit", &["replace", "write_file"]),
    ("run", &[SHELL]),
    ("fetch", &["web_fetch"]),
    ("web_search", &["google_web_search"]),
];

pub const SHELL: &str = "run_shell_command";
/// It loads a skill.
pub const SKILL: &str = "activate_skill";
/// How the tools of servers begin, followed by the name of the server and a `_`.
pub const SERVERS: &str = "mcp_";

/// All tools of a server.
pub fn of_server(name: &str) -> String {
    format!("{SERVERS}{name}_*")
}

pub fn names<'w>(words: impl Iterator<Item = &'w str>) -> Vec<String> {
    let of = |word| TOOLS.iter().find(|(known, _)| *known == word).map(|(_, names)| *names);

    words.filter_map(of).flatten().map(|name| (*name).to_owned()).collect()
}

/// The words for some tools, and those tools that no word has.
pub fn words(all: &[String]) -> (Vec<String>, Vec<String>) {
    let mut rest = all.to_vec();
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

/// What is wrong with the name of a tool, for which Gemini CLI would leave out a whole file or never find the tool.
pub fn mistake_in(name: &str) -> Option<String> {
    let is_letter = |letter: char| letter.is_ascii_alphanumeric() || "_-.:".contains(letter);

    // A `*` stands for all tools, for those of all servers, or for those of one.
    let plain = match name.strip_suffix('*') {
        Some("" | SERVERS) => return None,

        Some(start) => {
            let server = start.strip_prefix(SERVERS).and_then(|server| server.strip_suffix('_'));

            server.filter(|server| !server.is_empty() && !server.contains('_'))
        }

        None => Some(name).filter(|name| !name.is_empty() && *name != SERVERS),
    };

    if plain.is_some_and(|plain| plain.chars().all(is_letter) && !plain.contains("__")) {
        return None;
    }

    Some(format!(
        "{name:?} is no name of a tool for Gemini CLI. Write one such as `read_file`, `mcp_docs_search`, `mcp_docs_*` \
         for all tools of the server `docs`, or `*` for all"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_stands_for_all_of_its_tools_or_for_none() {
        let all = ["write_file", "glob", "replace", "mcp_docs_*"].map(str::to_owned);
        let (found, rest) = words(&all);

        assert_eq!(found, ["edit"]);
        assert_eq!(rest, ["glob", "mcp_docs_*"]);
        assert_eq!(names(["search", "run"].into_iter()), ["grep_search", "glob", SHELL]);
    }

    #[test]
    fn a_name_that_finds_nothing_is_told() {
        for good in ["read_file", "*", "mcp_*", "mcp_docs_*", "mcp_my-docs_find", "invoke_agent"] {
            assert_eq!(mistake_in(good), None, "{good}");
        }

        for bad in
            ["", "read_*", "mcp_", "mcp__*", "mcp_my_docs_*", "mcp__docs__find", "a b", "run(ls)"]
        {
            assert!(mistake_in(bad).is_some(), "{bad}");
        }
    }
}
