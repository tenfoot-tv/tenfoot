//! The PC's games in the run loop (`docs/contracts.md`, "Games"): the list
//! for the Games wall, and a game as an app.
//!
//! - The store starts the game (`steam://rungameid/…`), so it is never in a
//!   process tree of Tenfoot's. It is known by its install folder instead:
//!   every program that runs from there is the game's (`AppProcesses::start_game`).
//! - The store itself (Steam) is never Tenfoot's: it stays when a game closes.
//! - Home keeps a game open, as `keepOpen` does for a tile: closing it could
//!   lose what was not saved. "Close" ends it.
//! - A game may start slowly and restart itself on the way (its store's
//!   check, its own launcher), so a moment without a window is no end.

use launcher_core::apps::FullscreenMode;
use launcher_core::games::{Game, GameStore, steam};
use launcher_core::protocol::{GameTile, GamesReply, GamesRequest, StoreGames, StoreState};

use super::*;

/// A game may take this long to show its first window.
pub const GAME_LAUNCH_LIMIT: Millis = 120_000;
/// A game with no window and no program left has ended.
pub const GAME_GONE_AFTER: Millis = 5_000;
/// A game whose window went away while something of it still runs has ended
/// too (a crash reporter, a helper that stays).
pub const GAME_WINDOWLESS_AFTER: Millis = 30_000;

/// Where Steam is on this PC.
pub type FindSteam = Arc<dyn Fn() -> Option<PathBuf> + Send + Sync>;

#[derive(Default)]
pub(super) struct GamesRun {
    /// Games opened and not over yet, by ID.
    open: BTreeMap<String, (Game, AppEntry)>,
    /// The game being started, and until when it may still turn up.
    starting: Option<(String, Millis)>,
    /// Since when the game in front has had no window.
    no_window: Option<Millis>,
}

/// A Games job's result.
#[derive(Debug)]
pub enum GamesEvent {
    List { stores: Vec<StoreGames>, games: Vec<Game>, covers_made: bool },
    Open { id: String, game: Option<Box<Game>> },
}

fn event(games: GamesEvent) -> JobDone {
    JobDone { games: Some(Box::new(games)), ..JobDone::default() }
}

/// Every store and its games. Reads the stores' own files.
fn look(find_steam: &FindSteam) -> (Vec<StoreGames>, Vec<Game>) {
    let (state, games) = match find_steam() {
        None => (StoreState::NotInstalled, Vec::new()),
        Some(folder) if !steam::readable(&folder) => (StoreState::Unreadable, Vec::new()),
        Some(folder) => (StoreState::Ready, steam::installed(&folder)),
    };
    (vec![StoreGames { store: GameStore::Steam, state, games: games.len() as u32 }], games)
}

/// Makes the small covers that are missing, and forgets those of games that
/// are gone.
fn make_covers(paths: &ConfigPaths, games: &[Game]) {
    let mut kept = BTreeSet::new();
    for game in games.iter().filter(|g| g.cover.is_some()) {
        match game.make_small_cover(paths) {
            Ok(file) => {
                kept.insert(file);
            }
            Err(e) => eprintln!("launcherd: the cover of {} was not made: {e}", game.id()),
        }
    }
    for file in std::fs::read_dir(paths.games_cache_dir()).into_iter().flatten().flatten() {
        if !kept.contains(&file.path()) {
            let _ = std::fs::remove_file(file.path());
        }
    }
}

impl<D: Desktop> Daemon<D> {
    pub(super) fn games_request(&mut self, request: GamesRequest, now: Millis) {
        match request {
            GamesRequest::List => {
                let find = self.services.steam.clone();
                self.job("games-list", move |_| {
                    let (stores, games) = look(&find);
                    event(GamesEvent::List { stores, games, covers_made: false })
                });
            }
            GamesRequest::Open { id } if self.games.open.contains_key(&id) => self.game_launch(&id, now),
            GamesRequest::Open { id } => {
                let find = self.services.steam.clone();
                self.job("games-open", move |_| {
                    let game = look(&find).1.into_iter().find(|g| g.id() == id).map(Box::new);
                    event(GamesEvent::Open { id, game })
                });
            }
            GamesRequest::Show { id, on } => {
                if !is_game(&id) {
                    return;
                }
                let before = self.config.hidden_games.clone();
                if on {
                    self.config.hidden_games.remove(&id);
                } else {
                    self.config.hidden_games.insert(id);
                }
                if self.config.hidden_games != before && !self.save_config_and_tell() {
                    self.config.hidden_games = before;
                }
                self.games_request(GamesRequest::List, now);
            }
        }
    }

    pub(super) fn games_event(&mut self, done: GamesEvent, now: Millis) {
        match done {
            GamesEvent::List { stores, games, covers_made } => {
                let paths = self.opts.paths.clone();
                let tile = |g: &Game| GameTile {
                    id: g.id(),
                    name: g.name.clone(),
                    store: g.store,
                    cover: g.small_cover(&paths).map(|f| f.to_string_lossy().into_owned()),
                    shown: !self.config.hidden_games.contains(&g.id()),
                };
                let tiles: Vec<GameTile> = games.iter().map(tile).collect();
                let missing = games.iter().zip(&tiles).any(|(g, t)| g.cover.is_some() && t.cover.is_none());
                self.send(DaemonMessage::Games { reply: GamesReply::List { stores: stores.clone(), games: tiles } });
                // Once only: a cover that does not decode stays missing.
                if missing && !covers_made {
                    self.job("games-covers", move |_| {
                        make_covers(&paths, &games);
                        event(GamesEvent::List { stores, games, covers_made: true })
                    });
                }
            }
            GamesEvent::Open { id, game: None } => {
                let message = "This game is not on this PC any more.".into();
                self.send(DaemonMessage::LaunchFailed { app_id: id, message });
            }
            GamesEvent::Open { id, game: Some(game) } => {
                let entry = AppEntry {
                    schema: 1,
                    id: id.clone(),
                    name: game.name.clone(),
                    launch: Launch::Shortcut { path: game.address().unwrap_or_default() },
                    icon: Default::default(),
                    tile: Default::default(),
                    // A game fills the screen its own way.
                    fullscreen: FullscreenMode::Off,
                    keep_open: true,
                    start_hidden: false,
                };
                self.games.open.insert(id.clone(), (*game, entry));
                self.game_launch(&id, now);
            }
        }
    }

    fn game_launch(&mut self, id: &str, now: Millis) {
        if let Err(message) = self.launch(id, now) {
            self.send(DaemonMessage::LaunchFailed { app_id: id.into(), message });
        }
    }

    /// The game as an app, while it is open.
    pub(super) fn game(&self, id: &str) -> Option<&AppEntry> {
        self.games.open.get(id).map(|(_, entry)| entry)
    }

    pub(super) fn spawn_game(&mut self, id: &str, now: Millis) -> Result<(), String> {
        let (game, _) = self.games.open.get(id).ok_or("This game is not on this PC any more.")?;
        let address = game.address().ok_or("The store's number for this game does not make sense.")?;
        let folder = game.folder.clone();
        self.radio_make_way();
        self.visualiser_end();
        let before = self.desk.windows();
        self.desk.start_game(id, &address, &folder).map_err(|e| format!("The game could not start: {e}"))?;
        self.takeover.start(id, FullscreenMode::Off, AppKind::Program, &before, now);
        self.games.starting = Some((id.to_string(), now + GAME_LAUNCH_LIMIT));
        self.games.no_window = None;
        self.log(format!("{id}: asked its store to start it"));
        self.launched(id);
        Ok(())
    }

    /// Each tick: a game in front that has ended, a game that turns up after
    /// its start was called off, and games that are over.
    pub(super) fn games_tick(&mut self, now: Millis) {
        if self.games.open.is_empty() {
            return;
        }
        let in_front = match self.session.state() {
            State::App { apps } => apps.iter().find(|a| is_game(a)).cloned(),
            _ => None,
        };
        if let Some(id) = in_front {
            self.games.starting = None;
            if !self.app_windows(&id).is_empty() {
                self.games.no_window = None;
                return;
            }
            let since = *self.games.no_window.get_or_insert(now);
            let limit = if self.desk.pids(&id).is_empty() { GAME_GONE_AFTER } else { GAME_WINDOWLESS_AFTER };
            if now.saturating_sub(since) >= limit {
                self.games.no_window = None;
                self.log(format!("{id}: the game has ended"));
                self.send(DaemonMessage::AppExited { app_id: id.clone(), code: None });
                self.feed(Event::AppExited(id), now);
            }
            return;
        }
        if *self.session.state() != State::Home {
            return;
        }
        // Home was pressed (or the time ran out) while the store was still
        // starting it: nobody waits for it now, and it just began.
        if let Some((id, until)) = self.games.starting.clone() {
            // Kept open by a Home that came right after its window did.
            let kept = self.session.background().contains(&id);
            if kept || now >= until || self.aside.is_some() {
                self.games.starting = None;
            } else if !self.desk.pids(&id).is_empty() {
                self.log(format!("{id}: turned up after its start was called off; closing it"));
                self.desk.kill_tree(&id);
                self.games.starting = None;
            }
        }
        let over: Vec<String> = self.games.open.keys().filter(|id| self.game_is_over(id)).cloned().collect();
        for id in over {
            self.desk.forget_game(&id);
            self.games.open.remove(&id);
        }
    }

    fn game_is_over(&self, id: &str) -> bool {
        self.session.background().iter().all(|a| a != id)
            && self.session.closing().all(|a| a != id)
            && self.games.starting.as_ref().is_none_or(|(a, _)| a != id)
            && self.background.launch_next.as_deref() != Some(id)
    }
}

/// Steam's folder, from where Steam itself writes it.
#[cfg(windows)]
pub fn find_steam() -> Option<PathBuf> {
    let written = crate::platform::windows::session::steam_folder();
    let usual = || std::env::var_os("ProgramFiles(x86)").map(|p| PathBuf::from(p).join("Steam"));
    written.or_else(usual).filter(|folder| folder.join("steam.exe").is_file())
}

/// Steam's folder: where its package puts it, or inside the Flatpak's or the Snap's own folder.
#[cfg(not(windows))]
pub fn find_steam() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let places = [
        ".local/share/Steam",
        ".steam/steam",
        ".steam/debian-installation",
        ".var/app/com.valvesoftware.Steam/.local/share/Steam",
        "snap/steam/common/.local/share/Steam",
    ];
    places.iter().map(|p| home.join(p)).find(|folder| folder.join("steamapps").is_dir())
}
