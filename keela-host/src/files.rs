//! Reading and writing files, within what a program may.

use std::io::{self, ErrorKind, Read, Write};

use cap_fs_ext::{FollowSymlinks, OpenOptionsFollowExt};
use cap_std::fs::{File, Metadata, OpenOptions};
use wasmtime::Linker;

use crate::memory::Charge;
use crate::operations::MODULE;
use crate::permissions::{Access, Place, Refusal, shown_path};
use crate::state::{Host, Outcome, Ref, State, failed, hold, list, reserve, text, text_in, wrap};
use crate::value::Value;

/// How much is read before the size of a file is known to be wrong.
const FIRST_BYTES: usize = 8 * 1024;

/// What became of an attempt: a value, or why there is none.
type Attempt<T> = Outcome<Result<T, String>>;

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
            let written = found.and_then(|found| write(&found, content.of.as_bytes()));
            let written = written.map_err(|refusal| said(&refusal, Access::Write, &path.of));

            finish(&mut host, written.map(|()| Value::Nothing), place)
        },
    )?;

    linker.func_wrap(MODULE, "files_list", |mut host: Host<'_>, path: Ref, place: Ref| {
        let path = text_in(&host, path)?;
        let found = host.data().shared.reach.find(Access::Read, &path.of);
        let names = found.and_then(|found| names(&found));

        let listed = match names {
            Err(refusal) => Err(said(&refusal, Access::Read, &path.of)),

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
        let removed = removed.map_err(|refusal| said(&refusal, Access::Write, &path.of));

        finish(&mut host, removed.map(|()| Value::Nothing), place)
    })?;

    Ok(())
}

/// Gives a program its result.
fn finish(host: &mut Host<'_>, attempt: Result<Value, String>, place: Ref) -> Outcome<Ref> {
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
    let said = |refusal: Refusal| said(&refusal, Access::Read, path);

    let opened = host.data().shared.reach.find(Access::Read, path).and_then(|place| {
        let found = ordinary(place.above.symlink_metadata(&place.path)?)?;
        let file = open(&place, OpenOptions::new().read(true))?;

        Ok((file, found.len()))
    });

    let (mut file, length) = match opened {
        Ok(opened) => opened,
        Err(refusal) => return Ok(Err(said(refusal))),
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

            Err(error) => return Ok(Err(said(error.into()))),
        }
    }

    Ok(String::from_utf8(bytes).map_err(|_| format!("cannot read `{path}`: it is not text")))
}

fn write(place: &Place, content: &[u8]) -> Result<(), Refusal> {
    match place.above.symlink_metadata(&place.path) {
        Ok(found) => {
            ordinary(found)?;
        }

        Err(error) if error.kind() == ErrorKind::NotFound => {
            if let Some(folder) = place.path.parent().filter(|path| !path.as_os_str().is_empty()) {
                place.above.create_dir_all(folder)?;
            }
        }

        Err(error) => return Err(error.into()),
    }

    let mut options = OpenOptions::new();
    let mut file = open(place, options.write(true).create(true).truncate(true))?;

    Ok(file.write_all(content)?)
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
fn names(place: &Place) -> Result<Vec<String>, Refusal> {
    let mut names = Vec::new();

    for entry in place.above.read_dir(&place.path)? {
        let entry = entry?;
        let mut name = entry.file_name().to_string_lossy().into_owned();

        if entry.file_type()?.is_dir() {
            name.push('/');
        }

        names.push(name);
    }

    names.sort_unstable();

    Ok(names)
}

/// Removes a file, a link, or a folder with nothing in it.
fn remove(place: &Place) -> Result<(), Refusal> {
    let found = place.above.symlink_metadata(&place.path)?;

    if found.is_dir() {
        place.above.remove_dir(&place.path)?;
    } else {
        place.above.remove_file(&place.path)?;
    }

    Ok(())
}

fn said(refusal: &Refusal, access: Access, path: &str) -> String {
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
            shown_path(real)
        ),

        Refusal::Failed(error) => format!("cannot {verb} `{path}`: {}", cause(error)),
    }
}

/// What went wrong, in the same words on every system where that is possible.
fn cause(error: &io::Error) -> String {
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
