//! Gets the program of a target from where its plugin says that it is.
//!
//! A host can send anything. So Keela asks only the hosts that somebody saw when they installed the plugin, takes no more
//! than a program can have, and gives nothing away before its checksum is right.

use std::fs::File;
use std::io::{self, Read, Write};
use std::time::Duration;

use keela_target::{Build, Install, Processor, Reading, Sum, System, VERSION, is_version};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::requests::{Answer, Reach};
use crate::stop::printable;
use crate::targets::is_checksum;

/// How much a version or a list of checksums can have. Real ones have less than 100 kB.
const MOST_SAID_BYTES: u64 = 4_000_000;

/// How much a program can have. The largest agent has about 350 MB today.
pub(crate) const MOST_BYTES: u64 = 1_500_000_000;

/// How long somebody waits for a few lines, and for a whole program. A slow connection still gets it in this time.
const PATIENCE: Duration = Duration::from_secs(60);
const PATIENCE_FOR_ALL: Duration = Duration::from_secs(60 * 60);

const MOST_REDIRECTS: usize = 5;

const PIECE_BYTES: usize = 128 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum DownloadError {
    #[error("{0}")]
    Reach(String),
    #[error(
        "`{from}` sends this on to `{to}`, which its plugin does not name, so Keela does not go there"
    )]
    Elsewhere { from: String, to: String },
    #[error("`{0}` sends this on again and again")]
    Endless(String),
    #[error("`{host}` answered with {status}. Try again later")]
    Status { host: String, status: u16 },
    #[error("`{host}` has no version {version}. Look for one that is there, or write `\"latest\"`")]
    Unknown { host: String, version: String },
    #[error(
        "`{0}` does not say which version is the newest, as its plugin expects. A newer plugin can help"
    )]
    Unclear(String),
    #[error(
        "`{host}` names no checksum for version {version}, as its plugin expects. A newer plugin can help"
    )]
    Unproven { host: String, version: String },
    #[error("`{host}` answered with more than {} MB", .most / 1_000_000)]
    Large { host: String, most: u64 },
    #[error(
        "the download from `{0}` does not have the SHA-256 that its release names. Try again, and tell its vendor if it stays so"
    )]
    Broken(String),
    #[error("cannot keep the download: {0}")]
    Kept(io::Error),
}

/// The program of one target, where it is published.
pub struct Downloads<'a> {
    install: &'a Install,
    reach: &'a dyn Reach,
}

impl<'a> Downloads<'a> {
    pub fn new(install: &'a Install, reach: &'a dyn Reach) -> Self {
        Self { install, reach }
    }

    /// The host of a build.
    pub fn host_of(build: &Build) -> &str {
        host_of(&build.at)
    }

    /// The number of the newest version.
    ///
    /// # Errors
    ///
    /// Fails when its host does not answer, or not with a version.
    pub fn newest(&self) -> Result<String, DownloadError> {
        let latest = &self.install.latest;
        let host = host_of(&latest.at);

        let said = match &latest.read {
            Reading::Text => Some(self.text(&latest.at, None)?),
            Reading::Json(names) => found_in(&self.text(&latest.at, None)?, names),

            Reading::Redirect => {
                let answer = self.reach.get(&latest.at, PATIENCE).map_err(DownloadError::Reach)?;

                // Nobody goes there, so it does not matter whose address it is.
                answer.leads_to.map(|to| to.rsplit('/').next().unwrap_or_default().to_owned())
            }
        };

        said.as_deref()
            .and_then(|said| said.trim().strip_prefix(&*latest.after))
            .filter(|version| is_version(version))
            .map(str::to_owned)
            .ok_or_else(|| DownloadError::Unclear(host.to_owned()))
    }

    /// The checksum that a version has for one kind of computer.
    ///
    /// # Errors
    ///
    /// Fails when there is no such version, or no checksum for it.
    pub fn sha256(&self, version: &str, build: &Build) -> Result<String, DownloadError> {
        let address = with(&self.install.checksums, version);
        let text = self.text(&address, Some(version))?;

        let at = with(&build.at, version);
        let name = at.rsplit('/').next().unwrap_or_default();

        let found = match &build.sha256 {
            Sum::Json(names) => {
                let names: Vec<_> = names.iter().map(|name| with(name, version)).collect();

                found_in(&text, &names)
            }

            Sum::Listed => listed(&text, name),
            Sum::Release => in_release(&text, name),
        };

        found.map(|found| found.to_ascii_lowercase()).filter(|found| is_checksum(found)).ok_or_else(
            || DownloadError::Unproven {
                host: host_of(&address).to_owned(),
                version: version.to_owned(),
            },
        )
    }

    /// Writes a build into a file, and says so only when it has that checksum. `went_on` hears how many bytes there
    /// are, and of how many.
    ///
    /// # Errors
    ///
    /// Fails when it does not arrive whole, or is something else. What is in the file must not be used then.
    pub fn fetch(
        &self,
        version: &str,
        build: &Build,
        sha256: &str,
        file: &mut File,
        went_on: &mut dyn FnMut(u64, Option<u64>),
    ) -> Result<(), DownloadError> {
        let address = with(&build.at, version);
        let host = host_of(&address);

        let Answer { mut body, length, .. } =
            self.follow(&address, Some(version), PATIENCE_FOR_ALL)?;

        let large = || DownloadError::Large { host: host.to_owned(), most: MOST_BYTES };

        if length.is_some_and(|length| length > MOST_BYTES) {
            return Err(large());
        }

        let mut hash = Sha256::new();
        let mut piece = vec![0; PIECE_BYTES];
        let mut done = 0;

        loop {
            let read =
                body.read(&mut piece).map_err(|error| DownloadError::Reach(error.to_string()))?;

            if read == 0 {
                break;
            }

            done += read as u64;

            if done > MOST_BYTES {
                return Err(large());
            }

            hash.update(&piece[..read]);
            file.write_all(&piece[..read]).map_err(DownloadError::Kept)?;
            went_on(done, length);
        }

        file.sync_all().map_err(DownloadError::Kept)?;

        if crate::targets::digits(&hash.finalize()) == sha256 {
            Ok(())
        } else {
            Err(DownloadError::Broken(host.to_owned()))
        }
    }

    /// A few lines of text. With a version, a page that is not there means that there is no such version.
    fn text(&self, address: &str, version: Option<&str>) -> Result<String, DownloadError> {
        let answer = self.follow(address, version, PATIENCE)?;
        let host = host_of(address);
        let mut bytes = Vec::new();

        answer
            .body
            .take(MOST_SAID_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| DownloadError::Reach(error.to_string()))?;

        if bytes.len() as u64 > MOST_SAID_BYTES {
            return Err(DownloadError::Large { host: host.to_owned(), most: MOST_SAID_BYTES });
        }

        // What is no text has no version and no checksum either.
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// Asks an address, and those that it leads to, as long as the plugin names their hosts.
    fn follow(
        &self,
        address: &str,
        version: Option<&str>,
        most: Duration,
    ) -> Result<Answer, DownloadError> {
        let mut address = address.to_owned();

        for _ in 0..=MOST_REDIRECTS {
            let answer = self.reach.get(&address, most).map_err(DownloadError::Reach)?;
            let host = host_of(&address).to_owned();

            if let Some(to) = answer.leads_to {
                if !self.may_ask(&to) {
                    let to = printable(host_of(&to));

                    return Err(DownloadError::Elsewhere { from: host, to });
                }

                address = to;
                continue;
            }

            return match (answer.status, version) {
                (200, _) => Ok(answer),

                (404, Some(version)) => {
                    Err(DownloadError::Unknown { host, version: version.to_owned() })
                }

                (status, _) => Err(DownloadError::Status { host, status }),
            };
        }

        Err(DownloadError::Endless(host_of(&address).to_owned()))
    }

    /// Whether an address is encrypted, and of one of the hosts.
    fn may_ask(&self, address: &str) -> bool {
        address.starts_with("https://")
            && self.install.hosts.iter().any(|host| host == host_of(address))
    }
}

/// What the plugin has for a computer. `system` can be one of the two kinds of Linux.
pub fn build_for(install: &Install, system: System, processor: Processor) -> Option<&Build> {
    install.builds.iter().find(|build| build.system == system && build.processor == processor)
}

/// An address or a name with the version in it.
pub(crate) fn with(text: &str, version: &str) -> String {
    text.replace(VERSION, version)
}

/// Everything between `https://` and the path. A name, a password, or a port makes it none of the hosts.
fn host_of(address: &str) -> &str {
    let rest = address.split_once("://").map_or(address, |(_, rest)| rest);

    rest.split(['/', '?', '#', '\\']).next().unwrap_or_default()
}

/// The text at the end of names in JSON.
fn found_in(text: &str, names: &[String]) -> Option<String> {
    let whole: Value = serde_json::from_str(text).ok()?;
    let found = names.iter().try_fold(&whole, |value, name| value.get(name))?;

    found.as_str().map(str::to_owned)
}

/// The checksum of a file in what GitHub says about a release:
/// <https://docs.github.com/en/rest/releases/releases#get-a-release-by-tag-name>.
fn in_release(text: &str, file: &str) -> Option<String> {
    let whole: Value = serde_json::from_str(text).ok()?;
    let assets = whole.get("assets")?.as_array()?;

    let mut found =
        assets.iter().filter(|asset| asset.get("name").and_then(Value::as_str) == Some(file));

    // Two of them would leave open which one is right.
    let asset = found.next().filter(|_| found.next().is_none())?;

    asset.get("digest")?.as_str()?.strip_prefix("sha256:").map(str::to_owned)
}

/// The checksum before the name of a file. A `*` there says that nothing was changed for Windows.
fn listed(text: &str, file: &str) -> Option<String> {
    let mut found = text.lines().filter_map(|line| {
        let (sum, name) = line.trim().split_once(char::is_whitespace)?;
        let name = name.trim_start();

        (name.strip_prefix('*').unwrap_or(name) == file).then(|| sum.to_owned())
    });

    // Two of them would leave open which one is right.
    found.next().filter(|_| found.next().is_none())
}
