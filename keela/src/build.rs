use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::{env, process};

use keela_host::{ExecutableError, SYSTEMS, System, pack, printable, runtime_of, unpack};
use keela_syntax::Code;

use crate::report::{Built, Report};
use crate::{agree, check, run};

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Packs a program and the runtime of a system into one executable.
pub fn run(file: &Path, output: Option<PathBuf>, system: Option<&str>) -> Report {
    let mut report = Report::new("build");

    let system = match system {
        Some(name) => SYSTEMS.iter().find(|system| system.name == name),
        None => System::here(),
    };

    let Some(system) = system else {
        report.stop("Keela cannot build for this system. Name another one with `--system`".into());

        return report;
    };

    let Some(project) = check::open(file, &mut report) else {
        return report;
    };

    let Some(compiled) = run::compiled(file, &project, &mut report) else {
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

    let built = Built {
        file: output.display().to_string(),
        system: system.name,
        bytes: executable.len(),
        allows: agree::list(compiled.permissions()),
    };

    report.summary = summary(&built, !compiled.permissions().run.is_empty());
    report.built = Some(built);

    report
}

fn summary(Built { file, system, bytes, allows }: &Built, runs_commands: bool) -> String {
    let megabytes = bytes.div_ceil(100_000);
    let (whole, tenth) = (megabytes / 10, megabytes % 10);
    let mut lines = vec![format!("Built {} for {system}, {whole}.{tenth} MB.", printable(file))];

    if !allows.is_empty() {
        lines.push("It does not ask whoever runs it, and may".to_owned());
        lines.extend(allows.iter().map(|allowed| format!("  {allowed}")));
    }

    if runs_commands {
        lines.push(agree::COMMANDS.to_owned());
    }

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
        .and_then(|keela| keela.canonicalize())
        .map_err(|error| format!("cannot find where Keela is installed: {error}"))?
        .with_file_name(name);

    let shown = path.display();

    let runtime = fs::read(&path).map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => format!(
            "building for {} needs its runtime, and {shown} is not there. Take it from the same \
             version of Keela, {VERSION}",
            system.name
        ),

        _ => format!("cannot read the runtime {shown}: {error}"),
    })?;

    match runtime_of(&runtime) {
        Some((VERSION, found)) if found == system.name => Ok(runtime),

        Some((version, found)) => Err(format!(
            "{shown} is the runtime of Keela {version} for {found}. Put the one of Keela \
             {VERSION} for {} there",
            system.name
        )),

        None => Err(format!("{shown} is no runtime of Keela. Install Keela again")),
    }
}

fn named_after(file: &Path, system: &System) -> PathBuf {
    let mut name = file.file_stem().unwrap_or_default().to_owned();

    name.push(system.suffix());

    PathBuf::from(name)
}

/// Writes an executable at once, and only where nothing is lost.
fn put(output: &Path, executable: &[u8]) -> Result<(), String> {
    let shown = output.display();

    if !is_free(output).map_err(|error| format!("cannot look at {shown}: {error}"))? {
        return Err(format!(
            "{shown} is there already, and Keela did not build it. Choose another name with \
             `--output`"
        ));
    }

    let mut name = output.file_name().unwrap_or_default().to_owned();

    name.push(format!(".{}.new", process::id()));

    let beside = output.with_file_name(name);

    let written = create(&beside).and_then(|mut new| {
        new.write_all(executable).and_then(|()| new.sync_all())?;
        drop(new);

        fs::rename(&beside, output)
    });

    written.map_err(|error| {
        let _ = fs::remove_file(&beside);

        format!("cannot write {shown}: {error}")
    })
}

/// Whether nothing is there, or only something that Keela built.
fn is_free(output: &Path) -> io::Result<bool> {
    let found = match output.symlink_metadata() {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(true),
        found => found?,
    };

    // Opening something else, such as a pipe, could wait forever.
    if !found.is_file() {
        return Ok(false);
    }

    match unpack(&mut File::open(output)?) {
        Ok(_) => Ok(true),
        Err(ExecutableError::Read(error)) => Err(error),
        Err(_) => Ok(false),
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
