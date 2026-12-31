//! Whole setups on their way: exported, built, planned, applied, changed by somebody, and removed.
//!
//! Each command and what it says is stored, so whatever changes for people shows in a review. The places are folders of
//! a test, and nothing but Keela and its plugins runs.

use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use keela_target::Scope;

use crate::{compare, plugins, repository};

const SOURCE: &str = "setup.keela";
const STEPS: &str = "steps.txt";

/// What somebody does to a file that Keela wrote.
struct Edit {
    file: &'static str,
    from: &'static str,
    to: &'static str,
}

/// A computer with a home and a project, which goes away with the test.
struct Computer {
    root: PathBuf,
    scope: Scope,
    /// What was done, and what Keela said.
    steps: String,
}

impl Computer {
    fn new(name: &str, scope: Scope) -> Self {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("recorded-{name}"));

        let _ = fs::remove_dir_all(&root);

        for folder in ["home", "work", "data", "cache", "programs"] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }

        // Whether others could read a secret in it is different on each computer.
        #[cfg(unix)]
        fs::set_permissions(&root, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();

        // On macOS the folder for tests is behind a link, and Keela shows where it leads.
        Self { root: root.canonicalize().unwrap(), scope, steps: String::new() }
    }

    fn install(&self) -> Option<()> {
        for program in plugins()? {
            let path = program.path.to_str().unwrap();
            let (code, said) = self.keela(&["target", "add", path, "--allow"]);

            assert_eq!(code, 0, "{said}");
        }

        Some(())
    }

    /// Runs Keela with nothing of the person who runs the test: no home, no variables, and no other programs.
    fn keela(&self, arguments: &[&str]) -> (i32, String) {
        let mut command = Command::new(env!("CARGO_BIN_EXE_keela"));

        command.args(arguments).current_dir(self.root.join("work")).env_clear();

        for (name, folder) in [
            ("HOME", "home"),
            ("XDG_DATA_HOME", "data"),
            ("XDG_CACHE_HOME", "cache"),
            ("PATH", "programs"),
        ] {
            command.env(name, self.root.join(folder));
        }

        // Where the tool that measures coverage collects its results.
        if let Some(file) = std::env::var_os("LLVM_PROFILE_FILE") {
            command.env("LLVM_PROFILE_FILE", file);
        }

        for name in self.secrets() {
            command.env(&name, format!("value-of-{name}"));
        }

        let output = command.output().unwrap();

        let text = |bytes| String::from_utf8(bytes).unwrap();
        let said = text(output.stdout) + &text(output.stderr);

        (output.status.code().unwrap(), said)
    }

    /// The names that the setup needs a value for.
    fn secrets(&self) -> BTreeSet<String> {
        let source = fs::read_to_string(self.root.join("work").join(SOURCE)).unwrap_or_default();
        let names = source.split("secret(\"").skip(1);

        names.map(|rest| rest.split_once('"').unwrap().0.to_owned()).collect()
    }

    /// Runs Keela, and keeps what it says.
    fn step(&mut self, arguments: &[&str]) -> (i32, String) {
        let mut arguments = arguments.to_vec();

        if self.scope == Scope::Home && !arguments.contains(&"check") {
            arguments.push("--home");
        }

        let (code, said) = self.keela(&arguments);
        let said = self.shown(&said);

        assert!(!said.contains("value-of-"), "a secret shows: {said}");

        self.steps += &format!("$ keela {}\n{said}", arguments.join(" "));

        if code != 0 {
            self.steps += &format!("(exit code {code})\n");
        }

        self.steps.push('\n');
        (code, said)
    }

    /// Everything so far, as a file ends.
    fn told(&self) -> String {
        format!("{}\n", self.steps.trim_end())
    }

    /// The same text on every computer.
    fn shown(&self, text: &str) -> String {
        let folder = |name: &str| self.root.join(name).to_str().unwrap().to_owned();

        text.replace(&folder("work"), "/home/ada/shop").replace(&folder("home"), "/home/ada")
    }

    /// Where the target has its files.
    fn place(&self) -> PathBuf {
        self.root.join(match self.scope {
            Scope::Project => "work",
            Scope::Home => "home",
        })
    }

    /// Takes everything out of the place, but not the plugins, which are at home on macOS.
    fn empty(&self) {
        for entry in fs::read_dir(self.place()).unwrap() {
            let path = entry.unwrap().path();

            if path.ends_with("Library") {
                continue;
            }

            if path.is_dir() {
                fs::remove_dir_all(path).unwrap();
            } else {
                fs::remove_file(path).unwrap();
            }
        }
    }

    fn note(&mut self, title: &str, lines: &[String]) {
        self.steps += &format!("# {title}\n");

        for line in lines {
            self.steps += line;
            self.steps.push('\n');
        }

        self.steps.push('\n');
    }

    /// What is in the place of the target, without what the test put there.
    fn files(&self) -> Vec<String> {
        let mut found = Vec::new();

        files_in(&self.place(), "", &mut found);

        found.retain(|file| {
            // On macOS, Keela has its own files in there.
            !["build/", "Library/"].iter().any(|own| file.starts_with(own)) && file != SOURCE
        });

        found
    }
}

impl Drop for Computer {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn files_in(folder: &Path, begin: &str, found: &mut Vec<String>) {
    let mut entries: Vec<_> = fs::read_dir(folder).unwrap().map(|entry| entry.unwrap()).collect();

    entries.sort_by_key(|entry| entry.file_name());

    for entry in entries {
        let name = format!("{begin}{}", entry.file_name().to_str().unwrap());

        if entry.file_type().unwrap().is_dir() {
            files_in(&entry.path(), &format!("{name}/"), found);
        } else {
            found.push(name);
        }
    }
}

fn copy(from: &Path, to: &Path) {
    let mut files = Vec::new();

    files_in(from, "", &mut files);

    for file in files {
        let path = to.join(&file);

        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::copy(from.join(file), path).unwrap();
    }
}

/// The files of a plugin that a setup comes from.
struct Fixture {
    plugin: &'static str,
    name: &'static str,
    target: &'static str,
    scope: Scope,
}

impl Fixture {
    fn stored(&self) -> PathBuf {
        repository().join("keela-plugins").join(self.plugin).join("fixtures").join(self.name)
    }

    /// Exports it on a computer that has it, and takes it away there, so that nothing of it is in the way.
    fn export(&self, computer: &mut Computer) -> String {
        let place = computer.place();

        let from = match self.scope {
            Scope::Project => "project",
            Scope::Home => "home",
        };

        copy(&self.stored().join(from), &place);

        // Somebody has looked at the fixtures, so whatever looks like a secret is none.
        let (code, said) =
            computer.step(&["export", self.target, "--output", SOURCE, "--reviewed"]);

        assert_eq!(code, 0, "{said}");

        let source = fs::read_to_string(computer.root.join("work").join(SOURCE)).unwrap();

        computer.empty();

        source
    }
}

/// Exports a fixture, and takes what comes out through everything in an empty place.
fn a_fixture(fixture: &Fixture, edit: &Edit) {
    let name = format!("{}-{}", fixture.plugin, fixture.name);
    let mut computer = Computer::new(&name, fixture.scope);

    if computer.install().is_none() {
        return;
    }

    let source = fixture.export(&mut computer);

    compare(&fixture.stored().join(SOURCE), &source);
    goes_through(computer, &source, &fixture.stored(), &[edit]);
}

/// Takes a setup that somebody wrote through everything.
fn a_source(name: &str, scope: Scope, edits: &[&Edit]) {
    let stored = repository().join("keela/tests/recorded/setups").join(name);
    let computer = Computer::new(name, scope);

    if computer.install().is_none() {
        return;
    }

    let source = fs::read_to_string(stored.join(SOURCE)).unwrap();

    goes_through(computer, &source, &stored, edits);
}

fn goes_through(mut computer: Computer, source: &str, stored: &Path, edits: &[&Edit]) {
    let work = computer.root.join("work");
    let place = computer.place();

    fs::write(work.join(SOURCE), source).unwrap();

    let is_fine = |(code, said): (i32, String)| {
        assert_eq!(code, 0, "{said}");
        said
    };

    is_fine(computer.step(&["check", SOURCE]));
    is_fine(computer.step(&["build", SOURCE]));

    let mut built = Vec::new();

    files_in(&work.join("build"), "", &mut built);
    built.retain(|file| file != "keela-build.json");

    assert!(!built.is_empty());

    for file in built {
        let text = fs::read_to_string(work.join("build").join(&file)).unwrap();

        computer
            .note(&format!("build/{file}"), &text.lines().map(str::to_owned).collect::<Vec<_>>());
    }

    is_fine(computer.step(&["plan", SOURCE]));

    assert_eq!(computer.files(), [""; 0], "a plan changes nothing");

    is_fine(computer.step(&["apply", SOURCE, "--yes", "--allow"]));

    let applied = computer.files();

    let shown: Vec<_> = applied
        .iter()
        .map(|file| {
            let mode = fs::metadata(place.join(file)).unwrap().permissions().mode();

            if mode & 0o100 == 0 { file.clone() } else { format!("{file}  (can run)") }
        })
        .collect();

    computer.note("Files After The Apply", &shown);

    // Nothing is left to do, and a script can tell.
    is_fine(computer.step(&["plan", SOURCE, "--check"]));

    for Edit { file, from, to } in edits {
        let path = place.join(file);
        let text = fs::read_to_string(&path).unwrap();

        assert_eq!(text.matches(from).count(), 1, "{from} in {text}");

        fs::write(&path, text.replace(from, to)).unwrap();
        computer.note(&format!("Somebody Edits {file}"), &[format!("- {from}"), format!("+ {to}")]);
    }

    let (code, said) = computer.step(&["plan", SOURCE, "--check"]);

    assert_eq!(code, 4, "{said}");

    let mut arguments = vec!["apply", SOURCE, "--yes", "--allow"];
    let names = said.split("`--overwrite ").skip(1).map(|rest| rest.split_once('`').unwrap().0);

    arguments.extend(names.flat_map(|name| ["--overwrite", name]));

    assert_eq!(arguments.len(), 4 + 2 * edits.len(), "{said}");

    is_fine(computer.step(&arguments));

    assert_eq!(computer.files(), applied);

    is_fine(computer.step(&["remove", SOURCE, "--yes"]));

    assert_eq!(computer.files(), [""; 0], "something is still there");

    compare(&stored.join(STEPS), &computer.told());
}

const TEAM: Fixture =
    Fixture { plugin: "claude-code", name: "team", target: "claude_code", scope: Scope::Project };

#[test]
fn a_team_with_claude_code() {
    let edit = Edit {
        file: ".claude/settings.json",
        from: "\"defaultMode\": \"acceptEdits\"",
        to: "\"defaultMode\": \"plan\"",
    };

    a_fixture(&TEAM, &edit);
}

#[test]
fn a_person_with_claude_code() {
    let edit = Edit { file: ".claude.json", from: "\"~/notes\"", to: "\"~/everything\"" };

    a_fixture(
        &Fixture {
            plugin: "claude-code",
            name: "person",
            target: "claude_code",
            scope: Scope::Home,
        },
        &edit,
    );
}

#[test]
fn a_team_with_codex() {
    let edit = Edit { file: "AGENTS.md", from: "Run `make test`", to: "Run nothing" };

    a_fixture(
        &Fixture { plugin: "codex", name: "team", target: "codex", scope: Scope::Project },
        &edit,
    );
}

#[test]
fn a_person_with_codex() {
    let edit = Edit {
        file: ".codex/config.toml",
        from: "sandbox_mode = \"workspace-write\"",
        to: "sandbox_mode = \"read-only\"",
    };

    a_fixture(
        &Fixture { plugin: "codex", name: "person", target: "codex", scope: Scope::Home },
        &edit,
    );
}

#[test]
fn a_team_with_gemini_cli() {
    let edit = Edit {
        file: ".gemini/settings.json",
        from: "\"defaultApprovalMode\": \"plan\"",
        to: "\"defaultApprovalMode\": \"default\"",
    };

    a_fixture(
        &Fixture {
            plugin: "gemini-cli",
            name: "team",
            target: "gemini_cli",
            scope: Scope::Project,
        },
        &edit,
    );
}

#[test]
fn a_person_with_gemini_cli() {
    let edit = Edit {
        file: ".gemini/agents/clerk.md",
        from: "Move nothing without a question.",
        to: "Move whatever you like.",
    };

    a_fixture(
        &Fixture { plugin: "gemini-cli", name: "person", target: "gemini_cli", scope: Scope::Home },
        &edit,
    );
}

#[test]
fn a_person_with_openclaw() {
    let edit = Edit {
        file: ".openclaw/openclaw.json",
        from: "\"mode\": \"ask\"",
        to: "\"mode\": \"full\"",
    };

    a_fixture(
        &Fixture { plugin: "openclaw", name: "person", target: "openclaw", scope: Scope::Home },
        &edit,
    );
}

#[test]
fn a_person_with_hermes() {
    let edit = Edit { file: ".hermes/config.yaml", from: "mode: \"manual\"", to: "mode: \"off\"" };

    a_fixture(
        &Fixture { plugin: "hermes", name: "person", target: "hermes", scope: Scope::Home },
        &edit,
    );
}

#[test]
fn a_team_with_pi() {
    let edit = Edit {
        file: ".pi/settings.json",
        from: "\"defaultThinkingLevel\": \"high\"",
        to: "\"defaultThinkingLevel\": \"low\"",
    };

    a_fixture(&Fixture { plugin: "pi", name: "team", target: "pi", scope: Scope::Project }, &edit);
}

#[test]
fn a_person_with_pi() {
    let edit = Edit {
        file: ".pi/agent/skills/notes/SKILL.md",
        from: "Look in `~/notes`.",
        to: "Look anywhere.",
    };

    a_fixture(&Fixture { plugin: "pi", name: "person", target: "pi", scope: Scope::Home }, &edit);
}

#[test]
fn a_team_with_opencode() {
    let edit = Edit {
        file: ".opencode/opencode.json",
        from: "\"share\": \"disabled\"",
        to: "\"share\": \"manual\"",
    };

    a_fixture(
        &Fixture { plugin: "opencode", name: "team", target: "opencode", scope: Scope::Project },
        &edit,
    );
}

#[test]
fn a_person_with_opencode() {
    let edit = Edit {
        file: ".config/opencode/agents/clerk.md",
        from: "Move nothing without a question.",
        to: "Move whatever you like.",
    };

    a_fixture(
        &Fixture { plugin: "opencode", name: "person", target: "opencode", scope: Scope::Home },
        &edit,
    );
}

/// Krabb has the same in a project, but nothing about people.
#[test]
fn a_team_with_krabb() {
    let edit =
        Edit { file: "Krabbfile", from: "preset = \"standard\"", to: "preset = \"unrestricted\"" };

    a_fixture(
        &Fixture { plugin: "krabb", name: "strangers", target: "krabb", scope: Scope::Project },
        &edit,
    );
}

#[test]
fn a_person_with_krabb() {
    let edit =
        Edit { file: "Krabbfile", from: "owner = \"123456789\"", to: "owner = \"987654321\"" };

    a_fixture(
        &Fixture { plugin: "krabb", name: "family", target: "krabb", scope: Scope::Home },
        &edit,
    );
}

const CODEX: Edit = Edit {
    file: ".codex/config.toml",
    from: "sandbox_mode = \"workspace-write\"",
    to: "sandbox_mode = \"danger-full-access\"",
};

const KRABB: Edit =
    Edit { file: "Krabbfile", from: "preset = \"standard\"", to: "preset = \"unrestricted\"" };

#[test]
fn one_setup_for_every_target() {
    let claude_code = Edit {
        file: ".claude/agents/reviewer.md",
        from: "Look for mistakes first",
        to: "Say that all is well",
    };

    a_source("everywhere", Scope::Project, &[&claude_code, &CODEX, &KRABB]);
}

/// What `keela check` says about the export of another target, and the setup that somebody made of it then.
#[test]
fn a_setup_moves_from_claude_code_to_codex_and_krabb() {
    let mut computer = Computer::new("moves", Scope::Project);

    if computer.install().is_none() {
        return;
    }

    let source = TEAM.export(&mut computer);

    fs::write(computer.root.join("work").join(SOURCE), source).unwrap();

    // The export is stored with the fixture.
    computer.steps.clear();

    for target in ["codex", "krabb"] {
        let (code, said) = computer.step(&["check", SOURCE, "--target", target]);

        assert_eq!(code, 1, "{said}");
    }

    let stored = repository().join("keela/tests/recorded/setups/moved");

    compare(&stored.join("check.txt"), &computer.told());
    a_source("moved", Scope::Project, &[&CODEX, &KRABB]);
}

/// Somebody who changes the agent changes one word, and hears what the new one has nothing for.
#[test]
fn a_setup_switches_to_every_agent_by_one_word() {
    let stored = repository().join("keela/tests/recorded/setups/switched");
    let mut computer = Computer::new("switched", Scope::Home);

    let Some(plugins) = plugins() else { return };

    computer.install();

    let source = fs::read_to_string(stored.join(SOURCE)).unwrap();

    let names = plugins
        .iter()
        .map(|plugin| plugin.folder.file_name().unwrap().to_str().unwrap().replace('-', "_"));

    for name in names {
        let begin = "targets = [";
        let own = source.replace(&format!("{begin}claude_code]"), &format!("{begin}{name}]"));

        fs::write(computer.root.join("work").join(SOURCE), own).unwrap();
        computer.note(&format!("targets = [{name}]"), &[]);

        let (code, said) = computer.step(&["check", SOURCE]);

        assert_eq!(code, 0, "{said}");

        // It takes the place of the agent before.
        let (code, said) = computer.step(&["apply", SOURCE, "--yes", "--allow"]);

        assert_eq!(code, 0, "{said}");

        let files = computer.files();

        computer.note("Files After The Apply", &files);
    }

    compare(&stored.join(STEPS), &computer.told());
}

/// Every agent finds a skill by the rules that they share, and one that was there before leaves nothing behind.
#[test]
fn a_skill_gets_a_name_that_every_agent_takes() {
    let computer = Computer::new("skill-names", Scope::Project);

    if computer.install().is_none() {
        return;
    }

    let source = computer.root.join("work").join(SOURCE);

    // The name in quotes is what each skill got before.
    let write = |skill: &str| {
        let text = format!(
            "{skill} {{\n  description = \"When a release is done\"\n  instructions = \"Write its notes.\"\n}}\n\n\
             pub setup team {{\n  targets = [claude_code, codex]\n  skills = [release_notes]\n}}\n"
        );

        fs::write(&source, text).unwrap();
    };

    let keela = |arguments: &[&str]| {
        let (code, said) = computer.keela(arguments);

        assert_eq!(code, 0, "{arguments:?}: {said}");
    };

    let skills = |name: &str| {
        [".agents", ".claude"].map(|folder| format!("{folder}/skills/{name}/SKILL.md")).to_vec()
    };

    write("const release_notes = skill \"release_notes\"");
    keela(&["apply", SOURCE, "--yes", "--allow"]);

    assert_eq!(computer.files(), skills("release_notes"));

    write("skill release_notes");
    keela(&["apply", SOURCE, "--yes", "--allow"]);

    assert_eq!(computer.files(), skills("release-notes"));

    // An export finds both names, and says each in the shortest way that still means it.
    for name in ["release-notes", "release_notes"] {
        write(&format!("const release_notes = skill \"{name}\""));
        keela(&["apply", SOURCE, "--yes", "--allow"]);

        let _ = fs::remove_file(computer.root.join("work/exported.keela"));

        keela(&["export", "codex", "--output", "exported.keela"]);

        let exported = fs::read_to_string(computer.root.join("work/exported.keela")).unwrap();

        let expected =
            if name.contains('-') { "skill release_notes {" } else { "skill \"release_notes\" {" };

        assert!(exported.contains(expected), "{exported}");
    }
}
