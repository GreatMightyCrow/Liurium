//! Finding the user's Claude Code and asking it two things: its version, and whether it
//! is signed in. Never from the project or the search path (T15). What it prints beside
//! the version holds account details and is dropped unread (ADR-0024).

use std::{
    io::Read,
    path::{Component, Path, PathBuf, Prefix},
    process::Stdio,
    time::{Duration, Instant},
};

use super::process::command;
use crate::agents::Availability;

/// The oldest version Liurium was tested with.
pub const OLDEST: Version = Version(2, 1, 347);

const CHECK_WITHIN: Duration = Duration::from_secs(20);
const MAX_VERSION_TEXT: u64 = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u32, pub u32, pub u32);

impl Version {
    /// From `2.1.347 (Claude Code)`.
    pub fn parse(text: &str) -> Option<Self> {
        let mut numbers = text.split_whitespace().next()?.splitn(3, '.');
        let mut next = || numbers.next()?.parse().ok();
        Some(Self(next()?, next()?, next()?))
    }
}

/// Where Claude Code's own installer puts it.
pub fn usual_place() -> Option<PathBuf> {
    dirs::home_dir().map(|home| home.join(".local").join("bin").join("claude.exe"))
}

/// Whether Liurium may start this file: an `.exe` with its full path on a drive of this
/// computer. Scripts such as npm's `claude.cmd` would need a shell.
pub fn startable(path: &Path) -> bool {
    let drive = matches!(
        path.components().next(),
        Some(Component::Prefix(prefix)) if matches!(prefix.kind(), Prefix::Disk(_))
    );
    let exe = path
        .extension()
        .is_some_and(|ending| ending.eq_ignore_ascii_case("exe"));
    drive && exe && path.is_absolute() && path.is_file()
}

/// Runs a check to its end, or stops it with everything it started. The exit code, and
/// the beginning of what it printed if `read`.
fn ask(exe: &Path, room: &Path, arguments: &[&str], read: bool) -> Option<(bool, String)> {
    let mut command = command(exe, room);
    command.command_mut().args(arguments).stdin(Stdio::null());
    command
        .command_mut()
        .stdout(if read { Stdio::piped() } else { Stdio::null() });
    let mut child = command.spawn().ok()?;
    let reading = child.stdout().take().map(|output| {
        std::thread::spawn(move || {
            let mut text = String::new();
            output
                .take(MAX_VERSION_TEXT)
                .read_to_string(&mut text)
                .map(|_| text)
                .unwrap_or_default()
        })
    });
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if started.elapsed() < CHECK_WITHIN => {
                std::thread::sleep(Duration::from_millis(20));
            }
            _ => break None,
        }
    };
    if status.is_none() {
        child.start_kill().ok();
        child.wait().ok();
    }
    let text = reading
        .map(|reading| reading.join().unwrap_or_default())
        .unwrap_or_default();
    Some((status?.success(), text))
}

/// What is missing, if anything.
pub fn check(exe: Option<&Path>, room: &Path) -> Availability {
    let Some(exe) = exe.filter(|exe| startable(exe)) else {
        return Availability::NotInstalled;
    };
    let version = match ask(exe, room, &["--version"], true) {
        Some((true, text)) => Version::parse(&text),
        _ => None,
    };
    match version {
        None => return Availability::CheckFailed,
        Some(version) if version < OLDEST => return Availability::TooOld,
        Some(_) => {}
    }
    match ask(exe, room, &["auth", "status"], false) {
        Some((true, _)) => Availability::Ready,
        Some((false, _)) => Availability::NotSignedIn,
        None => Availability::CheckFailed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::temp_dir;

    #[test]
    fn versions_are_read_and_compared_by_number() {
        assert_eq!(Version::parse("2.1.347 (Claude Code)\n"), Some(OLDEST));
        assert!(Version::parse("2.1.1000 (Claude Code)") > Some(OLDEST));
        assert!(Version::parse("2.0.999 (Claude Code)") < Some(OLDEST));
        for text in ["", "Claude Code", "2.1", "2.1.x", "v2.1.347"] {
            assert_eq!(Version::parse(text), None, "{text}");
        }
    }

    #[test]
    fn only_a_program_file_with_its_full_path_on_a_drive_is_started() {
        let dir = temp_dir();
        let file = |name: &str| {
            let path = dir.path().join(name);
            std::fs::write(&path, b"not a program").expect("file");
            path
        };
        let (exe, script) = (file("claude.exe"), file("claude.cmd"));

        assert!(startable(&exe));
        assert!(!startable(&script));
        assert!(!startable(&dir.path().join("missing.exe")));
        assert!(!startable(Path::new("claude.exe")));
        assert!(!startable(Path::new(r"\\server\share\claude.exe")));
        // Not a program at all: a failed check, not a missing sign-in.
        assert_eq!(check(Some(&exe), dir.path()), Availability::CheckFailed);
        assert_eq!(check(None, dir.path()), Availability::NotInstalled);
        assert_eq!(check(Some(&script), dir.path()), Availability::NotInstalled);
    }
}
