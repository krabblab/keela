use std::collections::HashSet;
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use keela_syntax::{Code, FormatError, MAX_ERRORS, MAX_SOURCE_BYTES, Source, format};
use keela_types::{ProjectError, ReadError, read_file};

use crate::report::{Mistake, Report, count};

/// Formats files, and the ones in folders. A file with a mistake is left as it is, and does not keep
/// the others from being formatted.
pub fn run(paths: &[PathBuf], only_check: bool) -> Report {
    let mut report = Report::new("fmt");
    let mut files = Vec::new();

    for path in paths {
        collect(path, &mut files, &mut report);
    }

    files.sort();

    // The same file can be named twice, and be found in a folder that is named too.
    let mut seen = HashSet::new();

    files.retain(|file| seen.insert(file.canonicalize().unwrap_or_else(|_| file.clone())));

    for file in &files {
        if let Some(text) = laid_out(file, &mut report) {
            if !only_check && let Err(error) = replace(file, &text) {
                report.fail(
                    file,
                    Code::FileUnwritable,
                    format!("{} cannot be written: {error}", file.display()),
                );

                continue;
            }

            report.changed.push(file.clone());
        }
    }

    let changed = report.changed.len();

    report.summary = match (only_check, changed) {
        (_, 0) if !report.is_good() => String::new(),
        (_, 0) if files.is_empty() => "No Keela files found.".to_owned(),
        (_, 0) => format!("{} formatted already.", are(files.len())),
        (false, changed) => format!("Formatted {}.", count(changed, "file")),

        (true, changed) => {
            format!("{} not formatted. Run the same command without `--check`.", are(changed))
        }
    };

    report.unformatted = only_check && changed > 0;
    report
}

fn are(files: usize) -> String {
    format!("{} {}", count(files, "file"), if files == 1 { "is" } else { "are" })
}

/// Finds the Keela files of a folder. Hidden folders belong to tools, and a link could lead anywhere,
/// so only what was named itself is looked into.
fn collect(path: &Path, files: &mut Vec<PathBuf>, report: &mut Report) {
    let unreadable = |report: &mut Report, path: &Path, error: io::Error| {
        let name = path.display().to_string();

        let error = if error.kind() == io::ErrorKind::NotFound {
            ProjectError::Missing(name)
        } else {
            ProjectError::Unreadable { name, cause: ReadError::from(error) }
        };

        report.fail(path, error.code(), error.to_string());
    };

    match path.metadata() {
        Ok(found) if !found.is_dir() => return files.push(plain(path)),

        Ok(_) => {}
        Err(error) => return unreadable(report, path, error),
    }

    let mut folders = vec![path.to_owned()];

    while let Some(folder) = folders.pop() {
        let entries = match fs::read_dir(&folder) {
            Ok(entries) => entries,

            Err(error) => {
                unreadable(report, &folder, error);

                continue;
            }
        };

        for entry in entries {
            let found = entry.and_then(|entry| entry.file_type().map(|kind| (entry, kind)));

            let (entry, kind) = match found {
                Ok(found) => found,

                Err(error) => {
                    unreadable(report, &folder, error);

                    continue;
                }
            };

            let hidden = entry.file_name().to_string_lossy().starts_with('.');
            let path = plain(&entry.path());

            if kind.is_dir() && !hidden {
                folders.push(path);
            } else if kind.is_file() && path.extension().is_some_and(|end| end == "keela") {
                files.push(path);
            }
        }
    }
}

/// Returns a path without `./` before it, which says nothing.
fn plain(path: &Path) -> PathBuf {
    path.strip_prefix(".").unwrap_or(path).to_owned()
}

/// Returns how a file should look, if it looks different.
fn laid_out(file: &Path, report: &mut Report) -> Option<String> {
    let name = file.display().to_string();

    let text = match read_file(file) {
        Ok(text) => text,

        Err(cause) => {
            let error = ProjectError::Unreadable { name, cause };

            report.fail(file, error.code(), error.to_string());

            return None;
        }
    };

    let source = Source::new(name.as_str(), text).expect("a file that was read is small enough");

    match format(&source) {
        Ok(text) => (text != source.text()).then_some(text),

        Err(FormatError::Mistakes(errors)) => {
            report.is_cut |= errors.len() >= MAX_ERRORS;
            report.is_complete &= errors.len() < MAX_ERRORS;

            report
                .mistakes
                .extend(errors.into_iter().map(|error| Mistake::new(file, &source, error)));

            None
        }

        Err(FormatError::TooLarge) => {
            report.fail(
                file,
                Code::FileUnwritable,
                format!(
                    "{name} would be over {MAX_SOURCE_BYTES} bytes after formatting. Split it into \
                     smaller files"
                ),
            );

            None
        }

        Err(FormatError::Changed) => {
            report.fail(
                file,
                Code::Unformatted,
                format!("{name} would mean something else after formatting, so it was left alone"),
            );

            None
        }
    }
}

/// Puts a new text in the place of a file at once, so a full disk or a crash never leaves half of it.
pub fn replace(file: &Path, text: &str) -> io::Result<()> {
    // What a link points to is replaced, and not the link.
    let file = file.canonicalize()?;
    let old = file.metadata()?;

    // Its folder could allow a new file where this one may not be written.
    if old.permissions().readonly() {
        return Err(io::ErrorKind::PermissionDenied.into());
    }

    // A new file would leave the other names of this one with the old text.
    if has_other_names(&old) {
        return fs::write(&file, text);
    }

    // Its folder can refuse a new file, its owner can be one that nobody may give away, or its name
    // too long for more. None of that keeps its text from being written.
    let Ok((beside, new)) = prepare(&file, &old) else { return fs::write(&file, text) };

    // The old text stays where it is unless the new one is safe on the disk.
    if let Err(error) = fill(new, text) {
        let _ = fs::remove_file(&beside);

        return Err(error);
    }

    if fs::rename(&beside, &file).is_err() {
        let _ = fs::remove_file(&beside);

        return fs::write(&file, text);
    }

    Ok(())
}

/// Makes an empty file beside another one, with the same owner and permissions.
fn prepare(file: &Path, old: &Metadata) -> io::Result<(PathBuf, File)> {
    let mut name = file.file_name().unwrap_or_default().to_owned();

    name.push(format!(".{}.new", std::process::id()));

    let beside = file.with_file_name(name);
    let new = create(&beside)?;

    if let Err(error) = keep_owner(&new, old).and_then(|()| new.set_permissions(old.permissions()))
    {
        let _ = fs::remove_file(&beside);

        return Err(error);
    }

    Ok((beside, new))
}

/// Nobody else may read the new file before it has the permissions of the old one.
fn create(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();

    options.write(true).create_new(true);

    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);

    options.open(path)
}

#[cfg(unix)]
fn has_other_names(file: &Metadata) -> bool {
    std::os::unix::fs::MetadataExt::nlink(file) > 1
}

#[cfg(not(unix))]
fn has_other_names(_: &Metadata) -> bool {
    false
}

#[cfg(unix)]
fn keep_owner(new: &File, old: &Metadata) -> io::Result<()> {
    use std::os::unix::fs::{MetadataExt, fchown};

    let found = new.metadata()?;
    let changed = |found: u32, old: u32| (found != old).then_some(old);

    fchown(new, changed(found.uid(), old.uid()), changed(found.gid(), old.gid()))
}

#[cfg(not(unix))]
#[allow(clippy::unnecessary_wraps)]
fn keep_owner(_: &File, _: &Metadata) -> io::Result<()> {
    Ok(())
}

fn fill(mut file: File, text: &str) -> io::Result<()> {
    file.write_all(text.as_bytes())?;
    file.sync_all()
}
