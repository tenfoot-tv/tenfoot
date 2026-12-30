//! The shell contract test for the Slint build (scripts/shell-contract.mjs in
//! the React build): every screen in the registry, every view, full and Lite.
//!
//! - every item can be reached with the arrows, and exactly one item is
//!   focused (with exactly one ring) after every key;
//! - the focused item is on screen (in the setup wizard: wholly inside its
//!   scrolling body), and its focus mark meets WCAG 2.2 Focus Appearance in
//!   every focus style: the pixels that change by at least 3:1 against the
//!   unfocused picture cover at least a 2 px perimeter (measured on the
//!   rendered pixels, tests/common/appearance.rs), on the default and a light
//!   skin; the ring is at least 2 px wide, and the bold style's ring still at
//!   least 4 px;
//! - Home goes to the home screen's first item and tells the daemon `home`
//!   (in the setup wizard: its list of steps, with the first item focused;
//!   on the startup code screen: its first key, the screen stays);
//! - every view and home shell also at the smallest (0.75×) and largest (2×)
//!   text size: reachable, one item focused, Home;
//! - no text is clipped at 0.75×, 1.5× or 2× text size, and no type role
//!   goes under its readable floor (0.75 rem; 1 rem for labels and larger);
//! - Lite animates only position, scale and opacity;
//! - the mouse rules: hover focuses, click opens, right-click is Back, the
//!   wheel moves between rows, the on-screen Home button shows while a mouse
//!   is in use and goes when a key is pressed.
//!
//! Input is driven from inside the program: the core's entry points and Slint
//! window events dispatched to the app's own window. Nothing reaches the desktop.
//!
//! Split into the contract_keys, _sizes, _text, _focus_bold, _focus_lift and _mouse test programs
//! (one process each), so they run side by side.

#![allow(dead_code)]

use std::path::Path;

use i_slint_backend_testing::ElementHandle;
use launcher_core::protocol::{DaemonMessage, SessionState, UiMessage};
use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition};
use tenfoot_ui::app::AppRc;
use tenfoot_ui::core::input::KeyPress;
use tenfoot_ui::{Focus, FocusStyle, Tokens};

use crate::common;
use crate::common::checks::*;

/// Items measured per view for Focus Appearance (the first, then spread out).
pub const APPEARANCE_SAMPLES: usize = 4;

/// The smallest and largest text sizes (`config::TEXT_SCALES`).
pub const EXTREMES: [(&str, f64); 2] = [("0.75x", 0.75), ("2x", 2.0)];

/// The text sizes the clipped-text check runs at.
pub const CLIP_SCALES: [f64; 3] = [0.75, 1.5, 2.0];

/// The properties Lite may animate (plan §6.4 rule 1: transform and opacity).
pub const MAY_ANIMATE: [&str; 5] = ["x", "y", "opacity", "transform-scale-x", "transform-scale-y"];

/// The one screen without a ring in the default focus style.
const NO_RING: [&str; 3] = ["blue-bar", "crossbar", "estuary"];

/// Its apps are bare logos (the owner, 30 December 2026: no line, no pill): in
/// the default focus style the mark is the logo itself, larger and in its own
/// colours, with the app's name under it, so all of that is measured.
const BARE_LOGOS: &str = "no-dock";

/// WCAG 2.2 Focus Appearance in every focus style, every view, full and
/// Lite, on a sample of items per view; then the Living Room's first row
/// (a dark, a purple and the white YouTube tile) on the light test skin.
pub fn focus_appearance(app: &AppRc, styles: &[&str], failures: &mut Vec<String>) {
    for (style_name, style) in common::FOCUS_STYLES.into_iter().filter(|(n, _)| styles.contains(n)) {
        common::set_focus_style(app, style);
        for (mode, lite) in common::MODES {
            for (screen, view) in common::views() {
                // The owner asked for Blue Bar 1:1 (15 December 2026): as in
                // the original the chosen item turns blue and has no ring in
                // the default style. Crossbar's main menu has none either (the
                // owner, 17 December 2026): the chosen item is larger and lit.
                // Their rings are measured in the other styles.
                if NO_RING.contains(&screen) && style == FocusStyle::Lift {
                    continue;
                }
                let name = format!("{} ({mode}, focus {style_name})", common::label(screen, view));
                common::show(app, screen, view, common::display(lite, 1.0));
                let items = app.borrow().items();
                let step = (items.len() / APPEARANCE_SAMPLES).max(1);
                for item in items.iter().step_by(step).take(APPEARANCE_SAMPLES) {
                    // An earlier sample may have scrolled the item away: start
                    // again from the screen as it opens.
                    if !app.borrow().items().iter().any(|i| i.id == item.id) {
                        common::show(app, screen, view, common::display(lite, 1.0));
                    }
                    let whole = screen == BARE_LOGOS && style == FocusStyle::Lift && item.id.starts_with("tile-");
                    appearance_of(app, &name, &item.id, whole, failures);
                }
                if screen == "one-row" {
                    common::daylight(app);
                    let first_row: Vec<String> =
                        app.borrow().items().into_iter().map(|i| i.id).filter(|id| id.starts_with("tile-0-")).collect();
                    for id in first_row {
                        appearance_of(app, &format!("{name} on the light skin"), &id, false, failures);
                    }
                    common::set_home_default(app, screen);
                }
            }
        }
    }
    common::set_focus_style(app, FocusStyle::Bold);
}

pub fn appearance_of(app: &AppRc, name: &str, id: &str, whole: bool, failures: &mut Vec<String>) {
    if !common::focus(app, id) {
        failures.push(format!("{name}: {id} cannot take the focus"));
        return;
    }
    // Items scrolled out of the window are measured when the core brings them in.
    let Some(item) = app.borrow().items().into_iter().find(|i| i.id == id) else { return };
    let (w, h) = (common::SIZE.0 as f32, common::SIZE.1 as f32);
    let r = item.rect;
    if r.x < 0.0 || r.y < 0.0 || r.x + r.width > w || r.y + r.height > h {
        return;
    }
    match common::appearance::measure_in(app, id, whole) {
        Some(m) if !m.passes() => failures.push(format!(
            "{name}: the focus mark on {id} changes {:.0} px by 3:1, under the 2 px perimeter ({:.0} px)",
            m.area, m.needed
        )),
        Some(_) => {}
        None => failures.push(format!("{name}: {id} disappeared when its focus was cleared")),
    }
}

/// The type roles keep their readable floors after scaling (CONTRIBUTING.md rule
/// 8, visual redesign §3.1): no text under 1 rem (raised from 0.75 rem by
/// the design audit, 12 December 2026) and no label (nor any
/// larger role) under 1 rem at the smallest sizes; nothing grows below 1x;
/// the clock is fixed at every size.
pub fn text_never_under_the_floor(app: &AppRc, failures: &mut Vec<String>) {
    let ui = app.borrow().ui().clone_strong();
    let t = ui.global::<Tokens>();
    // (name, size, its floor)
    let sizes = |t: &Tokens| {
        let (any, label) = (t.get_font_size_floor(), t.get_font_size_label_floor());
        [
            ("micro", t.get_font_size_micro(), any),
            ("body", t.get_font_size_body(), any),
            ("label", t.get_font_size_label(), label),
            ("title", t.get_font_size_title(), label),
            ("display", t.get_font_size_display(), label),
        ]
    };
    common::show(app, "one-row", "", common::display(false, 1.0));
    let rem = t.get_rem();
    if (t.get_font_size_floor() - rem).abs() > 0.01 || (t.get_font_size_label_floor() - rem).abs() > 0.01 {
        failures.push(format!(
            "the floors are {} px and {} px, not 1 rem and 1 rem (the design audit raised the text floor from 0.75 rem, 12 December 2026)",
            t.get_font_size_floor(),
            t.get_font_size_label_floor()
        ));
    }
    let usual = sizes(&t);
    let clock = t.get_font_size_clock();
    for scale in [0.75, 0.85, 2.0] {
        common::show(app, "one-row", "", common::display(false, scale));
        for ((name, size, floor), (_, at_1x, _)) in sizes(&t).into_iter().zip(usual) {
            if size < floor - 0.01 {
                failures.push(format!("the {name} size is {size:.1} px at {scale}x, under its {floor:.1} px floor"));
            }
            if scale < 1.0 && size > at_1x + 0.01 {
                failures.push(format!("the {name} size grew at {scale}x ({size:.1} px > {at_1x:.1} px)"));
            }
        }
        if (t.get_font_size_clock() - clock).abs() > 0.01 {
            failures
                .push(format!("the clock changed size at {scale}x ({} px, {clock} px at 1x)", t.get_font_size_clock()));
        }
    }
}

/// Every `animate` in the UI moves only position, scale or opacity.
pub fn lite_animates_only_position_scale_and_opacity(failures: &mut Vec<String>) {
    let ui = Path::new(env!("CARGO_MANIFEST_DIR")).join("ui");
    let mut files = Vec::new();
    slint_files(&ui, &mut files);
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        for (n, line) in text.lines().enumerate() {
            let line = line.trim();
            let Some(rest) = line.strip_prefix("animate ") else { continue };
            let targets = rest.split('{').next().unwrap_or("");
            for target in targets.split(',').map(str::trim).filter(|t| !t.is_empty()) {
                if !MAY_ANIMATE.contains(&target) {
                    failures.push(format!("{}:{}: animates {target}", file.display(), n + 1));
                } else if target.starts_with("transform-scale") {
                    // Allowed by plan §6.4, but Slint's software renderer (the
                    // Wyse build) ignores transforms: grow with x/y/width/height.
                    println!(
                        "WARNING {}:{}: animates {target}, which shows no movement on the software renderer",
                        file.display(),
                        n + 1
                    );
                }
            }
        }
    }
}

pub fn slint_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            slint_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "slint") {
            out.push(path);
        }
    }
}

// ----- The mouse -----

pub fn dispatch(app: &AppRc, event: WindowEvent) {
    let ui = app.borrow().ui().clone_strong();
    ui.window().dispatch_event(event);
    common::settle();
}

pub fn center_of(app: &AppRc, id: &str) -> Option<LogicalPosition> {
    let item = app.borrow().items().into_iter().find(|i| i.id == id)?;
    let (x, y) = item.rect.center();
    Some(LogicalPosition::new(x, y))
}

pub fn pointer_home_shown(app: &AppRc) -> bool {
    let ui = app.borrow().ui().clone_strong();
    ui.global::<Focus>().get_pointer() && ElementHandle::find_by_accessible_label(&ui, "Home").next().is_some()
}

pub fn mouse_rules(app: &AppRc, failures: &mut Vec<String>) {
    // Two rows, for the wheel.
    let mut rows = tenfoot_ui::data::sample_rows();
    let more = tenfoot_ui::data::Row { id: "more".into(), title: "More".into(), ..rows[0].clone() };
    rows.push(more);
    app.borrow_mut().set_rows_for_test(rows);
    app.borrow_mut().set_home("one-row");
    common::show(app, "one-row", "", common::display(false, 1.0));
    let items = app.borrow().items();
    let Some(target) = items.iter().find(|i| i.id.starts_with("tile-") && i.id.ends_with("-1")).map(|i| i.id.clone())
    else {
        failures.push("mouse: no second tile in the first row".into());
        return;
    };
    let Some(at) = center_of(app, &target) else { return };

    // Hover focuses, and the on-screen Home button appears.
    dispatch(app, WindowEvent::PointerMoved { position: at });
    if app.borrow().focused().as_deref() != Some(target.as_str()) {
        failures.push(format!("mouse: hovering {target} did not focus it"));
    }
    if !pointer_home_shown(app) {
        failures.push("mouse: the on-screen Home button did not show".into());
    }
    one_focus(app, "mouse", "after hovering", failures);

    // A key hides it again.
    app.borrow_mut().key(&KeyPress::key(Key::LeftArrow));
    common::settle();
    if pointer_home_shown(app) {
        failures.push("mouse: the on-screen Home button stayed after a key".into());
    }

    // The wheel moves between rows.
    let row_of = |id: &str| id.split('-').nth(1).map(str::to_owned);
    app.borrow_mut().focus(&target);
    let row_before = row_of(&target);
    dispatch(app, WindowEvent::PointerScrolled { position: at, delta_x: 0.0, delta_y: -120.0 });
    let now = app.borrow().focused().unwrap_or_default();
    if row_of(&now) == row_before {
        failures.push(format!("mouse: the wheel did not move from {target} to another row (now {now})"));
    }
    one_focus(app, "mouse", "after the wheel", failures);

    // Click opens.
    common::show(app, "one-row", "", common::display(false, 1.0));
    let Some(at) = center_of(app, &target) else { return };
    let launches = |app: &AppRc| app.borrow().sent().iter().filter(|m| matches!(m, UiMessage::Launch { .. })).count();
    let before = launches(app);
    dispatch(app, WindowEvent::PointerMoved { position: at });
    dispatch(app, WindowEvent::PointerPressed { position: at, button: PointerEventButton::Left });
    dispatch(app, WindowEvent::PointerReleased { position: at, button: PointerEventButton::Left });
    if launches(app) != before + 1 {
        failures.push(format!("mouse: clicking {target} did not open it"));
    }
    // Back from the app ("Opening ..." covers the screen until the daemon says home).
    app.borrow_mut().key(&KeyPress::key(Key::Home));
    common::settle();

    // Right-click is Back (Settings closes to the home screen).
    common::show(app, "settings", "code", common::display(false, 1.0));
    let corner = LogicalPosition::new(4.0, 4.0);
    dispatch(app, WindowEvent::PointerMoved { position: corner });
    dispatch(app, WindowEvent::PointerPressed { position: corner, button: PointerEventButton::Right });
    dispatch(app, WindowEvent::PointerReleased { position: corner, button: PointerEventButton::Right });
    if app.borrow().current_screen() != tenfoot_ui::screens::DEFAULT_HOME {
        failures.push(format!("mouse: right-click left {} open", app.borrow().current_screen()));
    }

    // The on-screen Home button goes home.
    common::show(app, "settings", "code", common::display(false, 1.0));
    dispatch(app, WindowEvent::PointerMoved { position: corner });
    let home = ElementHandle::find_by_accessible_label(app.borrow().ui(), "Home").next();
    match home {
        Some(button) => {
            let p = button.absolute_position();
            let s = button.size();
            let at = LogicalPosition::new(p.x + s.width / 2.0, p.y + s.height / 2.0);
            dispatch(app, WindowEvent::PointerMoved { position: at });
            dispatch(app, WindowEvent::PointerPressed { position: at, button: PointerEventButton::Left });
            dispatch(app, WindowEvent::PointerReleased { position: at, button: PointerEventButton::Left });
            if app.borrow().current_screen() != tenfoot_ui::screens::DEFAULT_HOME {
                failures.push("mouse: the on-screen Home button did not go home".into());
            }
        }
        None => failures.push("mouse: no on-screen Home button on Settings".into()),
    }
}

/// The heartbeat runs whenever the daemon's session is not `app`, whether
/// the window is visible or not (the Wyse restart-loop fix).
pub fn heartbeat_follows_the_session(app: &AppRc, failures: &mut Vec<String>) {
    let states = [
        (SessionState::Home, true),
        (SessionState::Launching { app_id: "stremio".into() }, true),
        (SessionState::App { app_ids: vec!["stremio".into()] }, false),
        (SessionState::Returning, true),
        (SessionState::App { app_ids: vec!["stremio".into()] }, false),
        (SessionState::Home, true),
    ];
    for (state, beating) in states {
        let name = format!("{state:?}");
        app.borrow_mut().receive(DaemonMessage::State { state });
        common::settle();
        if app.borrow().heartbeat() != beating {
            failures.push(format!("heartbeat: {} during {name}", if beating { "stopped" } else { "kept going" }));
        }
    }
}
