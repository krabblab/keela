//! Finds everything that a command started, also what left its group for one of its own.
//!
//! Agents start their commands like that. Each process that comes from one has a mark in its environment, and those
//! that lost it are known by whoever started them, as long as somebody looks in time.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rustix::process::Pid;

/// Holds one mark for each agent around a process, because an agent can run a program that asks another one.
const MARKS: &str = "KEELA_CALLS";

/// How often somebody looks who is there while the command runs.
const BETWEEN: Duration = Duration::from_secs(1);

#[derive(Debug)]
pub(super) struct Kin {
    mark: String,
    /// Those that were seen, each with when it began. The system gives a number to another process later.
    known: HashMap<Pid, String>,
    seen: Option<Instant>,
}

/// A process that runs, as the system lists it.
#[derive(Debug)]
struct Process {
    id: Pid,
    parent: Option<Pid>,
    began: String,
    is_marked: bool,
}

impl Kin {
    /// Marks a command that did not start yet, with everything that it will start.
    pub fn new(command: &mut Command) -> Self {
        static COUNT: AtomicU64 = AtomicU64::new(0);

        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
        let mark = format!("{}-{count}-{now}", std::process::id());

        let mut marks = std::env::var_os(MARKS).unwrap_or_default();

        if !marks.is_empty() {
            marks.push(OsString::from(","));
        }

        marks.push(&mark);
        command.env(MARKS, marks);

        Self { mark, known: HashMap::new(), seen: None }
    }

    /// Remembers who is there, unless somebody did just now.
    pub fn look(&mut self, first: Pid) {
        if self.seen.is_none_or(|seen| seen.elapsed() >= BETWEEN) {
            self.living(first);
            self.seen = Some(Instant::now());
        }
    }

    /// Everything that comes from the command and still runs.
    pub fn living(&mut self, first: Pid) -> Vec<Pid> {
        self.living_of(first, &processes(&self.mark))
    }

    fn living_of(&mut self, first: Pid, all: &[Process]) -> Vec<Pid> {
        let known = |process: &&Process| {
            process.id == first
                || process.is_marked
                || self.known.get(&process.id) == Some(&process.began)
        };

        let mut living: HashSet<_> = all.iter().filter(known).map(|process| process.id).collect();

        // Whoever comes from one of them belongs to them, however deep.
        loop {
            let before = living.len();

            let is_child =
                |process: &&Process| process.parent.is_some_and(|parent| living.contains(&parent));

            let children: Vec<_> = all.iter().filter(is_child).map(|child| child.id).collect();

            living.extend(children);

            if living.len() == before {
                break;
            }
        }

        let living = all.iter().filter(|process| living.contains(&process.id));

        self.known = living.map(|process| (process.id, process.began.clone())).collect();
        self.known.keys().copied().collect()
    }
}

/// What runs right now. One that has ended and only waits for its parent does not count.
#[cfg(target_os = "linux")]
fn processes(mark: &str) -> Vec<Process> {
    let folders = std::fs::read_dir("/proc").into_iter().flatten().flatten();

    let read = |folder: std::fs::DirEntry| {
        let id = Pid::from_raw(folder.file_name().to_str()?.parse().ok()?)?;
        let status = std::fs::read_to_string(folder.path().join("stat")).ok()?;

        // The name of the program is in parentheses, and can have some itself.
        let (_, rest) = status.rsplit_once(')')?;
        let parts: Vec<_> = rest.split_whitespace().collect();

        if matches!(*parts.first()?, "Z" | "X") {
            return None;
        }

        let parent = Pid::from_raw(parts.get(1)?.parse().ok()?);

        // Nobody but its user can read it, and a stranger has no mark.
        let around = std::fs::read(folder.path().join("environ")).unwrap_or_default();

        let is_marked = around
            .split(|byte| *byte == 0)
            .filter_map(|variable| variable.strip_prefix(MARKS.as_bytes())?.strip_prefix(b"="))
            .any(|marks| marks.split(|byte| *byte == b',').any(|one| one == mark.as_bytes()));

        Some(Process { id, parent, began: (*parts.get(19)?).to_owned(), is_marked })
    };

    folders.filter_map(read).collect()
}

#[cfg(not(target_os = "linux"))]
fn processes(mark: &str) -> Vec<Process> {
    listed(mark, &["-A", "-E"])
}

/// The same from the list that the system makes for people. The flags ask for all processes with their environment,
/// which the system leaves out for its own programs.
#[cfg(any(test, not(target_os = "linux")))]
fn listed(mark: &str, flags: &[&str]) -> Vec<Process> {
    /// The day, the month, its number, the time, and the year.
    const PARTS_OF_BEGIN: usize = 5;

    let mut command = Command::new("/bin/ps");

    command.args(flags).env("LC_ALL", "C");
    command.args("-ww -o pid= -o ppid= -o state= -o lstart= -o command=".split(' '));

    let Ok(list) = command.output() else {
        return Vec::new();
    };

    let read = |line: &str| {
        let mut parts = line.split_whitespace();

        let id = Pid::from_raw(parts.next()?.parse().ok()?)?;
        let parent = Pid::from_raw(parts.next()?.parse().ok()?);

        if parts.next()?.starts_with('Z') {
            return None;
        }

        let began = parts.by_ref().take(PARTS_OF_BEGIN).collect::<Vec<_>>().join(" ");

        let is_marked = parts
            .filter_map(|part| part.strip_prefix(MARKS)?.strip_prefix('='))
            .any(|marks| marks.split(',').any(|one| one == mark));

        Some(Process { id, parent, began, is_marked })
    };

    String::from_utf8_lossy(&list.stdout).lines().filter_map(read).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(number: i32) -> Pid {
        Pid::from_raw(number).unwrap()
    }

    fn process(number: i32, parent: i32, began: &str, is_marked: bool) -> Process {
        Process {
            id: id(number),
            parent: Pid::from_raw(parent),
            began: began.to_owned(),
            is_marked,
        }
    }

    fn numbers(found: Vec<Pid>) -> Vec<i32> {
        let mut numbers: Vec<_> = found.iter().map(|id| id.as_raw_nonzero().get()).collect();

        numbers.sort_unstable();
        numbers
    }

    #[test]
    fn whoever_was_seen_stays_known_until_its_number_is_that_of_another() {
        let mut kin = Kin::new(&mut Command::new("none"));

        let before = [
            process(1, 0, "a", false),
            process(10, 1, "b", true),
            // It has no mark any more.
            process(11, 10, "c", false),
            process(12, 11, "d", false),
            process(20, 1, "b", false),
        ];

        assert_eq!(numbers(kin.living_of(id(10), &before)), [10, 11, 12]);

        // Whoever started them has ended, and the system took them over.
        let after = [
            process(1, 0, "a", false),
            process(11, 1, "c", false),
            process(12, 1, "e", false),
            process(13, 11, "e", false),
            process(14, 1, "e", true),
        ];

        assert_eq!(numbers(kin.living_of(id(10), &after)), [11, 13, 14]);
        assert_eq!(numbers(kin.living_of(id(10), &before[..1])), [0; 0]);
    }

    #[test]
    fn a_mark_is_found_wherever_the_process_went() {
        let mut command = Command::new("sleep");
        let mut kin = Kin::new(&mut command);

        std::os::unix::process::CommandExt::process_group(&mut command, 0);

        let mut child = command.arg("60").spawn().unwrap();
        let itself = Pid::from_child(&child);

        // No process has the number of the first one here.
        let nobody = id(i32::MAX);
        let start = Instant::now();

        // Its environment is there once it is another program than this one.
        while kin.living(nobody).is_empty() && start.elapsed().as_secs() < 10 {}

        // The system hides the environment of its own programs on macOS.
        if cfg!(target_os = "linux") {
            assert_eq!(kin.living(nobody), [itself]);
        }

        assert_eq!(kin.living(itself), [itself]);

        if cfg!(target_os = "linux") && std::path::Path::new("/bin/ps").exists() {
            let list = listed(&kin.mark, &["axe"]);
            let marked = list.iter().filter(|process| process.is_marked).map(|process| process.id);

            assert_eq!(marked.collect::<Vec<_>>(), [itself]);
            assert!(list.iter().any(|process| process.id == itself && process.parent.is_some()));
        }

        child.kill().unwrap();
        child.wait().unwrap();

        assert_eq!(numbers(kin.living(itself)), [0; 0]);
    }
}
