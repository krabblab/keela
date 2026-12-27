//! The login that Git has saved for an address.
//!
//! Git keeps none itself. It asks a helper that somebody chose, such as the keychain of the system. So this
//! one call runs as they would run it, with their settings and their environment, and it only gets the
//! address. What comes back stays in memory, and goes to the server of this address alone.

use std::env;
use std::path::Path;
use std::process::Command;
use std::time::Instant;

use crate::git::{GitError, PATIENCE, finished};
use crate::process::Limits;

/// More than any token has.
const MOST_ANSWER_BYTES: usize = 100_000;

const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// A name and a password, which nothing shows.
pub(crate) struct Login {
    password: String,
    /// Both as a server reads them.
    encoded: String,
}

impl Login {
    /// Asks for the one that belongs to an address. There is none when nobody saved any, and nobody is asked
    /// for it then.
    pub fn saved(program: &Path, folder: &Path, address: &str) -> Result<Option<Self>, GitError> {
        let mut command = Command::new(program);

        command.args(["-c", "credential.interactive=false", "credential", "fill"]);

        // Whoever calls Keela from a hook has variables that name another repository. Those with settings are
        // part of how somebody uses Git.
        for (name, _) in env::vars_os() {
            let name = name.to_string_lossy();

            if name.starts_with("GIT_") && !name.starts_with("GIT_CONFIG") {
                command.env_remove(&*name);
            }
        }

        command
            .current_dir(folder)
            // No settings from a repository around this folder.
            .env("GIT_CEILING_DIRECTORIES", folder.parent().unwrap_or(folder))
            .env("GIT_TERMINAL_PROMPT", "0")
            // An empty one keeps Git from every program that opens a window.
            .env("GIT_ASKPASS", "")
            .env("GCM_INTERACTIVE", "never");

        let limits = Limits {
            until: Instant::now() + PATIENCE,
            // A helper can be any program, and some reserve much more than they use.
            most_memory: None,
            most_output: MOST_ANSWER_BYTES,
            most_said: 0,
            keeps_end: false,
        };

        let ended = finished(&mut command, format!("url={address}\n\n").into(), &limits, || true)
            .map_err(|error| match error {
            GitError::Slow => GitError::Helper,
            error => error,
        })?;

        // What it says about a failure can have the password in it, so nobody passes that on.
        Ok(ended.status.success().then(|| Self::read(&ended.output)).flatten())
    }

    fn read(answer: &[u8]) -> Option<Self> {
        let answer = str::from_utf8(answer).ok()?;
        let find = |name| answer.lines().find_map(|line| line.strip_prefix(name));
        let (user, password) = (find("username=")?, find("password=")?);

        if password.is_empty() {
            return None;
        }

        Some(Self {
            password: password.to_owned(),
            encoded: base64(format!("{user}:{password}").as_bytes()),
        })
    }

    /// Gives it to Git for one command. Other people on this computer can read the arguments of a program, and not
    /// its environment.
    pub fn give_to(&self, command: &mut Command) {
        command
            .env("GIT_CONFIG_COUNT", "1")
            .env("GIT_CONFIG_KEY_0", "http.extraHeader")
            .env("GIT_CONFIG_VALUE_0", format!("Authorization: Basic {}", self.encoded));
    }

    /// Whether a text has it, as when a server sends back what it got.
    pub fn is_in(&self, text: &str) -> bool {
        text.contains(&self.password) || text.contains(&self.encoded)
    }
}

fn base64(bytes: &[u8]) -> String {
    let mut text = String::new();

    for three in bytes.chunks(3) {
        let at = |index: usize| u32::from(three.get(index).copied().unwrap_or(0));
        let bits = at(0) << 16 | at(1) << 8 | at(2);

        for place in 0..4 {
            let six = (bits >> (18 - 6 * place) & 63) as usize;
            let letter = if place > three.len() { b'=' } else { LETTERS[six] };

            text.push(char::from(letter));
        }
    }

    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_login_is_written_as_a_server_reads_it() {
        // The first one is from RFC 7617, and the second one from RFC 4648.
        for (text, wanted) in [
            ("Aladdin:open sesame", "QWxhZGRpbjpvcGVuIHNlc2FtZQ=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
            ("", ""),
            ("\u{ff}\u{fe}?>", "w7/Dvj8+"),
        ] {
            assert_eq!(base64(text.as_bytes()), wanted);
        }
    }

    #[test]
    fn an_answer_without_a_password_is_no_login() {
        for answer in ["", "username=ada\n", "username=ada\npassword=\n", "password=hunter2\n"] {
            assert!(Login::read(answer.as_bytes()).is_none(), "{answer}");
        }

        let login = Login::read(b"protocol=https\nusername=ada\npassword=a=b\n").unwrap();

        assert_eq!(login.encoded, base64(b"ada:a=b"));
        assert!(login.is_in("remote: you sent a=b"));
        assert!(!login.is_in("remote: ada is unknown"));
    }
}
