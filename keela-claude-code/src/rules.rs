//! What a setup may do, as the rules of Claude Code.
//!
//! See <https://code.claude.com/docs/en/permissions>. A rule for commands covers `Bash`, and one for hosts the
//! tool that fetches pages.

use keela_target::{Block, Field, Scope};

use crate::values::{field, list};

/// The permissions of a setup, the list of rules that each becomes, and the option for rules as they are.
pub const LISTS: [(&str, &str, &str); 3] = [
    ("allow", "allow", "allow_rules"),
    ("confirm", "ask", "ask_rules"),
    ("deny", "deny", "deny_rules"),
];

const FIELDS: [&str; 4] = ["read", "write", "run", "connect"];

/// All rules of one permission of a setup.
pub fn write(scope: Scope, setup: &str, permission: &Block) -> Result<Vec<String>, String> {
    write_for(scope, "setup", setup, permission)
}

/// The same for another kind of block.
pub fn write_for(
    scope: Scope,
    of: &str,
    name: &str,
    permission: &Block,
) -> Result<Vec<String>, String> {
    let mut rules = Vec::new();

    for field in &permission.fields {
        for text in permission.words(&field.name) {
            let rule = rule(scope, &permission.kind, &field.name, text).map_err(|why| {
                format!(
                    "`{}` of `{}` in the {of} `{name}` cannot have {text:?}: {why}",
                    field.name, permission.kind
                )
            })?;

            rules.push(rule);
        }
    }

    Ok(rules)
}

/// Sorts rules into the fields of a permission. What comes back beside them fits into none.
pub fn read(scope: Scope, kind: &str, rules: Vec<String>) -> (Vec<Field>, Vec<String>) {
    let mut found = FIELDS.map(|field| (field, Vec::new()));
    let mut rest = Vec::new();

    for text in rules {
        let fit = found.iter_mut().find_map(|(field, values)| {
            let value = candidate(scope, kind, field, &text)?;
            let is_same = rule(scope, kind, field, &value).is_ok_and(|rule| rule == short(&text));

            // Only a value that becomes this rule again says the same.
            is_same.then_some((values, value))
        });

        match fit {
            Some((values, value)) => values.push(value),
            None => rest.push(text),
        }
    }

    let fields = found.into_iter().filter(|(_, values)| !values.is_empty());

    (fields.map(|(name, values)| field(name, list(values))).collect(), rest)
}

fn rule(scope: Scope, kind: &str, field: &str, text: &str) -> Result<String, String> {
    let instead = |list: &str| format!("Write the rule itself in `{}`", option(list));

    if text.trim() != text || text.is_empty() || text.contains(char::is_control) {
        return Err("it has to be one line without spaces around it".to_owned());
    }

    match field {
        // A command counts with whatever it gets. `Bash(git log *)` also covers `git log` alone.
        "run" if text.contains('*') => Err(format!(
            "a command covers whatever it gets already, and `*` means something else there. {}",
            instead(kind)
        )),

        "run" => Ok(format!("Bash({text} *)")),

        "connect" if text.contains([':', '/', '(', ')']) => {
            Err("a rule here takes only the name of a host, for every port of it".to_owned())
        }

        "connect" => Ok(format!("WebFetch(domain:{text})")),

        _ => {
            let tool = if field == "read" { "Read" } else { "Edit" };

            path(scope, kind, text).map(|path| format!("{tool}({path})"))
        }
    }
}

/// Whether a path is a whole one.
pub fn is_whole(path: &str) -> bool {
    path.starts_with(['/', '\\']) || path.as_bytes().get(1) == Some(&b':')
}

/// A file or a folder with everything in it, as a pattern.
///
/// A name alone counts in every folder below, which would allow too much. So `allow` gets a place, and the
/// others keep it, because they only take away.
fn path(scope: Scope, kind: &str, text: &str) -> Result<String, String> {
    let is_drive =
        text.as_bytes().get(1) == Some(&b':') && text.as_bytes()[0].is_ascii_alphabetic();

    // What begins with `!` would take something out of the other rules.
    if text.starts_with('!') {
        return Err("a path that begins with `!` would take a limit away".to_owned());
    }

    // The documentation of these patterns has no `..`, so a limit with one could hold nothing back.
    if text.split(['/', '\\']).any(|name| name == "..") {
        return Err(
            "a rule cannot leave a folder with `..`. Write the whole path, or begin it with `~/`"
                .to_owned(),
        );
    }

    Ok(if is_drive {
        let rest = text[2..].replace('\\', "/");

        format!("//{}{rest}", text[..1].to_ascii_lowercase())
    } else if matches!(text, "." | "./") {
        "./**".to_owned()
    } else if text.starts_with('/') {
        // With one `/` it would begin in the folder of the settings.
        format!("/{text}")
    } else if text.starts_with("~/") || kind != "allow" {
        text.to_owned()
    } else {
        let text = text.trim_start_matches("./").trim_end_matches('/');

        match scope {
            // In the settings of a project, this begins in the project.
            Scope::Project => format!("/{text}"),
            // Those of a person begin elsewhere, and this form is the only one that stays in the folder of
            // the work. It covers a folder, and not a single file.
            Scope::Home => format!("{text}/**"),
        }
    })
}

/// What could have become a rule. Whether it did is for others to say.
fn candidate(scope: Scope, kind: &str, field: &str, rule: &str) -> Option<String> {
    let inner = |tool: &str| rule.strip_prefix(tool)?.strip_prefix('(')?.strip_suffix(')');

    match field {
        "run" => {
            let command = inner("Bash")?;

            command.strip_suffix(" *").or_else(|| command.strip_suffix(":*")).map(str::to_owned)
        }

        "connect" => inner("WebFetch")?.strip_prefix("domain:").map(str::to_owned),

        _ => {
            let path = inner(if field == "read" { "Read" } else { "Edit" })?;

            Some(match (path, scope) {
                ("./**", _) => ".".to_owned(),
                (path, _) if path.starts_with("//") => path[1..].to_owned(),
                (path, _) if path.starts_with("~/") || kind != "allow" => path.to_owned(),
                (path, Scope::Project) => path.strip_prefix('/')?.to_owned(),
                (path, Scope::Home) => path.strip_suffix("/**")?.to_owned(),
            })
        }
    }
}

/// The two ways to write the end of a command mean the same.
fn short(rule: &str) -> String {
    match rule.strip_prefix("Bash(").and_then(|rule| rule.strip_suffix(":*)")) {
        Some(command) => format!("Bash({command} *)"),
        None => rule.to_owned(),
    }
}

fn option(kind: &str) -> &'static str {
    LISTS.iter().find(|(name, ..)| *name == kind).map_or("", |(_, _, option)| option)
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::values::block;

    fn written(scope: Scope, kind: &str, field_name: &str, text: &str) -> Result<String, String> {
        let permission = block(kind, "", vec![field(field_name, list([text.to_owned()]))]);

        write(scope, "a", &permission).map(|mut rules| rules.remove(0))
    }

    #[test]
    fn a_permission_becomes_a_rule() {
        use Scope::{Home, Project};

        for (scope, kind, field, text, wanted) in [
            (Project, "allow", "run", "git diff", "Bash(git diff *)"),
            (Project, "deny", "connect", "example.com", "WebFetch(domain:example.com)"),
            (Project, "allow", "read", ".", "Read(./**)"),
            (Project, "allow", "write", "./src/", "Edit(/src)"),
            (Home, "allow", "write", "src", "Edit(src/**)"),
            (Home, "allow", "read", "~/notes", "Read(~/notes)"),
            (Project, "deny", "read", ".env", "Read(.env)"),
            (Project, "confirm", "write", "/etc", "Edit(//etc)"),
            (Home, "deny", "read", "C:\\Keys\\a", "Read(//c/Keys/a)"),
        ] {
            assert_eq!(written(scope, kind, field, text).unwrap(), wanted);
        }
    }

    #[test]
    fn what_would_mean_something_else_is_refused() {
        for (kind, field, text, wanted) in [
            (
                "deny",
                "run",
                "git * main",
                "`run` of `deny` in the setup `a` cannot have \"git * main\": a command covers whatever it gets already, and `*` \
                 means something else there. Write the rule itself in `deny_rules`",
            ),
            (
                "allow",
                "connect",
                "nas.local:5001",
                "`connect` of `allow` in the setup `a` cannot have \"nas.local:5001\": a rule here takes only the name of a host, \
                 for every port of it",
            ),
            (
                "deny",
                "read",
                "!.env",
                "`read` of `deny` in the setup `a` cannot have \"!.env\": a path that begins with `!` would take a limit away",
            ),
            (
                "deny",
                "read",
                "../keys",
                "`read` of `deny` in the setup `a` cannot have \"../keys\": a rule cannot leave a folder with `..`. Write the whole \
                 path, or begin it with `~/`",
            ),
            (
                "allow",
                "read",
                "",
                "`read` of `allow` in the setup `a` cannot have \"\": it has to be one line without spaces around it",
            ),
        ] {
            assert_eq!(written(Scope::Project, kind, field, text).unwrap_err(), wanted);
        }
    }

    /// Whatever is read becomes the same rule again, or stays a rule.
    #[test]
    fn a_rule_is_only_read_when_nothing_gets_lost() {
        let rules = [
            "Bash(git diff *)",
            "Bash(npm test:*)",
            "Bash(npm run build)",
            "Bash(git * main)",
            "Bash",
            "Read(.env)",
            "Read(/secrets/**)",
            "Read(!sample.env)",
            "Read(//etc/**)",
            "Edit(src/**)",
            "Edit(/src/**)",
            "WebFetch(domain:*.example.com)",
            "WebFetch",
            "mcp__github",
            "Read(C:/x)",
            "Read(~/x)",
            "Read(./**)",
            "Read()",
        ];

        for scope in [Scope::Project, Scope::Home] {
            for (kind, ..) in LISTS {
                for text in rules {
                    let (fields, rest) = read(scope, kind, vec![text.to_owned()]);
                    let again = write(scope, "a", &block(kind, "", fields)).unwrap();

                    assert_eq!([again, rest].concat(), [short(text)], "{kind} {text}");
                }
            }
        }

        let (fields, rest) =
            read(Scope::Project, "deny", rules.iter().map(ToString::to_string).collect());

        let count: usize =
            fields.iter().map(|field| crate::values::texts(&field.value).unwrap().len()).sum();

        assert_eq!((count, rest.len()), (8, 10), "{rest:?}");
    }
}
