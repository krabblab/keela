//! Groups of processes, and what happens to them when somebody ends the program.

use std::collections::HashMap;
use std::io;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, ExitStatus};
use std::sync::{Mutex, MutexGuard, Once, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use rustix::io::Errno;

use rustix::process::{
    Pid, Signal, WaitId, WaitIdOptions, getpgid, kill_process, kill_process_group, waitid,
};

use signal_hook::consts::{SIGCHLD, SIGHUP, SIGINT, SIGQUIT, SIGTERM};
use signal_hook::iterator::Signals;
use signal_hook::low_level::emulate_default_handler;

use super::Hold;
use super::kin::Kin;

/// How many times somebody looks for what is left. What is being ended can still start something.
const MOST_LOOKS: usize = 100;

/// The first process of each group that runs. As long as one is here, the system gives its number to
/// nobody else, so a signal cannot reach a stranger.
static RUNNING: Mutex<Option<HashMap<Pid, Held>>> = Mutex::new(None);

#[derive(Debug)]
struct Held {
    hold: Hold,
    /// What an agent started.
    kin: Option<Kin>,
}

#[derive(Debug, Clone)]
pub(crate) struct Group(Pid);

fn running() -> MutexGuard<'static, Option<HashMap<Pid, Held>>> {
    RUNNING.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Group {
    /// Starts a command in a session and a group of its own. Without the terminal of the program, a
    /// command that asks for a password there fails at once, instead of waiting in the background.
    ///
    /// With a limit, each process in it can have so many bytes of memory.
    #[allow(unsafe_code)]
    pub fn start(command: &mut Command, hold: Hold) -> io::Result<(Child, Self)> {
        let Hold { memory, is_agent } = hold;
        let kin = is_agent.then(|| Kin::new(command));

        // A command of the user gets them like in a terminal. An agent works for whoever wrote its prompt.
        let left_open = if is_agent { left_open() } else { Vec::new() };

        // SAFETY: this runs between the two halves of a start, where only plain calls to the system
        // are allowed. `setsid` is one, and so are those that read and set a limit, a signal, or what a
        // file descriptor does at a start. Nothing here asks for memory.
        unsafe {
            command.pre_exec(move || {
                rustix::process::setsid()?;

                #[cfg(target_os = "linux")]
                if let Some(memory) = memory {
                    limit(memory)?;
                }

                // Nothing else is left to stop an agent when the system ends the program with force.
                #[cfg(target_os = "linux")]
                if is_agent {
                    rustix::process::set_parent_process_death_signal(Some(Signal::TERM))?;
                }

                for number in &left_open {
                    libc::fcntl(*number, libc::F_SETFD, libc::FD_CLOEXEC);
                }

                Ok(())
            });
        }

        // Only Linux keeps such a limit. For the others, `is_within` looks.
        #[cfg(not(target_os = "linux"))]
        let _ = (memory, is_agent);

        // Nothing can start while the program is being ended.
        let mut running = running();

        let child = command.spawn()?;
        let first = Pid::from_child(&child);

        running.get_or_insert_default().insert(first, Held { hold, kin });

        Ok((child, Self(first)))
    }

    /// Whether everything in it together has no more memory than this. Linux takes care of it itself.
    #[cfg(target_os = "linux")]
    #[allow(clippy::unused_self)]
    pub fn is_within(&self, _: u64) -> bool {
        true
    }

    /// Whether everything in it together has no more memory than this, as far as anybody can tell.
    #[cfg(not(target_os = "linux"))]
    pub fn is_within(&self, memory: u64) -> bool {
        memory_of(self.0).is_none_or(|used| used <= memory)
    }

    /// Asks everything in it to end.
    pub fn ask_to_stop(&self) {
        self.send(Signal::TERM);
    }

    pub fn stop(&self) {
        self.send(Signal::KILL);
    }

    /// Remembers what an agent started so far, because that can leave it.
    pub fn look(&self) {
        if let Some(kin) = running().as_mut().and_then(|all| all.get_mut(&self.0)?.kin.as_mut()) {
            kin.look(self.0);
        }
    }

    fn send(&self, signal: Signal) {
        if let Some(held) = running().as_mut().and_then(|running| running.get_mut(&self.0)) {
            held.send(self.0, signal);
        }
    }

    /// Waits for the command, and ends what it left behind.
    pub fn wait(self, mut child: Child) -> io::Result<ExitStatus> {
        // Its number stays taken until `wait` below.
        let seen = loop {
            match waitid(WaitId::Pid(self.0), WaitIdOptions::EXITED | WaitIdOptions::NOWAIT) {
                Err(Errno::INTR) => {}
                seen => break seen,
            }
        };

        // When the system does not know it, its number can belong to somebody else already.
        if seen.is_ok() {
            self.stop();
        }

        if let Some(running) = running().as_mut() {
            running.remove(&self.0);
        }

        seen?;
        child.wait()
    }
}

impl Held {
    fn send(&mut self, first: Pid, signal: Signal) {
        // Once one of them has ended, nobody can tell any more whom it started.
        let mut living = self.kin.as_mut().map(|kin| kin.living(first)).unwrap_or_default();

        // It fails only when everything has ended already.
        let _ = kill_process_group(first, signal);

        living = apart_from(first, living);

        for _ in 0..MOST_LOOKS {
            for process in &living {
                let _ = kill_process(*process, signal);
            }

            // Only what nobody can refuse is worth another look.
            let Some(kin) = self.kin.as_mut().filter(|_| signal == Signal::KILL) else {
                return;
            };

            living = kin.living(first);

            if living.is_empty() {
                return;
            }

            thread::sleep(Duration::from_millis(5));
        }
    }
}

/// What whoever started the program left open for everything that starts from here. Whatever the program opens itself
/// ends at such a start.
#[allow(unsafe_code)]
fn left_open() -> Vec<i32> {
    let numbers = std::fs::read_dir("/dev/fd").into_iter().flatten().flatten();

    numbers
        .filter_map(|entry| entry.file_name().to_str()?.parse().ok())
        .filter(|number| *number > libc::STDERR_FILENO)
        .filter(|number| {
            // SAFETY: this only reads a number of the system, also when nothing is open there any more.
            let flags = unsafe { libc::fcntl(*number, libc::F_GETFD) };

            flags >= 0 && flags & libc::FD_CLOEXEC == 0
        })
        .collect()
}

/// Those that are not in a group. Many programs take a second request to end for one to leave everything as it is.
fn apart_from(group: Pid, mut processes: Vec<Pid>) -> Vec<Pid> {
    processes.retain(|process| getpgid(Some(*process)) != Ok(group));

    processes
}

/// Makes sure that no command outlives the program when somebody ends it.
pub(crate) fn watch() {
    static ONCE: Once = Once::new();

    ONCE.call_once(|| {
        // Whoever started the program can have said that nobody waits for its children. The system would
        // then forget how a command ended, and give its number away.
        listen_to_children();

        let ends =
            [SIGINT, SIGQUIT, SIGTERM, SIGHUP].into_iter().filter(|signal| !is_ignored(*signal));

        // Without it, the program still ends, and only its commands stay.
        let Ok(mut signals) = Signals::new(ends) else {
            return;
        };

        thread::spawn(move || {
            for signal in signals.forever() {
                // Holding this until the end keeps the program from starting anything else.
                let mut running = running();

                end_all(running.get_or_insert_default());
                crate::folders::remove_temporary();

                // The program ends as if nobody had listened, so that others see why.
                let _ = emulate_default_handler(signal);
            }
        });
    });
}

/// Gives this process and all that it starts so much room for addresses, unless it has less already.
#[cfg(target_os = "linux")]
fn limit(memory: u64) -> io::Result<()> {
    use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};

    let most = getrlimit(Resource::As).maximum.map_or(memory, |most| most.min(memory));

    Ok(setrlimit(Resource::As, Rlimit { current: Some(most), maximum: Some(most) })?)
}

/// The memory of a group in bytes, as the system lists it for people.
#[cfg(any(test, not(target_os = "linux")))]
fn memory_of(group: Pid) -> Option<u64> {
    let list = Command::new("/bin/ps").args(["-A", "-o", "pgid=", "-o", "rss="]).output().ok()?;
    let list = String::from_utf8(list.stdout).ok()?;
    let group = group.as_raw_nonzero().to_string();

    let used = list.lines().filter_map(|line| {
        let (of, kilobytes) = line.trim().split_once(char::is_whitespace)?;

        (of == group).then(|| kilobytes.trim().parse::<u64>().ok()).flatten()
    });

    Some(used.sum::<u64>() * 1024)
}

fn end_all(groups: &mut HashMap<Pid, Held>) {
    let patience = groups.values().map(|held| held.hold.patience()).max().unwrap_or_default();
    let until = Instant::now() + patience;

    for (first, held) in groups.iter_mut() {
        held.send(*first, Signal::TERM);
    }

    while Instant::now() < until && groups.keys().any(|first| is_running(*first)) {
        thread::sleep(Duration::from_millis(10));
    }

    for (first, held) in groups.iter_mut() {
        held.send(*first, Signal::KILL);
    }
}

fn is_running(first: Pid) -> bool {
    let options = WaitIdOptions::EXITED | WaitIdOptions::NOWAIT | WaitIdOptions::NOHANG;

    matches!(waitid(WaitId::Pid(first), options), Ok(None))
}

#[allow(unsafe_code)]
fn listen_to_children() {
    if !is_ignored(SIGCHLD) {
        return;
    }

    // SAFETY: the usual action runs no code of this program.
    unsafe {
        libc::signal(SIGCHLD, libc::SIG_DFL);
    }
}

/// Whether whoever started the program said that this signal does not count, as `nohup` does.
#[allow(unsafe_code)]
fn is_ignored(signal: i32) -> bool {
    // SAFETY: without a new action, this only writes the current one into a value that lives here,
    // and all zeros are such a value.
    unsafe {
        let mut current: libc::sigaction = std::mem::zeroed();

        libc::sigaction(signal, std::ptr::null(), &raw mut current) == 0
            && current.sa_sigaction == libc::SIG_IGN
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whoever_is_in_the_group_is_asked_to_end_once() {
        let mut command = Command::new("sh");

        command.args(["-c", "sleep 60 & sleep 60"]);

        let hold = Hold { is_agent: true, ..Hold::default() };
        let (child, group) = Group::start(&mut command, hold).unwrap();
        let mut other = Command::new("sleep").arg("60").process_group(0).spawn().unwrap();
        let elsewhere = Pid::from_child(&other);

        let living = running()
            .as_mut()
            .unwrap()
            .get_mut(&group.0)
            .unwrap()
            .kin
            .as_mut()
            .unwrap()
            .living(group.0);

        assert!(living.contains(&group.0), "{living:?}");

        let asked = [living, vec![elsewhere]].concat();

        assert_eq!(apart_from(group.0, asked), [elsewhere]);

        group.stop();
        group.wait(child).unwrap();
        other.kill().unwrap();
        other.wait().unwrap();
    }

    #[test]
    fn the_memory_of_a_group_is_that_of_everything_in_it() {
        if !std::path::Path::new("/bin/ps").exists() {
            return;
        }

        let mut command = Command::new("sh");

        command.args(["-c", "sleep 60 & sleep 60"]);

        let (child, group) = Group::start(&mut command, Hold::default()).unwrap();
        let started = Instant::now();
        let mut used = memory_of(group.0).unwrap();

        // A system can show a program before anything of it is loaded.
        while used < 100_000 && started.elapsed() < Duration::from_secs(10) {
            thread::sleep(Duration::from_millis(20));
            used = memory_of(group.0).unwrap();
        }

        group.stop();
        group.clone().wait(child).unwrap();

        assert!((100_000..100_000_000).contains(&used), "{used}");
        assert_eq!(memory_of(group.0), Some(0));
    }
}
