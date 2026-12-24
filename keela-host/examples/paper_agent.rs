//! The agent of the plugin `paper`, which does not exist: it asks no model, and shows how one can be started.
//!
//! It says what it got, so that a test can see it. A prompt that begins with `Fail` makes it fail.

use std::fs;
use std::io;
use std::process::ExitCode;

use serde_json::{Map, Value, json};

fn main() -> ExitCode {
    match answer() {
        Ok(answer) => {
            println!("{answer}");
            ExitCode::SUCCESS
        }

        Err(why) => {
            println!("{}", json!({ "error": why }));
            ExitCode::FAILURE
        }
    }
}

fn answer() -> Result<Value, String> {
    let mut arguments = std::env::args().skip(1);

    if arguments.next().as_deref() != Some("ask") {
        return Err("it can only be asked".to_owned());
    }

    let (mut role, mut tools, mut schema) = (String::new(), String::new(), None);

    while let Some(flag) = arguments.next() {
        let value = arguments.next().ok_or_else(|| format!("{flag} needs a value"))?;
        let read = || fs::read_to_string(&value).map_err(|error| error.to_string());

        match flag.as_str() {
            "--role" => role = read()?,
            "--schema" => schema = Some(read()?),
            "--tools" => tools = value,
            _ => return Err(format!("{flag} is not known")),
        }
    }

    let prompt = io::read_to_string(io::stdin()).map_err(|error| error.to_string())?;

    if prompt.starts_with("Fail") {
        return Err("the paper is wet".to_owned());
    }

    let Some(schema) = schema else {
        return Ok(json!({ "said": format!("{role} | {tools} | {prompt}") }));
    };

    let schema: Value = serde_json::from_str(&schema).map_err(|error| error.to_string())?;
    let parts = schema["properties"].as_object().cloned().unwrap_or_default();

    let made: Map<_, _> = parts
        .into_iter()
        .map(|(name, part)| {
            let first = part["enum"].get(0).cloned();

            (name, first.unwrap_or_else(|| prompt.clone().into()))
        })
        .collect();

    Ok(json!({ "made": made }))
}
