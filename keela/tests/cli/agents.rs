//! What a person reads before a program may ask agents, and what makes Keela ask again.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;

use super::Folder;

const FEATURES: &str = r#"{"of":"agent","field":"instructions"},{"of":"agent","field":"tools"},{"of":"agent.allow","field":"read"},{"of":"agent.allow","field":"write"},{"of":"agent.allow","field":"run"},{"of":"agent.allow","field":"connect"},{"of":"agent.deny","field":"read"}"#;

const PROMISES: &str = r#","only_reads":true,"stays_inside":true"#;

const MAIN: &str = r#"agent fixer {
  targets = [desk, till]
  description = "Fixes things"
  instructions = "Fix it."
  timeout = 2.minutes
  allow { write = ["src"], run = ["make test"], connect = ["example.com"], read = ["notes", "../more"] }
}

agent triager {
  targets = [desk]
  budget = optional(1.usd)
}

agent idle { targets = [desk], allow { run = ["rm"] } }

fn about(who: Agent) { print(ask who "Hello" else error { error.message }) }

allow {
  read = ["issues"]
  ask = ["desk"]
}

fn main() {
  for who in [triager, fixer] { about(who) }
}
"#;

/// The plugin of a target whose agent can be asked.
fn plugin(name: &str, asks: &str) -> String {
    let title = name[..1].to_uppercase() + &name[1..];

    format!(
        r#"#!/bin/sh
case "$(cat)" in
  *'"ask":{{"ask":'*) echo '{{"protocol":2,"answer":{{"ask":{{"arguments":[],"input":"x"}}}}}}'; exit;;
  *'"ask":{{"answer":'*) echo '{{"protocol":2,"answer":{{"answer":{{"text":"It is done"}}}}}}'; exit;;
esac
echo '{{"protocol":2,"answer":{{"description":{{"name":"{name}","title":"{title}","version":"1.2",
"features":[{FEATURES}],"options":[{{"of":"agent","name":"turns","takes":"int","note":"How long"}},{{"of":"agent","name":"color","takes":"text","note":"Its color"}}],
"places":[{{"scope":"home","path":".{name}/"}}],
"reads":[{{"scope":"home","path":".{name}/"}},{{"scope":"project","path":".{name}hooks/"}},{{"scope":"home","path":".config/{name}/"}}],
"hiding":[{{"scope":"home","path":".{name}.json","hides":".{name}/a.json","why":"Only one is read"}}]{asks}}}}}}}'
"#
    )
}

fn asks(name: &str, features: &str, more: &str) -> String {
    format!(r#","asks":{{"program":"{name}","features":[{features}]{more}}}"#)
}

struct Place(Folder);

impl Place {
    /// A computer with the agent of `desk`, and with a plugin alone for `till`.
    fn new(name: &str, main: &str) -> Self {
        let desk = plugin("desk", &asks("desk", FEATURES, PROMISES));
        let till = plugin("till", &asks("till", FEATURES, PROMISES));

        let files =
            [("main.keela", main), ("desk.sh", &desk), ("till.sh", &till), ("other/.keep", "")];

        let place = Self(Folder::new(name, &files));

        place.program("bin/desk");

        for plugin in ["desk.sh", "till.sh"] {
            assert_eq!(place.0.run(&["target", "add", plugin, "--allow"]).0, 0);
        }

        place
    }

    /// Something that can be started, and leaves a file when it is.
    fn program(&self, name: &str) -> PathBuf {
        let path = self.0.0.join(name);

        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "#!/bin/sh\ntouch started\n").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn write(&self, main: &str) {
        fs::write(self.0.0.join("main.keela"), main).unwrap();
    }

    fn command(&self, folders: &str, arguments: &[&str]) -> Command {
        let mut command = self.0.command(arguments);
        let folders = folders.split(':').map(|folder| self.0.0.join(folder));
        let system = ["/usr/bin", "/bin"].map(PathBuf::from);

        command.env("PATH", std::env::join_paths(folders.chain(system)).unwrap());
        command
    }

    fn run_with(&self, folders: &str, arguments: &[&str]) -> (i32, String, String) {
        let output = self.command(folders, arguments).output().unwrap();
        let text = |bytes| String::from_utf8(bytes).unwrap();

        (output.status.code().unwrap(), text(output.stdout), text(output.stderr))
    }

    fn run(&self, arguments: &[&str]) -> (i32, String, String) {
        self.run_with("bin", arguments)
    }

    /// Lets somebody answer, and returns what they saw.
    #[cfg(target_os = "linux")]
    fn shown(&self, folders: &str, typed: &str) -> String {
        super::command_in_terminal(self.command(folders, &["run"]), typed)
    }

    fn mistakes(&self, main: &str) -> String {
        self.write(main);

        let (code, text, _) = self.run(&["check"]);

        assert_eq!(code, 1, "{text}");

        assert_eq!(
            self.run(&["run", "--allow"]).0,
            1,
            "a mistake of `check` keeps it from running"
        );

        text
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_person_sees_what_each_agent_may_do() {
    let place = Place::new("agents-shown", MAIN);
    let folder = place.0.0.canonicalize().unwrap();
    let program = folder.join("bin/desk");

    let shown = place.shown("bin", "\n");

    let wanted = format!(
        "main.keela wants to
  ask Desk (`{1}`), with your account and money
    fixer: runs `make test`, changes `src`, connects to `example.com`, reads everything in `{0}` and `../more`
    triager: reads everything in `{0}`
      not held: `budget`
  read `issues`
A command can do everything that you can, also what is not in this list.
Keela cannot check that an agent keeps to this list. What it reads goes to whoever runs its model.
A yes is kept. It also counts after the agent is updated.
Allow this? [y/N] ",
        folder.display(),
        program.display()
    );

    assert!(shown.contains(&wanted), "{shown}");
    assert!(shown.contains("did not run, because you did not agree"), "{shown}");

    // Without a person, the same is in one sentence.
    let (code, _, said) = place.run(&["run"]);

    assert_eq!(code, 3);
    assert!(!place.0.0.join("started").exists());

    assert!(
        said.contains(
            "with your account and money (fixer: runs `make test`, changes `src`, connects to `example.com`, reads everything in `"
        ),
        "{said}"
    );

    assert!(
        said.contains("; not held: `budget`), read `issues`. Nobody is here to agree"),
        "{said}"
    );

    let yes = place.shown("bin", "y\n");

    assert_eq!(yes.matches("It is done").count(), 2, "{yes}");
    assert!(place.0.0.join("started").exists());
    assert_eq!(place.run(&["run"]).1, "It is done\nIt is done\n");
}

#[cfg(target_os = "linux")]
#[test]
fn a_change_that_matters_asks_again() {
    let place = Place::new("agents-again", MAIN);
    let is_asked = |folders| place.run_with(folders, &["run"]).0 == 3;

    assert!(place.shown("bin", "y\n").contains("Allow this?"));
    assert!(!is_asked("bin"));

    // Another program with the same name, which comes first.
    place.program("other/desk");

    assert!(is_asked("other:bin"));
    assert!(!is_asked("bin"));

    // What the agent does has nothing to do with it, and neither has a limit that nobody holds. The others have.
    for (from, to, wanted) in [
        ("Fix it.", "Fix it now.", false),
        ("\"src\"", "\"docs\"", true),
        ("optional(1.usd)", "optional(2.usd)", false),
        ("targets = [desk]\n", "targets = [desk]\n  tools = [read]\n", true),
        ("targets = [desk]\n", "targets = [desk]\n  deny { read = [\".env\"] }\n", true),
    ] {
        place.write(&MAIN.replace(from, to));

        assert_eq!(is_asked("bin"), wanted, "{from} to {to}");
    }

    // The same file, and another plugin for it.
    place.write(MAIN);

    let newer = plugin("desk", &asks("desk", FEATURES, PROMISES)).replace("1.2", "1.3");

    fs::write(place.0.0.join("desk.sh"), newer).unwrap();

    assert_eq!(place.run(&["target", "add", "desk.sh", "--allow"]).0, 0);
    assert!(is_asked("bin"));

    // The first one of its targets that is here does the work.
    let both =
        MAIN.replace("[desk, till]", "[till, desk]").replace("[\"desk\"]", "[\"desk\", \"till\"]");

    place.write(&both);

    let first = place.shown("bin", "y\n");

    assert!(first.contains("  ask `till`, which cannot be asked now: `till` is not installed here: there is no program `till` in the folders of `PATH`\n"), "{first}");
    assert!(first.contains("fixer: runs"), "{first}");
    assert!(!is_asked("bin"));

    place.program("bin/till");

    let second = place.shown("bin", "\n");

    assert!(
        second.contains("/bin/till`), with your account and money\n    fixer: runs"),
        "{second}"
    );

    assert!(
        second.contains("/bin/desk`), with your account and money\n    triager: reads"),
        "{second}"
    );
}

#[test]
fn a_program_asks_only_whom_it_names() {
    let place = Place::new("agents-named", MAIN);

    let (code, text, _) = place.run(&["check"]);

    assert_eq!(code, 0, "{text}");

    assert!(
        text.contains("`desk` leaves out `budget` when a program asks the agent `triager`."),
        "{text}"
    );

    for (from, to, wanted) in [
        ("  ask = [\"desk\"]\n", "", "this program may not ask an agent [K603]"),
        ("[\"desk\"]", "[\"desc\"]", "there is no target `desc` [K201]"),
        (
            "[\"desk\"]",
            "[\"d{1}\"]",
            "a permission is written out, so that everybody can read it [K603]",
        ),
        ("[\"desk\"]", "\"desk\"", "`ask` takes a list of targets [K603]"),
        (
            "[\"desk\"]",
            "[\"till\"]",
            "this program may not ask `triager`, which is for `desk` [K603]",
        ),
        (
            "  targets = [desk]\n",
            "",
            "a program asks `triager`, and nothing says on which target [K604]",
        ),
        (
            "2.minutes",
            "2.days",
            "the `timeout` of an agent that is asked is more than nothing, and at most 1 day [K604]",
        ),
        ("optional(1.usd)", "1.usd", "Desk has nothing like `budget` for this agent [K604]"),
        (
            "  targets = [desk]\n",
            "  targets = [desk]\n  confirm { run = [\"make\"] }\n",
            "Desk cannot hold this agent to `confirm.run` [K604]",
        ),
        ("\"src\"", "\"a`b\"", "nobody could read this before agreeing to it [K604]"),
        ("\"src\"", "\"a\\u{202e}b\"", "nobody could read this before agreeing to it [K604]"),
    ] {
        let found = place.mistakes(&MAIN.replace(from, to));

        assert!(found.contains(wanted), "{to}: {found}");
        assert!(found.contains("1 mistake."), "{to}: {found}");
    }

    let long = format!("\"{}\"", "a".repeat(200));

    assert!(place.mistakes(&MAIN.replace("\"src\"", &long)).contains("nobody could read this"));

    let many: Vec<_> = (0..20).map(|number| format!("\"{number}\"")).collect();
    let found = place.mistakes(&MAIN.replace("\"src\"", &many.join(", ")));

    assert!(
        found.contains("this agent may do 23 things, and nobody reads more than 20"),
        "{found}"
    );

    let crowd =
        "const crowd = for number in 1 to 51 { agent \"a{number}\" { targets = [desk] } }\n";

    let found = place.mistakes(&format!("{crowd}{}", MAIN.replace("[triager, fixer]", "crowd")));

    assert!(
        found.contains("this program asks 51 agents, and nobody reads about more than 50"),
        "{found}"
    );
}

/// The plugin has to say what holds, and what it does not say is shown.
#[cfg(target_os = "linux")]
#[test]
fn what_a_plugin_does_not_promise_is_shown() {
    let place = Place::new("agents-unsaid", MAIN);

    let loose =
        plugin("desk", &asks("desk", FEATURES, r#","limits":["turns"],"stays_inside":true"#));

    fs::write(place.0.0.join("desk.sh"), loose).unwrap();

    assert_eq!(place.run(&["target", "add", "desk.sh", "--allow"]).0, 0);

    place.write(
        &MAIN.replace(
            "optional(1.usd)\n",
            "optional(1.usd)\n  desk { turns = 3, color = \"red\" }\n",
        ),
    );

    let shown = place.shown("bin", "\n");
    let folder = place.0.0.canonicalize().unwrap();

    assert!(
        shown.contains(&format!(
            "    triager: changes and runs anything, reads everything in `{}`\n      not held: `budget`, `turns`\n      left out: `color`\n",
            folder.display()
        )),
        "{shown}"
    );

    let far = plugin(
        "desk",
        &asks(
            "desk",
            FEATURES,
            r#","options":["turns"],"only_reads":true,"variables":["DESK_HOME","DESK_KEY"]"#,
        ),
    );

    fs::write(place.0.0.join("desk.sh"), far).unwrap();

    assert_eq!(place.run(&["target", "add", "desk.sh", "--allow"]).0, 0);

    let shown = place.shown("bin", "\n");

    assert!(
        shown.contains(
            "\n    all of them get `DESK_HOME`, `DESK_KEY` from your environment, for its login\n"
        ),
        "{shown}"
    );

    assert!(
        shown.contains("    triager: sets `turns` to 3, reads anything that you can\n"),
        "{shown}"
    );

    place.write(MAIN);

    let shown = place.shown("bin", "\n");

    assert!(shown.contains("    triager: reads anything that you can\n"), "{shown}");

    // The settings are where the variable leads, also in a folder that is not there yet.
    place.write(&MAIN.replace("  ask =", "  write = [\"moved\"]\n  ask ="));

    for (value, wanted) in
        [(folder.join("moved"), true), (folder.join("other"), false), (PathBuf::new(), false)]
    {
        let output = place.command("bin", &["run"]).env("DESK_HOME", &value).output().unwrap();
        let said = String::from_utf8(output.stderr).unwrap();

        assert_eq!(
            said.contains("can run anything as you, because it can change the settings of Desk"),
            wanted,
            "{}: {said}",
            value.display()
        );
    }
}

#[test]
fn an_agent_that_is_made_later_may_do_no_more_than_the_others() {
    let main = r#"agent fixer { targets = [desk], allow { write = ["src"] }, budget = optional(1.usd) }

allow { ask = ["desk"] }

fn made(where: String) -> Agent {
  return agent maker { targets = [desk], allow { write = [where] } }
}

fn main() {
  for who in [
    fixer with { timeout = 1.minutes },
    made("src"),
    made("/"),
    fixer with { allow { run = ["make"] } },
    fixer with { deny { read = [".env"] } },
    agent plain { targets = [desk], tools = optional([read]) },
    agent far { targets = [till] },
    agent lost {},
  ] {
    print(ask who "Hello" else error { error.message })
  }
}
"#;

    let place = Place::new("agents-later", main);
    let (code, text, said) = place.run(&["run", "--allow"]);

    assert_eq!(code, 0, "{text}{said}");

    let done = "It is done";
    let top = "Write this agent at the top of a file, so that Keela can show it";

    assert_eq!(
        text.lines().collect::<Vec<_>>(),
        [
            done,
            done,
            &format!("nobody agreed that `maker` changes `/` on Desk. {top}"),
            &format!("nobody agreed that `fixer` runs `make` on Desk. {top}"),
            done,
            done,
            "this program may not ask `till`. Add it to `ask = [...]` in the `allow` of its main file",
            "nothing says on which target `lost` is asked. Write `targets = [...]` in it",
        ]
    );
}

#[test]
fn without_its_agent_a_program_is_not_shown() {
    let place = Place::new("agents-gone", MAIN);

    let (code, _, said) = place.run_with("other", &["run", "--allow"]);

    assert_eq!(code, 3);

    assert!(
        said.contains(
            "nobody can do the work of `triager`: `desk` is not installed here: there is no program `desk` in the folders of `PATH`"
        ),
        "{said}"
    );

    // A computer that only checks does not need the agent.

    assert_eq!(place.run_with("other", &["check"]).0, 0);

    let mute = plugin("desk", "");

    fs::write(place.0.0.join("desk.sh"), mute).unwrap();

    assert_eq!(place.run(&["target", "add", "desk.sh", "--allow"]).0, 0);

    let found = place.mistakes(MAIN);

    assert!(found.contains("the plugin for Desk cannot ask its agent [K603]"), "{found}");
}

#[test]
fn a_built_program_says_what_its_agents_may_do() {
    let place = Place::new("agents-built", MAIN);
    let suffix = std::env::consts::EXE_SUFFIX;
    let runtime = format!("keela-runtime {} {}\n", super::VERSION, super::here());

    let keela =
        super::installed(&place.0, &[(&format!("keela-runtime{suffix}"), runtime.as_str())]);

    let build = |arguments: &[&str]| {
        let mut command = Command::new(&keela);

        // The plugins are at the place where this command finds them.
        for (name, value) in place.command("bin", &[]).get_envs() {
            command.env(name, value.unwrap_or_default());
        }

        let output = command.arg("build").args(arguments).current_dir(&place.0.0).output().unwrap();

        String::from_utf8(output.stdout).unwrap()
    };

    let text = build(&["main.keela"]);

    assert!(
        text.ends_with(
            "It does not ask whoever runs it, and may
  ask `desk`, with the account and money of whoever runs it
    fixer: runs `make test`, changes `src`, connects to `example.com`, reads everything in the folder where it runs and `../more`
    triager: reads everything in the folder where it runs
      not held: `budget`
  read `issues`
A command can do everything that you can, also what is not in this list.
Keela cannot check that an agent keeps to this list. What it reads goes to whoever runs its model.
If it or its agents may write the settings of an agent, the files of Keela, or a folder of `PATH`, where it runs, it can run anything there.
"
        ),
        "{text}"
    );

    let json = build(&["main.keela", "--json"]);

    assert!(
        json.contains(
            "\"allows\":[\"ask `desk`, with the account and money of whoever runs it (fixer: runs `make test`,"
        ),
        "{json}"
    );
}

/// Nothing makes this agent end by itself.
#[test]
fn an_agent_that_does_not_listen_is_stopped() {
    let main = "agent fixer { targets = [desk], timeout = 1.seconds }\n\nallow { ask = [\"desk\"] }\n\nfn main() -> Result { print(ask fixer \"Hello\"?) }\n";
    let place = Place::new("agents-deaf", main);

    let deaf = "#!/bin/sh\ntrap '' TERM HUP INT\nwhile :; do echo . >> beats; sleep 0.05; done\n";

    fs::write(place.0.0.join("bin/desk"), deaf).unwrap();

    let (code, _, said) = place.run(&["run", "--allow"]);
    let length = || fs::metadata(place.0.0.join("beats")).unwrap().len();
    let before = length();

    assert_eq!(code, 1);

    assert!(
        said.contains("`fixer` took longer than its `timeout` of 1 second, and was stopped"),
        "{said}"
    );

    std::thread::sleep(std::time::Duration::from_millis(300));

    assert_eq!(length(), before);
}

/// Each of these was shown somewhere else, or as something that is held.
#[test]
fn what_was_shown_elsewhere_does_not_count() {
    let main = r#"agent fixer { targets = [desk, till], allow { run = ["git *"] } }

agent looker { targets = [till] }

allow { ask = ["desk", "till"] }

fn main() {
  for who in [
    fixer,
    looker,
    agent quick { targets = [till], allow { run = ["git *"] } },
  ] {
    print(ask who "Hello" else error { error.message })
  }
}
"#;

    let place = Place::new("agents-elsewhere", main);

    place.program("bin/till");

    let (code, text, said) = place.run(&["run", "--allow"]);
    let yet = "It is done";
    let top = "Write this agent at the top of a file, so that Keela can show it";

    assert_eq!(code, 0, "{text}{said}");

    assert_eq!(
        text,
        format!("{yet}\n{yet}\nnobody agreed that `quick` runs `git *` on Till. {top}\n")
    );

    let holding = r#"{"of":"agent","field":"budget"},{"of":"agent.deny","field":"run"}"#;
    let desk = plugin("desk", &asks("desk", &format!("{FEATURES},{holding}"), PROMISES));

    fs::write(place.0.0.join("desk.sh"), desk).unwrap();

    assert_eq!(place.run(&["target", "add", "desk.sh", "--allow"]).0, 0);

    place.write(
        r#"record Job { who: Agent }

agent fixer { targets = [desk], budget = 1.usd, allow { run = ["git *"] }, deny { run = ["git push"] } }

allow { ask = ["desk"] }

fn made(most: Usd) -> Agent {
  return agent maker { targets = [desk], budget = most, allow { run = ["git *"] }, deny { run = ["git push"] } }
}

fn main() {
  const job = Job { who = agent free { targets = [desk], allow { run = ["git *"] } } }

  for who in [fixer, made(0.5.usd), made(1000.usd), job.who] {
    print(ask who "Hello" else error { error.message })
  }
}
"#,
    );

    let (code, text, said) = place.run(&["run", "--allow"]);

    assert_eq!(code, 0, "{text}{said}");

    assert_eq!(
        text,
        format!(
            "{yet}\n{yet}\nnobody agreed that `maker` has a looser `budget` on Desk. {top}\nnobody agreed that `free` has a looser `budget` on Desk. {top}\n"
        )
    );
}

/// The line and what it allows are only there for a program that can come to such an agent.
#[test]
fn an_agent_made_later_is_shown_only_when_there_can_be_one() {
    let place = Place::new("agents-others", MAIN);

    let shows = |extra: &str, who: &str| {
        let main = MAIN.replace("[triager, fixer]", who);

        place.write(&format!("{extra}\n{main}"));

        let (code, text, said) = place.run(&["run"]);

        assert_eq!(code, 3, "{who}: {text}{said}");
        assert!(said.contains("triager: reads everything in `"), "{who}: {said}");

        said.contains("at any cost")
    };

    let made = "agent maker { targets = [desk] }";
    let never = "fn never() -> Agent { return triager with { model = \"x\" } }";
    let job = "record Job { who: Agent = agent made { targets = [desk] } }";

    for (extra, who) in [
        ("", "[triager]"),
        ("const all = { \"a\" = [fixer, triager] }", "all.get(\"a\") else [triager]"),
        ("fn same(who: Agent) -> Agent { return who }", "[same(triager)]"),
        (never, "[triager]"),
        (job, "[triager]"),
        (
            "record Job { name: String = \"x\" }\nconst job = Job {}",
            "[triager, fixer].filter(who => job.name == \"x\")",
        ),
        ("pub setup shop { targets = [desk], agents = [agent inner {}] }", "[triager]"),
    ] {
        assert!(!shows(extra, who), "{extra}: {who}");
    }

    for (extra, who) in [
        ("", format!("[triager, {made}]")),
        ("", "[triager with { model = optional(\"x\") }]".to_owned()),
        (never, "[triager, never()]".to_owned()),
        (job, "[triager, Job {}.who]".to_owned()),
        (
            "record Job { who: Agent }\nconst job = Job { who = fixer }",
            "[triager, job.who]".to_owned(),
        ),
        (
            "record Job { who: Agent }\nrecord Plan { jobs: List<Job> }\nconst plan = Plan { jobs = [Job { who = fixer }] }",
            "[triager, (plan.jobs.first() else Job { who = triager }).who]".to_owned(),
        ),
        (
            "fn makes() -> Agent { return agent maker { targets = [desk] } }\nconst make = makes",
            "[triager, make()]".to_owned(),
        ),
        (
            "fn given(who: Agent = agent maker { targets = [desk] }) -> Agent { return who }",
            "[triager, given()]".to_owned(),
        ),
    ] {
        assert!(shows(extra, &who), "{extra}: {who}");
    }
}

#[test]
fn a_question_that_nobody_reads_is_refused() {
    let desk = plugin(
        "desk",
        &asks("desk", &format!(r#"{FEATURES},{{"of":"agent.deny","field":"run"}}"#), PROMISES),
    );

    let place = Place::new("agents-long", MAIN);

    fs::write(place.0.0.join("desk.sh"), desk).unwrap();

    assert_eq!(place.run(&["target", "add", "desk.sh", "--allow"]).0, 0);

    let refusals = |count: usize| {
        let refusals: Vec<_> = (0..count).map(|number| format!("\"never {number}\"")).collect();

        MAIN.replace(
            "  budget = optional(1.usd)\n",
            &format!("  deny {{ run = [{}] }}\n", refusals.join(", ")),
        )
    };

    assert!(place.mistakes(&refusals(400)).contains(
        "main.keela:9:1: 400 entries limit this agent, and nobody reads more than 30 before agreeing [K604]"
    ));

    assert!(place.mistakes(&refusals(31)).contains("31 entries limit this agent"));

    place.write(&refusals(30));

    assert_eq!(place.run(&["check"]).0, 0);

    // Each of these is short enough, and all of them are not.
    let many: Vec<_> = (0..20).map(|number| format!("\"{number:0150}\"")).collect();

    let crowd = format!(
        "const crowd = for number in 1 to 40 {{ agent \"a{{number}}\" {{ targets = [desk], allow {{ write = [{}] }} }} }}\n",
        many.join(", ")
    );

    let found = place.mistakes(&format!("{crowd}{}", MAIN.replace("[triager, fixer]", "crowd")));

    assert!(found.contains("nobody reads more than 5000 before agreeing [K603]"), "{found}");

    // The files of a program count, too.
    let paths: Vec<_> = (0..1000).map(|number| format!("\"notes/{number}\"")).collect();

    place.write(&MAIN.replace("\"issues\"", &paths.join(", ")));

    let (code, _, said) = place.run(&["run"]);

    assert_eq!(code, 3);
    assert!(said.contains("is too long for a question"), "{said}");
    assert!(said.len() < 1000, "{said}");
}

/// What runs commands is read first, also when its target is named last.
#[test]
fn what_is_dangerous_comes_first() {
    let main = r#"agent looker { targets = [desk] }
agent runner { targets = [till], allow { run = ["make"] } }

allow { ask = ["desk", "till"] }

fn main() { for who in [looker, runner] { print(ask who "Hello" else "") } }
"#;

    let place = Place::new("agents-order", main);

    place.program("bin/till");

    let (_, _, said) = place.run(&["run"]);
    let at = |text: &str| said.find(text).unwrap_or_else(|| panic!("no {text}: {said}"));

    assert!(at("runner: runs `make`") < at("looker: reads"), "{said}");
}

/// Whatever a program or an agent can put there runs later, although no list names a command.
#[test]
fn what_can_make_something_run_is_said_first() {
    use std::os::unix::fs::symlink;

    let place = Place::new("agents-exposed", MAIN);
    let folder = place.0.0.canonicalize().unwrap();
    let home = folder.join(".cache");

    for inside in [".cache/.desk/hooks", "dotfiles", "tools", "real"] {
        fs::create_dir_all(folder.join(inside)).unwrap();
    }

    // The agent, its settings, and a helper are somewhere else than they seem to be.
    fs::rename(folder.join("bin/desk"), folder.join("real/desk")).unwrap();
    fs::write(folder.join("dotfiles/desk.json"), "{}").unwrap();

    symlink("../real/desk", folder.join("bin/desk")).unwrap();
    symlink("../../dotfiles/desk.json", home.join(".desk/settings.json")).unwrap();
    symlink("bin", folder.join("link")).unwrap();

    // Links lead on, and a program is often only the start of what lies beside it.
    fs::create_dir_all(home.join(".desk/skills/deep")).unwrap();
    symlink("../../../../linked", home.join(".desk/skills/deep/link")).unwrap();
    fs::create_dir_all(folder.join("linked")).unwrap();

    let programs = format!("a program in `{}`", folder.join("bin").display());
    let settings = "the settings of Desk".to_owned();

    let said = |write: &str| {
        let write = write.replace("HOME", home.to_str().unwrap());

        place.write(&MAIN.replace("  ask =", &format!("  write = [\"{write}\"]\n  ask =")));

        let (code, _, said) = place.run(&["run"]);

        assert_eq!(code, 3, "{said}");
        said
    };

    // Where Keela keeps its plugins is a matter of the system.
    let data = if cfg!(target_os = "macos") {
        "HOME/Library/Application Support/keela"
    } else {
        "HOME/keela"
    };

    let caches = if cfg!(target_os = "macos") { "HOME/Library/Caches/keela" } else { "HOME/keela" };

    let plugins = "the plugins of Keela".to_owned();
    let records = "what Keela remembers of its changes".to_owned();
    let agreements = "what you agreed to".to_owned();

    for (write, wanted) in [
        ("HOME/.desk", &settings),
        ("HOME/.desk/hooks/new", &settings),
        ("HOME/.DESK", &settings),
        ("dotfiles", &settings),
        ("bin", &programs),
        ("bin/new", &programs),
        ("link", &programs),
        ("real", &programs),
        ("real/lib", &programs),
        ("linked", &settings),
        ("HOME/.desk.json", &settings),
        ("HOME/.config/desk/new", &settings),
        ("HOME/.config", &settings),
        (".deskhooks/run.sh", &settings),
        ("../.deskhooks", &settings),
        (&format!("{data}/targets"), &plugins),
        (&format!("{data}/targets/new"), &plugins),
        (&format!("{data}/state/new.copy"), &records),
        (&format!("{caches}/programs"), &agreements),
        (&format!("{caches}/programs/new.keela-agreed"), &agreements),
        (&format!("{caches}/calls/new"), &agreements),
    ] {
        let said = said(write);

        let line = format!(
            "with your account and money (this program can run anything as you, because it can change {wanted}; fixer: "
        );

        assert!(said.contains(&line), "{write}: {said}");
    }

    let all = said("..");

    assert!(
        all.contains(&format!(
            "can change {settings}, {plugins}, {records}, {agreements}, and {programs}"
        )),
        "{all}"
    );

    let near = format!("{data}/new");

    for write in ["notes", "bin/data/inside", "HOME/.desks", "HOME/.config/other", &near] {
        let said = said(write);

        assert!(!said.contains("can run anything"), "{write}: {said}");
    }

    // A program that asks nobody can also answer for another one.
    let main = format!("allow {{ write = [\"{caches}/programs/new\"] }}\n\nfn main() {{}}\n");

    place.write(&main.replace("HOME", home.to_str().unwrap()));

    let (code, _, said) = place.run(&["run"]);

    assert_eq!(code, 3, "{said}");

    assert!(
        said.contains(&format!(
            "wants to run anything as you, because it can change {agreements}, write and remove"
        )),
        "{said}"
    );

    // Neither does an agent hide it that is not here.
    let main = main.replace("allow {", "allow { ask = [\"desk\"],");

    place.write(&main.replace("HOME", home.to_str().unwrap()));

    let (code, _, said) = place.run_with("nothing", &["run"]);

    assert_eq!(code, 3, "{said}");
    assert!(said.contains("which cannot be asked now"), "{said}");

    assert!(
        said.contains(&format!("can run anything as you, because it can change {agreements}")),
        "{said}"
    );

    // An agent that may write there can do the same, also with a pattern.
    for (write, wanted) in [("HOME/.des?/x", &settings), ("[.]deskhooks/x", &settings)] {
        let write = write.replace("HOME", home.to_str().unwrap());

        place.write(&MAIN.replace("\"src\"", &format!("\"{write}\"")));

        let (_, _, said) = place.run(&["run"]);

        assert!(said.contains("(`fixer` can run anything as you, because"), "{write}: {said}");
        assert!(said.contains(wanted), "{write}: {said}");
    }

    place.write(&MAIN.replace("\"src\"", "\"bin/**\""));

    let (_, _, said) = place.run(&["run"]);

    assert!(
        said.contains(&format!(
            "(`fixer` can run anything as you, because it can change {programs}; "
        )),
        "{said}"
    );
}

/// Somebody who agreed did so while nothing of that ran.
#[cfg(target_os = "linux")]
#[test]
fn a_folder_that_programs_come_from_later_asks_again() {
    let main = MAIN
        .replace("  ask =", "  write = [\"later\"]\n  ask =")
        .replace("run = [\"make test\"], ", "");

    let place = Place::new("agents-path", &main);

    let first = place.shown("bin", "y\n");

    assert!(!first.contains("can run anything"), "{first}");
    assert!(!first.contains("A command can do everything"), "{first}");
    assert_eq!(place.run(&["run"]).0, 0);

    let second = place.shown("bin:later", "\n");
    let first = second.find("\n    this program can run anything as you").expect(&second);

    assert!(first < second.find("fixer: ").unwrap(), "{second}");
    assert!(second.contains("A command can do everything"), "{second}");
}

/// An answer can hold what moves the cursor, and hide what stands before it.
#[cfg(target_os = "linux")]
#[test]
fn a_terminal_shows_nothing_that_would_change_it() {
    let folder = Folder::new(
        "terminal-text",
        &[("main.keela", "fn main() { print(\"one\\u{1b}[2Jtwo\\tthree\\nfour\\u{202e}\") }\n")],
    );

    let shown = super::in_terminal(&folder, &["run"], "");

    assert!(shown.contains("one\u{fffd}[2Jtwo\tthree\nfour\u{fffd}\n"), "{shown:?}");

    // Whatever reads a file or a pipe gets the text itself.

    assert_eq!(folder.run(&["run"]).1, "one\u{1b}[2Jtwo\tthree\nfour\u{202e}\n");
}

/// The agent would work and cost money, and then the answer would fail.
#[test]
fn an_answer_with_a_type_is_refused_before_anything_starts() {
    let place = Place::new("agents-typed", MAIN);
    let wanted = "an agent can only answer with a text for now [K311]";

    let typed = "record Label { name: String }\nfn label(who: Agent) -> Result<Label> { return ask who \"Hello\" as Label }\n";

    // Nothing asks for it.
    place.write(&format!("{typed}{MAIN}"));

    assert_eq!(place.run(&["check"]).0, 0);

    let main = MAIN.replace("{ about(who) }", "{ print(label(who)?.name) }");

    let found =
        place.mistakes(&format!("{typed}{main}").replace("fn main()", "fn main() -> Result"));

    assert!(found.contains(wanted), "{found}");
    assert!(!place.0.0.join("started").exists());
}

#[test]
fn an_amount_below_zero_stops_the_program() {
    let main = r#"agent fixer { targets = [desk], budget = optional(1.usd) }

allow { ask = ["desk"] }

fn main() {
  const spent = 6.usd

  print("before")
  print(ask (fixer with { budget = optional(1.usd - spent) }) "Hello" else "")
}
"#;

    let place = Place::new("agents-below", main);
    let (code, text, said) = place.run(&["run", "--allow"]);
    let all = format!("{text}{said}");

    assert_eq!(code, 1, "{all}");
    assert!(all.contains("`budget` has to be more than nothing, and this is -5.00 USD"), "{all}");
}
