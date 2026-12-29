//! How Krabb takes the file, and what its commands say.
//!
//! The commands are those of <https://github.com/krabblab/krabb/blob/v0.1.4/krabb-docs/commands.md>. What they write is
//! from 0.1.4, which ran in an empty home for it.

use keela_target::{
    Does, Ended, Folder, Ran, Setting, Stands, Step, Takes, Took, Value, Word, toml,
};

use serde_json::Value as Json;

use crate::commands::PROGRAM;
use crate::describe::TITLE;
use crate::options::FOLDER;
use crate::places::KRABBFILE;

/// The variable that has all of it in one folder.
const HOME: &str = "KRABB_HOME";

/// From here on, an import keeps approvals and the tokens of clients.
const KEEPS: (u64, u64) = (0, 2);

pub fn takes() -> Takes {
    use Word::{File, New};

    let text = |word: &str| Word::Text(word.to_owned());
    let words = |line: &str| line.split(' ').map(text).collect::<Vec<_>>();
    let with = |line: &str, last: Word| [words(line), vec![last]].concat();

    let step = |does, commands| Step { does, commands };

    // `--yes` answers the question of Krabb, because somebody has said yes to Keela.
    let import =
        |more: &str| [with("import --path", File), words(&format!("--yes{more} --json"))].concat();

    Takes {
        program: PROGRAM.to_owned(),
        file: KRABBFILE.to_owned(),
        steps: vec![
            step(Does::Look, vec![words("doctor --json"), words("status --json")]),
            step(Does::Check, vec![[with("validate --path", File), words("--json")].concat()]),
            step(Does::Show, vec![with("export --path", New)]),
            step(Does::Save, vec![words("backup create --json")]),
            step(Does::Take, vec![import("")]),
            step(Does::Replace, vec![import(" --force")]),
            step(Does::Restart, vec![words("service restart")]),
        ],
        // Each of them moves a part of what it has: <https://github.com/krabblab/krabb/blob/v0.1.4/krabb-docs/storage.md>.
        variables: [
            HOME,
            "KRABB_CONFIG_DIR",
            "KRABB_DATA_DIR",
            "KRABB_STATE_DIR",
            "KRABB_CACHE_DIR",
            "KRABB_RUNTIME_DIR",
        ]
        .map(str::to_owned)
        .into(),

        folder: Some(Folder { option: FOLDER[0].name.to_owned(), variable: HOME.to_owned() }),
    }
}

pub fn took(ran: &Ran) -> Result<Took, String> {
    if let Some(failed) = ran.ended.iter().find(|ended| ended.status != 0) {
        return Err(why(failed));
    }

    match ran.does {
        Does::Look => stands(&ran.ended).map(Took::Stands),

        Does::Show => {
            settings(ran.file.as_deref().ok_or("Krabb wrote no file")?).map(Took::Settings)
        }

        Does::Check => said(&ran.ended, "valid").map(|_| Took::Done { at: None }),

        // It ends with 0 also when it did not do it.
        Does::Take | Does::Replace => said(&ran.ended, "imported").map(|_| Took::Done { at: None }),

        Does::Save => {
            let copy = last(&ran.ended)?;
            let at = copy["path"].as_str().ok_or("Krabb does not say where the backup is")?;

            Ok(Took::Done { at: Some(at.to_owned()) })
        }

        Does::Restart => Ok(Took::Done { at: None }),
    }
}

fn stands(ended: &[Ended]) -> Result<Stands, String> {
    let [doctor, status] = ended else {
        return Err("Krabb did not say how it is".to_owned());
    };

    let (doctor, status) = (json(doctor)?, json(status)?);

    let text = |of: &Json, name: &str| {
        of[name]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| format!("Krabb does not say its `{name}`"))
    };

    let (version, home) = (text(&status, "version")?, text(&doctor, "home")?);
    let (mode, daemon) = (text(&doctor, "mode")?, text(&status, "daemon")?);

    let is_set_up = doctor["config"]["present"]
        .as_bool()
        .ok_or("Krabb does not say whether it has a configuration")?;

    let cannot = if mode != "user" {
        Some("it runs for the whole system here, which only an administrator can change".to_owned())
    } else if is_set_up && !keeps(&version) {
        Some(format!(
            "Krabb {version} forgets approvals and the tokens of clients on an import. Update it with `krabb update`"
        ))
    } else {
        None
    };

    Ok(Stands { version, home, is_set_up, is_running: daemon == "running", cannot })
}

/// Whether an import of this version keeps what no file has. One that nobody can read does not.
fn keeps(version: &str) -> bool {
    let mut numbers = version.split(['.', '-', '+']).map(str::parse::<u64>);

    match (numbers.next(), numbers.next()) {
        (Some(Ok(major)), Some(Ok(minor))) => (major, minor) >= KEEPS,
        _ => false,
    }
}

/// Every setting in a file for an import, by its names. A plugin is one, by its ID.
fn settings(text: &str) -> Result<Vec<Setting>, String> {
    let Value::Map(entries) = toml::read(text, TITLE)? else {
        return Err("its settings are no table".to_owned());
    };

    let mut found = Vec::new();

    for (key, value) in entries {
        match (&*key, value) {
            ("config", value) => flatten(String::new(), &value, &mut found),

            ("plugins", Value::List(plugins)) => {
                for (index, plugin) in plugins.iter().enumerate() {
                    let id = match plugin {
                        Value::Map(fields) => fields.iter().find(|(name, _)| name == "id"),
                        _ => None,
                    };

                    let id = id
                        .and_then(|(_, id)| id.as_text())
                        .map_or_else(|| index.to_string(), quoted);

                    found.push(Setting { name: format!("plugins.{id}"), value: plain(plugin) });
                }
            }

            _ => {}
        }
    }

    Ok(found)
}

/// Goes into tables. One without anything in it says nothing.
fn flatten(name: String, value: &Value, found: &mut Vec<Setting>) {
    let Value::Map(entries) = value else {
        found.push(Setting { name, value: plain(value) });
        return;
    };

    for (key, value) in entries {
        let key = quoted(key);

        flatten(if name.is_empty() { key } else { format!("{name}.{key}") }, value, found);
    }
}

/// A name that a dot does not take apart, as TOML has it.
fn quoted(key: &str) -> String {
    let is_plain = !key.is_empty()
        && key.chars().all(|letter| letter.is_ascii_alphanumeric() || "-_".contains(letter));

    if is_plain { key.to_owned() } else { Json::from(key).to_string() }
}

/// A value without how it was written.
fn plain(value: &Value) -> Json {
    match value {
        Value::Bool(yes) => (*yes).into(),
        Value::Int(number) => (*number).into(),
        Value::Text(text) | Value::Decimal(text) => text.clone().into(),
        Value::List(items) => items.iter().map(plain).collect(),

        Value::Map(entries) => {
            entries.iter().map(|(key, value)| (key.clone(), plain(value))).collect()
        }

        _ => Json::Null,
    }
}

/// What a command says with `--json`, when that has the status that it has to have.
fn said(ended: &[Ended], wanted: &str) -> Result<Json, String> {
    let said = last(ended)?;

    match said["status"].as_str() {
        Some(status) if status == wanted => Ok(said),
        Some(status) => Err(format!("Krabb says {status:?} and not {wanted:?}")),
        None => Err("Krabb does not say whether it is done".to_owned()),
    }
}

fn last(ended: &[Ended]) -> Result<Json, String> {
    ended.last().ok_or_else(|| "nothing ran".to_owned()).and_then(json)
}

fn json(ended: &Ended) -> Result<Json, String> {
    serde_json::from_str(&ended.output)
        .map_err(|_| "Krabb wrote something that cannot be read".to_owned())
}

/// The reason that Krabb gives, as JSON or as text.
fn why(failed: &Ended) -> String {
    let error = serde_json::from_str::<Json>(&failed.errors).ok();

    let error = error.as_ref().and_then(|said| said["error"].as_str());

    let line = || failed.errors.lines().map(str::trim).find(|line| !line.is_empty());

    match error.or_else(line) {
        Some(why) => why.trim_end_matches('.').to_owned(),
        None => format!("Krabb ended with {} and gave no reason", failed.status),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOCTOR: &str =
        r#"{"config":{"present":false,"valid":null},"home":"/home/ada/.krabb","mode":"user"}"#;

    const STATUS: &str = r#"{"daemon":"stopped","version":"0.1.4"}"#;

    fn ended(status: i32, output: &str, errors: &str) -> Ended {
        Ended { status, output: output.to_owned(), errors: errors.to_owned() }
    }

    fn look(doctor: &str, status: &str) -> Result<Stands, String> {
        let ended = vec![ended(0, doctor, ""), ended(0, status, "")];

        match took(&Ran { does: Does::Look, ended, file: None })? {
            Took::Stands(stands) => Ok(stands),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn an_empty_krabb_can_take_a_file() {
        assert_eq!(
            look(DOCTOR, STATUS).unwrap(),
            Stands {
                version: "0.1.4".to_owned(),
                home: "/home/ada/.krabb".to_owned(),
                is_set_up: false,
                is_running: false,
                cannot: None,
            }
        );
    }

    #[test]
    fn a_krabb_that_would_forget_something_is_left_alone() {
        let set_up = DOCTOR.replace("false", "true");

        for (version, can) in [
            ("0.1.4", false),
            ("0.1.99", false),
            ("0.2.0-rc.1", true),
            ("0.2.0", true),
            ("1.0.0", true),
            ("next", false),
        ] {
            let status = STATUS.replace("0.1.4", version).replace("stopped", "running");
            let stands = look(&set_up, &status).unwrap();

            assert!(stands.is_set_up && stands.is_running);
            assert_eq!(stands.cannot.is_none(), can, "{version}");
        }

        let system = look(&DOCTOR.replace("user", "system"), STATUS).unwrap();

        assert!(system.cannot.unwrap().contains("an administrator"));
    }

    /// Whatever it does not say, nobody may guess.
    #[test]
    fn a_krabb_that_does_not_say_how_it_is_gives_no_answer() {
        for (doctor, status) in [
            ("{}", STATUS),
            (DOCTOR, "{}"),
            ("", STATUS),
            (&DOCTOR.replace("false", "null"), STATUS),
        ] {
            assert!(look(doctor, status).is_err(), "{doctor} {status}");
        }
    }

    fn done(does: Does, status: i32, output: &str, errors: &str) -> Result<Took, String> {
        took(&Ran { does, ended: vec![ended(status, output, errors)], file: None })
    }

    #[test]
    fn an_import_is_only_done_when_krabb_says_so() {
        let imported =
            r#"{"action":"import","path":"/work/Krabbfile","plugins":0,"status":"imported"}"#;

        for does in [Does::Take, Does::Replace] {
            assert_eq!(done(does, 0, imported, ""), Ok(Took::Done { at: None }));

            assert_eq!(
                done(does, 0, &imported.replace("imported", "declined"), "").unwrap_err(),
                "Krabb says \"declined\" and not \"imported\""
            );

            assert_eq!(
                done(does, 1, "", "{\n  \"error\": \"Configuration already exists, so use --force to replace it.\"\n}")
                    .unwrap_err(),
                "Configuration already exists, so use --force to replace it"
            );
        }

        assert_eq!(
            done(Does::Restart, 1, "", "The service is not installed.\nInstall it.\n").unwrap_err(),
            "The service is not installed"
        );

        assert_eq!(
            done(Does::Save, 0, r#"{"path":"/home/ada/.krabb/backups/a"}"#, ""),
            Ok(Took::Done { at: Some("/home/ada/.krabb/backups/a".to_owned()) })
        );
    }

    #[test]
    fn every_setting_has_one_name() {
        let file = r#"
version = "0.1"

[config]
update = "check"

[config.clients]

[config.channels.telegram]
owner = "42"
admin = ["7"]

[config.channels."a.b"]
tools = false

[[plugins]]
id = "telegram"
version = "0.1.0"
"#;

        let ran = Ran { does: Does::Show, ended: Vec::new(), file: Some(file.to_owned()) };

        let Ok(Took::Settings(settings)) = took(&ran) else {
            panic!("settings were expected");
        };

        let shown: Vec<_> =
            settings.iter().map(|one| format!("{} = {}", one.name, one.value)).collect();

        assert_eq!(
            shown,
            [
                r#"update = "check""#,
                r#"channels.telegram.owner = "42""#,
                r#"channels.telegram.admin = ["7"]"#,
                r#"channels."a.b".tools = false"#,
                r#"plugins.telegram = {"id":"telegram","version":"0.1.0"}"#,
            ]
        );
    }
}
