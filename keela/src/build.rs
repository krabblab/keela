use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::{env, process};

use keela_compiler::is_program;

use keela_host::{
    ExecutableError, Permissions, SYSTEMS, System, pack, printable, real, runtime_of, unpack,
};

use keela_syntax::Code;
use keela_target::Scope;
use keela_types::Project;

use crate::generate::Request;
use crate::report::{Built, Report};
use crate::{agree, check, generate, run};

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// What to build, and where to put it.
pub struct Wanted {
    pub output: Option<PathBuf>,
    pub system: Option<String>,
    pub target: Option<String>,
    pub is_home: bool,
}

/// Builds a program into an executable, and a setup into the files of its targets.
pub fn run(file: &Path, wanted: Wanted) -> Report {
    let mut report = Report::new("build");

    let Some(project) = check::open(file, &mut report) else {
        return report;
    };

    let Some(checked) = check::looked_at(file, &project, &mut report) else {
        return report;
    };

    let is_setup = wanted.target.is_some() || wanted.is_home;

    if is_program(&checked) && !is_setup {
        return executable(file, &project, wanted.output, wanted.system.as_deref(), report);
    }

    let chosen = match check::chosen(wanted.target.as_deref(), &project, &mut report) {
        Ok(chosen) => chosen,
        Err(()) => return report,
    };

    let Some((setup, omitted)) = check::setup_of(file, &project, &checked, chosen, &mut report)
    else {
        return report;
    };

    if !is_setup && setup.blocks.is_empty() || wanted.system.is_some() {
        return executable(file, &project, wanted.output, wanted.system.as_deref(), report);
    }

    let targets = match chosen {
        Some(chosen) => vec![chosen],
        None => generate::named(&setup, project.targets()),
    };

    let shown = printable(&file.display().to_string());

    if setup.blocks.is_empty() {
        report.stop(format!("{shown} offers no part of a setup. Write `pub` before an agent"));
    } else if targets.is_empty() {
        report.stop(format!(
            "nothing in {shown} says which target it is for. Write `targets = [...]`, or choose one \
             with `--target`"
        ));
    } else {
        let scope = if wanted.is_home { Scope::Home } else { Scope::Project };

        let request = Request {
            setup: &setup,
            file,
            installed: project.targets(),
            targets: &targets,
            is_chosen: chosen.is_some(),
            scope,
            output: wanted.output,
        };

        generate::run(&request, &mut report);

        report.omitted = omitted;
    }

    report
}

/// Packs a program and the runtime of a system into one executable.
fn executable(
    file: &Path,
    project: &Project,
    output: Option<PathBuf>,
    system: Option<&str>,
    mut report: Report,
) -> Report {
    let system = match system {
        Some(name) => SYSTEMS.iter().find(|system| system.name == name),
        None => System::here(),
    };

    let Some(system) = system else {
        report.stop("Keela cannot build for this system. Name another one with `--system`".into());

        return report;
    };

    let Some(compiled) = run::compiled(file, project, &mut report) else {
        return report;
    };

    let made = runtime(system).and_then(|runtime| {
        let program = compiled.build(system).map_err(|error| error.to_string())?;

        pack(&runtime, &program).map_err(|error| without_stop(&error.to_string()))
    });

    let executable = match made {
        Ok(executable) => executable,

        Err(why) => {
            report.stop(why);

            return report;
        }
    };

    let output = output.unwrap_or_else(|| named_after(file, system));

    if let Err(why) = put(&output, &executable) {
        report.fail(&output, Code::FileUnwritable, why);

        return report;
    }

    let allows = agree::list(compiled.permissions());

    let built = Built {
        file: output.display().to_string(),
        system: system.name,
        bytes: executable.len(),
        allows: allows.iter().map(agree::Line::flat).collect(),
    };

    report.summary = summary(&built, compiled.permissions(), &allows);
    report.built = Some(built);

    report
}

fn summary(
    Built { file, system, bytes, .. }: &Built,
    permissions: &Permissions,
    allows: &[agree::Line],
) -> String {
    let tenths = bytes.div_ceil(100_000);
    let (whole, tenth) = (tenths / 10, tenths % 10);
    let mut lines = vec![format!("Built {} for {system}, {whole}.{tenth} MB.", printable(file))];

    if !allows.is_empty() {
        lines.push("It does not ask whoever runs it, and may".to_owned());
        lines.extend(allows.iter().map(ToString::to_string));
    }

    let agents = || permissions.agents.iter().flatten();
    let mut warnings = agree::warnings(permissions, agents(), false);

    let writes =
        !permissions.write.is_empty() || agents().any(|grant| grant.changes().next().is_some());

    if writes && !permissions.ask.is_empty() {
        warnings.push(agree::ELSEWHERE);
    }

    lines.extend(warnings.into_iter().map(str::to_owned));

    lines.join("\n")
}

/// Finds the runtime of a system beside Keela, where it was installed with it.
fn runtime(system: &System) -> Result<Vec<u8>, String> {
    let is_here = System::here() == Some(system);
    let suffix = system.suffix();

    let name = if is_here {
        format!("keela-runtime{suffix}")
    } else {
        format!("keela-runtime-{}{suffix}", system.name)
    };

    // A link to Keela is often in another folder than Keela itself.
    let path = env::current_exe()
        .and_then(|keela| real(&keela))
        .map_err(|error| format!("cannot find where Keela is installed: {error}"))?
        .with_file_name(name);

    let shown = path.display();

    let source = if is_here {
        "Install Keela again".to_owned()
    } else {
        format!("Take it from Keela {VERSION} on that system")
    };

    let runtime = fs::read(&path).map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => format!(
            "building for {} needs its runtime, and {shown} is not there. {source}",
            system.name
        ),

        _ => format!("cannot read the runtime {shown}: {error}"),
    })?;

    match runtime_of(&runtime) {
        Some((VERSION, found)) if found == system.name => Ok(runtime),

        Some((version, found)) => Err(format!(
            "{shown} is the runtime of Keela {version} for {found}, and not of Keela {VERSION} for \
             {}. {source}",
            system.name
        )),

        None => Err(format!("{shown} is no runtime of Keela. {source}")),
    }
}

fn named_after(file: &Path, system: &System) -> PathBuf {
    let mut name = file.file_stem().unwrap_or_default().to_owned();

    name.push(system.suffix());

    PathBuf::from(name)
}

/// Writes an executable at once, and only where nothing is lost.
fn put(output: &Path, executable: &[u8]) -> Result<(), String> {
    let mut name = output.file_name().unwrap_or_default().to_owned();

    name.push(format!(".{}.new", process::id()));

    put_through(&output.with_file_name(name), output, executable)
}

/// Writes to `beside` first, so nobody ever finds half an executable.
fn put_through(beside: &Path, output: &Path, executable: &[u8]) -> Result<(), String> {
    let shown = output.display();

    let taken = || {
        format!(
            "{shown} is there already, and Keela did not build it. Choose another name with \
             `--output`"
        )
    };

    let unwritten = |error: io::Error| format!("cannot write {shown}: {error}");

    let found = find(output).map_err(|error| format!("cannot look at {shown}: {error}"))?;

    if found == Found::Foreign {
        return Err(taken());
    }

    // When this fails, what is there belongs to somebody else and stays.
    let mut new = create(beside).map_err(|error| match error.kind() {
        io::ErrorKind::AlreadyExists => {
            format!("cannot write {shown}, because {} is there", beside.display())
        }

        _ => unwritten(error),
    })?;

    let written = new.write_all(executable).and_then(|()| new.sync_all());

    drop(new);

    let placed = written.and_then(|()| match found {
        Found::Nothing => place(beside, output),
        _ => fs::rename(beside, output),
    });

    placed.map_err(|error| {
        let _ = fs::remove_file(beside);

        match error.kind() {
            io::ErrorKind::AlreadyExists => taken(),
            _ => unwritten(error),
        }
    })
}

/// Gives a file its name without replacing one that came there meanwhile, which a rename would do.
fn place(beside: &Path, output: &Path) -> io::Result<()> {
    match fs::hard_link(beside, output) {
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Err(error),

        // Some disks give a file only one name.
        Err(_) => fs::rename(beside, output),

        // The executable is there, and its first name is of no more use.
        Ok(()) => fs::remove_file(beside),
    }
}

#[derive(PartialEq)]
enum Found {
    Nothing,

    /// An executable that Keela built.
    Built,

    Foreign,
}

fn find(output: &Path) -> io::Result<Found> {
    let found = match output.symlink_metadata() {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Found::Nothing),
        found => found?,
    };

    // Opening something else, such as a pipe, could wait forever.
    if !found.is_file() {
        return Ok(Found::Foreign);
    }

    match unpack(&mut File::open(output)?) {
        Ok(_) => Ok(Found::Built),
        Err(ExecutableError::Read(error)) => Err(error),
        Err(_) => Ok(Found::Foreign),
    }
}

fn create(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();

    options.write(true).create_new(true);

    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o777);

    options.open(path)
}

/// A report ends each sentence itself.
fn without_stop(text: &str) -> String {
    text.trim_end_matches('.').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_build_keeps_a_file_that_has_the_name_of_its_own() {
        let folder = env::temp_dir().join(format!("keela-build-{}", process::id()));
        let (beside, output) = (folder.join("clean.1.new"), folder.join("clean"));

        fs::create_dir_all(&folder).unwrap();
        fs::write(&beside, "mine").unwrap();

        let why = put_through(&beside, &output, b"program").unwrap_err();

        assert!(why.ends_with("clean.1.new is there"), "{why}");
        assert_eq!(fs::read(&beside).unwrap(), b"mine");
        assert!(!output.exists());

        // One that came while Keela wrote the executable stays too.
        fs::write(&output, "theirs").unwrap();

        assert_eq!(place(&beside, &output).unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&output).unwrap(), b"theirs");

        fs::remove_dir_all(&folder).unwrap();
    }
}
