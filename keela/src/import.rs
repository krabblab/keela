//! Brings in setups from Git repositories, and gives every other command what is here of them.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anstyle::Style;

use keela_host::{
    Commit, Fetching, Imports, Kept, LOCK_FILE, Pins, Place, Take, printable, shells,
};

use keela_syntax::tree::{Item, ItemKind};
use keela_syntax::{MAX_SOURCE_BYTES, Source, parse};
use keela_target::{KEYWORDS, Left};

use keela_types::{
    Files, Folder, MAX_FILES, MAX_PROJECT_BYTES, Project, ProjectError, ReadError, Repository,
    Unfetched, is_file_name, is_revision, is_usable, main_name, read_file, repositories,
    wrong_address, wrong_folder,
};

use crate::agree::Origin;
use crate::fmt::replace;
use crate::report::{Imported, Mistake, Report, count};

/// What counts of a repository: no more than a project can use.
const TAKE: Take = Take {
    is_usable,
    ending: ".keela",
    most_files: MAX_FILES,
    most_bytes: MAX_PROJECT_BYTES,
    most_file_bytes: MAX_SOURCE_BYTES,
};

/// How many files of a repository are shown. The JSON has all of them.
const MOST_SHOWN: usize = 8;

const MOST_NAME_BYTES: usize = 100;

/// How long `fetch` goes on after one that cannot be had. Many servers that say nothing would keep it busy
/// for hours.
const PATIENCE: Duration = Duration::from_secs(60);

/// The files of a project with those of its repositories, as far as they are here. It never fetches any.
pub struct Local {
    folder: Folder,
    file: PathBuf,
}

/// The files of one repository. They are the ones that were compared, and not those on the disk.
struct Texts(BTreeMap<String, String>);

impl Local {
    pub fn new(folder: Folder, file: &Path) -> Self {
        Self { folder, file: file.to_owned() }
    }
}

impl Files for Local {
    fn read(&self, path: &[&str]) -> Result<Option<String>, ReadError> {
        self.folder.read(path)
    }

    fn repository(&self, wanted: &Repository) -> Result<Box<dyn Files>, Unfetched> {
        let again = again(&self.file);
        let run = format!("Run `{again}`");
        let not_here = |why: &str, help: String| Unfetched { why: why.to_owned(), help };

        let pins = Pins::read(folder_of(&self.file)).map_err(|error| {
            let why = format!("cannot be compared with its checksum, because {error}");

            Unfetched { why, help: error.help(&again) }
        })?;

        let Some(sha256) = pins.find(place(wanted)) else {
            return Err(not_here("is not fetched yet", run));
        };

        let kept = Imports::open().and_then(|imports| imports.texts(place(wanted), sha256));

        match kept {
            Ok(Kept::Same(texts)) => Ok(Box::new(Texts(texts))),
            Ok(Kept::Missing) => Err(not_here("is not fetched on this computer yet", run)),

            Ok(Kept::Changed) => Err(not_here(
                "was changed on this computer since it was fetched",
                format!("Run `{again}` to get it again"),
            )),

            Err(error) => Err(not_here("cannot be read", sentence(&error.to_string()))),
        }
    }
}

impl Files for Texts {
    fn read(&self, path: &[&str]) -> Result<Option<String>, ReadError> {
        Ok(self.0.get(&format!("{}.keela", path.join("/"))).cloned())
    }
}

/// The main file of a project, before anything that it uses is read.
struct Main {
    file: PathBuf,
    source: Source,
    items: Vec<Item>,
    repositories: Vec<Repository>,
}

impl Main {
    /// Reads a file, or says in the report why it cannot be used.
    fn read(file: &Path, report: &mut Report) -> Option<Self> {
        let name = file.display().to_string();

        // Every other command refuses it, so nothing may be written into it either.
        if let Err(error) = main_name(file) {
            report.fail(file, error.code(), error.to_string());

            return None;
        }

        let text = match read_file(file) {
            Ok(text) => text,

            Err(cause) => {
                let is_missing = file.symlink_metadata().is_err();

                let error = if is_missing {
                    ProjectError::Missing(name)
                } else {
                    ProjectError::Unreadable { name, cause }
                };

                report.fail(file, error.code(), error.to_string());

                return None;
            }
        };

        let source = Source::new(name, text).expect("a file that was read is small enough");
        let parsed = parse(&source);
        let (repositories, wrong) = repositories(&parsed.file);
        let mistakes: Vec<_> = parsed.errors.into_iter().chain(wrong).collect();

        if !mistakes.is_empty() {
            let mistakes = mistakes.into_iter().map(|one| Mistake::new(file, &source, one));

            report.mistakes.extend(mistakes);

            return None;
        }

        Some(Self { file: file.to_owned(), source, items: parsed.file.items, repositories })
    }

    /// Writes the source anew, once it is certain that it says what it should.
    fn write(&self, text: &str, wanted: &Repository) -> Result<(), String> {
        let shown = printable(&self.file.display().to_string());

        let is_right = Source::new(self.source.name(), text).is_ok_and(|source| {
            let parsed = parse(&source);
            let (found, wrong) = repositories(&parsed.file);

            let same = |one: &Repository| one.name == wanted.name && place(one) == place(wanted);

            let is_new = self.repositories.iter().all(|one| one.name != wanted.name);

            parsed.errors.is_empty()
                && wrong.is_empty()
                && found.iter().any(same)
                && parsed.file.items.len() == self.items.len() + usize::from(is_new)
        });

        if !is_right {
            return Err(format!("{shown} has no place for this import. Write it there yourself"));
        }

        // Fetching takes a while, and somebody can have gone on writing.
        if read_file(&self.file).ok().as_deref() != Some(self.source.text()) {
            return Err(format!(
                "{shown} was changed in the meantime, so it was left alone. Run the same command again"
            ));
        }

        replace(&self.file, text).map_err(|error| format!("cannot write {shown}: {error}"))
    }

    /// The text with another import after the last `use` or `import`, or at the end.
    fn with(&self, repository: &Repository) -> String {
        let text = self.source.text();

        let last = self.items.iter().rfind(|item| match &item.kind {
            ItemKind::Use(_) => true,
            ItemKind::Block(block) => block.kind.text == "import",
            _ => false,
        });

        // Everything that is there stays as it is, on both sides.
        let at = last.map_or(text.trim_end().len(), |item| {
            let end = item.span.end;

            text[end..].find(['\r', '\n']).map_or(text.len(), |line| end + line)
        });

        let (before, after) = text.split_at(at);
        let new_line = if text.contains("\r\n") { "\r\n" } else { "\n" };

        let Repository { name, git, revision, folder, .. } = repository;
        let folder = folder.as_ref().map(|folder| format!("  folder = \"{folder}\""));

        let block = [
            Some(format!("import {name} {{")),
            Some(format!("  git = \"{git}\"")),
            Some(format!("  revision = \"{revision}\"")),
            folder,
            Some("}".to_owned()),
        ];

        let block = block.into_iter().flatten().collect::<Vec<_>>().join(new_line);

        let is_close = after.lines().nth(1).is_some_and(|line| !line.trim().is_empty());

        let over = if before.is_empty() { String::new() } else { new_line.repeat(2) };

        let under = if after.is_empty() || is_close { new_line } else { "" };

        format!("{before}{over}{block}{under}{after}")
    }
}

/// What somebody wants to add.
pub struct Wanted<'a> {
    pub address: &'a str,
    pub folder: Option<&'a str>,
    /// A tag, a branch, or a commit.
    pub revision: Option<&'a str>,
    pub name: Option<String>,
}

/// Adds a repository to a project.
pub fn add(wanted: Wanted<'_>, file: &Path) -> Report {
    let Wanted { address, folder, revision, name } = wanted;
    let mut report = Report::new("import add");

    // Before anything shows it, because it can have a password in it.
    let wrong = wrong_address(address).or_else(|| folder.and_then(wrong_folder));

    if let Some((wrong, help)) = wrong {
        report.stop(format!("{wrong}. {help}"));

        return report;
    }

    let Some(main) = Main::read(file, &mut report) else {
        return report;
    };

    let added = named(folder.unwrap_or(address), name, &main).and_then(|name| {
        let fetching = Fetcher::new(file)?;
        let commit = fetching.commit(address, revision)?;

        let repository = Repository {
            name,
            git: address.to_owned(),
            revision: commit.revision,
            folder: folder.map(str::to_owned),
            span: keela_syntax::Span::default(),
            revision_span: keela_syntax::Span::default(),
        };

        let imported = fetching.bring(&repository)?;

        main.write(&main.with(&repository), &repository)?;

        Ok(Imported { reference: commit.reference, ..imported })
    });

    match added {
        Err(why) => report.stop(why),

        Ok(imported) => {
            let first = imported.files.first().map_or("", |file| file.trim_end_matches(".keela"));

            report.summary = format!(
                "It is in {} now. Use something from it as in `use {}.{}.NAME`. Share {LOCK_FILE} with your \
                 source.",
                printable(&file.display().to_string()),
                imported.name,
                first.replace('/', "."),
            );

            report.imported = Some(vec![imported]);
        }
    }

    report
}

/// Takes another commit of a repository.
pub fn update(name: &str, file: &Path, revision: Option<&str>) -> Report {
    let mut report = Report::new("import update");

    let Some(main) = Main::read(file, &mut report) else {
        return report;
    };

    let shown = printable(&file.display().to_string());

    let Some(old) = main.repositories.iter().find(|repository| repository.name == name) else {
        let names: Vec<_> = main.repositories.iter().map(|one| format!("`{}`", one.name)).collect();

        report.stop(format!(
            "{shown} has no import `{}`. {}",
            printable(name),
            if names.is_empty() {
                format!("Add one with `keela import add ADDRESS{}`", file_part(file))
            } else {
                format!("It has {}", names.join(", "))
            }
        ));

        return report;
    };

    let updated = Fetcher::new(file).and_then(|fetching| {
        let commit = fetching.commit(&old.git, revision)?;
        let new = Repository { revision: commit.revision, ..old.clone() };
        let imported = fetching.bring(&new)?;

        if new.revision != old.revision {
            let (text, span) = (main.source.text(), old.revision_span);

            let text = format!("{}\"{}\"{}", &text[..span.start], new.revision, &text[span.end..]);

            main.write(&text, &new)?;
        }

        let before = (new.revision != old.revision).then(|| old.revision.clone());

        Ok(Imported { reference: commit.reference, before, ..imported })
    });

    match updated {
        Err(why) => report.stop(why),

        Ok(imported) => {
            report.summary = if imported.before.is_some() {
                format!("It is in {shown} now. `keela plan` shows what that would change.")
            } else {
                format!("{shown} has this commit already.")
            };

            report.imported = Some(vec![imported]);
        }
    }

    report
}

/// Gets everything that a project imports.
pub fn fetch(file: &Path) -> Report {
    let mut report = Report::new("import fetch");

    let Some(main) = Main::read(file, &mut report) else {
        return report;
    };

    let mut imported = Vec::new();

    let mut wrong: Vec<String> = Vec::new();

    let started = Instant::now();

    // One that cannot be had keeps none of the others away.
    match Fetcher::new(file) {
        Err(why) => wrong.push(why),

        Ok(fetching) => {
            for repository in &main.repositories {
                if !wrong.is_empty() && started.elapsed() > PATIENCE {
                    wrong.push("the others were not tried, because this took too long".to_owned());
                    break;
                }

                match fetching.bring(repository) {
                    Ok(one) => imported.push(one),

                    Err(why) if wrong.contains(&why) => {}
                    Err(why) => wrong.push(why),
                }
            }
        }
    }

    if let Some((first, more)) = wrong.split_first() {
        let more = more.iter().map(|why| format!(". {}", sentence(why)));

        report.stop(first.clone() + &more.collect::<String>());
    }

    let new = imported.iter().filter(|one| one.fetched).count();

    report.summary = match (imported.len(), new) {
        _ if !report.is_good() => String::new(),
        (0, _) => format!("{} imports nothing.", printable(&file.display().to_string())),
        (_, 0) => "Everything is here already, and as it was.".to_owned(),
        _ => format!("Fetched {}. Share {LOCK_FILE} with your source.", count(new, "import")),
    };

    report.imported = Some(imported);
    report
}

/// What somebody asked for, and the commit that it is.
struct Chosen {
    revision: String,
    reference: Option<String>,
}

/// Fetches for one project.
struct Fetcher {
    imports: Imports,
    file: PathBuf,
}

impl Fetcher {
    fn new(file: &Path) -> Result<Self, String> {
        let imports = Imports::open().map_err(|error| error.to_string())?;

        Ok(Self { imports, file: file.to_owned() })
    }

    fn begin(&self) -> Result<Fetching<'_>, String> {
        self.imports.begin().map_err(|error| error.to_string())
    }

    /// The commit that somebody means. Only the ID of one needs no question to the repository.
    fn commit(&self, address: &str, name: Option<&str>) -> Result<Chosen, String> {
        // Capital letters mean the same digits.
        let id = name.map(str::to_ascii_lowercase).filter(|name| is_revision(name));

        if let Some(revision) = id {
            return Ok(Chosen { revision, reference: None });
        }

        say(&format!("Asking {address}"));

        let Commit { revision, reference } = self
            .begin()?
            .find(address, name)
            .map_err(|error| format!("cannot find a commit in {address}: {error}"))?;

        if !is_revision(&revision) {
            return Err(format!("{address} names its commits in a way that Keela does not know"));
        }

        Ok(Chosen { revision, reference: Some(reference) })
    }

    /// Makes sure that a repository is here with the checksum that the project knows, and lets the project
    /// know one that is new.
    fn bring(&self, repository: &Repository) -> Result<Imported, String> {
        let Repository { name, git, revision, folder, .. } = repository;
        let place = place(repository);

        let imported =
            |texts: BTreeMap<String, String>, sha256: String, left: Option<Vec<Left>>| Imported {
                name: name.clone(),
                git: git.clone(),
                revision: revision.clone(),
                folder: folder.clone(),
                sha256,
                reference: None,
                before: None,
                fetched: false,
                files: texts.into_keys().collect(),
                left,
            };

        if let Some(sha256) = pins(&self.file)?.find(place)
            && let Ok(Kept::Same(texts)) = self.imports.texts(place, sha256)
        {
            return Ok(imported(texts, sha256.to_owned(), None));
        }

        say(&format!("Fetching {git} at {revision}{}", below(folder.as_deref())));

        let fetched = self
            .begin()?
            .fetch(place, &TAKE)
            .map_err(|error| format!("cannot fetch `{name}` from {git}: {error}"))?;

        // Another Keela can have written into the same file while Git was at work.
        let changing = self.imports.change().map_err(|error| error.to_string())?;
        let mut pins = pins(&self.file)?;
        let known = pins.find(place).map(str::to_owned);

        if let Some(known) = known.as_ref().filter(|known| **known != fetched.sha256) {
            return Err(format!(
                "`{name}` is not what it was, so it was not kept. {LOCK_FILE} has the checksum {known} for \
                 {git} at {revision}, and now its files have {}. A commit never changes, so somebody changed \
                 {LOCK_FILE} or what the server gives out. Compare {LOCK_FILE} with an earlier version of \
                 it. Only when you know that it is wrong, remove this entry there and run the same \
                 command again",
                fetched.sha256
            ));
        }

        if fetched.texts.is_empty() {
            let left = fetched.left.first().map(|Left { what, why }| {
                format!(". It left out {}, because {why}", printable(what))
            });

            return Err(format!(
                "`{name}` has no Keela file that a `use` can name{}. Look whether this is the right \
                 {}",
                left.unwrap_or_default(),
                if folder.is_some() { "folder" } else { "repository" }
            ));
        }

        changing.keep(place, &fetched).map_err(|error| error.to_string())?;

        if known.is_none() {
            pins.add(place, &fetched.sha256);

            write(pins.path(), &pins.text())
                .map_err(|error| format!("cannot write {}: {error}", pins.path().display()))?;
        }

        Ok(Imported {
            fetched: true,
            ..imported(fetched.texts, fetched.sha256, Some(fetched.left))
        })
    }
}

/// Writes the file with the checksums. One that is there was read before, so it is Keela's own.
fn write(path: &Path, text: &str) -> std::io::Result<()> {
    if path.symlink_metadata().is_ok() {
        return replace(path, text);
    }

    std::fs::File::create_new(path)?.write_all(text.as_bytes())
}

/// The name for a new import, which nothing else in the project has.
fn named(address: &str, name: Option<String>, main: &Main) -> Result<String, String> {
    let is_name = |name: &str| {
        is_file_name(name) && name.len() <= MOST_NAME_BYTES && !KEYWORDS.contains(&name)
    };

    let is_chosen = name.is_some();
    let name = name.unwrap_or_else(|| derived(address));

    if !is_name(&name) {
        return Err(if is_chosen {
            format!(
                "`{}` cannot be the name of an import. It starts with a small letter, has only letters, \
                 digits, and `_`, and is no word of the language",
                printable(&name)
            )
        } else {
            "its last part gives no name for `use`. Choose one with `--name`".to_owned()
        });
    }

    if main.repositories.iter().any(|repository| repository.name == name) {
        return Err(format!(
            "`{name}` is imported already. Take another commit with `keela import update {name}{}`, or \
             choose another name with `--name`",
            file_part(&main.file)
        ));
    }

    let folder = folder_of(&main.file);

    for own in [format!("{name}.keela"), name.clone()] {
        if folder.join(&own).exists() {
            return Err(format!(
                "`{own}` is in this project already, so `use {name}` could mean both. Choose another name \
                 with `--name`"
            ));
        }
    }

    Ok(name)
}

/// The last part of an address or a folder, in the letters that a name can have.
fn derived(address: &str) -> String {
    let last = address.trim_end_matches('/').rsplit('/').next().unwrap_or_default();
    let last = last.strip_suffix(".git").unwrap_or(last);

    let name: String =
        last.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();

    let mut letters = name.chars();
    let first = letters.next().map(|first| first.to_ascii_lowercase());

    first.into_iter().chain(letters).collect()
}

/// The folder in a repository, after its commit.
fn below(folder: Option<&str>) -> String {
    folder.map(|folder| format!(" in `{folder}`")).unwrap_or_default()
}

fn place(repository: &Repository) -> Place<'_> {
    let Repository { git, revision, folder, .. } = repository;

    Place { git, revision, folder: folder.as_deref() }
}

/// Where a repository in the source comes from, for people.
pub fn origin(repository: &Repository) -> String {
    let Repository { name, git, revision, folder, .. } = repository;

    format!("`{name}`, {git} at {revision}{}", below(folder.as_deref()))
}

/// The repositories that the code of a program comes from, with the checksums that they have in the project.
pub fn origins(file: &Path, project: &Project) -> Result<Vec<Origin>, String> {
    let mut repositories = project.repositories().peekable();

    if repositories.peek().is_none() {
        return Ok(Vec::new());
    }

    let pins = pins(file)?;

    let origins = repositories.map(|repository| Origin {
        shown: origin(repository),
        sha256: pins.find(place(repository)).unwrap_or_default().to_owned(),
    });

    Ok(origins.collect())
}

/// A repository that is here, for people.
pub fn shown(imported: &Imported, bold: Style, dim: Style) -> String {
    let Imported { name, git, revision, folder, sha256, reference, before, files, left, .. } =
        imported;

    let mut text = String::new();

    let reference =
        reference.as_ref().map(|name| format!("  ({} now)", printable(name))).unwrap_or_default();

    let _ = writeln!(text, "{bold}{name}{bold:#}  {git}");

    if let Some(before) = before {
        let _ = writeln!(text, "  {dim}before   {before}{dim:#}");
    }

    let _ = writeln!(text, "  revision {revision}{reference}");

    if let Some(folder) = folder {
        let _ = writeln!(text, "  folder   {folder}");
    }

    let _ = writeln!(text, "  {dim}sha256   {sha256}{dim:#}");

    let some: Vec<_> = files.iter().take(MOST_SHOWN).map(String::as_str).collect();
    let more = files.len() - some.len();
    let more = if more > 0 { format!(" and {}", count(more, "more file")) } else { String::new() };

    let _ = writeln!(text, "  has {}{more}", some.join(", "));

    let left = left.as_deref().unwrap_or_default();

    for Left { what, why } in left.iter().take(MOST_SHOWN) {
        let _ = writeln!(text, "  left out {}: {}", printable(what), printable(why));
    }

    if left.len() > MOST_SHOWN {
        let _ = writeln!(text, "  left out {}", count(left.len() - MOST_SHOWN, "more file"));
    }

    text
}

/// Says what takes a while. It is no part of the result.
fn say(what: &str) {
    let _ = writeln!(anstream::stderr(), "{what}");
}

/// The checksums beside a main file, or what is wrong with them and what to do.
fn pins(file: &Path) -> Result<Pins, String> {
    Pins::read(folder_of(file)).map_err(|error| format!("{error}. {}", error.help(&again(file))))
}

/// The command that gets everything that a project imports.
fn again(file: &Path) -> String {
    format!("keela import fetch{}", file_part(file))
}

/// What a command needs to find a project, which is nothing for `main.keela`.
fn file_part(file: &Path) -> String {
    if file == Path::new("main.keela") {
        String::new()
    } else {
        format!(" {}", shells::word(&file.display().to_string()))
    }
}

fn folder_of(file: &Path) -> &Path {
    file.parent().unwrap_or(Path::new(""))
}

/// A text of an error as a sentence of its own.
fn sentence(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().map(|first| first.to_ascii_uppercase());

    first.into_iter().chain(letters).collect()
}
