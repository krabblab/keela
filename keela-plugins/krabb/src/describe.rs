//! What Krabb has for the fields of Keela, and what only it has.

use keela_target::{Description, Feature, OptionField, Scope};

use crate::whole::CHANNELS;
use crate::{commands, install, options, places, takes};

/// What a setup calls this target.
pub const NAME: &str = "krabb";
/// What people call it.
pub const TITLE: &str = "Krabb";

/// What a file for `krabb import` has something for.
///
/// The rest is left out, so that Keela says it when a setup has it. Krabb keeps its instructions, servers, and
/// schedules in its own home, and it has no skills or hooks. What it may do is for its presets and roles, which
/// are options.
const FEATURES: [(&str, &[&str]); 2] =
    [("agent", &["instructions", "model"]), ("setup", &["model", "agents"])];

/// Who can write to Krabb. Those are real people, so it is not for a project.
///
/// It has nothing for `groups`: once somebody is named, nobody else gets an answer, also not in a group. And its
/// `mention` is a word that a message needs.
const FOR_PEOPLE: [(&str, &str); 3] =
    [("setup", "channels"), ("channel", "platform"), ("channel", "people")];

pub fn description() -> Description {
    let features = FEATURES.iter().flat_map(|(of, fields)| {
        fields.iter().map(move |field| Feature {
            of: (*of).to_owned(),
            field: (*field).to_owned(),
            words: None,
            scope: None,
        })
    });

    let for_people = FOR_PEOPLE.iter().map(|(of, field)| Feature {
        of: (*of).to_owned(),
        field: (*field).to_owned(),
        words: (*field == "platform").then(|| CHANNELS.map(str::to_owned).to_vec()),
        scope: Some(Scope::Home),
    });

    Description {
        name: NAME.to_owned(),
        title: TITLE.to_owned(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        features: features.chain(for_people).collect(),
        options: all_options(),
        places: places::written(),
        reads: places::read(),
        hiding: places::hiding(),
        locks: Vec::new(),
        programs: vec![commands::PROGRAM.to_owned()],
        takes: Some(takes::takes()),
        install: Some(install::install()),
    }
}

fn all_options() -> Vec<OptionField> {
    let of = |of: &'static str, all: &'static [options::Own]| {
        all.iter().map(move |own| own.describe(of))
    };

    of("setup", &options::PLACE)
        .chain(of("setup", &options::FOLDER))
        .chain(of("setup", &options::SHARED))
        .chain(of("setup", &options::POWERS))
        .chain(of("setup", &options::ROLES))
        .chain(of("setup", &options::SECTION))
        .chain(of("setup", &options::CHANNEL))
        .chain(of("setup", &options::CLIENT))
        .chain(of("setup", &options::MAIN))
        .chain(of("setup", &options::PLUGIN))
        .chain(of("agent", &options::AGENT))
        .collect()
}
