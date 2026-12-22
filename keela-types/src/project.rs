//! The files of a project, and how they use each other.

use std::collections::HashMap;
use std::fs;
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};

use keela_syntax::tree::{File, ItemKind, Name};
use keela_syntax::{Diagnostic, MAX_ERRORS, MAX_SOURCE_BYTES, Source, SourceError, Span, parse};

use crate::graph;

/// How many files one project can have. A setup comes from anywhere, so all it can make Keela
/// read is bounded.
pub const MAX_FILES: usize = 1_000;

/// How large all files of a project can be together.
pub const MAX_PROJECT_BYTES: usize = 32 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum ProjectError {
    #[error("there is no file {0}")]
    Missing(String),

    #[error("the name of a Keela file is a name with `.keela` after it, unlike {0}")]
    Name(String),

    #[error("{name} cannot be read: {cause}")]
    Unreadable { name: String, cause: String },

    #[error(transparent)]
    Source(#[from] SourceError),

    #[error("the project has more than {MAX_FILES} files")]
    TooManyFiles,

    #[error("the project is larger than {MAX_PROJECT_BYTES} bytes")]
    TooLarge,
}

/// Where the text of a project comes from.
pub trait Files {
    /// Reads the file for a path such as `["team", "reviewer"]`, if there is one.
    ///
    /// # Errors
    ///
    /// Says why a file that is there cannot be read.
    fn read(&self, path: &[&str]) -> io::Result<Option<String>>;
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
    pub fn new(root: &Path) -> io::Result<Self> {
        Ok(Self { root: root.canonicalize()? })
    }
}

impl Files for Folder {
    fn read(&self, path: &[&str]) -> io::Result<Option<String>> {
        let wanted = path.iter().collect::<PathBuf>().with_extension("keela");

        let found = match self.root.join(&wanted).canonicalize() {
            Ok(found) => found,

            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
                ) =>
            {
                return Ok(None);
            }

            Err(error) => return Err(error),
        };

        let Ok(inside) = found.strip_prefix(&self.root) else {
            return Err(io::Error::other("a link leads out of the project"));
        };

        // Some systems find `Team/a.keela` for `team/a.keela`. Others would not, and a project has
        // to work on both.
        if inside != wanted && same_but_for_case(inside, &wanted) {
            return Ok(None);
        }

        let mut text = String::new();
        let limit = MAX_SOURCE_BYTES as u64 + 1;

        if !found.metadata()?.is_file() {
            return Err(io::Error::other("it is not a file"));
        }

        fs::File::open(found)?.take(limit).read_to_string(&mut text)?;

        Ok(Some(text))
    }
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

/// Files that are only in memory, by the path that an import would use, such as `team.reviewer`.
impl Files for HashMap<String, String> {
    fn read(&self, path: &[&str]) -> io::Result<Option<String>> {
        Ok(self.get(&path.join(".")).cloned())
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
}

#[derive(Debug)]
pub(crate) struct Module {
    pub source: Source,
    pub file: File,
    /// The place of each import among the items, and what it means.
    pub imports: Vec<(usize, Import)>,
}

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
    /// Fails when a file cannot be read, or when the project is too large. A mistake in the source
    /// is no failure here: [`check`](crate::check) reports it with all the others.
    pub fn load(files: &impl Files, entry: &str) -> Result<Self, ProjectError> {
        let mut loader = Loader { files, known: HashMap::new(), modules: Vec::new(), bytes: 0 };
        let mut problems = Vec::new();

        if loader.find(&[entry])?.is_none() {
            return Err(ProjectError::Missing(format!("{entry}.keela")));
        }

        let mut at = 0;

        // Reading an import adds the file it names to the end.
        while at < loader.modules.len() {
            loader.imports(at, &mut problems)?;
            at += 1;
        }

        let mut project = Self { modules: loader.modules, order: Vec::new(), problems };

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
        let shown = entry.display().to_string();
        let stem = entry.file_stem().and_then(|stem| stem.to_str()).filter(|stem| is_name(stem));

        let Some(stem) = stem.filter(|_| entry.extension().is_some_and(|end| end == "keela"))
        else {
            return Err(ProjectError::Name(shown));
        };

        let parent = entry.parent().filter(|parent| !parent.as_os_str().is_empty());

        let folder = Folder::new(parent.unwrap_or(Path::new(".")))
            .map_err(|_| ProjectError::Missing(shown))?;

        Self::load(&folder, stem)
    }

    /// The source of a file, by the number in a [`Problem`]. The first one is where it all starts.
    pub fn source(&self, file: usize) -> Option<&Source> {
        self.modules.get(file).map(|module| &module.source)
    }

    /// A problem in one line, as `team/reviewer.keela:3:8: ...`.
    pub fn describe(&self, problem: &Problem) -> String {
        problem.diagnostic.describe(&self.modules[problem.file].source)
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
                let way = graph::way_around(&group, &edges);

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
            Diagnostic::new(span, "a file cannot use itself").with_help("Remove this line")
        } else {
            Diagnostic::new(span, format!("these files use each other in a circle: {}", all(names)))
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

fn is_name(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_lowercase())
        && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

struct Loader<'f, F> {
    files: &'f F,
    /// Every path that was looked for, and its file if there is one.
    known: HashMap<String, Option<usize>>,
    modules: Vec<Module>,
    bytes: usize,
}

impl<F: Files> Loader<'_, F> {
    fn find(&mut self, path: &[&str]) -> Result<Option<usize>, ProjectError> {
        let key = path.join(".");

        if let Some(known) = self.known.get(&key) {
            return Ok(*known);
        }

        let name = format!("{}.keela", path.join("/"));

        let text = self.files.read(path).map_err(|error| ProjectError::Unreadable {
            name: name.clone(),
            cause: error.to_string(),
        })?;

        let Some(text) = text else {
            self.known.insert(key, None);

            return Ok(None);
        };

        self.bytes += text.len();

        if self.bytes > MAX_PROJECT_BYTES {
            return Err(ProjectError::TooLarge);
        }

        if self.modules.len() >= MAX_FILES {
            return Err(ProjectError::TooManyFiles);
        }

        let index = self.modules.len();
        let source = Source::new(name, text)?;

        self.modules.push(Module { source, file: File::default(), imports: Vec::new() });
        self.known.insert(key, Some(index));

        Ok(Some(index))
    }

    /// Parses a file and finds the ones it names.
    fn imports(&mut self, at: usize, problems: &mut Vec<Problem>) -> Result<(), ProjectError> {
        let parsed = parse(&self.modules[at].source);

        problems
            .extend(parsed.errors.into_iter().map(|diagnostic| Problem { file: at, diagnostic }));

        for (item, path) in parsed.file.items.iter().enumerate().filter_map(|(index, item)| {
            if let ItemKind::Use(path) = &item.kind { Some((index, path)) } else { None }
        }) {
            match self.import(path)? {
                Ok(import) => self.modules[at].imports.push((item, import)),
                Err(diagnostic) => problems.push(Problem { file: at, diagnostic }),
            }
        }

        self.modules[at].file = parsed.file;

        Ok(())
    }

    fn import(&mut self, path: &[Name]) -> Result<Result<Import, Diagnostic>, ProjectError> {
        let names: Vec<_> = path.iter().map(|name| name.text.as_str()).collect();
        let (last, folders) = path.split_last().expect("the parser reads at least one name");
        let is_type = last.text.starts_with(|c: char| c.is_ascii_uppercase());
        let span = path[0].span.to(last.span);

        let file = if is_type { None } else { self.find(&names)? };

        let around = if folders.is_empty() { None } else { self.find(&names[..folders.len()])? };

        Ok(match (file, around) {
            // The file wins only when it is alone: whoever reads the line cannot see which it is.
            (Some(_), Some(around)) => Err(Diagnostic::new(
                span,
                format!(
                    "this can be the file `{}.keela` or something in `{}`",
                    names.join("/"),
                    self.modules[around].source.name()
                ),
            )
            .with_help("Rename one of the two")),

            (Some(file), None) => Ok(Import::File(file)),
            (None, Some(around)) => Ok(Import::Item(around, last.clone())),
            (None, None) => Err(self.missing(&names, is_type, span)),
        })
    }

    fn missing(&self, names: &[&str], is_type: bool, span: Span) -> Diagnostic {
        let whole = format!("`{}.keela`", names.join("/"));
        let around = format!("`{}.keela`", names[..names.len() - 1].join("/"));

        let message = match (is_type, names.len()) {
            (true, _) => format!("there is no file {around}"),
            (false, 1) => format!("there is no file {whole}"),
            (false, _) => format!("there is no file {whole} or {around}"),
        };

        let entry = self.modules[0].source.name();

        Diagnostic::new(span, message)
            .with_help(format!("Paths start at the folder of `{entry}`, the file that began"))
    }
}
