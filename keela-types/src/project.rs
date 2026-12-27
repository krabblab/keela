//! The files of a project, and how they use each other.

use std::collections::HashMap;
use std::fs;
use std::io::{ErrorKind, Read};
use std::path::{Component, Path, PathBuf};

use keela_syntax::tree::{File, ItemKind, Label, Name};
use keela_target::Description;

use keela_syntax::{
    Code, Diagnostic, MAX_ERRORS, MAX_SOURCE_BYTES, Source, SourceError, Span, parse,
};

use crate::graph;
use crate::repositories::{Repository, imports, repositories};
use crate::setups::WORDS;
use crate::types::Words;

/// How many files one project can have. A setup comes from anywhere, so all it can make Keela
/// read is bounded.
pub const MAX_FILES: usize = 1_000;

/// How large all files of a project can be together. Their trees take about eighty times as much
/// memory in the worst case.
pub const MAX_PROJECT_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum ProjectError {
    #[error("there is no file {0}")]
    Missing(String),

    #[error(
        "{0} is no name for a Keela file. It starts with a small letter, has only letters, digits, \
         and `_`, and ends with `.keela`"
    )]
    Name(String),

    #[error("{name} cannot be read: {cause}. {}", cause.help())]
    Unreadable { name: String, cause: ReadError },

    #[error("the project has more than {MAX_FILES} files")]
    TooManyFiles,

    #[error("the project is larger than {MAX_PROJECT_BYTES} bytes")]
    TooLarge,
}

/// Why a file that is there cannot be read. What the system says about it differs between
/// machines, so it is left out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ReadError {
    #[error("a link leads out of the project")]
    Outside,

    #[error("it is not a file")]
    NotAFile,

    #[error("it is not text")]
    NotText,

    #[error("it is larger than {MAX_SOURCE_BYTES} bytes")]
    TooLarge,

    #[error("you may not open it")]
    Denied,

    #[error("the system could not open it")]
    Failed,
}

impl ProjectError {
    pub fn code(&self) -> Code {
        match self {
            Self::Missing(_) => Code::FileMissing,
            Self::Name(_) => Code::FileName,
            Self::Unreadable { .. } => Code::FileUnreadable,
            Self::TooManyFiles | Self::TooLarge => Code::ProjectTooLarge,
        }
    }
}

impl ReadError {
    pub fn help(self) -> &'static str {
        match self {
            Self::Outside => "Put a copy of the file into the project",
            Self::NotAFile => "Rename what is there, or write the file",
            Self::NotText => "Save it as UTF-8",
            Self::TooLarge => "Split it into smaller files",
            Self::Denied => "Change its permissions",
            Self::Failed => "Look whether an editor can open it",
        }
    }
}

impl From<std::io::Error> for ReadError {
    fn from(error: std::io::Error) -> Self {
        match error.kind() {
            ErrorKind::PermissionDenied => Self::Denied,
            _ => Self::Failed,
        }
    }
}

/// Where the text of a project comes from.
pub trait Files {
    /// Reads the file for a path such as `["team", "reviewer"]`, if there is one.
    ///
    /// # Errors
    ///
    /// Says why a file that is there cannot be read.
    fn read(&self, path: &[&str]) -> Result<Option<String>, ReadError>;

    /// Opens the files of a repository that the main file brings in. They have to be here already,
    /// because checking a project reaches nothing else.
    ///
    /// # Errors
    ///
    /// Says why they cannot be used, and what gets them.
    fn repository(&self, _: &Repository) -> Result<Box<dyn Files>, Unfetched> {
        Err(Unfetched::default())
    }
}

/// Why the files of a repository are not here, and what to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unfetched {
    pub why: String,
    pub help: String,
}

impl Default for Unfetched {
    fn default() -> Self {
        Self { why: "is not fetched yet".to_owned(), help: "Run `keela import fetch`".to_owned() }
    }
}

/// The files of a project on this machine.
#[derive(Debug)]
pub struct Folder {
    /// With every link on the way resolved.
    root: PathBuf,
}

impl Folder {
    /// # Errors
    ///
    /// Fails when the folder is not there.
    pub fn new(root: &Path) -> std::io::Result<Self> {
        Ok(Self { root: root.canonicalize()? })
    }
}

impl Files for Folder {
    fn read(&self, path: &[&str]) -> Result<Option<String>, ReadError> {
        let wanted = path.iter().collect::<PathBuf>().with_extension("keela");

        let found = match self.root.join(&wanted).canonicalize() {
            Ok(found) => found,

            Err(error)
                if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) =>
            {
                return Ok(None);
            }

            Err(error) => return Err(error.into()),
        };

        let Ok(inside) = found.strip_prefix(&self.root) else {
            return Err(ReadError::Outside);
        };

        // Some systems find `Team/a.keela` for `team/a.keela`. Others would not, and a project has
        // to work on both.
        if inside != wanted && same_but_for_case(inside, &wanted) {
            return Ok(None);
        }

        read_file(&found).map(Some)
    }
}

/// Reads one file of source, whose size is limited because nobody checked it.
///
/// # Errors
///
/// Says why the file cannot be read.
pub fn read_file(path: &Path) -> Result<String, ReadError> {
    // Opening something else, such as a pipe, could wait forever.
    if !path.metadata()?.is_file() {
        return Err(ReadError::NotAFile);
    }

    let mut bytes = Vec::new();

    // One byte more shows that there is more, and a character could be cut there.
    fs::File::open(path)?.take(MAX_SOURCE_BYTES as u64 + 1).read_to_end(&mut bytes)?;

    if bytes.len() > MAX_SOURCE_BYTES {
        return Err(ReadError::TooLarge);
    }

    String::from_utf8(bytes).map_err(|_| ReadError::NotText)
}

fn same_but_for_case(a: &Path, b: &Path) -> bool {
    let lower = |path: &Path| -> Vec<String> {
        path.components()
            .filter(|part| matches!(part, Component::Normal(_)))
            .map(|part| part.as_os_str().to_string_lossy().to_lowercase())
            .collect()
    };

    lower(a) == lower(b)
}

/// Files that are only in memory, by the path that an import would use, such as `team.reviewer`. One of a
/// repository has the name of that before it, as in `ada:team.reviewer`.
impl Files for HashMap<String, String> {
    fn read(&self, path: &[&str]) -> Result<Option<String>, ReadError> {
        Ok(self.get(&path.join(".")).cloned())
    }

    fn repository(&self, wanted: &Repository) -> Result<Box<dyn Files>, Unfetched> {
        let inside = self.iter().filter_map(|(path, text)| {
            let path = path.strip_prefix(&wanted.name)?.strip_prefix(':')?;

            Some((path.to_owned(), text.clone()))
        });

        let files: Self = inside.collect();

        if files.is_empty() {
            return Err(Unfetched::default());
        }

        Ok(Box::new(files))
    }
}

/// A mistake in one of the files of a project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub file: usize,
    pub diagnostic: Diagnostic,
}

/// A program or setup with every file it uses.
#[derive(Debug)]
pub struct Project {
    pub(crate) modules: Vec<Module>,
    /// Each file after the ones it uses.
    pub(crate) order: Vec<usize>,
    pub(crate) problems: Vec<Problem>,
    /// What a setup in it can be for.
    pub(crate) targets: Vec<Description>,
    repositories: Vec<Repository>,
}

#[derive(Debug)]
pub(crate) struct Module {
    pub source: Source,
    /// The repository that it comes from, by its place among those of the project.
    origin: Origin,
    pub file: File,
    /// The place of each import among the items, and what it means.
    pub imports: Vec<(usize, Import)>,
}

/// A repository by its number, or nothing for the project itself.
type Origin = Option<usize>;

#[derive(Debug, Clone)]
pub(crate) enum Import {
    File(usize),
    /// Something in a file, by its name.
    Item(usize, Name),
}

impl Project {
    /// Reads the file with a name such as `setup`, and every one it uses.
    ///
    /// # Errors
    ///
    /// Fails when the first file cannot be read, or when the project is too large. A mistake in the
    /// source and an import that cannot be read are no failures here: [`check`](crate::check)
    /// reports them with all the others.
    pub fn load(files: &impl Files, entry: &str) -> Result<Self, ProjectError> {
        let mut loader = Loader {
            files,
            repositories: Vec::new(),
            known: HashMap::new(),
            modules: Vec::new(),
            bytes: 0,
        };

        let mut problems = Vec::new();

        let name = format!("{entry}.keela");

        match loader.find(None, &[entry])? {
            Ok(Some(_)) => {}
            Ok(None) => return Err(ProjectError::Missing(name)),
            Err(cause) => return Err(ProjectError::Unreadable { name, cause }),
        }

        let mut at = 0;

        // Reading an import adds the file it names to the end. Nobody would see more errors than
        // these, and each one takes memory.
        while at < loader.modules.len() && problems.len() < MAX_ERRORS {
            loader.imports(at, &mut problems)?;
            at += 1;
        }

        let mut project = Self {
            modules: loader.modules,
            order: Vec::new(),
            problems,
            targets: Vec::new(),
            repositories: loader
                .repositories
                .into_iter()
                .map(|(repository, _)| repository)
                .collect(),
        };

        project.sort();
        project.problems.sort_by_key(|problem| (problem.file, problem.diagnostic.span.start));
        project.problems.truncate(MAX_ERRORS);

        Ok(project)
    }

    /// Reads a file on this machine. Its folder is the folder of the project, and nothing outside
    /// of it is read.
    ///
    /// # Errors
    ///
    /// Fails like [`load`](Self::load).
    pub fn open(entry: &Path) -> Result<Self, ProjectError> {
        Self::open_with(entry, |folder| folder)
    }

    /// Reads a file on this machine as [`open`](Self::open) does, from files that know more than its
    /// folder.
    ///
    /// # Errors
    ///
    /// Fails like [`load`](Self::load).
    pub fn open_with<F: Files>(
        entry: &Path,
        files: impl FnOnce(Folder) -> F,
    ) -> Result<Self, ProjectError> {
        let stem = main_name(entry)?;
        let shown = entry.display().to_string();

        let parent = entry.parent().filter(|parent| !parent.as_os_str().is_empty());

        let folder = Folder::new(parent.unwrap_or(Path::new(".")))
            .map_err(|_| ProjectError::Missing(shown))?;

        Self::load(&files(folder), stem)
    }

    /// Says which targets there are, for the names in `targets` and the fields that only they have.
    #[must_use]
    pub fn for_targets(mut self, targets: Vec<Description>) -> Self {
        self.targets = targets;
        self
    }

    pub fn targets(&self) -> &[Description] {
        &self.targets
    }

    /// The words that can stand by themselves where one of them is expected.
    pub fn words(&self, of: Words) -> Vec<&str> {
        if of == Words::Target {
            return self.targets.iter().map(|target| target.name.as_str()).collect();
        }

        WORDS.iter().filter(|(kind, ..)| *kind == of).map(|(_, name, _)| *name).collect()
    }

    /// The source of a file, by the number in a [`Problem`]. The first one is where it all starts.
    pub fn source(&self, file: usize) -> Option<&Source> {
        self.modules.get(file).map(|module| &module.source)
    }

    /// The repositories that the project has a file from.
    pub fn repositories(&self) -> impl Iterator<Item = &Repository> {
        let is_used =
            |number: usize| self.modules.iter().any(|module| module.origin == Some(number));

        self.repositories
            .iter()
            .enumerate()
            .filter(move |(number, _)| is_used(*number))
            .map(|(_, repository)| repository)
    }

    /// Whether a file comes from a repository, so that it is in no folder of the project.
    pub fn is_imported(&self, file: usize) -> bool {
        self.modules.get(file).is_some_and(|module| module.origin.is_some())
    }

    /// How many files the project has.
    pub fn files(&self) -> usize {
        self.modules.len()
    }

    /// Whether every file could be read. Types are only checked then.
    pub fn is_read(&self) -> bool {
        self.problems.is_empty()
    }

    /// A problem in one line, as `team/reviewer.keela:3:8: ...`.
    pub fn describe(&self, problem: &Problem) -> String {
        match self.source(problem.file) {
            Some(source) => problem.diagnostic.describe(source),
            None => problem.diagnostic.message.clone(),
        }
    }

    fn sort(&mut self) {
        let edges: Vec<Vec<usize>> = self
            .modules
            .iter()
            .map(|module| {
                let used = module.imports.iter().map(|(_, import)| match import {
                    Import::File(file) | Import::Item(file, _) => *file,
                });

                used.collect()
            })
            .collect();

        for group in graph::groups(&edges) {
            if graph::is_cycle(&group, &edges) {
                let way = graph::way_around(group[0], &group, &edges);

                self.report_cycle(&way);
            }

            self.order.extend(group);
        }
    }

    fn report_cycle(&mut self, way: &[usize]) {
        let first = &self.modules[way[0]];
        let next = way.get(1).unwrap_or(&way[0]);

        let import = first.imports.iter().find(|(_, import)| match import {
            Import::File(file) | Import::Item(file, _) => file == next,
        });

        let span = import.map(|(item, _)| first.file.items[*item].span).unwrap_or_default();
        let names = way.iter().map(|file| self.modules[*file].source.name());

        let diagnostic = if way.len() == 1 {
            Diagnostic::new(Code::FileCircle, span, "a file cannot use itself")
                .with_help("Remove this line")
        } else {
            Diagnostic::new(
                Code::FileCircle,
                span,
                format!("these files use each other in a circle: {}", all(names)),
            )
            .with_help("Move what they share into a file of its own")
        };

        self.problems.push(Problem { file: way[0], diagnostic });
    }
}

/// Joins names for a message, and leaves out most of a very long list.
pub(crate) fn all<'a>(names: impl ExactSizeIterator<Item = &'a str>) -> String {
    const SHOWN: usize = 6;

    let count = names.len();
    let mut shown: Vec<_> = names.take(SHOWN).map(|name| format!("`{name}`")).collect();

    if count > SHOWN {
        shown.push(format!("{} more", count - SHOWN));
    }

    let last = shown.pop().unwrap_or_default();

    if shown.is_empty() { last } else { format!("{} and {last}", shown.join(", ")) }
}

/// The name of a main file without its ending.
///
/// # Errors
///
/// Fails when no Keela file is called like that.
pub fn main_name(file: &Path) -> Result<&str, ProjectError> {
    let stem = file.file_stem().and_then(|stem| stem.to_str()).filter(|stem| is_file_name(stem));

    stem.filter(|_| file.extension().is_some_and(|end| end == "keela"))
        .ok_or_else(|| ProjectError::Name(file.display().to_string()))
}

/// Whether a file can have this name, without its ending.
pub fn is_file_name(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_lowercase())
        && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The file that a path leads to, if there is one.
type Found = Result<Option<usize>, ReadError>;

struct Loader<'f, F> {
    files: &'f F,
    /// Those of the main file. One without files has been reported already.
    repositories: Vec<(Repository, Option<Box<dyn Files>>)>,
    /// What came of every path that was looked for.
    known: HashMap<String, Found>,
    modules: Vec<Module>,
    bytes: usize,
}

impl<F: Files> Loader<'_, F> {
    /// The path of a file as people see it, such as `team/reviewer.keela` or `ada:team/reviewer.keela`.
    /// No file of the project itself has a colon in its name.
    fn shown(&self, origin: Origin, path: &[&str]) -> String {
        let before = origin.map(|origin| format!("{}:", self.repositories[origin].0.name));

        format!("{}{}.keela", before.unwrap_or_default(), path.join("/"))
    }

    fn find(&mut self, origin: Origin, path: &[&str]) -> Result<Found, ProjectError> {
        let name = self.shown(origin, path);

        if let Some(known) = self.known.get(&name) {
            return Ok(*known);
        }

        let read = match origin {
            None => self.files.read(path),

            Some(origin) => {
                self.repositories[origin].1.as_ref().map_or(Ok(None), |files| files.read(path))
            }
        };

        let found = match read {
            Ok(Some(text)) => self.add(origin, name.clone(), text)?,
            Ok(None) => Ok(None),
            Err(cause) => Err(cause),
        };

        self.known.insert(name, found);

        Ok(found)
    }

    fn add(&mut self, origin: Origin, name: String, text: String) -> Result<Found, ProjectError> {
        self.bytes += text.len();

        if self.bytes > MAX_PROJECT_BYTES {
            return Err(ProjectError::TooLarge);
        }

        if self.modules.len() >= MAX_FILES {
            return Err(ProjectError::TooManyFiles);
        }

        let source = match Source::new(name, text) {
            Ok(source) => source,
            Err(SourceError::TooLarge { .. }) => return Ok(Err(ReadError::TooLarge)),
        };

        self.modules.push(Module { source, origin, file: File::default(), imports: Vec::new() });

        Ok(Ok(Some(self.modules.len() - 1)))
    }

    /// Parses a file and finds the ones it names.
    fn imports(&mut self, at: usize, problems: &mut Vec<Problem>) -> Result<(), ProjectError> {
        let parsed = parse(&self.modules[at].source);
        let mut wrong = parsed.errors;

        wrong.extend(self.repositories_of(at, &parsed.file));
        problems.extend(wrong.into_iter().map(|diagnostic| Problem { file: at, diagnostic }));

        for (item, path) in parsed.file.items.iter().enumerate().filter_map(|(index, item)| {
            if let ItemKind::Use(path) = &item.kind { Some((index, path)) } else { None }
        }) {
            if problems.len() >= MAX_ERRORS {
                break;
            }

            let known = self.named(self.modules[at].origin, &path[0]);

            // The import itself is the mistake then, and one is enough.
            if known.is_none() && imports_it(&parsed.file, &path[0]) {
                continue;
            }

            match self.import(self.modules[at].origin, path)? {
                Ok(Some(import)) => self.modules[at].imports.push((item, import)),

                Ok(None) => {}
                Err(diagnostic) => problems.push(Problem { file: at, diagnostic }),
            }
        }

        self.modules[at].file = parsed.file;

        Ok(())
    }

    /// The repository that a path begins with. A file in one knows only the files beside it.
    fn named(&self, from: Origin, first: &Name) -> Origin {
        let mut names = self.repositories.iter().map(|(repository, _)| &repository.name);

        names.position(|name| *name == first.text).filter(|_| from.is_none())
    }

    /// Opens the repositories that the main file brings in, and says what is wrong with them. Another
    /// file cannot bring in any, so nothing comes from an address that its owner did not write.
    fn repositories_of(&mut self, at: usize, file: &File) -> Vec<Diagnostic> {
        if at > 0 {
            let help = match self.modules[at].origin {
                None => "Move it there",
                Some(_) => "Use another file of this repository, or a copy of what you need",
            };

            let misplaced = imports(file).map(|(block, _)| {
                Diagnostic::new(
                    Code::Repository,
                    block.kind.span,
                    "only the main file of a project can import a repository",
                )
                .with_help(help)
            });

            return misplaced.collect();
        }

        let (found, mut wrong) = repositories(file);

        for repository in found {
            let files = match self.files.repository(&repository) {
                Ok(files) => Some(files),

                Err(Unfetched { why, help }) => {
                    let message = format!("`{}` {why}", repository.name);
                    let diagnostic = Diagnostic::new(Code::Unfetched, repository.span, message);

                    wrong.push(diagnostic.with_help(help));

                    None
                }
            };

            self.repositories.push((repository, files));
        }

        wrong
    }

    /// Finds what a path leads to. There is nothing when its repository has no files here, which has been
    /// said already.
    fn import(
        &mut self,
        from: Origin,
        path: &[Name],
    ) -> Result<Result<Option<Import>, Diagnostic>, ProjectError> {
        let first = &path[0];
        let span = first.span.to(path[path.len() - 1].span);

        let Some(repository) = self.named(from, first) else {
            return Ok(self.lead(from, path, span)?.map(Some));
        };

        let own = [path, &path[..path.len() - 1]];

        for names in own.into_iter().filter(|names| !names.is_empty()) {
            let names: Vec<_> = names.iter().map(|name| name.text.as_str()).collect();

            if let Ok(Some(file)) = self.find(None, &names)? {
                let message = format!(
                    "this can be the repository `{}` or the file `{}`",
                    first.text,
                    self.modules[file].source.name()
                );

                return Ok(Err(Diagnostic::new(Code::Import, span, message)
                    .with_help("Give the import another name")));
            }
        }

        if self.repositories[repository].1.is_none() {
            return Ok(Ok(None));
        }

        let inside = &path[1..];

        if inside.is_empty() || inside.len() == 1 && is_type(&inside[0]) {
            let example = inside.first().map_or(String::new(), |name| format!(".{}", name.text));

            return Ok(Err(Diagnostic::new(
                Code::Import,
                span,
                format!("`{}` is a whole repository", first.text),
            )
            .with_help(format!("Name a file in it, as in `use {}.main{example}`", first.text))));
        }

        Ok(self.lead(Some(repository), inside, span)?.map(Some))
    }

    /// Finds the file, or the thing in a file, that a path leads to inside of a project or a repository.
    fn lead(
        &mut self,
        origin: Origin,
        path: &[Name],
        span: Span,
    ) -> Result<Result<Import, Diagnostic>, ProjectError> {
        let names: Vec<_> = path.iter().map(|name| name.text.as_str()).collect();
        let (last, folders) = path.split_last().expect("the parser reads at least one name");
        let is_type = is_type(last);

        let file = if is_type { Ok(None) } else { self.find(origin, &names)? };

        let around =
            if folders.is_empty() { Ok(None) } else { self.find(origin, &names[..folders.len()])? };

        let unreadable = |names: &[&str], cause: ReadError| {
            let message = format!("`{}` cannot be read: {cause}", self.shown(origin, names));

            Ok(Err(Diagnostic::new(Code::Import, span, message).with_help(cause.help())))
        };

        let (file, around) = match (file, around) {
            (Err(cause), _) => return unreadable(&names, cause),
            (_, Err(cause)) => return unreadable(&names[..folders.len()], cause),
            (Ok(file), Ok(around)) => (file, around),
        };

        Ok(match (file, around) {
            // The file wins only when it is alone: whoever reads the line cannot see which it is.
            (Some(_), Some(around)) => Err(Diagnostic::new(
                Code::Import,
                span,
                format!(
                    "this can be the file `{}` or something in `{}`",
                    self.shown(origin, &names),
                    self.modules[around].source.name()
                ),
            )
            .with_help("Rename one of the two")),

            (Some(file), None) => Ok(Import::File(file)),
            (None, Some(around)) => Ok(Import::Item(around, last.clone())),
            (None, None) => Err(self.missing(origin, &names, is_type, span)),
        })
    }

    fn missing(&self, origin: Origin, names: &[&str], is_type: bool, span: Span) -> Diagnostic {
        let whole = format!("`{}`", self.shown(origin, names));
        let around = format!("`{}`", self.shown(origin, &names[..names.len() - 1]));

        let message = match (is_type, names.len()) {
            (true, _) => format!("there is no file {around}"),
            (false, 1) => format!("there is no file {whole}"),
            (false, _) => format!("there is no file {whole} or {around}"),
        };

        let help = match origin {
            None => {
                let entry = self.modules[0].source.name();

                format!("Paths start at the folder of `{entry}`, the file that began")
            }

            Some(origin) => {
                let Repository { name, folder, .. } = &self.repositories[origin].0;

                match folder {
                    None => format!("Paths in `{name}` start at the top of its repository"),

                    Some(folder) => {
                        format!(
                            "Paths in `{name}` start at the folder `{folder}` of its repository"
                        )
                    }
                }
            }
        };

        Diagnostic::new(Code::Import, span, message).with_help(help)
    }
}

/// Whether a file has an `import` with this name, right or wrong.
fn imports_it(file: &File, first: &Name) -> bool {
    imports(file).any(
        |(block, _)| matches!(&block.label, Some(Label::Name(name)) if name.text == first.text),
    )
}

fn is_type(name: &Name) -> bool {
    name.text.starts_with(|c: char| c.is_ascii_uppercase())
}
