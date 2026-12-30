//! The headless harness the contract test and the screenshots share: Slint's
//! testing backend with the real software rasterizer and the real fonts, a
//! mocked clock, and the app in offline mode. Input is driven from inside the
//! program (the core's own entry points and Slint window events), never as
//! synthetic desktop input.

#![allow(dead_code, reason = "each test binary uses part of the harness")]

pub mod appearance;
pub mod checks;
pub mod seven;

use std::time::Duration;

use i_slint_backend_testing::{TestingBackend, TestingBackendOptions, mock_elapsed_time};
use tenfoot_ui::app::{AppRc, Options};
use tenfoot_ui::skin::Display;

pub const SIZE: (u32, u32) = (1920, 1080);

/// Once per test binary (one test function per binary: the platform is per thread).
pub fn init() {
    slint::platform::set_platform(Box::new(TestingBackend::new(TestingBackendOptions {
        mock_time: true,
        threading: false,
        renderer_name: Some("software".into()),
    })))
    .expect("the testing backend");
}

/// Lets every animation finish (the longest is a 200 ms screen move).
pub fn settle() {
    for _ in 0..4 {
        mock_elapsed_time(Duration::from_millis(150));
        slint::platform::update_timers_and_animations();
    }
}

pub fn app() -> AppRc {
    let app = tenfoot_ui::offline_app(Options::default(), SIZE).expect("the window");
    settle();
    app
}

/// The window with One row as the home screen under every other screen, for
/// tests of what the Dock does its own way (rings, rows under each other).
#[allow(dead_code)]
pub fn one_row_app() -> AppRc {
    set_under("one-row");
    let app = app();
    app.borrow_mut().set_home("one-row");
    settle();
    app
}

/// The sample's first row, and a second one with the same apps under other
/// ids: the sample has one row of apps, and most home screens show only apps.
#[allow(dead_code)]
pub fn two_rows(app: &AppRc) {
    let mut rows = tenfoot_ui::data::sample_rows();
    let mut more = rows[0].clone();
    more.id = "more".into();
    more.title = "More".into();
    more.tiles.iter_mut().for_each(|t| t.id += "-2");
    rows.insert(1, more);
    app.borrow_mut().set_rows_for_test(rows);
    settle();
}

/// OK on the home screen's "Add an app" tile, which it shows while there are
/// no apps; the sample's rows are back afterwards.
#[allow(dead_code)]
pub fn press_add_an_app(app: &AppRc) {
    app.borrow_mut().set_rows_for_test(Vec::new());
    settle();
    assert!(focus(app, "tile-0-0"), "the Add an app tile can take the focus");
    app.borrow_mut().action(launcher_core::protocol::Action::Ok);
    settle();
    app.borrow_mut().set_rows_for_test(tenfoot_ui::data::sample_rows());
    settle();
}

/// The views to visit: (screen, view, home shell). Home screens are visited
/// as the home of their own shell; every other screen over the default home.
pub fn views() -> Vec<(&'static str, &'static str)> {
    tenfoot_ui::screens::REGISTRY.iter().flat_map(|d| d.views.iter().map(move |v| (d.id, *v))).collect()
}

thread_local! {
    static UNDER: std::cell::Cell<&'static str> = const { std::cell::Cell::new(tenfoot_ui::screens::DEFAULT_HOME) };
}

/// From now on `show` (and the checks that use it) puts every other screen
/// over this home screen, which chooses their look (skin.rs `system_look`).
pub fn set_under(home: &'static str) {
    UNDER.set(home);
}

fn under() -> &'static str {
    UNDER.get()
}

/// Shows one view in one display mode, settled.
pub fn show(app: &AppRc, screen: &str, view: &str, display: Display) {
    let def = tenfoot_ui::screens::find(screen).expect("a registered screen");
    {
        let mut a = app.borrow_mut();
        a.set_display(display);
        if def.home {
            a.set_home(screen);
        } else if a.home_screen() != under() {
            a.set_home(under());
        }
        a.show_view(screen, view);
    }
    settle();
    app.borrow_mut().refresh_focus(false);
}

pub fn label(screen: &str, view: &str) -> String {
    if view.is_empty() { screen.to_string() } else { format!("{screen}-{view}") }
}

pub const MODES: [(&str, bool); 2] = [("full", false), ("lite", true)];
pub const SCALES: [(&str, f64); 2] = [("1x", 1.0), ("1.5x", 1.5)];

pub fn display(lite: bool, text_scale: f64) -> Display {
    Display { text_scale, reduce_motion: false, lite }
}

/// Every focus style, the default first, with the names the flag takes.
pub const FOCUS_STYLES: [(&str, tenfoot_ui::FocusStyle); 4] = [
    ("b-lift", tenfoot_ui::FocusStyle::Lift),
    ("bold", tenfoot_ui::FocusStyle::Bold),
    ("a-soft", tenfoot_ui::FocusStyle::Soft),
    ("c-accent", tenfoot_ui::FocusStyle::Accent),
];

pub fn set_focus_style(app: &AppRc, style: tenfoot_ui::FocusStyle) {
    use slint::ComponentHandle;
    app.borrow().ui().global::<tenfoot_ui::Tokens>().set_focus_style(style);
    settle();
}

/// The light test skin (tests/data/skins/daylight) on the current home shell.
pub fn daylight(app: &AppRc) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/skins/daylight/skin.json");
    let look = tenfoot_ui::skin::load(&path).expect("the daylight skin");
    let shell = app.borrow().home_screen().to_string();
    let mut skin = look.skin;
    skin.shell = shell.clone();
    app.borrow_mut().receive(launcher_core::protocol::DaemonMessage::Skin {
        shell,
        skin: Some(Box::new(skin)),
        safe: false,
    });
    settle();
    app.borrow_mut().refresh_focus(false);
}

/// Back to a home shell's own skin (after `daylight`).
pub fn set_home_default(app: &AppRc, shell: &str) {
    app.borrow_mut().set_home(shell);
    settle();
    app.borrow_mut().refresh_focus(false);
}

/// Moves onto a group of the glass look's left column; what it asks the daemon
/// for has come (the groups of Files are folders).
pub fn focus_group(app: &AppRc, id: &str) -> bool {
    let there = focus(app, id);
    app.borrow_mut().pump();
    settle();
    there
}

/// Focuses one item and lets every move finish.
pub fn focus(app: &AppRc, id: &str) -> bool {
    let moved = app.borrow_mut().focus(id);
    settle();
    app.borrow_mut().refresh_focus(false);
    moved || app.borrow().focused().as_deref() == Some(id)
}
