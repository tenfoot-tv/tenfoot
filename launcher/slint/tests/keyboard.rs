//! The core's on-screen keyboard, driven like the remote: arrows, OK, Back
//! and Home through the core, a real keyboard through `App::key`. The text
//! goes to the screen that asked (the network screen's password), so every
//! scenario checks what that screen receives and sends.
//!
//! Covered here: every key reachable from every key (wrapping included), every
//! printable ASCII character typed through the keys, Shift one-shot and Caps
//! sticky, the focus across a page switch, Delete and Clear on empty text,
//! Done with nothing typed, a 64-character Wi-Fi password, Show/Hide, a real
//! keyboard mixed in, bursts of 100 presses, Home and Back. The contract test
//! visits the keyboard too (network view "password": reachability, one focus
//! ring, Home, no clipped key at 1.5× text, Lite mode).
//!
//! Input is driven from inside the program; nothing reaches the desktop.
//!
//!   cargo test -p tenfoot-ui --test keyboard

mod common;

use std::collections::{HashMap, HashSet, VecDeque};

use i_slint_backend_testing::ElementHandle;
use launcher_core::protocol::{Action, UiMessage, WifiRequest};
use slint::ComponentHandle;
use slint::platform::Key as SlintKey;
use tenfoot_ui::Keyboard as KeyboardState;
use tenfoot_ui::app::AppRc;
use tenfoot_ui::core::input::KeyPress;
use tenfoot_ui::core::keyboard::{KEY_PREFIX, KeyAct, Keyboard, ROWS, TextMode, TextRequest};
use tenfoot_ui::{Focus, NetworkState};

const ARROWS: [Action; 4] = [Action::Up, Action::Down, Action::Left, Action::Right];
/// The sample network that needs a password (the offline link's list, row 1).
const UPSTAIRS: &str = "network-row-1";

#[test]
fn keyboard() {
    common::init();
    every_key_reaches_every_key();
    page_switch_keeps_the_place();
    let app = common::one_row_app();
    every_printable_character(&app);
    shift_is_one_letter_and_caps_sticks(&app);
    symbols_and_back_keep_the_focus_on_the_page_key(&app);
    delete_and_clear_on_empty_text(&app);
    done_with_nothing_typed(&app);
    a_64_character_wifi_password(&app);
    show_password_changes_only_the_dots(&app);
    a_real_keyboard_mixed_in(&app);
    bursts_of_100_presses(&app);
    back_keeps_the_text(&app);
    home_closes_the_keyboard(&app);
    focus_comes_back_to_the_last_key(&app);
    a_long_text_keeps_every_key_on_screen(&app);
    large_text_and_lite(&app);
}

// ----- Helpers -----

/// Lets timers run without the full settle (the long scenarios press thousands of keys).
fn tick() {
    i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_millis(20));
    slint::platform::update_timers_and_animations();
}

fn act(app: &AppRc, action: Action) {
    app.borrow_mut().action(action);
    tick();
}

fn focused(app: &AppRc) -> String {
    app.borrow().focused().unwrap_or_default()
}

fn text(app: &AppRc) -> String {
    app.borrow().keyboard_text()
}

/// Exactly one item focused, a key while the keyboard is open, with one ring.
fn one_focus(app: &AppRc, when: &str) {
    app.borrow_mut().refresh_focus(false);
    let a = app.borrow();
    let focused = a.focused().unwrap_or_else(|| panic!("nothing focused {when}"));
    assert!(a.items().iter().any(|i| i.id == focused), "{focused} is not on screen {when}");
    if a.keyboard_open() {
        assert!(focused.starts_with(KEY_PREFIX), "{focused} is not a key {when}");
        assert!(a.items().iter().all(|i| i.id.starts_with(KEY_PREFIX)), "items behind the keyboard {when}");
    }
    assert_eq!(a.ui().global::<Focus>().get_focused(), focused.as_str(), "Slint and the core disagree {when}");
    let rings = ElementHandle::find_by_element_id(a.ui(), "FocusRing::ring").count();
    assert_eq!(rings, 1, "{rings} focus rings {when}");
}

/// The network screen with the keyboard open for "Upstairs".
fn open_keyboard(app: &AppRc) {
    app.borrow_mut().show_view("network", "");
    common::settle();
    assert!(app.borrow_mut().focus(UPSTAIRS), "the Upstairs row");
    common::settle();
    act(app, Action::Ok);
    common::settle();
    // Joining a new network asks for the settings code first (1234 offline).
    assert_eq!(app.borrow().ui().global::<NetworkState>().get_view(), "code", "joining asks for the code");
    for d in [Action::Digit1, Action::Digit2, Action::Digit3, Action::Digit4] {
        act(app, d);
    }
    assert!(app.borrow().keyboard_open(), "OK on a new secured network opens the keyboard");
    one_focus(app, "when the keyboard opens");
}

/// The id of the first key doing `act` on the page shown now.
fn key_of(app: &AppRc, act: KeyAct) -> String {
    app.borrow().keyboard().keys().into_iter().find(|k| k.act == act).map(|k| k.id).expect("the key")
}

/// The arrows from one key to another (breadth first over the keyboard's own moves).
fn path(k: &Keyboard, from: &str, to: &str) -> Vec<Action> {
    let mut came: HashMap<String, (String, Action)> = HashMap::new();
    let mut queue = VecDeque::from([from.to_string()]);
    let mut seen = HashSet::from([from.to_string()]);
    while let Some(at) = queue.pop_front() {
        if at == to {
            break;
        }
        for arrow in ARROWS {
            let next = step(k, &at, arrow);
            if seen.insert(next.clone()) {
                came.insert(next.clone(), (at.clone(), arrow));
                queue.push_back(next);
            }
        }
    }
    let mut moves = Vec::new();
    let mut at = to.to_string();
    while at != from {
        let (prev, arrow) = came.get(&at).unwrap_or_else(|| panic!("{to} cannot be reached from {from}")).clone();
        moves.push(arrow);
        at = prev;
    }
    moves.reverse();
    moves
}

fn step(k: &Keyboard, from: &str, arrow: Action) -> String {
    let (dx, dy) = match arrow {
        Action::Up => (0, -1),
        Action::Down => (0, 1),
        Action::Left => (-1, 0),
        _ => (1, 0),
    };
    k.neighbour(from, dx, dy).expect("every key has a neighbour")
}

/// Walks the focus to a key with the arrows, checking each step.
fn go_to(app: &AppRc, to: &str) {
    let moves = path(app.borrow().keyboard(), &focused(app), to);
    for arrow in moves {
        let want = step(app.borrow().keyboard(), &focused(app), arrow);
        act(app, arrow);
        assert_eq!(focused(app), want, "{arrow:?} moved somewhere else");
    }
    assert_eq!(focused(app), to);
}

fn press(app: &AppRc, act_: KeyAct) {
    let id = key_of(app, act_);
    go_to(app, &id);
    act(app, Action::Ok);
}

/// Types one character with the on-screen keys only (Page and Shift as needed).
fn type_on_keys(app: &AppRc, c: char) {
    if c == ' ' {
        return press(app, KeyAct::Space);
    }
    let lower = c.to_ascii_lowercase();
    let on_page = |app: &AppRc| app.borrow().keyboard().keys().iter().any(|k| k.act == KeyAct::Char(lower));
    if !on_page(app) {
        press(app, KeyAct::Page);
        assert!(on_page(app), "{c:?} is on neither page");
    }
    let k = app.borrow().keyboard().keys().into_iter().find(|k| k.act == KeyAct::Char(lower)).expect("the key");
    let upper_now = app.borrow().keyboard().shift() != app.borrow().keyboard().caps();
    if c.is_ascii_alphabetic() && c.is_ascii_uppercase() != upper_now {
        press(app, KeyAct::Shift);
    }
    let before = text(app);
    go_to(app, &k.id);
    act(app, Action::Ok);
    assert_eq!(text(app), format!("{before}{c}"), "typing {c:?}");
}

/// The last `wifi connect` sent: (network, password).
fn last_connect(app: &AppRc) -> Option<(String, Option<String>)> {
    app.borrow().sent().into_iter().rev().find_map(|m| match m {
        UiMessage::Wifi(WifiRequest::Connect { ssid, password }) => Some((ssid, password)),
        _ => None,
    })
}

fn connects(app: &AppRc) -> usize {
    app.borrow().sent().iter().filter(|m| matches!(m, UiMessage::Wifi(WifiRequest::Connect { .. }))).count()
}

fn clear(app: &AppRc) {
    press(app, KeyAct::Clear);
    assert_eq!(text(app), "");
}

// ----- Pure keyboard logic -----

fn open(mode: TextMode) -> Keyboard {
    let mut k = Keyboard::default();
    k.open(TextRequest { key: "t".into(), mode, title: "Test".into(), initial: String::new(), max_len: None });
    k
}

/// From every key, the arrows reach every other key, on both pages and in
/// every mode; left of a row's first key is its last key, up from the top
/// row is the bottom row.
fn every_key_reaches_every_key() {
    for mode in [TextMode::Text, TextMode::Password, TextMode::Address] {
        let mut k = open(mode);
        for _page in 0..2 {
            let keys = k.keys();
            for from in &keys {
                for to in &keys {
                    let _ = path(&k, &from.id, &to.id);
                }
            }
            for row in 0..ROWS {
                let in_row: Vec<_> = keys.iter().filter(|key| key.row == row).collect();
                let (first, last) = (in_row[0], in_row[in_row.len() - 1]);
                assert_eq!(step(&k, &first.id, Action::Left), last.id, "{mode:?} row {row} wraps left");
                assert_eq!(step(&k, &last.id, Action::Right), first.id, "{mode:?} row {row} wraps right");
            }
            let top = &keys[0];
            assert_eq!(k.find(&step(&k, &top.id, Action::Up)).map(|key| key.row), Some(ROWS - 1), "up wraps");
            let page = keys.iter().find(|key| key.act == KeyAct::Page).expect("the page key").id.clone();
            k.press(&page);
        }
    }
}

/// A key that is not on the other page hands the focus to the nearest one in its row.
fn page_switch_keeps_the_place() {
    let mut k = open(TextMode::Text);
    let slash = k.keys().into_iter().find(|key| key.act == KeyAct::Char('/')).expect("/");
    let page = k.keys().into_iter().find(|key| key.act == KeyAct::Page).expect("page").id;
    k.press(&page);
    assert!(k.find(&slash.id).is_none(), "the symbols page has fewer keys in that row");
    let to = k.same_place(&slash).and_then(|id| k.find(&id)).expect("a key nearby");
    assert_eq!(to.row, slash.row);
    assert_eq!(to.act, KeyAct::Char('~'), "the last symbol sits under the last letter row's end");
}

// ----- Through the app -----

fn every_printable_character(app: &AppRc) {
    open_keyboard(app);
    let all: String = (' '..='~').collect();
    for c in all.chars() {
        type_on_keys(app, c);
    }
    one_focus(app, "after typing every character");
    press(app, KeyAct::Done);
    common::settle();
    assert!(!app.borrow().keyboard_open(), "Done closes the keyboard");
    assert_eq!(last_connect(app), Some(("Upstairs".into(), Some(all))), "the screen sends exactly what was typed");
    one_focus(app, "after Done");
    assert_eq!(focused(app), UPSTAIRS, "the focus returns to the network");
}

fn shift_is_one_letter_and_caps_sticks(app: &AppRc) {
    open_keyboard(app);
    clear(app);
    press(app, KeyAct::Shift);
    assert!(app.borrow().keyboard().shift());
    let q = app.borrow().keyboard().keys().into_iter().find(|k| k.act == KeyAct::Char('q')).expect("q");
    assert_eq!(q.label, "Q", "Shift shows capitals");
    go_to(app, &q.id);
    act(app, Action::Ok);
    act(app, Action::Ok);
    assert_eq!(text(app), "Qq", "Shift is for one letter");
    press(app, KeyAct::Caps);
    let w = key_of(app, KeyAct::Char('w'));
    go_to(app, &w);
    act(app, Action::Ok);
    act(app, Action::Ok);
    assert_eq!(text(app), "QqWW", "Caps sticks");
    press(app, KeyAct::Shift);
    go_to(app, &w);
    act(app, Action::Ok);
    act(app, Action::Ok);
    assert_eq!(text(app), "QqWWwW", "Shift under Caps gives one small letter");
    press(app, KeyAct::Caps);
    assert!(!app.borrow().keyboard().caps());
    act(app, Action::Back);
}

fn symbols_and_back_keep_the_focus_on_the_page_key(app: &AppRc) {
    open_keyboard(app);
    let page = key_of(app, KeyAct::Page);
    go_to(app, &page);
    act(app, Action::Ok);
    assert!(app.borrow().keyboard().symbols());
    assert_eq!(focused(app), page, "the focus stays on the page key");
    one_focus(app, "on the symbols page");
    act(app, Action::Ok);
    assert!(!app.borrow().keyboard().symbols());
    assert_eq!(focused(app), page);
    act(app, Action::Back);
}

fn delete_and_clear_on_empty_text(app: &AppRc) {
    open_keyboard(app);
    clear(app);
    press(app, KeyAct::Delete);
    press(app, KeyAct::Clear);
    assert_eq!(text(app), "", "Delete and Clear on nothing do nothing");
    app.borrow_mut().key(&KeyPress::key(SlintKey::Backspace));
    tick();
    assert_eq!(text(app), "", "Backspace on a real keyboard too");
    assert!(app.borrow().keyboard_open(), "Backspace types, it is not Back");
    one_focus(app, "after deleting nothing");
    act(app, Action::Back);
}

fn done_with_nothing_typed(app: &AppRc) {
    open_keyboard(app);
    clear(app);
    let before = connects(app);
    press(app, KeyAct::Done);
    common::settle();
    assert_eq!(connects(app), before, "nothing is sent without a password");
    let message = app.borrow().ui().global::<NetworkState>().get_message().to_string();
    assert_eq!(message, "Upstairs needs a password. Choose it again to type one.");
    one_focus(app, "after Done with nothing typed");
}

fn a_64_character_wifi_password(app: &AppRc) {
    open_keyboard(app);
    clear(app);
    let password: String = "correct horse battery staple 0123456789 abcdefghijklmnopqrstuvwx".into();
    assert_eq!(password.len(), 64);
    for c in password.chars() {
        type_on_keys(app, c);
    }
    press(app, KeyAct::Done);
    common::settle();
    assert_eq!(last_connect(app), Some(("Upstairs".into(), Some(password))));
}

fn show_password_changes_only_the_dots(app: &AppRc) {
    open_keyboard(app);
    clear(app);
    for c in "ab1".chars() {
        type_on_keys(app, c);
    }
    let shown = |app: &AppRc| app.borrow().ui().global::<KeyboardState>().get_shown().to_string();
    assert_eq!(shown(app), "•••");
    press(app, KeyAct::Show);
    assert_eq!(shown(app), "ab1", "Show shows the password");
    assert_eq!(app.borrow().keyboard().keys().iter().find(|k| k.act == KeyAct::Show).unwrap().label, "Hide");
    press(app, KeyAct::Show);
    assert_eq!(shown(app), "•••");
    assert_eq!(text(app), "ab1", "the text never changes");
    act(app, Action::Back);
}

fn a_real_keyboard_mixed_in(app: &AppRc) {
    open_keyboard(app);
    clear(app);
    type_on_keys(app, 'a');
    for t in ["B", "c", " ", "#"] {
        app.borrow_mut().key(&KeyPress::text(t));
        tick();
    }
    // Digits arrive as actions and still type.
    app.borrow_mut().key(&KeyPress::text("7"));
    tick();
    type_on_keys(app, 'd');
    app.borrow_mut().key(&KeyPress::key(SlintKey::Backspace));
    tick();
    type_on_keys(app, 'E');
    assert_eq!(text(app), "aBc #7E");
    one_focus(app, "after mixing both keyboards");
    act(app, Action::Back);
}

/// A tiny repeatable random sequence (no extra crate).
fn lcg(seed: &mut u64) -> u64 {
    *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    *seed >> 33
}

fn bursts_of_100_presses(app: &AppRc) {
    let mut seed = 7;
    for burst in 0..5 {
        open_keyboard(app);
        clear(app);
        for _ in 0..100 {
            let action = match lcg(&mut seed) % 6 {
                0 => Action::Up,
                1 => Action::Down,
                2 => Action::Left,
                3 => Action::Right,
                _ => Action::Ok,
            };
            // No time passes between presses: as fast as a held button.
            app.borrow_mut().action(action);
            if !app.borrow().keyboard_open() {
                // Done was pressed: open it again and go on.
                common::settle();
                one_focus(app, &format!("after Done in burst {burst}"));
                assert!(app.borrow_mut().focus(UPSTAIRS));
                app.borrow_mut().action(Action::Ok);
            }
        }
        common::settle();
        one_focus(app, &format!("after burst {burst}"));
        assert!(text(app).chars().count() <= 100);
        act(app, Action::Back);
    }
}

fn back_keeps_the_text(app: &AppRc) {
    open_keyboard(app);
    clear(app);
    for c in "hello".chars() {
        type_on_keys(app, c);
    }
    let before = connects(app);
    act(app, Action::Back);
    common::settle();
    assert!(!app.borrow().keyboard_open(), "Back closes the keyboard");
    assert_eq!(app.borrow().current_screen(), "network", "Back closes only the keyboard");
    assert_eq!(connects(app), before, "Back sends nothing");
    assert_eq!(focused(app), UPSTAIRS);
    one_focus(app, "after Back");
    act(app, Action::Ok);
    assert!(app.borrow().keyboard_open());
    assert_eq!(text(app), "hello", "the text typed before is still there");
    act(app, Action::Back);
}

fn home_closes_the_keyboard(app: &AppRc) {
    open_keyboard(app);
    type_on_keys(app, 'x');
    act(app, Action::Home);
    common::settle();
    let a = app.borrow();
    assert!(!a.keyboard_open(), "Home closes the keyboard");
    assert_eq!(a.current_screen(), a.home_screen(), "and goes home");
    assert_eq!(a.focused(), a.items().first().map(|i| i.id.clone()), "on the first item");
    assert!(!a.ui().global::<KeyboardState>().get_open(), "the keyboard is no longer drawn");
    drop(a);
    one_focus(app, "after Home");
}

fn focus_comes_back_to_the_last_key(app: &AppRc) {
    open_keyboard(app);
    let m = key_of(app, KeyAct::Char('m'));
    go_to(app, &m);
    act(app, Action::Back);
    common::settle();
    act(app, Action::Ok);
    assert_eq!(focused(app), m, "the keyboard opens on the last key used");
    act(app, Action::Back);
}

/// At 1.5× text and in Lite mode the keyboard still works (the contract test
/// checks that no key's text is clipped there).
/// A long text at the largest text size: the field shows its end in at most
/// three lines and every key, Done and Clear included, stays on screen.
fn a_long_text_keeps_every_key_on_screen(app: &AppRc) {
    app.borrow_mut().set_display(common::display(false, 2.0));
    common::settle();
    let long = "W".repeat(tenfoot_ui::core::keyboard::MAX_LEN);
    app.borrow_mut().request_text_for_test(TextRequest {
        key: "long".into(),
        mode: TextMode::Text,
        title: "Name".into(),
        initial: long.clone(),
        max_len: None,
    });
    common::settle();
    assert!(app.borrow().keyboard_open());
    assert_eq!(text(app), long);
    let a = app.borrow();
    let (w, h) = (common::SIZE.0 as f32, common::SIZE.1 as f32);
    let keys: Vec<_> = a.items().into_iter().filter(|i| i.id.starts_with(KEY_PREFIX)).collect();
    assert_eq!(keys.len(), a.keyboard().keys().len(), "every key is there");
    for item in keys {
        let r = item.rect;
        assert!(r.x >= 0.0 && r.y >= 0.0 && r.x + r.width <= w && r.y + r.height <= h, "{} is off screen", item.id);
    }
    drop(a);
    act(app, Action::Back);
    app.borrow_mut().set_display(common::display(false, 1.0));
    common::settle();
}

fn large_text_and_lite(app: &AppRc) {
    for lite in [false, true] {
        app.borrow_mut().set_display(common::display(lite, 1.5));
        common::settle();
        open_keyboard(app);
        clear(app);
        for c in "Ab!".chars() {
            type_on_keys(app, c);
        }
        assert_eq!(text(app), "Ab!");
        let a = app.borrow();
        let (w, h) = (common::SIZE.0 as f32, common::SIZE.1 as f32);
        for item in a.items() {
            let r = item.rect;
            assert!(r.x >= 0.0 && r.y >= 0.0 && r.x + r.width <= w && r.y + r.height <= h, "{} is off screen", item.id);
        }
        drop(a);
        act(app, Action::Back);
    }
    app.borrow_mut().set_display(common::display(false, 1.0));
    common::settle();
}
