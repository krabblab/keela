//! A program and its plugin in one, so that the tests can start both on every system.
//!
//! The program has its settings as lines in its home, and writes down everything that it is told. A file with a certain
//! name in there makes it fail in a certain way.

use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use keela_target::{
    Archive, Block, Build, Command, Description, Does, Existing, Export, Feature, Folder, Install,
    Latest, Location, ONLY, OptionField, OptionType, Output, Packed, Processor, Program, Proposal,
    Ran, Reading, Refused, Scope, Setting, Stands, Step, Sum, System, Takes, Target, Took, Word,
    serve,
};

/// Only the program gets words. A plugin reads its question.
pub fn main(name: &'static str, title: &'static str, prefix: &'static str) -> ExitCode {
    let words: Vec<_> = env::args().skip(1).collect();

    if words.is_empty() {
        let plugin = Plugin { name, title, prefix };

        return match serve(&plugin, io::stdin().lock(), io::stdout().lock()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(_) => ExitCode::FAILURE,
        };
    }

    match run(name, prefix, &words) {
        Ok(()) => ExitCode::SUCCESS,

        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}

/// Where the program is. It fails when it gets more of the environment than its plugin names.
fn home(name: &str, prefix: &str) -> Result<PathBuf, String> {
    let own = |what: &str| env::var_os(format!("{prefix}_{what}")).filter(|own| !own.is_empty());

    if own("HOME").is_some() && own("SHELF").is_some() {
        return Err("there are two homes".to_owned());
    }

    if env::var_os("SHOP_KEY").is_some() {
        return Err("a secret is in the environment".to_owned());
    }

    let folders = env::var_os("PATH").unwrap_or_default();

    if env::split_paths(&folders).any(|folder| folder == Path::new("here")) {
        return Err("a folder of `PATH` is not whole".to_owned());
    }

    let usual = || {
        let user = env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })?;

        Some(Path::new(&user).join(name))
    };

    own("SHELF")
        .or_else(|| own("HOME"))
        .map(PathBuf::from)
        .or_else(usual)
        .ok_or_else(|| "there is no home".to_owned())
}

/// What came with it says which version it is.
fn own_version() -> Option<String> {
    let program = env::current_exe().ok()?.canonicalize().ok()?;

    fs::read_to_string(program.ancestors().nth(2)?.join("version")).ok()
}

fn run(name: &str, prefix: &str, words: &[String]) -> Result<(), String> {
    if words[0] == "--version" {
        println!("{name} {}", own_version().ok_or("nobody knows the version")?);

        // Somebody else puts one with this name there, right while Keela installs it.
        if let Ok(rival) = home(name, prefix).and_then(|home| {
            fs::read_to_string(home.join("rival")).map_err(|error| error.to_string())
        }) {
            let own = env::current_exe().map_err(|error| error.to_string())?;

            fs::copy(own, rival).map_err(|error| error.to_string())?;
        }

        return Ok(());
    }

    let home = home(name, prefix)?;

    fs::create_dir_all(&home).map_err(|error| error.to_string())?;

    let at = |name: &str| home.join(name);
    let has = |name: &str| at(name).exists();
    let wrong = |error: io::Error| error.to_string();

    let add = |path: &Path, line: &str| {
        let mut file = OpenOptions::new().create(true).append(true).open(path).map_err(wrong)?;

        writeln!(file, "{line}").map_err(wrong)
    };

    add(&at("log"), &words.join(" "))?;

    let file = words.get(1).map_or("", |file| file);

    match &*words[0] {
        "status" => {
            if has("fickle") && has("seen") {
                add(&at("settings"), "z=1")?;
            }

            fs::write(at("seen"), "").map_err(wrong)?;

            let version = own_version().map_or_else(|| fs::read_to_string(at("version")), Ok);
            let version = version.map_err(wrong)?;
            let (settings, running) = (has("settings"), has("running"));

            println!("{version}\n{settings}\n{running}\n{}", home.display());
        }

        "check" => {
            let text = fs::read_to_string(file).map_err(wrong)?;

            if text.lines().any(|line| line.starts_with("bad=")) {
                return Err("bad is no setting".to_owned());
            }
        }

        "show" if has("mute") => return Err(format!("the {name} says nothing")),

        "show" => {
            let settings = fs::read_to_string(at("settings")).map_err(wrong)?;

            fs::write(file, settings + "size=1\n").map_err(wrong)?;
        }

        "copy" => drop(fs::copy(at("settings"), file).map_err(wrong)?),
        "take" if has("settings") => return Err("there are settings already".to_owned()),
        "take" | "replace" => take(&home, Path::new(file), name, &add)?,
        "restart" if has("stuck") => return Err(format!("the {name} is stuck")),
        "restart" => fs::write(at("restarted"), "").map_err(wrong)?,
        other => return Err(format!("nobody knows {other}")),
    }

    Ok(())
}

fn take(
    home: &Path,
    file: &Path,
    name: &str,
    add: &dyn Fn(&Path, &str) -> Result<(), String>,
) -> Result<(), String> {
    let at = |name: &str| home.join(name);
    let has = |name: &str| at(name).exists();
    let wrong = |error: io::Error| error.to_string();

    if has("full") {
        return Err(format!("the {name} is full"));
    }

    if has("slow") {
        std::thread::sleep(Duration::from_secs(1));
    }

    #[cfg(unix)]
    if has("killer") {
        let parent = rustix::process::getppid().ok_or("there is no parent")?;

        rustix::process::kill_process(parent, rustix::process::Signal::KILL)
            .map_err(|error| error.to_string())?;
    }

    let mut text = fs::read_to_string(file).map_err(wrong)?;

    if has("lazy") {
        text = text.split_inclusive('\n').take(1).collect();
    }

    fs::write(at("settings"), text).map_err(wrong)?;

    // One program can change the file of the next one.
    match fs::read_to_string(at("other")) {
        Ok(other) => add(Path::new(&other), "x=1"),
        Err(_) => Ok(()),
    }
}

/// Writes the instructions of an agent into the file, and reads what the program says.
struct Plugin {
    name: &'static str,
    title: &'static str,
    prefix: &'static str,
}

impl Plugin {
    fn file(&self) -> String {
        format!("{}.txt", self.name)
    }

    fn variable(&self, what: &str) -> String {
        format!("{}_{what}", self.prefix)
    }

    fn takes(&self) -> Takes {
        let text = |word: &str| Word::Text(word.to_owned());
        let step = |does, words: Vec<Word>| Step { does, commands: vec![words] };

        Takes {
            program: self.name.to_owned(),
            file: self.file(),
            steps: vec![
                step(Does::Look, vec![text("status")]),
                step(Does::Check, vec![text("check"), Word::File]),
                step(Does::Show, vec![text("show"), Word::New]),
                step(Does::Save, vec![text("copy"), Word::New]),
                step(Does::Take, vec![text("take"), Word::File]),
                step(Does::Replace, vec![text("replace"), Word::File]),
                step(Does::Restart, vec![text("restart")]),
            ],
            variables: vec![self.variable("HOME"), self.variable("SHELF")],
            folder: Some(Folder { option: "home".to_owned(), variable: self.variable("HOME") }),
        }
    }

    /// Only one of them can come from somewhere. The folder in its archive has a name that no version is in.
    fn install(&self) -> Option<Install> {
        let host = format!("{}.example", self.name);

        let at = |path: &str| format!("https://{host}/{path}");

        let systems = [
            (System::Linux, "linux"),
            (System::LinuxMusl, "musl"),
            (System::Macos, "macos"),
            (System::Windows, "windows"),
        ];

        let build = |(system, of): (System, &str), processor, with| Build {
            system,
            processor,
            at: at(&format!("{{version}}/{}-{of}-{with}.tar.gz", self.name)),
            sha256: Sum::Listed,
            packed: Some(Packed { r#as: Archive::TarGz, folder: Some(ONLY.to_owned()) }),
        };

        let builds = systems.into_iter().flat_map(|system| {
            [
                build(system, Processor::X86_64, "x86_64"),
                build(system, Processor::Aarch64, "aarch64"),
            ]
        });

        (self.name == "till").then(|| Install {
            program: self.name.to_owned(),
            version: vec!["--version".to_owned()],
            oldest: None,
            updates: vec!["renew".to_owned(), "{version}".to_owned()],
            needs: None,
            hosts: vec![host.clone()],
            latest: Latest { at: at("latest"), read: Reading::Text, after: String::new() },
            checksums: at("{version}/SHA256SUMS"),
            builds: builds.collect(),
            commands: vec![Program {
                name: self.name.to_owned(),
                file: format!("bin/{}", self.name),
            }],
        })
    }

    fn stands(&self, said: &str) -> Result<Stands, String> {
        let [version, is_set_up, is_running, home] = said.lines().collect::<Vec<_>>()[..] else {
            return Err(format!("{} said something else: {said}", self.title));
        };

        let is_set_up = is_set_up == "true";

        let cannot = (version == "0.1" && is_set_up)
            .then(|| format!("{} 0.1 forgets who may sit there. Update it", self.title));

        Ok(Stands {
            version: version.to_owned(),
            home: home.to_owned(),
            is_set_up,
            is_running: is_running == "true",
            cannot,
        })
    }
}

impl Target for Plugin {
    fn describe(&self) -> Description {
        let place = |scope| Location { scope, path: self.file() };

        Description {
            name: self.name.to_owned(),
            title: self.title.to_owned(),
            version: "1".to_owned(),
            features: vec![Feature {
                of: "agent".to_owned(),
                field: "instructions".to_owned(),
                words: None,
                scope: None,
            }],
            options: vec![OptionField {
                of: "setup".to_owned(),
                name: "home".to_owned(),
                takes: OptionType::Text,
                note: "Where it is".to_owned(),
                example: None,
                scope: None,
                limits: None,
            }],
            places: vec![place(Scope::Project), place(Scope::Home)],
            reads: Vec::new(),
            hiding: Vec::new(),
            locks: Vec::new(),
            programs: vec![self.name.to_owned()],
            takes: Some(self.takes()),
            install: self.install(),
            by_hand: None,
            moved_by: Vec::new(),
        }
    }

    fn export(&self, _: Scope, _: &[Existing]) -> Result<Export, String> {
        Ok(Export::default())
    }

    fn write(&self, _: Scope, blocks: &[Block]) -> Result<Proposal, Refused> {
        let text = blocks
            .iter()
            .find_map(|block| block.field("instructions")?.value.as_text())
            .ok_or("nobody has instructions")?;

        let words = [self.name, "take", &self.file()].map(str::to_owned).into();

        Ok(Proposal {
            outputs: vec![Output::File {
                path: self.file(),
                text: text.to_owned(),
                is_executable: false,
            }],
            commands: vec![Command {
                words,
                why: "So".to_owned(),
                when: "Then".to_owned(),
                undo: None,
            }],
        })
    }

    fn took(&self, ran: &Ran) -> Result<Took, String> {
        if let Some(failed) = ran.ended.iter().find(|ended| ended.status != 0) {
            return Err(failed.errors.trim_end().to_owned());
        }

        let setting = |line: &str| {
            let (name, value) = line.split_once('=')?;

            Some(Setting { name: name.to_owned(), value: value.into() })
        };

        match ran.does {
            Does::Look => self.stands(&ran.ended[0].output).map(Took::Stands),

            Does::Show => {
                let text = ran.file.as_deref().ok_or("there is no file")?;

                Ok(Took::Settings(text.lines().filter_map(setting).collect()))
            }

            _ => Ok(Took::Done { at: None }),
        }
    }
}
