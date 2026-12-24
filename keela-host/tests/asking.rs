//! A built program gives work to an agent that asks no model. It is another process, because where the plugin and the
//! agent are depends on the environment.

use std::collections::HashMap;
use std::env::consts::EXE_SUFFIX;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use keela_compiler::{compile, setup};
#[cfg(unix)]
use keela_host::checksum;
use keela_host::{Candidate, System, Targets};
use keela_types::{Project, checked};

const RUNTIME: &str = env!("CARGO_BIN_EXE_keela-runtime");

/// Held while a test writes or starts an executable, because Linux refuses to run a file that anyone has open for
/// writing, and a process that starts in between inherits it.
static STARTING: Mutex<()> = Mutex::new(());

const CLERK: &str = r#"agent clerk {
  targets = [paper]
  instructions = "Be short."
  tools = [read]
}

fn tell(agent: Agent, prompt: String) {
  print(ask agent prompt else error { error.message })
}
"#;

/// A computer with a plugin, its agent, and one program.
struct Place(PathBuf);

impl Place {
    fn new(name: &str, main: &str) -> Self {
        Self::with(name, "allow { ask = [\"paper\"] }", main)
    }

    fn with(name: &str, allow: &str, main: &str) -> Self {
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("asking-{name}"));
        let _ = fs::remove_dir_all(&folder);

        for inside in ["bin", "home", "tmp", "work"] {
            fs::create_dir_all(folder.join(inside)).unwrap();
        }

        let place = Self(folder.canonicalize().unwrap());
        let _guard = STARTING.lock().unwrap_or_else(PoisonError::into_inner);

        fs::copy(env!("CARGO_BIN_EXE_keela-paper-agent"), place.agent()).unwrap();

        let paper = Candidate::read(Path::new(env!("CARGO_BIN_EXE_keela-paper"))).unwrap();

        let (installed, _) =
            Targets::in_folder(place.targets_folder()).install(&paper, |_, _| true).unwrap();

        let files = HashMap::from([("main".to_owned(), format!("{CLERK}\n{allow}\n\n{main}"))]);

        let project =
            Project::load(&files, "main").unwrap().for_targets(vec![installed.description]);

        let checked = checked(&project).unwrap();
        let mut compiled = compile(&checked).unwrap();

        compiled.show(setup(&checked).unwrap().unwrap().grants(&checked).unwrap().0);

        let program = compiled.build(System::here().unwrap()).unwrap();

        // A copy keeps the permission to run.
        fs::copy(RUNTIME, place.program()).unwrap();

        let packed = keela_host::pack(&fs::read(RUNTIME).unwrap(), &program).unwrap();

        fs::write(place.program(), packed).unwrap();

        place
    }

    fn agent(&self) -> PathBuf {
        self.0.join(format!("bin/paper{EXE_SUFFIX}"))
    }

    fn program(&self) -> PathBuf {
        self.0.join(format!("program{EXE_SUFFIX}"))
    }

    fn targets_folder(&self) -> PathBuf {
        let data = if cfg!(target_os = "macos") { "Library/Application Support/" } else { "" };

        self.0.join(format!("home/{data}keela/targets"))
    }

    fn command(&self) -> Command {
        let mut command = Command::new(self.program());
        let home = self.0.join("home");

        command.current_dir(self.0.join("work")).env("PATH", self.0.join("bin"));

        for name in ["HOME", "USERPROFILE", "LOCALAPPDATA", "XDG_DATA_HOME", "XDG_CACHE_HOME"] {
            command.env(name, &home);
        }

        for name in ["TMPDIR", "TEMP", "TMP"] {
            command.env(name, self.0.join("tmp"));
        }

        command
            .env("MY_API_KEY", "abc")
            .env("PAPER_KEY", "a-long-key-of-paper")
            .env("https_proxy", "http://localhost:1");

        command
    }

    /// What the program prints, line by line. In the end, no file of a call is left.
    fn run(&self) -> Vec<String> {
        self.run_as(self.command())
    }

    fn run_as(&self, mut command: Command) -> Vec<String> {
        let started = {
            let _guard = STARTING.lock().unwrap_or_else(PoisonError::into_inner);

            command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap()
        };

        let output = started.wait_with_output().unwrap();

        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));

        self.is_tidy();

        String::from_utf8(output.stdout).unwrap().lines().map(str::to_owned).collect()
    }

    fn is_tidy(&self) {
        let folders = [self.0.join("tmp"), self.calls()];

        let files = folders
            .iter()
            .flat_map(|folder| fs::read_dir(folder).into_iter().flatten())
            .map(|file| file.unwrap().file_name());

        // A run that measures coverage leaves its own file, because a plugin does not get to know a better place.
        let left: Vec<_> =
            files.filter(|name| !name.to_string_lossy().ends_with(".profraw")).collect();

        assert!(left.is_empty(), "{left:?}");
    }

    /// Where the files of a call are when the program can reach the folder for temporary ones.
    fn calls(&self) -> PathBuf {
        let caches = if cfg!(target_os = "macos") { "Library/Caches/" } else { "" };

        self.0.join(format!("home/{caches}keela/calls"))
    }

    /// Whether whatever makes this file longer has ended.
    fn is_still(&self, file: &str) -> bool {
        let length = || fs::metadata(self.0.join("work").join(file)).unwrap().len();
        let before = length();

        thread::sleep(Duration::from_millis(300));

        before > 0 && length() == before
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A path as an agent gets it. Everything here has the long form of Windows.
fn plain(path: &Path) -> PathBuf {
    path.to_str().unwrap().trim_start_matches(r"\\?\").into()
}

#[cfg(unix)]
fn waits_for(what: &str, is_there: impl Fn() -> bool) {
    let start = Instant::now();

    while !is_there() {
        assert!(start.elapsed().as_secs() < 30, "{what}");

        thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn an_agent_works_and_answers() {
    let place = Place::new(
        "works",
        r#"fn main() {
  tell(clerk, "What does this do?")
  tell(clerk, "Fail")
  tell(clerk, "Betray")
  tell(clerk, "Refuse")
  tell(clerk, "Lengthen")
  tell(clerk, "Repeat")
  tell(clerk, "Inventory")
}
"#,
    );

    let lines = place.run();

    assert_eq!(lines[0], "Be short. | read | What does this do?");
    assert_eq!(lines[1], "`clerk` gave no answer: the paper is wet");

    let work = place.0.join("work").canonicalize().unwrap();

    assert_eq!(
        lines[2],
        "the answer of `clerk` has the value of `PAPER_KEY` in it, so nobody gets it"
    );

    assert_eq!(lines[3], "`clerk` gave no answer: the value of PAPER_KEY is no key");

    assert!(lines[4].ends_with("xxxthe value ..."), "{}", lines[4]);
    assert!(lines[5].contains("it ended without an answer"), "{}", lines[5]);
    assert!(lines[5].contains(r#"{"repeat":"the value of PAPER_KEY"}"#), "{}", lines[5]);
    assert!(!lines.iter().any(|line| line.contains("a-long")), "{lines:?}");

    // Windows writes a whole path in a way that many programs cannot use, so no agent gets that.

    assert_eq!(lines[6], format!("in {}", plain(&work).display()));
    assert!(!lines.iter().any(|line| line.contains(r"\\?\")), "{lines:?}");

    for wanted in [
        format!("looks for programs in {}", plain(&place.0.join("bin")).display()),
        format!("runs as {}", plain(&place.agent()).display()),
        format!("keeps files in {}", plain(&place.0.join("tmp")).display()),
        format!("keeps files in {}", plain(&place.0.join("home")).display()),
    ] {
        assert!(lines.contains(&wanted), "{wanted}: {lines:?}");
    }

    let has =
        |name: &str| lines.iter().any(|line| line.eq_ignore_ascii_case(&format!("has {name}")));

    // The prompt and the instructions are in none of the arguments.
    let gets: Vec<_> = lines.iter().filter_map(|line| line.strip_prefix("gets ")).collect();

    assert_eq!(gets[..4], ["ask", "--tools", "read", "--role"]);
    assert!(gets[4].ends_with("role.md") && gets.len() == 5, "{gets:?}");
    assert!(!Path::new(gets[4]).exists());

    assert!(
        has("PATH") && has("PAPER_KEY") && has("HTTPS_PROXY") && !has("MY_API_KEY"),
        "{lines:?}"
    );

    if cfg!(unix) {
        assert_eq!(lines.last().unwrap(), "modes 700 600");
    }
}

#[test]
fn an_agent_that_takes_too_long_is_stopped() {
    let place = Place::new(
        "slow",
        r#"fn main() {
  const quick = clerk with { timeout = 1.seconds }

  tell(quick, "Wait beats")
  tell(quick, "Chatter")
}
"#,
    );

    let start = Instant::now();

    let wanted = "`clerk` took longer than its `timeout` of 1 second, and was stopped. What it did until then stays";

    assert_eq!(place.run(), [wanted; 2]);
    assert!(place.is_still("beats"));
    assert!(start.elapsed().as_secs() < 25, "{:?}", start.elapsed());
}

#[test]
fn nothing_that_an_agent_started_stays() {
    let place = Place::new(
        "left",
        r#"fn main() {
  tell(clerk, "Leave left")
  tell(clerk, "Hide hidden")
}
"#,
    );

    assert_eq!(place.run(), ["left", "hidden"]);
    assert!(place.is_still("left"));
    assert!(place.is_still("hidden"));
}

#[test]
fn what_an_agent_writes_is_bounded_and_not_trusted() {
    let place = Place::new(
        "writes",
        r#"fn main() {
  tell(clerk, "Flood")
  tell(clerk, "Garble")
}
"#,
    );

    assert_eq!(
        place.run(),
        [
            "`clerk` wrote more than 4 MB, and was stopped. What it did until then stays",
            "cannot read what `clerk` wrote: it is not text"
        ]
    );
}

#[test]
fn only_so_many_agents_work_at_once() {
    let place = Place::new(
        "many",
        r#"fn main() {
  parallel for number in 1 to 10 { tell(clerk, "Count at-once") }
}
"#,
    );

    fs::create_dir(place.0.join("work/at-once")).unwrap();

    let counts: Vec<usize> = place.run().iter().map(|line| line.parse().unwrap()).collect();

    assert_eq!(counts.len(), 10);
    assert!(counts.iter().all(|count| *count <= 4), "{counts:?}");
}

/// Somebody agreed to an agent in its place, and to the plugin as it was.
#[cfg(unix)]
#[test]
fn only_an_update_can_change_what_is_asked() {
    let main =
        "fn main() { for prompt in [\"Replace FILE\", \"Hello\"] { tell(clerk, prompt) } }\n";

    // An agent updates itself often.
    let place = Place::new("updated", &main.replace("FILE", "../bin/paper"));

    assert_eq!(place.run(), ["replaced", "Be short. | read | Hello"]);

    // Nobody can read the answer once the plugin is another one.
    let plugin = checksum(&fs::read(env!("CARGO_BIN_EXE_keela-paper")).unwrap());
    let main = main.replace("FILE", &format!("targets/{plugin}"));
    let place = Place::new("replaced-plugin", &main);

    // A prompt has no room for the blanks in the real path.
    std::os::unix::fs::symlink(place.targets_folder(), place.0.join("work/targets")).unwrap();

    let wanted = "cannot ask `clerk`: the plugin for `paper` is not what you installed any more. Install it again";

    assert_eq!(place.run(), [wanted; 2]);
}

const INVENTORY: &str = "fn main() { tell(clerk, \"Inventory\") }\n";

/// A folder without a whole path would be another one for each folder that an agent works in.
#[test]
fn an_agent_finds_programs_only_in_whole_folders() {
    let place = Place::new("folders", INVENTORY);
    let mut command = place.command();

    let bin = place.0.join("bin");
    let folders = ["".into(), "tools".into(), bin.clone(), "./more".into()];

    command.env("PATH", std::env::join_paths::<_, &PathBuf>(&folders).unwrap());

    let lines = place.run_as(command);
    let found = lines.iter().filter_map(|line| line.strip_prefix("looks for programs in "));

    assert_eq!(found.collect::<Vec<_>>(), [plain(&bin).to_str().unwrap()]);

    let is_told = lines.iter().any(|line| line == "has NoDefaultCurrentDirectoryInExePath");

    assert_eq!(is_told, cfg!(windows), "{lines:?}");
}

#[cfg(unix)]
#[test]
fn an_agent_holds_nothing_that_was_left_open() {
    let place = Place::new("handles", INVENTORY);
    let known = place.command();
    let mut command = Command::new("/bin/sh");

    command.args(["-c", "exec \"$0\" 7</dev/null"]).arg(place.program());
    command.current_dir(place.0.join("work"));

    for (name, value) in known.get_envs() {
        command.env(name, value.unwrap_or_default());
    }

    let lines = place.run_as(command);

    assert!(!lines.iter().any(|line| line.starts_with("holds")), "{lines:?}");
}

/// What an agent has to know could be changed before it reads that.
#[test]
fn a_program_cannot_reach_the_files_of_a_call() {
    let role = |lines: &[String]| {
        let mut arguments = lines.iter().filter_map(|line| line.strip_prefix("gets "));

        PathBuf::from(arguments.next_back().unwrap())
    };

    let near = Place::new("near", INVENTORY);

    assert!(role(&near.run()).starts_with(plain(&near.0.join("tmp"))));

    for (number, (access, folder)) in
        [("write", "../tmp"), ("read", "../tmp"), ("write", "../TMP"), ("read", "link")]
            .into_iter()
            .enumerate()
    {
        let allow = format!("allow {{ ask = [\"paper\"], {access} = [\"{folder}\"] }}");

        let place = Place::with(&format!("reached-{number}"), &allow, INVENTORY);

        if folder == "link" {
            #[cfg(unix)]
            std::os::unix::fs::symlink("../tmp", place.0.join("work/link")).unwrap();

            #[cfg(not(unix))]
            continue;
        }

        let role = role(&place.run());

        assert!(role.starts_with(plain(&place.calls())), "{folder}: {}", role.display());
    }

    // An agent that may write there could change what another one has to know.
    let other =
        "agent other { targets = [paper], tools = [], allow { write = [\"../tmp/*.md\"] } }";

    let main = format!(
        "{other}\n\n{}",
        INVENTORY.replace("fn main() {", "fn main() {\n  tell(other, \"Hello\")\n")
    );

    let place = Place::new("reached-agent", &main);
    let lines = place.run();
    let mut roles = lines.iter().filter(|line| line.ends_with("role.md"));

    assert_eq!(roles.clone().count(), 1, "{lines:?}");
    assert!(roles.all(|line| line.contains(plain(&place.calls()).to_str().unwrap())), "{lines:?}");

    // A pattern can mean every folder beside it.
    let every = Place::new("reached-pattern", &main.replace("../tmp/*.md", "../t?p"));
    let all = Place::with("all", "allow { ask = [\"paper\"], write = [\"..\"] }", INVENTORY);

    for place in [every, all] {
        let lines = place.run();

        assert_eq!(
            lines.last().unwrap(),
            "cannot ask `clerk`: this program may read or write every folder where Keela could keep what its agent has to know. Name less in `read` and `write`"
        );
    }
}

/// For some agents the closer of two paths counts, so what a denial closes must not reach them as allowed.
#[test]
fn a_denial_of_an_agent_wins_before_it_starts() {
    let main = r#"agent torn {
  targets = [paper]
  tools = [read]
  allow { write = ["sub/keys/a"] }
  deny { read = ["./sub/keys"] }
}

agent shut {
  targets = [paper]
  tools = [read]
  deny { read = ["../work"] }
}

fn main() {
  tell(torn, "Count starts")
  tell(shut, "Count starts")
}
"#;

    let place = Place::with("torn", "allow { ask = [\"paper\"], write = [\"sub\"] }", main);

    assert_eq!(
        place.run(),
        [
            "cannot ask `torn`: its `allow` opens \"sub/keys/a\", and its `deny` closes that. Take one of them out",
            "cannot ask `shut`: its `deny` closes the folder of the work",
        ]
    );

    assert!(!place.0.join("work/starts").exists());
}

/// Somebody who ends the program ends everything, and nothing of it stays.
#[cfg(unix)]
#[test]
fn an_agent_ends_with_the_program() {
    let main = r#"fn main() {
  parallel for prompt in ["Wait waits", "Leave left", "Wait too"] { tell(clerk, prompt) }
}
"#;

    let place = Place::new("ended", main);

    let start = |place: &Place| {
        let _guard = STARTING.lock().unwrap_or_else(PoisonError::into_inner);

        place.command().stdout(Stdio::null()).spawn().unwrap()
    };

    let end = |place: &Place, signal: &str| {
        let mut running = start(place);

        waits_for("nobody works", || {
            ["waits", "left", "too"].iter().all(|file| place.0.join("work").join(file).exists())
        });

        let id = running.id().to_string();

        assert!(Command::new("kill").args([signal, &id]).status().unwrap().success());
        assert!(!running.wait().unwrap().success());
    };

    end(&place, "-TERM");

    for file in ["waits", "left", "too"] {
        assert!(place.is_still(file), "{file}");
    }

    place.is_tidy();

    // Nobody can listen to this one, and Linux tells the agent itself.
    if cfg!(target_os = "linux") {
        let place = Place::new("killed", main);

        end(&place, "-KILL");

        assert!(place.is_still("waits"));
        assert!(place.is_still("too"));
    }
}

/// What an agent says is compared with the type, whatever its plugin and the schema promise.
#[test]
fn an_answer_with_a_type_is_a_value_or_a_reason() {
    let main = r#"enum Verdict { approve, reject }
record Problem { line: Int, text: String }

record Review {
  verdict: Verdict
  problems: List<Problem> = []
  score: Option<Decimal>
  labels: Map<String, Int> = {}
  next: Option<Review> = none
}

fn review(prompt: String) {
  const given = ask clerk prompt as Review else error {
    print(error.message)
    return
  }

  const score = given.score else 0.5

  print("{given.verdict} {given.problems.length()} {score} {given.next == none}")
}

fn numbers(prompt: String) {
  const given = ask clerk prompt as List<Int> else error {
    print(error.message)
    return
  }

  print(given.length())
}

fn main() -> Result {
  for answer in files.read("answers.txt")?.lines() { review("Say {answer}") }

  numbers("Say \{\"answer\":[1,2]\}")
  numbers("Say \{\"answer\":[1,\"2\"]\}")
  numbers("Say [1]")
  print(ask clerk "Hello" as String?)
}
"#;

    let cases = [
        (r#"{"verdict":"approve","score":null}"#, "approve 0 0.5 true"),
        (
            r#"{"verdict":"reject","problems":[{"line":3.0,"text":"a"}],"score":0.1,"labels":{"a":1}}"#,
            "reject 1 0.1 true",
        ),
        (r#"{"verdict":"approve","next":{"verdict":"reject"}}"#, "approve 0 0.5 false"),
        (
            r#"{"verdict":"approve","score":0.1234567890123456789012345678}"#,
            "approve 0 0.1234567890123456789012345678 true",
        ),
        ("{}", "`verdict` is missing"),
        ("[]", "it is a list, and a Review was expected"),
        (r#"{"verdict":"maybe SECRET"}"#, "`verdict` is no value of `Verdict`"),
        (r#"{"verdict":null}"#, "`verdict` is null, and a Verdict was expected"),
        (r#"{"verdict":"approve","SECRET":1}"#, "it has a field that `Review` does not have"),
        (r#"{"verdict":"approve","verdict":"reject"}"#, "it has the same name twice"),
        (
            r#"{"verdict":"approve","problems":[{"line":1,"text":"a"},{"line":1.5,"text":"a"}]}"#,
            "`problems[1].line` is a number that no Int can be",
        ),
        (
            r#"{"verdict":"approve","problems":[{"line":9223372036854775808,"text":"a"}]}"#,
            "`problems[0].line` is a number that no Int can be",
        ),
        (
            r#"{"verdict":"approve","problems":[{"line":"1","text":"a"}]}"#,
            "`problems[0].line` is a text, and an Int was expected",
        ),
        (r#"{"verdict":"approve","problems":[{"line":1}]}"#, "`problems[0].text` is missing"),
        (
            r#"{"verdict":"approve","problems":null}"#,
            "`problems` is null, and a List<Problem> was expected",
        ),
        (
            r#"{"verdict":"approve","score":0.12345678901234567890123456789}"#,
            "`score` has more digits than a Decimal can have",
        ),
        (
            r#"{"verdict":"approve","labels":{"SECRET":true}}"#,
            "`labels[...]` is true or false, and an Int was expected",
        ),
        (r#"{"verdict":"approve","next":{}}"#, "`next.verdict` is missing"),
    ];

    let place = Place::with("typed", "allow { ask = [\"paper\"], read = [\".\"] }", main);

    let deep = format!(
        "{}{{\"verdict\":\"approve\"}}{}",
        r#"{"verdict":"approve","next":"#.repeat(64),
        "}".repeat(64)
    );

    let answers: Vec<_> = cases.iter().map(|(answer, _)| *answer).chain([&*deep]).collect();

    fs::write(place.0.join("work/answers.txt"), answers.join("\n")).unwrap();

    let lines = place.run();

    for ((answer, wanted), line) in cases.iter().zip(&lines) {
        let line = line.strip_prefix("`clerk` gave no `Review`: ").unwrap_or(line);

        assert_eq!(line, *wanted, "{answer}");
    }

    let rest = &lines[cases.len()..];

    assert!(rest[0].ends_with("is inside of more than 64 other values"), "{rest:?}");

    assert_eq!(
        rest[1..],
        [
            "2",
            "`clerk` gave no `List<Int>`: `[1]` is a text, and an Int was expected",
            "`clerk` gave no `List<Int>`: it is a list, and an object with the field `answer` was expected",
            "Be short. | read | Hello",
        ]
    );
}

#[test]
fn a_default_that_fails_does_so_before_the_agent_starts() {
    let place = Place::new(
        "default",
        r#"record Score { points: Int = 1 / zero(), why: String }

fn zero() -> Int { return 0 }

fn main() {
  const score = ask clerk "Count starts" as Score else error {
    print(error.message)
    return
  }

  print(score.why)
}
"#,
    );

    let output = place.command().output().unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);

    assert!(!output.status.success());
    assert!(errors.contains("zero"), "{errors}");
    assert!(!place.0.join("work/starts").exists());
}

/// The plugin gets what the type says, and nothing that it could guess wrong.
#[test]
fn a_type_becomes_a_schema() {
    let place = Place::new(
        "schema",
        r#"enum Verdict { approve, reject }
record Note { text: String, more: List<Note> = [] }

record Review {
  verdict: Verdict
  score: Decimal
  why: Option<String>
  first: Note
  sure: Bool = true
  labels: Map<String, Int>
  rest: Any
}

fn main() {
  const review = ask clerk "Schema" as Review else error {
    print(error.message)
    return
  }

  print(review.verdict)
}
"#,
    );

    assert_eq!(place.run(), ["`clerk` gave no answer: it is in a file"]);

    let schema = fs::read(place.0.join("work/schema.json")).unwrap();
    let schema: serde_json::Value = serde_json::from_slice(&schema).unwrap();

    assert_eq!(
        schema,
        serde_json::json!({
            "type": "object",
            "properties": {
                "verdict": { "type": "string", "enum": ["approve", "reject"] },
                "score": { "type": "number" },
                "why": { "anyOf": [{ "type": "string" }, { "type": "null" }] },
                "first": { "$ref": "#/$defs/Note" },
                "sure": { "type": "boolean" },
                "labels": { "type": "object", "additionalProperties": { "type": "integer" } },
                "rest": {}
            },
            "required": ["verdict", "score", "first", "labels", "rest"],
            "additionalProperties": false,
            "$defs": {
                "Note": {
                    "type": "object",
                    "properties": {
                        "text": { "type": "string" },
                        "more": { "type": "array", "items": { "$ref": "#/$defs/Note" } }
                    },
                    "required": ["text"],
                    "additionalProperties": false
                }
            }
        })
    );
}
