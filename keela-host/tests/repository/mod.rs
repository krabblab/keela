//! Repositories that the tests make themselves, and a Git that finds them without a network.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The address of every repository here. The name belongs to nobody.
pub const HOST: &str = "https://git.test/";

/// A folder with repositories, which goes away with the test.
pub struct Repositories(pub PathBuf);

/// A repository in it.
pub struct Repository(pub PathBuf);

impl Repositories {
    pub fn new(folder: &Path) -> Self {
        let _ = fs::remove_dir_all(folder);

        fs::create_dir_all(folder.join("bin")).unwrap();
        fs::create_dir_all(folder.join("repositories")).unwrap();

        let all = Self(folder.to_owned());

        all.set_git("git \"$@\"");
        all
    }

    /// Makes a program that is called like Git from a script. In it, `git` is the right one, which looks for
    /// `https://git.test/` in this folder, and nowhere else.
    pub fn set_git(&self, script: &str) {
        let real = Command::new("sh").args(["-c", "command -v git"]).output().unwrap().stdout;
        let real = String::from_utf8(real).unwrap();
        let folder = self.0.join("repositories");

        let wrapper = format!(
            "#!/bin/sh\nallowed=\"$GIT_ALLOW_PROTOCOL\"\nGIT_ALLOW_PROTOCOL=file\nexport GIT_ALLOW_PROTOCOL\n\
             real=\"{}\"\ngit() {{ \"$real\" -c \"url.file://{}/.insteadOf={HOST}\" \"$@\"; }}\n{}\n",
            real.trim(),
            folder.display(),
            script,
        );

        // Another test can start a program at the same time, which then holds each file that is open here for a
        // moment, and Linux runs no file that somebody can write. So another process writes this one.
        let written = Command::new("sh")
            .args(["-c", "printf %s \"$2\" > \"$1\" && chmod 755 \"$1\"", "sh"])
            .arg(self.git())
            .arg(wrapper)
            .status()
            .unwrap();

        assert!(written.success());
    }

    pub fn git(&self) -> PathBuf {
        self.0.join("bin/git")
    }

    pub fn add(&self, name: &str) -> Repository {
        let repository = Repository(self.0.join("repositories").join(name));

        fs::create_dir_all(&repository.0).unwrap();
        repository.run(&["init", "--quiet", "--initial-branch=main"], "");
        repository
    }
}

impl Drop for Repositories {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Repository {
    /// Runs Git with the same identity and settings on every machine.
    pub fn run(&self, arguments: &[&str], input: &str) -> String {
        let mut command = Command::new("git");

        for (name, _) in std::env::vars().filter(|(name, _)| name.starts_with("GIT_")) {
            command.env_remove(name);
        }

        for who in ["AUTHOR", "COMMITTER"] {
            command
                .env(format!("GIT_{who}_NAME"), "Ada")
                .env(format!("GIT_{who}_EMAIL"), "ada@example.com")
                .env(format!("GIT_{who}_DATE"), "2026-01-01T00:00:00Z");
        }

        let mut running = command
            .args(arguments)
            .current_dir(&self.0)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();

        std::io::Write::write_all(&mut running.stdin.take().unwrap(), input.as_bytes()).unwrap();

        let output = running.wait_with_output().unwrap();

        assert!(output.status.success(), "{arguments:?}");

        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    }

    /// Commits these files beside those that are there, and gives the ID.
    pub fn commit(&self, files: &[(&str, &str)]) -> String {
        for (path, text) in files {
            let path = self.0.join(path);

            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }

        self.run(&["add", "--all"], "");
        self.run(&["commit", "--quiet", "--allow-empty", "--message=Setup"], "");
        self.run(&["rev-parse", "HEAD"], "")
    }

    /// Commits a tree with lines as `git mktree` reads them, also one that no folder can hold.
    #[allow(dead_code, reason = "not every test needs it")]
    pub fn commit_tree(&self, lines: &str) -> String {
        let tree = self.run(&["mktree"], lines);

        self.commit_of(&tree)
    }

    #[allow(dead_code, reason = "not every test needs it")]
    pub fn commit_of(&self, tree: &str) -> String {
        let commit = self.run(&["commit-tree", tree, "-m", "Setup"], "");

        self.run(&["update-ref", "refs/heads/main", &commit], "");
        commit
    }

    #[allow(dead_code, reason = "not every test needs it")]
    pub fn blob(&self, text: &str) -> String {
        self.run(&["hash-object", "-w", "--stdin"], text)
    }
}
