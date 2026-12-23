//! Reading and writing files, within what a program may.

use std::io::{self, ErrorKind, Read, Write};
use std::sync::atomic::{AtomicU64, Ordering};

use cap_fs_ext::{FollowSymlinks, OpenOptionsFollowExt};
use cap_std::fs::{File, Metadata, OpenOptions, Permissions};
use wasmtime::Linker;

use crate::memory::Charge;
use crate::operations::MODULE;
use crate::permissions::{Access, Place, Refusal};
use crate::state::{Host, Outcome, Ref, State, failed, hold, list, reserve, text, text_in, wrap};
use crate::value::Value;

/// How much is read before the size of a file is known to be wrong.
const FIRST_BYTES: usize = 8 * 1024;

/// What became of an attempt: a value, or why there is none.
pub(crate) type Attempt<T> = Outcome<Result<T, String>>;

pub(crate) fn add_to(linker: &mut Linker<State>) -> Outcome<()> {
    linker.func_wrap(MODULE, "files_read", |mut host: Host<'_>, path: Ref, place: Ref| {
        let path = text_in(&host, path)?;
        let read = read(&mut host, &path.of)?;

        let read = match read {
            Ok(found) => Ok(Value::Text(text(&mut host, found)?)),
            Err(problem) => Err(problem),
        };

        finish(&mut host, read, place)
    })?;

    linker.func_wrap(
        MODULE,
        "files_write",
        |mut host: Host<'_>, path: Ref, content: Ref, place: Ref| {
            let (path, content) = (text_in(&host, path)?, text_in(&host, content)?);
            let found = host.data().shared.reach.find(Access::Write, &path.of);

            // With a slash at its end, a path means a folder.
            let found = match found {
                Ok(_) if path.of.ends_with('/') => {
                    Err(Refusal::Failed(ErrorKind::IsADirectory.into()))
                }

                found => found,
            };

            let written = found.and_then(|found| write(&found, content.of.as_bytes()));
            let written = written.map_err(|refusal| message_for(&refusal, Access::Write, &path.of));

            finish(&mut host, written.map(|()| Value::Nothing), place)
        },
    )?;

    linker.func_wrap(MODULE, "files_list", |mut host: Host<'_>, path: Ref, place: Ref| {
        let path = text_in(&host, path)?;
        let found = host.data().shared.reach.find(Access::Read, &path.of);

        let names = match found {
            Ok(found) => names(&mut host, &found)?,
            Err(refusal) => Err(refusal),
        };

        let listed = match names {
            Err(refusal) => Err(message_for(&refusal, Access::Read, &path.of)),

            Ok(names) => {
                let mut items = Vec::with_capacity(names.len());

                for name in names {
                    items.push(Value::Text(text(&mut host, name)?));
                }

                Ok(list(&mut host, items)?)
            }
        };

        finish(&mut host, listed, place)
    })?;

    linker.func_wrap(MODULE, "files_remove", |mut host: Host<'_>, path: Ref, place: Ref| {
        let path = text_in(&host, path)?;
        let found = host.data().shared.reach.find_itself(Access::Write, &path.of);
        let removed = found.and_then(|found| remove(&found));
        let removed = removed.map_err(|refusal| message_for(&refusal, Access::Write, &path.of));

        finish(&mut host, removed.map(|()| Value::Nothing), place)
    })?;

    Ok(())
}

/// Gives a program its result.
pub(crate) fn finish(
    host: &mut Host<'_>,
    attempt: Result<Value, String>,
    place: Ref,
) -> Outcome<Ref> {
    let result = match attempt {
        Ok(value) => Value::Ok(wrap(host, value)?),

        Err(problem) => {
            let message = text(host, problem)?;
            let place = text_in(host, place)?;

            failed(host, message, place)?
        }
    };

    hold(host, result)
}

fn read(host: &mut Host<'_>, path: &str) -> Attempt<String> {
    let failed = |refusal: Refusal| message_for(&refusal, Access::Read, path);

    let opened = host.data().shared.reach.find(Access::Read, path).and_then(|place| {
        let found = ordinary(place.above.symlink_metadata(&place.path)?)?;
        let file = open(&place, OpenOptions::new().read(true))?;

        Ok((file, found.len()))
    });

    let (mut file, length) = match opened {
        Ok(opened) => opened,
        Err(refusal) => return Ok(Err(failed(refusal))),
    };

    // One more byte than the file has shows its end without asking for more room.
    let mut room = usize::try_from(length).unwrap_or(usize::MAX).saturating_add(1).max(FIRST_BYTES);
    let mut charges: Vec<Charge> = Vec::new();
    let mut bytes = Vec::new();

    loop {
        charges.push(reserve(host, room)?);
        bytes.reserve_exact(room);

        match (&mut file).take(room as u64).read_to_end(&mut bytes) {
            Ok(count) if count < room => break,

            // It is longer than it said, as one that is being written.
            Ok(_) => room = bytes.len(),

            Err(error) => return Ok(Err(failed(error.into()))),
        }
    }

    Ok(String::from_utf8(bytes).map_err(|_| format!("cannot read `{path}`: it is not text")))
}

/// Writes a file as a whole, or leaves the one before it as it was.
fn write(place: &Place, content: &[u8]) -> Result<(), Refusal> {
    let mut permissions = None;

    match place.above.symlink_metadata(&place.path) {
        Ok(found) => {
            permissions = Some(ordinary(found)?.permissions());

            // Putting another file in its place would also work for one that must not be changed.
            open(place, OpenOptions::new().write(true))?;
        }

        Err(error) if error.kind() == ErrorKind::NotFound => {
            if let Some(folder) = place.path.parent().filter(|path| !path.as_os_str().is_empty()) {
                place.above.create_dir_all(folder)?;
            }
        }

        Err(error) => return Err(error.into()),
    }

    // Some files can be changed and not replaced, such as one in a folder of somebody else.
    if !replace(place, content, permissions)? {
        let mut options = OpenOptions::new();

        open(place, options.write(true).create(true).truncate(true))?.write_all(content)?;
    }

    Ok(())
}

/// Puts a new file in a place at once, and reports whether the system allows that there.
fn replace(place: &Place, content: &[u8], permissions: Option<Permissions>) -> io::Result<bool> {
    static MADE: AtomicU64 = AtomicU64::new(0);

    let number = MADE.fetch_add(1, Ordering::Relaxed);
    let new = place.path.with_file_name(format!(".keela-{}-{number}", std::process::id()));

    let mut file =
        match place.above.open_with(&new, OpenOptions::new().write(true).create_new(true)) {
            Ok(file) => file,
            Err(error) if error.kind() == ErrorKind::PermissionDenied => return Ok(false),
            Err(error) => return Err(error),
        };

    let written = file
        .write_all(content)
        .and_then(|()| permissions.map_or(Ok(()), |permissions| file.set_permissions(permissions)));

    // Windows moves no file that is open.
    drop(file);

    let moved = written.map(|()| place.above.rename(&new, &place.above, &place.path));

    if !matches!(moved, Ok(Ok(()))) {
        let _ = place.above.remove_file(&new);
    }

    Ok(moved?.is_ok())
}

fn open(place: &Place, options: &mut OpenOptions) -> io::Result<File> {
    // Links were followed before the place was checked, so one that is here now is new.
    place.above.open_with(&place.path, options.follow(FollowSymlinks::No))
}

/// Refuses what is no file with a content of its own. A device could have no end, and a pipe could
/// wait for one forever.
fn ordinary(found: Metadata) -> io::Result<Metadata> {
    if found.is_dir() {
        return Err(ErrorKind::IsADirectory.into());
    }

    if !found.is_file() {
        return Err(io::Error::other("it is no ordinary file"));
    }

    Ok(found)
}

/// The names in a folder in the order of the alphabet, where that of a folder ends with `/`.
fn names(host: &mut Host<'_>, place: &Place) -> Outcome<Result<Vec<String>, Refusal>> {
    let open = || {
        if place.above.metadata(&place.path)?.is_dir() {
            place.above.read_dir(&place.path)
        } else {
            Err(io::Error::other("it is a file. Read it with `files.read`"))
        }
    };

    let entries = match open() {
        Ok(entries) => entries,
        Err(error) => return Ok(Err(error.into())),
    };

    let mut charges: Vec<Charge> = Vec::new();
    let mut names = Vec::new();

    for entry in entries {
        let name = entry.and_then(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();

            Ok(if entry.file_type()?.is_dir() { name + "/" } else { name })
        });

        match name {
            Ok(name) => {
                charges.push(reserve(host, name.len() + size_of::<(String, Charge)>())?);
                names.push(name);
            }

            Err(error) => return Ok(Err(error.into())),
        }
    }

    names.sort_unstable();

    Ok(Ok(names))
}

/// Removes a file, a link, or a folder with nothing in it.
fn remove(place: &Place) -> Result<(), Refusal> {
    let found = place.above.symlink_metadata(&place.path)?;

    if found.is_dir() && place.is_named {
        let why = "the permission is for what is in this folder, and not for the folder itself";

        return Err(io::Error::other(why).into());
    }

    if found.is_dir() {
        place.above.remove_dir(&place.path)?;
    } else {
        place.above.remove_file(&place.path)?;
    }

    Ok(())
}

fn message_for(refusal: &Refusal, access: Access, path: &str) -> String {
    let (verb, permission) = match access {
        Access::Read => ("read", "read"),
        Access::Write => ("change", "write"),
    };

    match refusal {
        Refusal::Forbidden(None) => format!(
            "this program may not {verb} `{path}`. Add it to `{permission} = [...]` in the `allow` of its main file"
        ),

        Refusal::Forbidden(Some(real)) => format!(
            "this program may not {verb} `{}`, where `{path}` leads. Add that to `{permission} = [...]` in the `allow` of its main file",
            real.display()
        ),

        Refusal::Failed(error)
            if access == Access::Read && error.kind() == ErrorKind::IsADirectory =>
        {
            format!("cannot read `{path}`: it is a folder. `files.list` gives its names")
        }

        Refusal::Failed(error) => format!("cannot {verb} `{path}`: {}", cause(error)),
    }
}

/// What went wrong, in the same words on every system where that is possible.
pub(crate) fn cause(error: &io::Error) -> String {
    let known = match error.kind() {
        ErrorKind::NotFound => "it is not there",
        ErrorKind::PermissionDenied => "the system does not let this user",
        ErrorKind::IsADirectory => "it is a folder",
        ErrorKind::NotADirectory => "a part of its path is no folder",
        ErrorKind::DirectoryNotEmpty => "the folder is not empty",
        ErrorKind::StorageFull => "the disk is full",
        ErrorKind::ReadOnlyFilesystem => "the disk can only be read",
        ErrorKind::InvalidInput => "this is no path of a file",
        _ => return error.to_string(),
    };

    known.to_owned()
}
