//! What is left to a person, because only a command of Krabb takes the file.
//!
//! See <https://github.com/krabblab/krabb/blob/v0.1.4/krabb-docs/commands.md>.

use keela_target::{Command, Output, Proposal};

use crate::places::KRABBFILE;

/// The only one whose commands it leaves.
pub const PROGRAM: &str = "krabb";

pub fn with(outputs: Vec<Output>) -> Proposal {
    let commands = if outputs.is_empty() { Vec::new() } else { all() };

    Proposal { outputs, commands }
}

/// Each names the file, because Krabb 0.1.4 looks for another name by itself.
fn all() -> Vec<Command> {
    let command = |words: &[&str], when: &str, why: &str| Command {
        words: words.iter().map(|word| (*word).to_owned()).collect(),
        why: why.to_owned(),
        when: when.to_owned(),
        undo: None,
    };

    vec![
        command(
            &[PROGRAM, "validate", "--path", KRABBFILE],
            "First",
            "Krabb says what it would refuse, and changes nothing",
        ),
        // Without `--force`, which nobody should copy before they know what it takes away.
        command(
            &[PROGRAM, "import", "--path", KRABBFILE],
            "Once that is fine",
            "Krabb takes the file, unless it has a configuration. `--force` puts the file in the place of all of it, so \
             read the page about Krabb and make a backup before",
        ),
        command(
            &[PROGRAM, "service", "restart"],
            "After the import",
            "A Krabb that runs goes on with what it had",
        ),
    ]
}
