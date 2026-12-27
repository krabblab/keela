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

/// Those that no word has. See
/// <https://github.com/google-gemini/gemini-cli/blob/v0.74.1/packages/core/src/tools/tool-names.ts>.
const OTHERS: [&str; 18] = [
    SKILL,
    "ask_user",
    "complete_task",
    "enter_plan_mode",
    "exit_plan_mode",
    "get_internal_docs",
    "invoke_agent",
    "list_mcp_resources",
    "read_mcp_resource",
    "search_file_content",
    "tracker_add_dependency",
    "tracker_create_task",
    "tracker_get_task",
    "tracker_list_tasks",
    "tracker_update_task",
    "tracker_visualize",
    "update_topic",
    "write_todos",
];

/// How those begin that a command of the settings names.
const DISCOVERED: &str = "discovered_tool_";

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

/// What is wrong with the name of a tool. Gemini CLI would leave out a whole agent for it, or never find what a rule means.
pub fn mistake_in(name: &str) -> Option<String> {
    let is_letter = |letter: char| letter.is_ascii_alphanumeric() || "_-.:".contains(letter);

    let is_of_server = |rest: &str| {
        // One of the names that it reads up to the first `_`.
        let Some((server, tool)) = rest.split_once('_') else {
            return rest == "*";
        };

        let is_tool = tool == "*" || tool.chars().all(is_letter) && tool.contains(|c| c != '_');

        !server.is_empty() && server.chars().all(is_letter) && is_tool
    };

    let is_known = match name.strip_prefix(SERVERS) {
        Some(rest) => is_of_server(rest),

        None => {
            name == "*"
                || name.starts_with(DISCOVERED)
                || OTHERS.contains(&name)
                || TOOLS.iter().any(|(_, names)| names.contains(&name))
        }
    };

    (!is_known).then(|| {
        format!(
            "{name:?} is no name of a tool for Gemini CLI. Write one such as `read_file`, `mcp_docs_search`, \
             `mcp_docs_*` for all tools of the server `docs`, or `*` for all"
        )
    })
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
        for good in [
            "read_file",
            "*",
            "mcp_*",
            "mcp_docs_*",
            "mcp_my-docs_find",
            "mcp_docs_a__b",
            "invoke_agent",
        ] {
            assert_eq!(mistake_in(good), None, "{good}");
        }

        for bad in [
            "",
            "read_*",
            "WebFetch",
            "shell",
            "mcp_docs",
            "mcp_docs__",
            "mcp_",
            "mcp__*",
            "mcp_my_docs_*",
            "mcp__docs__find",
            "a b",
            "run(ls)",
        ] {
            assert!(mistake_in(bad).is_some(), "{bad}");
        }
    }
}
