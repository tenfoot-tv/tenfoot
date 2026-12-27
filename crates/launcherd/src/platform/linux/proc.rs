//! Reading `/proc`: which processes run, what they run and who started them.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};

/// One process, as `/proc/<pid>/stat` tells it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Process {
    pub pid: u32,
    pub parent: u32,
    /// When it started (clock ticks since boot): with the ID, names one
    /// process for good, although numbers are used again.
    pub started: u64,
    /// Ended, and only waiting for its parent to notice.
    pub ended: bool,
}

/// `pid (name) state ppid ...`; the name may hold spaces and brackets.
pub fn parse_stat(text: &str) -> Option<Process> {
    let pid = text.split_once(' ')?.0.parse().ok()?;
    let mut rest = text.rsplit_once(')')?.1.split_whitespace();
    let state = rest.next()?;
    let parent = rest.next()?.parse().ok()?;
    // Field 22; the state is field 3 and the parent 4.
    let started = rest.nth(17)?.parse().ok()?;
    Some(Process { pid, parent, started, ended: matches!(state, "Z" | "X") })
}

pub fn process(pid: u32) -> Option<Process> {
    parse_stat(&std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?)
}

/// Every running process.
pub fn all() -> BTreeMap<u32, Process> {
    let Ok(entries) = std::fs::read_dir("/proc") else { return BTreeMap::new() };
    entries
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().to_str()?.parse().ok())
        .filter_map(process)
        .filter(|p| !p.ended)
        .map(|p| (p.pid, p))
        .collect()
}

/// `roots` and everything they started, directly or not.
pub fn with_children(roots: &BTreeSet<u32>, all: &BTreeMap<u32, Process>) -> BTreeSet<u32> {
    let mut found: BTreeSet<u32> = roots.iter().copied().filter(|p| all.contains_key(p)).collect();
    loop {
        let more: Vec<u32> =
            all.values().filter(|p| found.contains(&p.parent) && !found.contains(&p.pid)).map(|p| p.pid).collect();
        if more.is_empty() {
            return found;
        }
        found.extend(more);
    }
}

fn zero_separated(pid: u32, file: &str) -> Vec<Vec<u8>> {
    let bytes = std::fs::read(format!("/proc/{pid}/{file}")).unwrap_or_default();
    bytes.split(|b| *b == 0).filter(|part| !part.is_empty()).map(<[u8]>::to_vec).collect()
}

pub fn arguments(pid: u32) -> Vec<OsString> {
    zero_separated(pid, "cmdline").into_iter().map(OsString::from_vec).collect()
}

/// One variable a process was started with (only this user's processes).
pub fn variable(pid: u32, name: &str) -> Option<String> {
    let prefix = format!("{name}=");
    zero_separated(pid, "environ")
        .into_iter()
        .find_map(|v| v.strip_prefix(prefix.as_bytes()).map(|v| String::from_utf8_lossy(v).into_owned()))
}

/// The program file a process runs; one replaced by an update says
/// "(deleted)" after its name.
pub fn program(pid: u32) -> Option<PathBuf> {
    let path = std::fs::read_link(format!("/proc/{pid}/exe")).ok()?;
    match path.to_str().and_then(|p| p.strip_suffix(" (deleted)")) {
        Some(kept) => Some(PathBuf::from(kept)),
        None => Some(path),
    }
}

/// Lower-case program name (`helium`), empty when it cannot be read.
pub fn program_name(pid: u32) -> String {
    let from_file = program(pid).and_then(|p| Some(p.file_name()?.to_string_lossy().to_lowercase()));
    from_file
        .or_else(|| std::fs::read_to_string(format!("/proc/{pid}/comm")).ok().map(|c| c.trim().to_lowercase()))
        .unwrap_or_default()
}

/// Whether a process belongs to what is installed in `folder`: its program,
/// its working folder or a file it was started with. A Windows game under
/// Proton runs Wine's program, so the program alone is not enough.
pub fn works_in(pid: u32, folder: &Path) -> bool {
    program(pid).is_some_and(|p| p.starts_with(folder))
        || std::fs::read_link(format!("/proc/{pid}/cwd")).is_ok_and(|p| p.starts_with(folder))
        || arguments(pid).iter().any(|a| Path::new(a).starts_with(folder))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_with_brackets_does_not_confuse_the_numbers() {
        let line = "42 (Web (Content) 1) S 7 42 42 0 -1 4194304 1 0 0 0 1 2 0 0 20 0 30 0 987654 1 1";
        assert_eq!(parse_stat(line), Some(Process { pid: 42, parent: 7, started: 987_654, ended: false }));
        assert!(parse_stat("5 (x) Z 1 5 5 0 -1 0 0 0 0 0 0 0 0 0 20 0 1 0 10 0 0").unwrap().ended);
        assert_eq!(parse_stat("nonsense"), None);
    }

    #[test]
    fn a_tree_holds_children_of_children() {
        let p = |pid, parent| (pid, Process { pid, parent, started: 1, ended: false });
        let all = BTreeMap::from([p(1, 0), p(10, 1), p(11, 10), p(12, 11), p(20, 1)]);
        assert_eq!(with_children(&BTreeSet::from([10]), &all), BTreeSet::from([10, 11, 12]));
        assert!(with_children(&BTreeSet::from([99]), &all).is_empty(), "an ended program has no tree");
    }

    #[test]
    fn this_test_program_reads_itself() {
        let me = std::process::id();
        assert!(all().contains_key(&me));
        assert_eq!(program(me), std::env::current_exe().ok());
        assert!(works_in(me, std::env::current_exe().unwrap().parent().unwrap()));
        assert!(!works_in(me, Path::new("/nowhere")));
    }
}
