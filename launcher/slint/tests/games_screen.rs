//! The Games wall on the offline link's made-up games: what OK, Menu and Back
//! do, what a PC without games says, and the focus at every size.
//!
//!   cargo test -p tenfoot-ui --test games_screen
//!   cargo test -p tenfoot-ui --test games_screen -- --ignored    # pictures

mod common;

use std::path::{Path, PathBuf};

use launcher_core::games::GameStore;
use launcher_core::protocol::{Action, DaemonMessage, GamesReply, GamesRequest, StoreGames, StoreState, UiMessage};
use slint::{ComponentHandle, Model};
use tenfoot_ui::app::{AppRc, Options};
use tenfoot_ui::{GamesState, HomeData};

const LOOKS: [&str; 2] = ["blue-bar", "living-room"];

#[test]
fn games_screen() {
    common::init();
    for home in LOOKS {
        common::set_under(home);
        let app = tenfoot_ui::offline_app(Options::default(), common::SIZE).expect("the window");
        common::settle();
        ok_plays_the_last_played_game(&app);
        menu_has_its_choices_and_back_returns_to_it(&app);
        a_game_is_taken_off_and_put_back(&app);
        a_game_kept_open_says_so_and_can_be_closed(&app);
        a_pc_without_games_says_why(&app);
        settings_opens_it(&app);
    }
    every_size_keeps_the_focus_in_view();
}

fn act(app: &AppRc, action: Action) {
    app.borrow_mut().action(action);
    common::settle();
    app.borrow_mut().refresh_focus(false);
}

fn choose(app: &AppRc, id: &str) {
    assert!(common::focus(app, id), "{id} can take the focus");
    act(app, Action::Ok);
}

fn focused(app: &AppRc) -> String {
    app.borrow().focused().unwrap_or_default()
}

fn show(app: &AppRc, view: &str) {
    common::show(app, "games", view, common::display(false, 1.0));
}

fn receive(app: &AppRc, message: DaemonMessage) {
    app.borrow_mut().receive(message);
    common::settle();
    app.borrow_mut().refresh_focus(false);
}

fn last_request(app: &AppRc) -> Option<GamesRequest> {
    let all = app.borrow().sent();
    all.into_iter().filter_map(|m| if let UiMessage::Games(r) = m { Some(r) } else { None }).next_back()
}

fn names(app: &AppRc) -> Vec<String> {
    app.borrow().ui().global::<GamesState>().get_cards().iter().map(|c| c.name.to_string()).collect()
}

fn ok_plays_the_last_played_game(app: &AppRc) {
    show(app, "");
    assert_eq!(focused(app), "games-card-0");
    act(app, Action::Right);
    assert_eq!(focused(app), "games-card-1");
    act(app, Action::Down);
    let below: usize = focused(app).strip_prefix("games-card-").expect("a cover").parse().unwrap();
    assert!(below > 2, "Down goes to the next line: {below}");
    choose(app, "games-card-0");
    let Some(GamesRequest::Open { id }) = last_request(app) else { panic!("the game is asked for") };
    assert!(launcher_core::games::is_game(&id));
    act(app, Action::Home);
}

fn menu_has_its_choices_and_back_returns_to_it(app: &AppRc) {
    show(app, "");
    assert!(common::focus(app, "games-card-2"));
    let name = names(app)[2].clone();
    act(app, Action::Menu);
    assert_eq!(focused(app), "games-play");
    assert_eq!(app.borrow().ui().global::<GamesState>().get_name(), name.as_str());
    assert!(!common::focus(app, "games-close"), "only an open game can be closed");
    act(app, Action::Back);
    assert_eq!((app.borrow().current_screen(), focused(app).as_str()), ("games", "games-card-2"));
}

fn a_game_is_taken_off_and_put_back(app: &AppRc) {
    show(app, "");
    let before = names(app);
    act(app, Action::Menu);
    choose(app, "games-hide");
    assert_eq!(names(app), before[1..]);
    assert_eq!(focused(app), "games-card-0");
    choose(app, "games-choose");
    assert_eq!(focused(app), "games-show-0");
    act(app, Action::Ok);
    assert_eq!(focused(app), "games-show-0", "the switch keeps the focus");
    act(app, Action::Back);
    assert_eq!((names(app), focused(app).as_str()), (before, "games-choose"));
}

fn a_game_kept_open_says_so_and_can_be_closed(app: &AppRc) {
    show(app, "");
    choose(app, "games-card-1");
    let id = match last_request(app) {
        Some(GamesRequest::Open { id }) => id,
        other => panic!("{other:?}"),
    };
    act(app, Action::Home);
    receive(app, DaemonMessage::Running { app_ids: vec![id.clone()], background: vec![id.clone()] });
    show(app, "");
    let cards = app.borrow().ui().global::<GamesState>().get_cards();
    assert_eq!(cards.iter().map(|c| c.open).collect::<Vec<_>>()[..3], [false, true, false]);
    assert!(common::focus(app, "games-card-1"));
    act(app, Action::Menu);
    let close = UiMessage::CloseApp { app_id: id.clone() };
    let view = |app: &AppRc| app.borrow().ui().global::<GamesState>().get_view().to_string();
    // Close asks first; the focus starts on Keep playing, and Keep playing
    // and Back both leave the game running.
    choose(app, "games-close");
    assert_eq!((view(app), focused(app)), ("close".into(), "games-close-no".into()), "the safe answer");
    act(app, Action::Ok);
    assert_eq!((view(app), focused(app)), ("game".into(), "games-close".into()), "Keep playing goes back to Close");
    act(app, Action::Ok);
    act(app, Action::Back);
    assert_eq!((view(app), focused(app)), ("game".into(), "games-close".into()), "Back keeps it running too");
    assert!(!app.borrow().sent().contains(&close), "nothing was closed");
    act(app, Action::Ok);
    choose(app, "games-close-yes");
    assert!(app.borrow().sent().contains(&close));
    assert_eq!(focused(app), "games-card-1");
    receive(app, DaemonMessage::Running { app_ids: vec![], background: vec![] });
}

fn a_pc_without_games_says_why(app: &AppRc) {
    let said = |state, games| DaemonMessage::Games {
        reply: GamesReply::List { stores: vec![StoreGames { store: GameStore::Steam, state, games }], games: vec![] },
    };
    let empty = || app.borrow().ui().global::<GamesState>().get_empty().to_string();
    show(app, "");
    receive(app, said(StoreState::NotInstalled, 0));
    assert_eq!(empty(), "Steam: not installed.");
    choose(app, "games-get");
    assert_eq!(app.borrow().current_screen(), "add-app");
    act(app, Action::Back);
    assert_eq!(app.borrow().current_screen(), "games");
    receive(app, said(StoreState::Unreadable, 0));
    assert_eq!(empty(), "Steam: its games could not be read.");
    receive(app, said(StoreState::Ready, 0));
    assert!(empty().starts_with("No games are installed yet."));
    assert!(!focused(app).is_empty());
    act(app, Action::Home);
}

fn settings_opens_it(app: &AppRc) {
    // Back lands on the line each screen was opened from.
    for screen in ["network", "music", "files", "games"] {
        common::show(app, "settings", "list", common::display(false, 1.0));
        let line = format!("settings-{screen}");
        choose(app, &line);
        assert_eq!(app.borrow().current_screen(), screen);
        act(app, Action::Back);
        assert_eq!((app.borrow().current_screen(), focused(app)), ("settings", line));
    }
    act(app, Action::Home);
}

fn every_size_keeps_the_focus_in_view() {
    for size in [(1024, 768), (1280, 720), (3840, 2160)] {
        for text in [1.0, 2.0] {
            let app = tenfoot_ui::offline_app(Options::default(), size).expect("the window");
            for home in LOOKS {
                common::set_under(home);
                common::show(&app, "games", "", common::display(true, text));
                for _ in 0..8 {
                    act(&app, Action::Down);
                    in_view(&app, size);
                }
                act(&app, Action::Home);
            }
        }
    }
}

fn in_view(app: &AppRc, (_, h): (u32, u32)) {
    let a = app.borrow();
    let id = a.focused().unwrap_or_default();
    let item = a.items().into_iter().find(|i| i.id == id).unwrap_or_else(|| panic!("{id:?} is on the screen"));
    let r = item.rect;
    assert!(r.y >= -1.0 && r.y + r.height <= h as f32 + 1.0, "{id} at {r:?} is inside the {h} high window");
}

fn save(app: &AppRc, name: &str) {
    let dir = std::env::var_os("TENFOOT_SHOTS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shots/slint/games"));
    std::fs::create_dir_all(&dir).expect("the folder");
    app.borrow().ui().global::<HomeData>().set_time("10:09".into());
    common::settle();
    let buf = app.borrow().ui().window().take_snapshot().expect("a snapshot");
    let file = std::fs::File::create(dir.join(format!("{name}.png"))).expect("the picture file");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), buf.width(), buf.height());
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().and_then(|mut w| w.write_image_data(buf.as_bytes())).expect("the picture is saved");
}

#[test]
#[ignore = "pictures"]
fn games_pictures() {
    common::init();
    let app = common::app();
    for home in ["living-room", "blue-bar", "pop-sticker", "discover-rail"] {
        common::set_under(home);
        for (scale, tag) in [(1.0, ""), (2.0, "-2x")] {
            for (view, name) in [("", "wall"), ("game", "game"), ("close", "close"), ("choose", "choose")] {
                common::show(&app, "games", view, common::display(false, scale));
                if view.is_empty() {
                    act(&app, Action::Right);
                }
                save(&app, &format!("{home}-{name}{tag}"));
                act(&app, Action::Home);
            }
            common::show(&app, "settings", "list", common::display(false, scale));
            assert!(common::focus(&app, "settings-games"));
            save(&app, &format!("{home}-settings{tag}"));
            act(&app, Action::Home);
        }
    }
}
