//! Applies what a plugin writes in a folder of its own, and takes it away again.

use std::collections::BTreeSet;
use std::fmt::Display;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use keela_target::{Description, Existing, Output, Scope, is_inside};

use crate::apply::apply;
use crate::existing::{Gathered, gather};
use crate::ownership::Ownership;
use crate::plan::{Plan, Request, Wanted, plan};

/// An empty folder that nobody else uses. It goes away again.
pub struct Folder(PathBuf);

impl Folder {
    pub fn new() -> io::Result<Self> {
        static COUNT: AtomicU64 = AtomicU64::new(0);

        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("keela-conformance-{}-{count}", std::process::id());
        let folder = std::env::temp_dir().join(name);

        // It fails when something is there, which could belong to somebody else.
        fs::create_dir(&folder)?;

        Ok(Self(folder))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The names of what is in a folder.
pub fn names_in(folder: &Path) -> Result<Vec<String>, String> {
    let entries = fs::read_dir(folder).map_err(text)?;

    let mut names: Vec<_> = entries
        .filter_map(|entry| Some(entry.ok()?.file_name().to_string_lossy().into_owned()))
        .collect();

    names.sort();

    Ok(names)
}

/// A project or a home that somebody has, and what Keela knows about it.
pub struct Trial<'d> {
    description: &'d Description,
    scope: Scope,
    root: PathBuf,
    ownership: Ownership,
    _folder: Folder,
}

impl<'d> Trial<'d> {
    /// Begins with some files that are there already.
    pub fn new(
        description: &'d Description,
        scope: Scope,
        files: &[Existing],
    ) -> Result<Self, String> {
        let folder = Folder::new().map_err(text)?;
        let root = folder.path().join("root");

        fs::create_dir(&root).map_err(text)?;

        for file in files.iter().filter(|file| is_inside(&file.path)) {
            let path = root.join(&file.path);

            fs::create_dir_all(path.parent().unwrap_or(&root)).map_err(text)?;
            fs::write(path, &file.text).map_err(text)?;
        }

        let ownership = Ownership::open_in(&folder.path().join("state"), &root).map_err(text)?;

        Ok(Self { description, scope, root, ownership, _folder: folder })
    }

    /// Those parts that nothing which is there already keeps from being added.
    pub fn fitting(&self, outputs: &[Output]) -> Result<Vec<Output>, String> {
        let mut fitting = Vec::new();

        for output in outputs {
            if self.plan(std::slice::from_ref(output))?.conflicts.is_empty() {
                fitting.push(output.clone());
            }
        }

        Ok(fitting)
    }

    /// Adds everything, looks whether that is all, and gives what is there then.
    pub fn apply(&mut self, outputs: &[Output]) -> Result<Gathered, String> {
        self.change(outputs)?;

        let again = self.plan(outputs)?;

        if let Some(change) = again.changes.first() {
            return Err(format!(
                "once it is applied, a plan still wants to change {}",
                change.part.name()
            ));
        }

        self.files()
    }

    /// Takes everything away again.
    pub fn remove(&mut self) -> Result<Gathered, String> {
        self.change(&[])?;
        self.files()
    }

    /// Fails when anything is still there, also what the target does not read.
    pub fn is_empty(&self) -> Result<(), String> {
        match names_in(&self.root)?.first() {
            Some(name) => Err(format!("once it is removed, `{name}` is still there")),
            None => Ok(()),
        }
    }

    fn files(&self) -> Result<Gathered, String> {
        gather(&self.root, self.description, self.scope).map_err(text)
    }

    fn change(&mut self, outputs: &[Output]) -> Result<(), String> {
        let plan = self.plan(outputs)?;

        if let Some(conflict) = plan.conflicts.first() {
            return Err(format!("{} cannot be applied: {}", conflict.path, conflict.why));
        }

        apply(&self.root, &plan, &mut self.ownership).map_err(text)
    }

    fn plan(&self, outputs: &[Output]) -> Result<Plan, String> {
        let wanted = [Wanted {
            target: self.description.name.clone(),
            outputs: outputs.to_vec(),
            abilities: Vec::new(),
            hiding: Vec::new(),
            commands: Vec::new(),
        }];

        let request = Request {
            root: &self.root,
            source: "/conformance.keela",
            section: "conformance",
            wanted: if outputs.is_empty() { &[] } else { &wanted },
            only: None,
            overwrite: &BTreeSet::new(),
        };

        plan(&request, &self.ownership, |name| Some(format!("value of {name}"))).map_err(text)
    }
}

fn text(error: impl Display) -> String {
    error.to_string()
}
