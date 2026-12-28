//! Where the programs of a target come from.
//!
//! A plugin only describes this. Keela alone downloads, checks, and unpacks, and only from the hosts that somebody saw
//! when they installed the plugin.

use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use crate::answers::is_line;

use crate::commands::{
    LONGEST_COMMAND, MOST_WORDS, PROGRAM_ENDS, is_program, is_word, looks_secret,
};

use crate::describe::{Description, OptionField, OptionType};
use crate::names::is_inside;
use crate::protocol::Scope;
use crate::secrets::asked_value;
use crate::setup::Block;
use crate::takes::SETUP;
use crate::values::option;

/// Stands for the version in an address and in names.
pub const VERSION: &str = "{version}";

/// Stands for the one folder at the top of an archive, whatever its name is.
pub const ONLY: &str = "*";

/// What a setup writes to get the newest version.
pub const LATEST: &str = "latest";

/// How a setup says which version it wants. It means the same for every target, so no plugin has to describe it.
pub(crate) static OPTION: LazyLock<OptionField> = LazyLock::new(|| OptionField {
    of: SETUP.to_owned(),
    name: "version".to_owned(),
    takes: OptionType::Text,
    note: "Has Keela install this version of it, as in `1.4.0`, or always the `latest`".to_owned(),
    example: None,
    scope: Some(Scope::Home),
    limits: None,
});

/// How many hosts and commands a program can have. Somebody reads all of them.
const MOST_HOSTS: usize = 5;
const MOST_COMMANDS: usize = 5;

/// How many builds a version can have. Each system has two.
const MOST_BUILDS: usize = 8;

/// How many names can lead to a text in JSON.
const DEEPEST: usize = 10;

/// The longest name of a host that the network has, and the longest address that people still read.
const LONGEST_HOST: usize = 253;
const LONGEST_ADDRESS: usize = 300;

/// How Keela gets the program of a target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Install {
    /// The program that is asked for its version. It is one of the `commands`.
    pub program: String,
    /// The words after it that make it say its version, such as `--version`.
    pub version: Vec<String>,

    /// The oldest version that understands what the plugin writes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oldest: Option<String>,

    /// The words after it with which it goes to another version by itself. With them, Keela installs the program only
    /// where none is, and leaves its version to a person from then on. `{version}` stands for the version there.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub updates: Vec<String>,

    /// What has to be on a computer already. The files of its commands are scripts for it then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub needs: Option<Needs>,

    /// Everything comes from these, also after a redirect.
    pub hosts: Vec<String>,
    pub latest: Latest,
    /// The address of the file with the checksums of one version.
    pub checksums: String,
    pub builds: Vec<Build>,
    /// What people can call afterwards.
    pub commands: Vec<Program>,
}

/// What a program needs to start. Keela looks for it, and never installs it.
///
/// A plugin cannot name any program here, because such a program runs whatever it gets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Needs {
    /// The oldest Node.js with which it starts.
    pub node: String,
}

/// Where the number of the newest version stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Latest {
    pub at: String,
    pub read: Reading,

    /// What stands before the number, such as `v`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub after: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reading {
    /// The whole answer is the version.
    Text,
    /// The names that lead to it in JSON, from the outside in.
    Json(Vec<String>),
    /// The answer is a redirect, and the last part of its address is the version.
    Redirect,
}

/// What one kind of computer gets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Build {
    pub system: System,
    pub processor: Processor,
    pub at: String,
    pub sha256: Sum,

    /// Without it, the file is the program itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub packed: Option<Packed>,
}

/// Linux has two kinds, because a program for one does not always start on the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum System {
    Linux,
    LinuxMusl,
    Macos,
    Windows,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Processor {
    X86_64,
    Aarch64,
}

/// Where the SHA-256 of a build stands in the file with the checksums.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sum {
    /// Before the name of the file, as `sha256sum` writes it. The name is the last part of the address.
    Listed,
    /// The names that lead to it in JSON, from the outside in.
    Json(Vec<String>),
    /// In the JSON about a release, as GitHub has it: one of the `assets` has the `name` of the file, and its `digest`.
    Release,
}

/// What a download holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Packed {
    pub r#as: Archive,

    /// The folder in it where everything is, or [`ONLY`]. Without it, everything is at the top.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Archive {
    TarGz,
    Zip,
}

/// A program that is there afterwards.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Program {
    pub name: String,
    /// The program in what is unpacked, without the `.exe` that it has on Windows. A download that is no archive has
    /// only one program, whose `file` is its name.
    pub file: String,
}

impl Description {
    /// The version that some setups want, with the place of the first one.
    ///
    /// # Errors
    ///
    /// Fails when two of them want different ones. There is only one program.
    pub fn version_for<'b>(&self, blocks: &'b [Block]) -> Result<Option<&'b str>, String> {
        let setups = blocks.iter().filter(|block| block.kind == SETUP);

        let mut wanted =
            setups.filter_map(|block| option(block, &self.name, &OPTION.name)?.as_text());

        let first = wanted.next();

        match wanted.find(|other| Some(*other) != first) {
            None => Ok(first),

            Some(other) => Err(format!(
                "one setup wants {} {}, and another one {other}. There is only one on a computer, so write the same version",
                self.title,
                first.unwrap_or_default()
            )),
        }
    }

    /// Whether a field for this target alone is the version of its program.
    pub(crate) fn is_version(&self, of: &str, field: &str) -> bool {
        self.install.is_some() && of == SETUP && field == OPTION.name
    }

    /// Why a setup cannot want this version.
    pub(crate) fn mistake_in_version(&self, version: &str) -> Option<(String, String)> {
        let install = self.install.as_ref()?;

        if version == LATEST {
            return None;
        }

        if !is_version(version) {
            return Some((
                format!("`version` cannot be {version:?}"),
                format!("Write all three numbers, as in \"1.4.0\", or \"{LATEST}\""),
            ));
        }

        let oldest = install.oldest.as_deref()?;

        (compare(version, oldest) == Ordering::Less).then(|| {
            (
                format!("the plugin for {} does not know {version} any more", self.title),
                format!("Write \"{oldest}\" or a newer one"),
            )
        })
    }

    /// What is wrong with where its program comes from.
    pub(crate) fn mistakes_in_install(&self) -> Vec<String> {
        let Some(install) = &self.install else {
            return Vec::new();
        };

        let mut found = Vec::new();

        let mut wrong = |is_wrong: bool, why: &str| {
            if is_wrong {
                found.push(why.to_owned());
            }
        };

        wrong(
            !install.commands.iter().any(|command| command.name == install.program),
            "the program that it installs is none of its commands",
        );

        wrong(
            !are_questions(&install.program, &install.version),
            "it needs 1 to 19 plain words that make its program say its version, with at most 200 characters",
        );

        wrong(
            !install.updates.is_empty()
                && !are_questions(
                    &install.program,
                    &install
                        .updates
                        .iter()
                        .map(|word| word.replace(VERSION, "1.2.3"))
                        .collect::<Vec<_>>(),
                ),
            "it needs 1 to 19 plain words that make its program go to another version, with at most 200 characters",
        );

        // Its settings are asked for before anything changes, and another version could have others.
        wrong(
            self.takes.is_some() && install.updates.is_empty(),
            "a program that takes a file has to change its version itself, so it needs `updates`",
        );

        wrong(
            install.commands.iter().any(|command| command.name == install.program)
                && self.takes.as_ref().is_some_and(|takes| takes.program != install.program),
            "the program that it installs is another one than the one that takes its file",
        );

        wrong(
            install.oldest.as_deref().is_some_and(|oldest| !is_version(oldest)),
            "the oldest version of its program needs three numbers, as in `1.4.0`",
        );

        wrong(
            install.needs.as_ref().is_some_and(|needs| !is_version(&needs.node)),
            "the oldest Node.js for its program needs three numbers, as in `20.0.0`",
        );

        // Keela calls such a program itself, and only knows how to call one that needs nothing.
        wrong(
            install.needs.is_some() && self.takes.is_some(),
            "a program that takes a file cannot need Node.js",
        );

        wrong(
            self.options.iter().any(|option| option.of == SETUP && option.name == OPTION.name),
            "a setup says with `version` which one of its program it wants, so no option can have that name",
        );

        wrong(
            !(1..=MOST_HOSTS).contains(&install.hosts.len())
                || !install.hosts.iter().all(|host| is_host(host))
                || has_twice(&install.hosts),
            "its program needs 1 to 5 hosts to come from, each once, by a plain name such as `releases.paper.example`",
        );

        wrong(
            !install.is_address(&install.latest.at) || install.latest.at.contains(VERSION),
            "the newest version needs an address that begins with `https://` and one of the hosts, without a version",
        );

        wrong(
            matches!(&install.latest.read, Reading::Json(names) if !is_way(names))
                || !install.latest.after.is_empty() && !is_plain(&install.latest.after),
            "the newest version needs 1 to 10 short names that lead to it, and a plain text before it",
        );

        wrong(
            !install.is_address_of_version(&install.checksums),
            "the checksums need an address that begins with `https://` and one of the hosts, with `{version}` in it",
        );

        wrong(
            install.addresses().any(|address| !is_readable(address)),
            "each address has at most 300 characters, and in each part of its path only letters, digits, and `-_.+`, without a dot \
             at the beginning and without something like a secret",
        );

        found.extend(install.mistakes_in_builds());
        found.extend(install.mistake_in_commands());
        found
    }
}

impl Install {
    fn mistakes_in_builds(&self) -> Vec<String> {
        let count = self.builds.len();

        if !(1..=MOST_BUILDS).contains(&count) {
            return vec![format!(
                "its program has {count} builds, and it needs 1 to {MOST_BUILDS}"
            )];
        }

        let mut found = Vec::new();
        let mut seen = HashSet::new();
        let mut listed = HashMap::new();

        for build in &self.builds {
            let Build { system, processor, at, sha256, packed } = build;
            let what = format!("the build for {}", build.computer());

            if !seen.insert((system, processor)) {
                found.push(format!("{what} is there twice"));
            }

            if !self.is_address_of_version(at) {
                found.push(format!(
                    "{what} needs an address that begins with `https://` and one of the hosts, with `{VERSION}` in it"
                ));
            }

            let name = at.rsplit('/').next().unwrap_or_default();

            if matches!(sha256, Sum::Listed | Sum::Release)
                && *listed.entry(name).or_insert(at) != at
            {
                found.push(format!(
                    "{what} has the same name as another file, so nobody can say which checksum is its own"
                ));
            }

            if matches!(sha256, Sum::Json(names) if !is_way(names)) {
                found.push(format!("{what} needs 1 to 10 short names that lead to its checksum"));
            }

            let folder = packed.as_ref().and_then(|packed| packed.folder.as_deref());

            if folder.is_some_and(|folder| folder != ONLY && !is_file(folder)) {
                found.push(format!("{what} has a folder that is no path inside of its archive"));
            }

            let is_alone = matches!(&self.commands[..], [Program { name, file }] if name == file);

            if packed.is_none() && !is_alone {
                found.push(format!(
                    "{what} is no archive, so it can only have one command, whose file is its name"
                ));
            }
        }

        found
    }

    fn mistake_in_commands(&self) -> Option<String> {
        let names: Vec<_> =
            self.commands.iter().map(|command| command.name.to_ascii_lowercase()).collect();

        let are_sound = (1..=MOST_COMMANDS).contains(&names.len())
            && !has_twice(&names)
            && self.commands.iter().all(|Program { name, file }| {
                is_command(name) && is_file(file) && !ends_as_program(file)
            });

        // A name can be anything, so it is not repeated.
        (!are_sound).then(|| {
            "it needs 1 to 5 commands, each once, with a plain name that is no shell and not of Keela, \
             and the path of a file inside of what is unpacked, both without an ending such as `.exe`"
                .to_owned()
        })
    }

    /// Whether Keela would ask one of the hosts, and nobody can read the address in another way.
    fn is_address(&self, address: &str) -> bool {
        host_in(address).is_some_and(|host| self.hosts.iter().any(|one| one == host))
    }

    fn addresses(&self) -> impl Iterator<Item = &str> {
        let builds = self.builds.iter().map(|build| build.at.as_str());

        [self.latest.at.as_str(), self.checksums.as_str()].into_iter().chain(builds)
    }

    /// Where everything comes from, for people: the folders above the version. A host alone says little, because many
    /// people can have files on it.
    pub fn sources(&self) -> BTreeSet<&str> {
        let above = |address: &'_ str| {
            let end = address.find(VERSION).unwrap_or(address.len());

            address[..end].rfind('/').map_or(end, |slash| slash + 1)
        };

        let all: BTreeSet<_> = self.addresses().map(|address| &address[..above(address)]).collect();

        // One that is inside of another one says nothing new.
        let is_outer = |one: &&str| !all.iter().any(|other| other != one && one.starts_with(other));

        all.iter().copied().filter(is_outer).collect()
    }

    /// The hosts that only an answer of another one can lead to.
    pub fn others(&self) -> impl Iterator<Item = &str> {
        let is_named = |host: &str| {
            self.addresses().any(|address| host_in(address).is_some_and(|named| named == host))
        };

        self.hosts.iter().map(String::as_str).filter(move |host| !is_named(host))
    }

    fn is_address_of_version(&self, address: &str) -> bool {
        self.is_address(address) && address.contains(VERSION)
    }
}

impl Build {
    /// Which computer it is for, for people.
    pub fn computer(&self) -> String {
        let system = match self.system {
            System::Linux => "Linux",
            System::LinuxMusl => "Linux with musl",
            System::Macos => "macOS",
            System::Windows => "Windows",
        };

        let processor = match self.processor {
            Processor::X86_64 => "x86-64",
            Processor::Aarch64 => "ARM64",
        };

        format!("{system} on {processor}")
    }
}

/// Whether this is a whole version, as in `1.4.0` or `1.4.0-rc.1`.
pub fn is_version(text: &str) -> bool {
    let (numbers, rest) =
        text.split_once('-').map_or((text, None), |(numbers, rest)| (numbers, Some(rest)));

    let is_number = |part: &str| {
        (1..=9).contains(&part.len())
            && part.bytes().all(|byte| byte.is_ascii_digit())
            && (part == "0" || !part.starts_with('0'))
    };

    let is_word = |part: &str| {
        (1..=30).contains(&part.len()) && part.bytes().all(|byte| byte.is_ascii_alphanumeric())
    };

    numbers.split('.').count() == 3
        && numbers.split('.').all(is_number)
        && rest.is_none_or(|rest| rest.split('.').count() <= 5 && rest.split('.').all(is_word))
}

/// Which of two versions is newer. One with a word behind its numbers comes before the finished one, and two such
/// words say nothing about their order.
pub fn compare(one: &str, other: &str) -> Ordering {
    let parts = |version: &str| {
        let (numbers, word) = version.split_once('-').map_or((version, ""), |parts| parts);
        let numbers: Vec<u64> = numbers.split('.').filter_map(|part| part.parse().ok()).collect();

        (numbers, word.is_empty())
    };

    parts(one).cmp(&parts(other))
}

/// The version in what a program says about itself, such as `desk 1.4.0 (stable)`.
pub fn version_in(said: &str) -> Option<&str> {
    let words = said.split(|letter: char| letter.is_whitespace() || "(),;".contains(letter));

    words.map(|word| word.strip_prefix('v').unwrap_or(word)).find(|word| is_version(word))
}

/// Whether it is the name of a host on the internet. A number is none, since nobody knows whose it is.
fn is_host(host: &str) -> bool {
    let is_part = |part: &str| {
        (1..=63).contains(&part.len())
            && !part.starts_with('-')
            && !part.ends_with('-')
            && part
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    };

    let last = host.rsplit('.').next().unwrap_or_default();

    host.len() <= LONGEST_HOST
        && host.contains('.')
        && host.split('.').all(is_part)
        && last.starts_with(|first: char| first.is_ascii_lowercase())
}

/// The host of an encrypted address, with a path behind it.
fn host_in(address: &str) -> Option<&str> {
    address.strip_prefix("https://")?.split_once('/').map(|(host, _)| host)
}

/// Whether an address is one on its own that every shell and every person reads in the same way.
pub(crate) fn is_open_address(address: &str) -> bool {
    host_in(address).is_some_and(is_host) && !address.contains(VERSION) && is_readable(address)
}

/// Whether each part of the path of an address is itself, and leads no way back.
fn is_readable(address: &str) -> bool {
    let is_part = |part: &str| !part.is_empty() && !part.starts_with('.') && is_plain(part);

    // Without a host, there is another mistake.
    let Some(host) = host_in(address) else { return true };

    let path = &address["https://".len() + host.len() + 1..];

    address.len() <= LONGEST_ADDRESS
        && path.split('/').all(|part| is_part(&part.replace(VERSION, "0")))
        && !looks_secret(path)
}

fn is_plain(text: &str) -> bool {
    text.len() <= LONGEST_ADDRESS
        && text.chars().all(|letter| letter.is_ascii_alphanumeric() || "-_.+".contains(letter))
}

/// Whether it stays inside of the folder it is unpacked into, on every system.
fn is_file(path: &str) -> bool {
    let path = path.replace(VERSION, "0");

    path.len() <= LONGEST_ADDRESS && is_inside(&path)
}

/// Whether names can lead through JSON.
fn is_way(names: &[String]) -> bool {
    (1..=DEEPEST).contains(&names.len())
        && names.iter().all(|name| is_line(name) && !looks_secret(name))
}

/// Whether words only ask a program something. They follow the same rules as every command that Keela runs.
fn are_questions(program: &str, words: &[String]) -> bool {
    let line = std::iter::once(program).chain(words.iter().map(String::as_str));
    let line = line.collect::<Vec<_>>().join(" ");

    (1..MOST_WORDS).contains(&words.len())
        && line.chars().count() <= LONGEST_COMMAND
        && words.iter().all(|word| is_word(word) && asked_value(word).is_none())
        && !looks_secret(&line)
}

/// Whether it can be the name of a command that a setup brings. Nothing of Keela is replaced by one.
fn is_command(name: &str) -> bool {
    let small = name.to_ascii_lowercase();

    is_program(name)
        && is_inside(name)
        && !ends_as_program(name)
        && small.split(['-', '.', '_']).next() != Some("keela")
}

/// Whether it ends as a program on Windows, where Keela adds that itself.
fn ends_as_program(name: &str) -> bool {
    let small = name.to_ascii_lowercase();

    PROGRAM_ENDS.iter().any(|end| small.ends_with(end))
}

fn has_twice(names: &[String]) -> bool {
    let mut seen = HashSet::new();

    !names.iter().all(|name| seen.insert(name))
}
