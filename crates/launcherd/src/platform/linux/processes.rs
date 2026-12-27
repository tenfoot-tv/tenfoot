//! `AppProcesses` for Linux.
//!
//! - **Programs** start in a process group of their own, marked with a
//!   variable in their environment ([`MARK`]). Children inherit it even when
//!   they leave the group or outlive their parent, so the tree is every
//!   process with the mark and everything those started (a browser's helpers
//!   hide their environment, but not their parent). It plays the part of
//!   Windows' job object.
//! - **Menu entries** (`.desktop`) are read again at every start, so an app
//!   that was updated or moved by its package still opens.
//! - **Browser hand-over** (plan §4.3): a browser that was already open on the
//!   app's profile folder takes over and the new process ends; it is found by
//!   the folder on its command line.
//! - **Games**: a store starts them; the tree is what runs from their folder.
//!
//! If the daemon dies, its apps stay open for a moment: the next daemon ends
//! what carries the mark of one that is gone ([`LinuxProcesses::end_leftovers`]).

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use launcher_core::desktop_entry::DesktopEntry;
use rustix::process::{Pid, Signal, kill_process};

use super::proc::{self, Process};
use crate::platform::AppProcesses;

/// In the environment of every program Tenfoot starts:
/// `<daemon's process ID>-<its start time>:<app>:<count>`.
pub const MARK: &str = "TENFOOT_APP_TREE";
/// A list of processes this fresh answers again (the run loop asks for each
/// app in turn, every half second).
const FRESH: Duration = Duration::from_millis(200);
/// How long [`AppProcesses::kill_tree`] goes on finding new children.
const KILL_LIMIT: Duration = Duration::from_secs(2);

struct Tree {
    mark: String,
    /// The started process; `None` for a game (the store started it).
    main: Option<Child>,
    exit: Option<i32>,
    /// The browser profile folder on the command line.
    profile: Option<PathBuf>,
    /// A game: where its files are.
    folder: Option<PathBuf>,
    /// Seen with nothing left. Nothing can come back until Tenfoot starts the
    /// app again (a new tree), so closed apps cost nothing at home.
    ended: Cell<bool>,
}

#[derive(Default)]
struct Seen {
    at: Option<Instant>,
    all: BTreeMap<u32, Process>,
    /// The mark of each process looked at so far (it never changes), by ID and start time.
    marks: BTreeMap<(u32, u64), Option<String>>,
}

pub struct LinuxProcesses {
    trees: RefCell<BTreeMap<String, Tree>>,
    seen: RefCell<Seen>,
    daemon: String,
}

impl Default for LinuxProcesses {
    fn default() -> LinuxProcesses {
        LinuxProcesses::new()
    }
}

/// Names one daemon for good: a process ID alone may be used again.
fn daemon_name(pid: u32) -> Option<String> {
    proc::process(pid).filter(|p| !p.ended).map(|p| format!("{pid}-{}", p.started))
}

/// `--user-data-dir=<dir>` (Chromium) or `-profile <dir>` (Firefox).
fn profile_folder(args: &[OsString]) -> Option<PathBuf> {
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        if let Some(dir) = arg.to_str().and_then(|a| a.strip_prefix("--user-data-dir=")) {
            return Some(PathBuf::from(dir));
        }
        if arg == "-profile" {
            return it.next().map(PathBuf::from);
        }
    }
    None
}

/// What to run for `program`: itself, or the command in a menu entry.
fn command_for(program: &Path, args: &[String], working_dir: Option<&Path>) -> Result<Command, String> {
    let mut command = if program.extension().is_some_and(|e| e.eq_ignore_ascii_case("desktop")) {
        let text = std::fs::read_to_string(program).map_err(|e| format!("{} is gone ({e})", program.display()))?;
        let entry = DesktopEntry::parse(&text, &[]).ok_or_else(|| format!("{} is not an app", program.display()))?;
        let words = entry.command(program).ok_or_else(|| format!("{} has no command", program.display()))?;
        let mut command = Command::new(&words[0]);
        command.args(&words[1..]);
        if let Some(dir) = entry.working_dir.as_deref().filter(|d| Path::new(d).is_dir()) {
            command.current_dir(dir);
        }
        command
    } else {
        Command::new(program)
    };
    command.args(args);
    if let Some(dir) = working_dir {
        command.current_dir(dir);
    }
    Ok(command)
}

fn end(pid: u32) {
    if let Some(pid) = i32::try_from(pid).ok().and_then(Pid::from_raw) {
        // Fails only when it has already gone.
        let _ = kill_process(pid, Signal::KILL);
    }
}

impl Tree {
    /// Notices that the started process ended (which also lets the system
    /// forget it).
    fn look_at_main(&mut self) {
        if let Some(status) = self.main.as_mut().and_then(|c| c.try_wait().ok().flatten()) {
            // Ended by a signal: the shell's way of saying which.
            self.exit = status.code().or_else(|| status.signal().map(|s| 128 + s));
            self.main = None;
        }
    }
}

impl Seen {
    fn refresh(&mut self) {
        if self.at.is_some_and(|at| at.elapsed() < FRESH) {
            return;
        }
        self.all = proc::all();
        self.at = Some(Instant::now());
        let all = &self.all;
        self.marks.retain(|(pid, started), _| all.get(pid).is_some_and(|p| p.started == *started));
    }

    fn marked(&mut self, mark: &str) -> BTreeSet<u32> {
        let Seen { all, marks, .. } = self;
        all.values()
            .filter(|p| {
                let its = marks.entry((p.pid, p.started)).or_insert_with(|| proc::variable(p.pid, MARK));
                its.as_deref() == Some(mark)
            })
            .map(|p| p.pid)
            .collect()
    }
}

impl LinuxProcesses {
    pub fn new() -> LinuxProcesses {
        let me = std::process::id();
        LinuxProcesses {
            trees: RefCell::default(),
            seen: RefCell::default(),
            daemon: daemon_name(me).unwrap_or_else(|| me.to_string()),
        }
    }

    /// Ends what a daemon that is gone left open (Windows does it by itself,
    /// through the job object). Another running daemon's apps are not touched.
    pub fn end_leftovers(&self) {
        for pid in proc::all().into_keys() {
            let Some(mark) = proc::variable(pid, MARK) else { continue };
            let owner = mark.split(':').next().unwrap_or_default();
            let owner_pid = owner.split('-').next().and_then(|p| p.parse().ok());
            if owner_pid.is_some_and(|p| daemon_name(p).as_deref() != Some(owner)) {
                eprintln!("launcherd: ending process {pid}, left open by an earlier launcherd");
                end(pid);
            }
        }
    }

    fn tree_pids(&self, tree: &mut Tree) -> BTreeSet<u32> {
        tree.look_at_main();
        if tree.ended.get() {
            return BTreeSet::new();
        }
        let mut seen = self.seen.borrow_mut();
        seen.refresh();
        if let Some(folder) = &tree.folder {
            // A game may start minutes later (the store updates it first).
            return seen.all.keys().copied().filter(|pid| proc::works_in(*pid, folder)).collect();
        }
        let mut roots = seen.marked(&tree.mark);
        if let Some(main) = &tree.main {
            roots.insert(main.id());
        }
        let mut pids = proc::with_children(&roots, &seen.all);
        if pids.is_empty()
            && let Some(profile) = &tree.profile
        {
            let on_it = |pid: &u32| profile_folder(&proc::arguments(*pid)).as_ref() == Some(profile);
            let roots = seen.all.keys().copied().filter(on_it).collect();
            pids = proc::with_children(&roots, &seen.all);
        }
        // The daemon itself is never part of an app.
        pids.remove(&std::process::id());
        if pids.is_empty() && tree.main.is_none() {
            tree.ended.set(true);
        }
        pids
    }

    fn next_mark(&self, app: &str) -> String {
        static COUNT: AtomicU32 = AtomicU32::new(1);
        format!("{}:{app}:{}", self.daemon, COUNT.fetch_add(1, Ordering::Relaxed))
    }
}

impl AppProcesses for LinuxProcesses {
    fn spawn(&mut self, app: &str, program: &Path, args: &[String], working_dir: Option<&Path>) -> Result<u32, String> {
        let mark = self.next_mark(app);
        let mut command = command_for(program, args, working_dir)?;
        let profile = profile_folder(&command.get_args().map(Into::into).collect::<Vec<_>>());
        let child = command
            .env(MARK, &mark)
            .process_group(0)
            .stdin(Stdio::null())
            .spawn()
            .map_err(|e| format!("{} could not start ({e})", program.display()))?;
        let pid = child.id();
        let tree = Tree { mark, main: Some(child), exit: None, profile, folder: None, ended: Cell::new(false) };
        self.trees.borrow_mut().insert(app.to_string(), tree);
        // The next question must see the new process.
        self.seen.borrow_mut().at = None;
        Ok(pid)
    }

    fn start_game(&mut self, app: &str, address: &str, folder: &Path) -> Result<(), String> {
        if !folder.is_absolute() || folder.parent().is_none() {
            return Err("its folder is not known".into());
        }
        // Not marked: if the store starts now, it is not Tenfoot's to end.
        let mut opener = Command::new("xdg-open")
            .arg(address)
            .process_group(0)
            .stdin(Stdio::null())
            .spawn()
            .map_err(|e| format!("the game's store could not be opened ({e})"))?;
        // Only so the system forgets it once it has ended.
        std::thread::spawn(move || opener.wait());
        let tree = Tree {
            mark: self.next_mark(app),
            main: None,
            exit: None,
            profile: None,
            folder: Some(folder.to_path_buf()),
            ended: Cell::new(false),
        };
        self.trees.borrow_mut().insert(app.to_string(), tree);
        Ok(())
    }

    fn forget_game(&mut self, app: &str) {
        let mut trees = self.trees.borrow_mut();
        if trees.get(app).is_some_and(|t| t.folder.is_some()) {
            trees.remove(app);
        }
    }

    fn pids(&self, app: &str) -> BTreeSet<u32> {
        self.trees.borrow_mut().get_mut(app).map(|tree| self.tree_pids(tree)).unwrap_or_default()
    }

    fn exit_code(&self, app: &str) -> Option<i32> {
        let mut trees = self.trees.borrow_mut();
        let tree = trees.get_mut(app)?;
        tree.look_at_main();
        tree.exit
    }

    fn kill_tree(&mut self, app: &str) {
        // A process may start another while the first ones end: look again
        // until nothing is left.
        let started = Instant::now();
        while started.elapsed() < KILL_LIMIT {
            self.seen.borrow_mut().at = None;
            let pids = self.pids(app);
            if pids.is_empty() {
                return;
            }
            pids.into_iter().for_each(end);
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn running(&self) -> Vec<String> {
        let mut trees = self.trees.borrow_mut();
        trees.iter_mut().filter_map(|(app, tree)| (!self.tree_pids(tree).is_empty()).then(|| app.clone())).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sh(p: &mut LinuxProcesses, app: &str, script: &str) -> u32 {
        p.spawn(app, Path::new("/bin/sh"), &["-c".into(), script.into()], None).unwrap()
    }

    fn until(what: &str, mut done: impl FnMut() -> bool) {
        let started = Instant::now();
        while !done() {
            assert!(started.elapsed() < Duration::from_secs(10), "waited too long: {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn a_program_and_its_exit_code() {
        let mut p = LinuxProcesses::new();
        let pid = sh(&mut p, "a", "sleep 0.3; exit 7");
        assert!(p.pids("a").contains(&pid));
        assert_eq!(p.running(), ["a"]);
        assert_eq!(p.exit_code("a"), None);
        until("the end", || p.exit_code("a").is_some());
        assert_eq!(p.exit_code("a"), Some(7));
        assert!(p.running().is_empty());
        assert!(p.spawn("b", Path::new("/no/such/program"), &[], None).is_err());
    }

    /// A child that leaves the group and whose parent has ended is still the
    /// app's, and closing the app ends it.
    #[test]
    fn a_child_that_moved_out_is_still_in_the_tree() {
        let mut p = LinuxProcesses::new();
        let main = sh(&mut p, "a", "setsid sleep 60 & exit 0");
        until("the parent's end", || p.exit_code("a") == Some(0));
        let left = p.pids("a");
        assert!(!left.is_empty() && !left.contains(&main), "{left:?}");
        p.kill_tree("a");
        assert!(p.pids("a").is_empty());
        assert!(left.iter().all(|pid| proc::process(*pid).is_none_or(|x| x.ended)));
    }

    #[test]
    fn two_apps_do_not_mix() {
        let mut p = LinuxProcesses::new();
        let (a, b) = (sh(&mut p, "a", "sleep 60"), sh(&mut p, "b", "sleep 60"));
        assert!(p.pids("a").contains(&a) && !p.pids("a").contains(&b));
        p.kill_tree("a");
        assert_eq!(p.running(), ["b"]);
        assert_eq!(p.exit_code("a"), Some(128 + 9));
        p.kill_tree("b");
    }

    #[test]
    fn a_menu_entry_starts_its_command() {
        let dir = std::env::temp_dir().join(format!("tenfoot-entry-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("app.desktop");
        std::fs::write(&file, "[Desktop Entry]\nType=Application\nName=A\nExec=sh -c \"exit 5\" %U\n").unwrap();
        let mut p = LinuxProcesses::new();
        p.spawn("a", &file, &[], None).unwrap();
        until("the end", || p.exit_code("a").is_some());
        assert_eq!(p.exit_code("a"), Some(5));
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(p.spawn("a", &file, &[], None).unwrap_err().contains("gone"));
    }

    /// A browser already open on the app's profile takes the new window over.
    #[test]
    fn a_browser_that_took_over_is_found_by_its_profile() {
        let profile = format!("--user-data-dir=/tmp/tenfoot-profile-{}", std::process::id());
        // Started by somebody else: no mark.
        let mut open = Command::new("sh").args(["-c", "sleep 60; :", &profile]).spawn().unwrap();
        let mut p = LinuxProcesses::new();
        p.spawn("a", Path::new("/bin/true"), &[profile], None).unwrap();
        until("the hand-over", || p.pids("a").contains(&open.id()));
        p.kill_tree("a");
        assert!(!open.wait().unwrap().success());
        assert!(p.running().is_empty());
    }

    #[test]
    fn a_game_is_what_runs_from_its_folder() {
        let dir = std::env::temp_dir().join(format!("tenfoot-game-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut p = LinuxProcesses::new();
        let tree = Tree {
            mark: "x".into(),
            main: None,
            exit: None,
            profile: None,
            folder: Some(dir.clone()),
            ended: Cell::new(false),
        };
        p.trees.borrow_mut().insert("g".into(), tree);
        assert!(p.running().is_empty());
        let mut game = Command::new("sleep").arg("60").current_dir(&dir).spawn().unwrap();
        until("the game", || p.pids("g") == BTreeSet::from([game.id()]));
        p.forget_game("g");
        assert!(p.pids("g").is_empty());
        game.kill().unwrap();
        game.wait().unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(p.start_game("g", "steam://rungameid/1", Path::new("relative")).is_err());
    }

    #[test]
    fn only_a_gone_daemons_programs_are_ended() {
        let marked = |mark: &str| Command::new("sleep").arg("60").env(MARK, mark).spawn().unwrap();
        let me = daemon_name(std::process::id()).unwrap();
        // The same process ID, but another start time: that daemon is gone.
        let mut gone = marked(&format!("{}-1:app:1", std::process::id()));
        let mut mine = marked(&format!("{me}:app:1"));
        LinuxProcesses::new().end_leftovers();
        assert_eq!(gone.wait().unwrap().signal(), Some(9));
        assert!(mine.try_wait().unwrap().is_none());
        mine.kill().unwrap();
        mine.wait().unwrap();
    }
}
