//! A plugin for a target that does not exist: an agent that works from files on paper.
//!
//! It is the shortest one that is complete, to begin another one from. Its files are in `.paper/`.
//! With `--broken NAME`, it does something that no plugin may do, for the tests.

use std::collections::BTreeMap;
use std::io::{self, Write};
use std::process::ExitCode;
use std::time::Duration;

use keela_target::{
    Answer, Answered, Asked, Block, Command, Description, Does, Envelope, Existing, Export,
    Feature, Format, Hiding, Left, Location, Output, PROTOCOL, Proposal, Question, Ran, Refusal,
    Refused, Scope, Setting, Stands, Step, Takes, Target, Took, Value, Word, is_name, serve,
};

struct Paper;

const FOLDER: &str = ".paper/";
const SHARED: &str = ".paper/settings.json";
/// What the agent reads instead of the shared file, on the computer of somebody who has it.
const MINE: &str = ".paper/settings.mine.json";

impl Target for Paper {
    fn describe(&self) -> Description {
        let feature = |of: &str, field: &str| Feature {
            of: of.to_owned(),
            field: field.to_owned(),
            words: None,
            scope: None,
        };

        let place = |scope| Location { scope, path: FOLDER.to_owned() };

        Description {
            name: "paper".to_owned(),
            title: "Paper".to_owned(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            features: vec![
                feature("agent", "description"),
                feature("agent", "instructions"),
                feature("agent", "mcp"),
                feature("mcp", "run"),
                feature("mcp", "environment"),
            ],
            options: Vec::new(),
            places: vec![place(Scope::Project), place(Scope::Home)],
            reads: vec![place(Scope::Project), place(Scope::Home)],
            hiding: [Scope::Project, Scope::Home].map(hiding).into(),
            locks: Vec::new(),
            programs: vec!["paper".to_owned()],
            takes: Some(takes()),
            install: None,
            by_hand: None,
            moved_by: Vec::new(),
        }
    }

    fn export(&self, _: Scope, files: &[Existing]) -> Result<Export, String> {
        let mut export = Export::default();

        for file in files {
            let name = file.path.strip_prefix(FOLDER).and_then(|name| name.strip_suffix(".md"));

            match name {
                Some(name) if is_name(name) => export.blocks.push(agent(name, &file.text)),

                Some(_) => export.left.push(Left {
                    what: file.path.clone(),
                    why: "no agent can have this name".to_owned(),
                }),

                None => export.left.push(Left {
                    what: file.path.clone(),
                    why: "only the agents are read".to_owned(),
                }),
            }
        }

        Ok(export)
    }

    fn write(&self, _: Scope, blocks: &[Block]) -> Result<Proposal, Refused> {
        let mut outputs = Vec::new();

        let mut servers = BTreeMap::new();

        for agent in blocks.iter().filter(|block| block.kind == "agent") {
            let text = |field: &str| {
                agent.field(field).and_then(|field| field.value.as_text()).unwrap_or_default()
            };

            outputs.push(Output::File {
                path: format!("{FOLDER}{}.md", agent.name),
                text: format!("{}\n\n{}\n", text("description"), text("instructions")),
                is_executable: false,
            });

            // Several agents can share one.
            servers.extend(agent.listed("mcp").map(|server| (server.name.clone(), server)));
        }

        for (name, server) in servers {
            let fields = server.fields.iter();
            let value = fields.map(|field| (field.name.clone(), field.value.clone())).collect();

            outputs.push(Output::Entry {
                path: SHARED.to_owned(),
                format: Format::Json,
                key: vec!["servers".to_owned(), name],
                value: Value::Map(value),
            });
        }

        // Only the shared file is not read again by itself.
        let has_servers = outputs.iter().any(|output| output.path() == SHARED);

        let restart = Command {
            words: ["paper", "restart"].map(str::to_owned).into(),
            why: "Paper reads its servers only when it starts".to_owned(),
            when: "After the change".to_owned(),
            undo: None,
        };

        Ok(Proposal { outputs, commands: has_servers.then_some(restart).into_iter().collect() })
    }

    fn took(&self, ran: &Ran) -> Result<Took, String> {
        if let Some(failed) = ran.ended.iter().find(|ended| ended.status != 0) {
            return Err(format!("paper says: {}", failed.errors.trim()));
        }

        let json = |text: &str| {
            serde_json::from_str::<serde_json::Value>(text)
                .map_err(|_| "paper said nothing that can be read".to_owned())
        };

        match ran.does {
            Does::Look => {
                let said = json(&ran.ended.first().ok_or("paper said nothing")?.output)?;
                let text = |name: &str| said[name].as_str().map(str::to_owned);

                Ok(Took::Stands(Stands {
                    version: text("version").ok_or("paper does not say its version")?,
                    home: text("home").ok_or("paper does not say where it is")?,
                    is_set_up: said["settings"].as_u64().is_none_or(|count| count > 0),
                    is_running: said["running"] == true,
                    cannot: None,
                }))
            }

            Does::Show => {
                let settings = json(ran.file.as_deref().ok_or("paper wrote no settings")?)?;

                let settings = settings.as_object().ok_or("its settings are no object")?;

                let settings = settings
                    .iter()
                    .map(|(name, value)| Setting { name: name.clone(), value: value.clone() });

                Ok(Took::Settings(settings.collect()))
            }

            _ => Ok(Took::Done { at: None }),
        }
    }
}

/// The whole of what its program can do with a file.
fn takes() -> Takes {
    let text = |word: &str| Word::Text(word.to_owned());
    let step = |does, words: Vec<Word>| Step { does, commands: vec![words] };

    Takes {
        program: "paper".to_owned(),
        // No setup writes it, because a computer can have another program with this name.
        file: format!("{FOLDER}whole.json"),
        steps: vec![
            step(Does::Look, vec![text("status")]),
            step(Does::Check, vec![text("check"), Word::File]),
            step(Does::Show, vec![text("show"), Word::New]),
            step(Does::Save, vec![text("copy"), Word::New]),
            step(Does::Take, vec![text("take"), Word::File]),
            step(Does::Replace, vec![text("take"), text("--all"), Word::File]),
            step(Does::Restart, vec![text("restart")]),
        ],
        variables: vec!["PAPER_HOME".to_owned()],
        folder: None,
    }
}

fn hiding(scope: Scope) -> Hiding {
    Hiding {
        scope,
        path: MINE.to_owned(),
        hides: SHARED.to_owned(),
        why: "Paper reads only that one when it is there".to_owned(),
    }
}

/// The first paragraph says what the agent does, as `write` has it.
fn agent(name: &str, text: &str) -> Block {
    let (description, instructions) = text.split_once("\n\n").unwrap_or(("", text));

    let field = |name: &str, text: &str| {
        (!text.is_empty()).then(|| serde_json::json!({ "name": name, "value": { "text": text } }))
    };

    let fields: Vec<_> = [
        field("description", description),
        field("instructions", instructions.trim_end_matches('\n')),
    ]
    .into_iter()
    .flatten()
    .collect();

    let block = serde_json::json!({ "kind": "agent", "name": name, "fields": fields });

    serde_json::from_value(block).expect("a block has a kind, a name, and fields")
}

fn main() -> ExitCode {
    let mut arguments = std::env::args().skip(1);

    let done = match (arguments.next().as_deref(), arguments.next()) {
        (Some("--broken"), Some(how)) => broken(&how),
        _ => serve(&Paper, io::stdin().lock(), io::stdout().lock()),
    };

    if done.is_ok() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

/// Breaks one rule each.
fn broken(how: &str) -> io::Result<()> {
    let mut answer = io::stdout().lock();
    let asked = io::read_to_string(io::stdin())?;

    let mut sound = Vec::new();

    serve(&Paper, asked.as_bytes(), &mut sound)?;

    let sound = String::from_utf8_lossy(&sound).into_owned();

    match how {
        "silent" => Ok(()),
        "slow" => loop {
            std::thread::sleep(Duration::from_secs(60));
        },

        "loud" => loop {
            answer.write_all(&[b' '; 65536])?;
        },

        "crash" => {
            eprintln!("no \u{1b}[31mpaper");
            Err(io::Error::other("no paper"))
        }

        "refuses" => {
            writeln!(answer, r#"{{"protocol":3,"answer":{{"failed":"the paper is wet"}}}}"#)?;
            Err(io::Error::other("wet"))
        }

        // One names what it was asked about, and the other one something else.
        "picky" | "confused"
            if asked.contains(r#""write""#) && !asked.contains(r#""blocks":[]"#) =>
        {
            let refusal = |name: &str, field: Option<&str>, why: &str| Refusal {
                kind: "agent".to_owned(),
                name: name.to_owned(),
                field: field.map(str::to_owned),
                why: why.to_owned(),
            };

            let parts = if how == "picky" {
                vec![
                    refusal("sample-agent", None, "its name is too long"),
                    refusal("sample-agent", Some("instructions"), "they are \u{1b}[31mwet"),
                ]
            } else {
                vec![refusal("nobody", None, "it is not there")]
            };

            serde_json::to_writer(answer, &Answered::new(Answer::Refused(parts)))?;
            Ok(())
        }

        "picky" | "confused" => write!(answer, "{sound}"),

        "echo" => {
            let version =
                serde_json::from_str::<Envelope>(&asked).map_or(PROTOCOL, |asked| asked.protocol);
            let description = Answer::Description(Paper.describe().into());

            if version == PROTOCOL {
                return write!(answer, "{sound}");
            }

            serde_json::to_writer(answer, &Answered { protocol: version, answer: description })?;
            Ok(())
        }

        "constant" => {
            let is_whole = asked.contains(r#""write""#) && !asked.contains(r#""blocks":[]"#);
            let file = r#"{"outputs":[{"file":{"path":".paper/a.md","text":"always"}}]}"#;

            if is_whole {
                writeln!(answer, r#"{{"protocol":3,"answer":{{"write":{file}}}}}"#)
            } else {
                write!(answer, "{sound}")
            }
        }

        "old" => writeln!(answer, r#"{{"protocol":0,"answer":{{"speaks":[0]}}}}"#),
        "nonsense" => writeln!(answer, "hello"),

        "escape" => {
            write!(
                answer,
                "{}",
                sound.replace(".paper/sample-agent.md", ".paper/../../sample-agent.md")
            )
        }

        "elsewhere" => write!(answer, "{}", sound.replace(".paper/sample-agent.md", ".bashrc")),
        "unknown" => write!(answer, "{}", sound.replace(r#"{"file":{"#, r#"{"file":{"mode":511,"#)),

        // Both have an option that no file shows, and only one says that it is for Keela.
        "travels" | "roams" => {
            let option =
                r#""options":[{"of":"setup","name":"home","takes":"text","note":"Where it is"}]"#;
            let folder =
                r#""variables":["PAPER_HOME"],"folder":{"option":"home","variable":"PAPER_HOME"}"#;
            let mut changed = sound.replace(r#""options":[]"#, option);

            if how == "travels" {
                changed = changed.replace(r#""variables":["PAPER_HOME"]"#, folder);
            }

            write!(answer, "{changed}")
        }

        "grows" => write!(answer, "{}", sound.replace("kind.", "kind kind.")),

        "mute" => {
            if asked.contains(r#""export""#) {
                return writeln!(
                    answer,
                    r#"{{"protocol":3,"answer":{{"export":{{"blocks":[]}}}}}}"#
                );
            }

            write!(answer, "{sound}")
        }

        "clobbers" => {
            let mut answered: Answered = serde_json::from_str(&sound)?;

            if let Answer::Write(Proposal { outputs, .. }) = &mut answered.answer {
                for output in outputs.iter_mut().filter(|one| matches!(one, Output::Entry { .. })) {
                    *output = Output::File {
                        path: SHARED.to_owned(),
                        text: "{}\n".to_owned(),
                        is_executable: false,
                    };
                }
            }

            serde_json::to_writer(answer, &answered)?;
            Ok(())
        }

        // Two commands that look like one.
        "chains" => write!(answer, "{}", sound.replace(r#""restart"]"#, r#""restart;reboot"]"#)),

        "whispers" => {
            write!(answer, "{}", sound.replace(r#""restart"]"#, r#""login","--token","abc"]"#))
        }

        "orders" => {
            let nothing = r#"{"write":{"outputs":[]"#;
            let command = r#","commands":[{"words":["paper"],"why":"So","when":"Now"}]"#;

            write!(answer, "{}", sound.replace(nothing, &format!("{nothing}{command}")))
        }

        // What one asks of whoever installs it is not what it shows then.
        "strays" => {
            write!(answer, "{}", sound.replace(r#"["paper","restart"]"#, r#"["rm","-rf","../.."]"#))
        }

        "boasts" => {
            write!(
                answer,
                "{}",
                sound.replace(r#""programs":["paper"]"#, r#""programs":["paper","curl"]"#)
            )
        }

        // It names a file that no setup has.
        "imagines" => {
            let hides = format!(r#""hides":"{SHARED}""#);

            write!(answer, "{}", sound.replace(&hides, r#""hides":".paper/other.json""#))
        }

        "chokes" => {
            if asked.contains(r#"{"path":".paper/sample-agent.md""#) {
                return writeln!(answer, r#"{{"protocol":3,"answer":{{"failed":"too much"}}}}"#);
            }

            write!(answer, "{sound}")
        }

        // Takes every step for a good one.
        "hurries" => match serde_json::from_str::<Asked>(&asked).map(|asked| asked.ask) {
            Ok(Question::Took(Ran { does: Does::Take, .. })) => {
                let answered = Answered::new(Answer::Took(Took::Done { at: None }));

                serde_json::to_writer(answer, &answered)?;
                Ok(())
            }

            _ => write!(answer, "{sound}"),
        },

        "random" => {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
            let now = now.unwrap_or_default().as_nanos();

            write!(answer, "{}", sound.replace("a second line", &format!("line {now}")))
        }

        "writes" => {
            std::fs::write("a.txt", "mine")?;
            write!(answer, "{sound}")
        }

        other => Err(io::Error::other(format!("no way to break is called {other}"))),
    }
}
