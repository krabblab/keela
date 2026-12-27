//! The repositories that a project brings in with `import`, as the source names them.

use keela_syntax::tree::{
    Block, Expression, ExpressionKind, Field, File, ItemKind, Label, Name, Piece,
};

use keela_syntax::{Code, Diagnostic, Span};

use crate::project::is_file_name;

/// How many repositories one project can bring in. Each one can take as much memory as a project.
pub const MAX_REPOSITORIES: usize = 50;

/// The word before the block.
pub(crate) const IMPORT: &str = "import";

/// How many digits the ID of a commit has.
const REVISION_DIGITS: usize = 40;

/// A longer address is a mistake, or meant to fill a screen.
const MOST_ADDRESS_BYTES: usize = 500;

/// A Git repository at one commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repository {
    /// What stands before its files in `use`.
    pub name: String,
    pub git: String,
    /// The whole ID of a commit, because a name such as `main` can mean another one tomorrow.
    pub revision: String,
    /// The folder in it where its paths start, instead of its top.
    pub folder: Option<String>,
    /// Where its name stands.
    pub span: Span,
    /// Where its revision stands, with the quotes.
    pub revision_span: Span,
}

/// Finds the repositories that a file brings in, and what is wrong with the others.
pub fn repositories(file: &File) -> (Vec<Repository>, Vec<Diagnostic>) {
    let mut found: Vec<Repository> = Vec::new();
    let mut wrong = Vec::new();

    for (block, is_public) in imports(file) {
        if is_public {
            wrong.push(
                mistake(block.kind.span, "`pub` cannot stand before `import`")
                    .with_help("Offer something from it, as in `pub const team = [reviewer]`"),
            );

            continue;
        }

        let repository = match repository(block) {
            Ok(repository) => repository,

            Err(diagnostic) => {
                wrong.push(diagnostic);

                continue;
            }
        };

        if found.iter().any(|other| other.name == repository.name) {
            wrong.push(
                mistake(repository.span, format!("`{}` is imported already", repository.name))
                    .with_help("Choose another name, or remove one of them"),
            );

            continue;
        }

        if found.len() == MAX_REPOSITORIES {
            wrong.push(
                mistake(
                    repository.span,
                    format!("this is more than the {MAX_REPOSITORIES} imports of a project"),
                )
                .with_help("Remove those that nothing uses"),
            );

            break;
        }

        found.push(repository);
    }

    (found, wrong)
}

/// The `import` blocks of a file, and whether each has a `pub` before it.
pub(crate) fn imports(file: &File) -> impl Iterator<Item = (&Block, bool)> {
    file.items.iter().filter_map(|item| match &item.kind {
        ItemKind::Block(block) if block.kind.text == IMPORT => Some((block, item.public)),
        _ => None,
    })
}

fn repository(block: &Block) -> Result<Repository, Diagnostic> {
    let name = match &block.label {
        Some(Label::Name(name)) => name,

        _ => {
            return Err(mistake(block.kind.span, "this import has no name").with_help(
                "Write it as in `import team { ... }`, and use it as in `use team.main`",
            ));
        }
    };

    let mut git = None;
    let mut revision = None;
    let mut folder = None;

    for field in &block.fields {
        let (field, value) = match field {
            Field::Value(name, value) => (name, value),
            Field::Block(inner) => return Err(no_field(&inner.kind)),
        };

        let place = match field.text.as_str() {
            "git" => &mut git,
            "revision" => &mut revision,
            "folder" => &mut folder,
            _ => return Err(no_field(field)),
        };

        if place.is_some() {
            return Err(mistake(field.span, format!("`{}` is there already", field.text))
                .with_help("Remove one of them"));
        }

        *place = Some((written_out(field, value)?, value.span));
    }

    let missing = |field: &str, help: &str| {
        mistake(block.kind.span, format!("this import has no `{field}`")).with_help(help)
    };

    let (git, git_span) = git.ok_or_else(|| {
        missing("git", "Add the address of its repository, as in `git = \"https://...\"`")
    })?;

    if let Some((message, help)) = wrong_address(&git) {
        return Err(mistake(git_span, message).with_help(help));
    }

    let folder = match folder {
        None => None,

        Some((folder, span)) => match wrong_folder(&folder) {
            None => Some(folder),
            Some((message, help)) => return Err(mistake(span, message).with_help(help)),
        },
    };

    // Nothing else can put a commit where there is none yet.
    let to_find = format!(
        "Remove this import, and let `keela import add {git}{} --name {} --revision NAME` find it",
        folder.as_ref().map(|folder| format!(r#" --folder "{folder}""#)).unwrap_or_default(),
        name.text
    );

    let (revision, revision_span) = revision
        .ok_or_else(|| missing("revision", &format!("It names the commit to use. {to_find}")))?;

    let small = revision.to_ascii_lowercase();

    if small != revision && is_revision(&small) {
        return Err(mistake(revision_span, "the ID of a commit has small letters here")
            .with_help(format!("Write `\"{small}\"`")));
    }

    if !is_revision(&revision) {
        return Err(mistake(
            revision_span,
            "a revision is the whole ID of a commit, with 40 digits from 0 to 9 and a to f",
        )
        .with_help(format!("A branch, a tag, or a short ID can change its meaning. {to_find}")));
    }

    Ok(Repository {
        name: name.text.clone(),
        git,
        revision,
        folder,
        span: name.span,
        revision_span,
    })
}

/// A string without values in it, so that nothing has to run before the source is complete.
fn written_out(name: &Name, value: &Expression) -> Result<String, Diagnostic> {
    if let ExpressionKind::Text(pieces) = &value.kind
        && let [Piece::Text(text, _)] = pieces.as_slice()
    {
        return Ok(text.clone());
    }

    Err(mistake(value.span, format!("`{}` takes a string that is written out", name.text))
        .with_help("Write it between quotes, without values in it"))
}

fn no_field(name: &Name) -> Diagnostic {
    mistake(name.span, format!("an import has no field `{}`", name.text))
        .with_help("It has `git`, `revision`, and `folder`")
}

fn mistake(span: Span, message: impl Into<String>) -> Diagnostic {
    Diagnostic::new(Code::Repository, span, message)
}

/// Whether this is the whole ID of a commit.
pub fn is_revision(text: &str) -> bool {
    text.len() == REVISION_DIGITS
        && text.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// Whether `use` can lead to the file with this path in a repository, such as `team/reviewer.keela`.
pub fn is_usable(path: &str) -> bool {
    path.strip_suffix(".keela").is_some_and(|path| path.split('/').all(is_file_name))
}

/// What is wrong with the address of a repository, and what to do. It never repeats the address, which can
/// have a password in it.
///
/// Git takes much more than this, such as commands that it runs and paths on this computer. So only
/// what is known to be harmless gets through.
pub fn wrong_address(address: &str) -> Option<(&'static str, String)> {
    const HOW: &str = "Write it as in `\"https://github.com/ada/setup\"`";

    let wrong = |message| Some((message, HOW.to_owned()));

    if address.len() > MOST_ADDRESS_BYTES {
        return wrong("this address is too long");
    }

    let is_ssh = address.starts_with("ssh://");

    let Some(rest) = address.strip_prefix("https://").or_else(|| address.strip_prefix("ssh://"))
    else {
        let short = address.split_once(':').filter(|(host, _)| {
            host.contains('@') && !host.contains('/') && !address.contains("://")
        });

        return match short {
            Some(_) => Some((
                "a short address for SSH looks like a path",
                "Write it as in `\"ssh://git@github.com/ada/setup.git\"`".to_owned(),
            )),

            None => wrong("an address begins with `https://` or `ssh://`"),
        };
    };

    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));

    let host = match host.rsplit_once('@') {
        None => host,

        Some((user, host)) if is_ssh && is_plain(user, b"-_.") => host,

        Some(_) => {
            return Some((
                "an address with a password or a token would give it to everybody who reads this",
                "Take out what stands before the `@`, and make it invalid if you shared it. For a \
                 private repository, Keela asks Git for the login that it has saved"
                    .to_owned(),
            ));
        }
    };

    let (host, port) = host.split_once(':').map_or((host, None), |(host, port)| (host, Some(port)));

    let is_port = |port: &str| port.parse::<u16>().is_ok() && is_plain(port, b"");

    if !is_plain(host, b"-.") || !port.is_none_or(is_port) {
        return wrong("this address has no host that Keela can read");
    }

    if path.contains(['?', '#']) {
        return wrong("an address ends before `?` and `#`");
    }

    if !path.split('/').any(|part| !part.is_empty()) {
        return wrong("this address names a host and no repository");
    }

    let is_known = |byte: u8| byte.is_ascii_alphanumeric() || b"/-_.~+%".contains(&byte);

    if !path.bytes().all(is_known)
        || path.split('/').any(|part| part == ".." || part.starts_with('-'))
    {
        return wrong("this address has a path that Keela cannot use");
    }

    None
}

/// What is wrong with the name of a folder in a repository, and what to do. Nothing else means the same one, so
/// that one folder has one entry in `keela.lock`.
pub fn wrong_folder(folder: &str) -> Option<(&'static str, String)> {
    let is_known = |byte: u8| byte.is_ascii_alphanumeric() || b"/-_.+ ".contains(&byte);

    let is_part = |part: &str| {
        !matches!(part, "" | "." | "..") && !part.starts_with(' ') && !part.ends_with(' ')
    };

    let is_right = folder.len() <= MOST_ADDRESS_BYTES
        && folder.bytes().all(is_known)
        && folder.split('/').all(is_part);

    (!is_right).then(|| {
        (
            "this is no folder that Keela can look for in a repository",
            "Write it from the top of the repository, as in `\"setups/review\"`, with letters, digits, spaces, \
             and `-_.+`. Without this field, paths start at the top"
                .to_owned(),
        )
    })
}

/// Whether a part has only letters, digits, and these, and begins with neither of them. One that begins
/// with a dash would be an option for the program that gets it.
fn is_plain(part: &str, more: &[u8]) -> bool {
    part.starts_with(|c: char| c.is_ascii_alphanumeric())
        && part.bytes().all(|byte| byte.is_ascii_alphanumeric() || more.contains(&byte))
}
