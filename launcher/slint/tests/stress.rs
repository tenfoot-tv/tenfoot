//! Stress tests of the window (the owner's request before the Wyse test:
//! "rigorous tests of every situation we can think of").
//!
//! - Random viewers and a random daemon (tests/random): keys, the mouse,
//!   daemon `input`, apps appearing and ending, launches that time out, the
//!   daemon restarting, the pipe dropping, rows rewritten with the worst cases
//!   (no apps, forty apps, long names, emoji, other scripts), skins, text
//!   sizes, Lite, notices, every screen. After every step: one item focused,
//!   one ring, on screen; Home on home's first item; no "Opening ..." left
//!   while the daemon is home; the window hidden exactly while an app is in
//!   front; the heartbeat off exactly then; nothing sent that the protocol
//!   forbids. Failures shrink to a minimal sequence and print it.
//! - Fast navigation: bursts of 50-200 presses with 0-20 ms between them
//!   (through the 150 ms focus moves, the row slides and the header fades)
//!   end where the same presses end when each is allowed to finish; nothing
//!   is left half-grown; a held key (Slint key repeat) does the same. The
//!   software renderer's frame time during a burst is printed (a number for
//!   the Wyse comparison, not a pass/fail on this PC).
//!
//! Seeded: `TENFOOT_SEED=<n>` for other random cases.
//!
//!   cargo test -p tenfoot-ui --test stress -- --nocapture

mod common;
mod random;

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use i_slint_backend_testing::mock_elapsed_time;
use proptest::prelude::*;
use proptest::test_runner::TestCaseError;
use random::Rig;
use slint::ComponentHandle;
use slint::platform::{Key, WindowEvent};
use tenfoot_ui::app::Options;
use tenfoot_ui::core::input::KeyPress;

#[test]
fn stress() {
    common::init();
    let started = Instant::now();
    random_viewers_keep_the_rules();
    println!("random viewers: {:.1} s", started.elapsed().as_secs_f64());
    let started = Instant::now();
    fast_navigation_ends_where_slow_navigation_ends();
    println!("fast navigation: {:.1} s", started.elapsed().as_secs_f64());
    let started = Instant::now();
    a_held_key_repeats_like_single_presses();
    println!("held keys: {:.1} s", started.elapsed().as_secs_f64());
}

// ----- Random viewers -----

fn random_viewers_keep_the_rules() {
    let cases = std::env::var("TENFOOT_CASES").ok().and_then(|c| c.parse().ok()).unwrap_or(24);
    let mut runner = random::runner(cases);
    let strategy = (0..random::ROW_SETS, prop::bool::weighted(0.15), prop::collection::vec(random::op(), 1..45));
    let result = runner.run(&strategy, |(rows, setup, ops)| {
        let rig = Rig::new(rows, Options { setup, ..Options::default() });
        random::check(&rig, &random::Did::default())
            .map_err(|e| TestCaseError::fail(format!("at the start (rows {rows}, setup {setup}): {e}")))?;
        for at in 0..ops.len() {
            let did = random::run(&rig, &ops[at]);
            random::check(&rig, &did).map_err(|e| {
                TestCaseError::fail(format!(
                    "rows {rows}, setup {setup}, {}: {e} {}",
                    random::describe(&ops, at),
                    random::context(&rig)
                ))
            })?;
        }
        let did = random::reconnect(&rig);
        random::check(&rig, &did).map_err(|e| {
            TestCaseError::fail(format!(
                "rows {rows}, setup {setup}, after the pipe came back: {e} {}",
                random::context(&rig)
            ))
        })?;
        Ok(())
    });
    if let Err(e) = result {
        panic!("{e}");
    }
}

// ----- Fast navigation -----

/// A place to navigate: rows layout, and a screen to open over home (or none).
struct Place {
    name: Cow<'static, str>,
    rows: usize,
    shell: &'static str,
    screen: Option<(&'static str, &'static str)>,
    text_scale: f64,
}

const PLACES: [Place; 16] = [
    Place { name: Cow::Borrowed("one row, sample rows"), rows: 0, shell: "one-row", screen: None, text_scale: 1.0 },
    Place { name: Cow::Borrowed("one row, forty apps"), rows: 2, shell: "one-row", screen: None, text_scale: 1.0 },
    Place { name: Cow::Borrowed("one row, long names"), rows: 3, shell: "one-row", screen: None, text_scale: 1.5 },
    Place { name: Cow::Borrowed("dock, forty apps"), rows: 2, shell: "dock", screen: None, text_scale: 1.0 },
    Place { name: Cow::Borrowed("dock, long names"), rows: 3, shell: "dock", screen: None, text_scale: 1.5 },
    Place { name: Cow::Borrowed("no-dock, forty apps"), rows: 2, shell: "no-dock", screen: None, text_scale: 1.0 },
    Place { name: Cow::Borrowed("no-dock, long names"), rows: 3, shell: "no-dock", screen: None, text_scale: 1.5 },
    Place { name: Cow::Borrowed("app-grid, forty apps"), rows: 2, shell: "app-grid", screen: None, text_scale: 1.0 },
    Place { name: Cow::Borrowed("app-grid, long names"), rows: 3, shell: "app-grid", screen: None, text_scale: 1.5 },
    Place { name: Cow::Borrowed("lavender, forty apps"), rows: 2, shell: "lavender", screen: None, text_scale: 1.0 },
    Place { name: Cow::Borrowed("lavender, long names"), rows: 3, shell: "lavender", screen: None, text_scale: 1.5 },
    Place {
        name: Cow::Borrowed("settings general, 1.5x"),
        rows: 0,
        shell: "one-row",
        screen: Some(("settings", "general")),
        text_scale: 1.5,
    },
    Place {
        name: Cow::Borrowed("app library, 1.5x"),
        rows: 0,
        shell: "one-row",
        screen: Some(("add-app", "")),
        text_scale: 1.5,
    },
    Place {
        name: Cow::Borrowed("buttons, 1.5x"),
        rows: 0,
        shell: "one-row",
        screen: Some(("buttons", "")),
        text_scale: 1.5,
    },
    Place {
        name: Cow::Borrowed("settings voice, 2x"),
        rows: 0,
        shell: "one-row",
        screen: Some(("settings", "voice")),
        text_scale: 2.0,
    },
    Place {
        name: Cow::Borrowed("themes share, 2x"),
        rows: 0,
        shell: "one-row",
        screen: Some(("themes", "share")),
        text_scale: 2.0,
    },
];

/// The smallest and largest text sizes (`config::TEXT_SCALES`).
const EXTREMES: [f64; 2] = [0.75, 2.0];

/// The places above, then every home shell (forty apps) and every other
/// screen's first view at the smallest and largest text size (owner,
/// 7 December 2026). The startup code screen is left out: only the code leaves it.
fn places() -> Vec<Place> {
    let mut all: Vec<Place> = PLACES.iter().map(|p| Place { name: p.name.clone(), screen: p.screen, ..*p }).collect();
    for scale in EXTREMES {
        for def in tenfoot_ui::screens::REGISTRY.iter().filter(|d| d.id != "lock") {
            let Some(view) = def.views.first() else { continue };
            let (shell, screen, rows) =
                if def.home { (def.id, None, 2) } else { ("one-row", Some((def.id, *view)), 0) };
            all.push(Place {
                name: Cow::Owned(format!("{}, {scale}x", def.id)),
                rows,
                shell,
                screen,
                text_scale: scale,
            });
        }
    }
    all
}

const ARROWS: [Key; 6] = [Key::UpArrow, Key::DownArrow, Key::LeftArrow, Key::RightArrow, Key::PageUp, Key::PageDown];

fn rig_at(place: &Place) -> Rig {
    let rig = Rig::new(place.rows, Options::default());
    {
        let mut a = rig.app.borrow_mut();
        a.set_display(common::display(false, place.text_scale));
        a.set_home(place.shell);
        if let Some((screen, view)) = place.screen {
            a.show_view(screen, view);
        }
    }
    common::settle();
    rig.app.borrow_mut().refresh_focus(false);
    rig
}

fn press(rig: &Rig, key: Key) {
    rig.app.borrow_mut().key(&KeyPress::key(key));
}

/// A tile width in tenths of a pixel.
type Width = i32;

/// Tiles are `tile-<row>-<column>`: in each row every tile but the focused one
/// has the same size once the animations have finished. Growth always changes
/// the width, so a tile whose width matches counts as at rest. Lavender's apps are plain words, each as
/// wide as its name, and never grow (its skin's focus scale is 1), so it has
/// no common size to compare with.
fn nothing_half_grown(rig: &Rig, shell: &str) -> Result<(), String> {
    if shell == "lavender" {
        return Ok(());
    }
    let a = rig.app.borrow();
    let focused = a.focused().unwrap_or_default();
    let mut rows: BTreeMap<String, Vec<(String, Width)>> = BTreeMap::new();
    for item in a.items() {
        let mut parts = item.id.split('-');
        if let (Some("tile"), Some(row), Some(_)) = (parts.next(), parts.next(), parts.next()) {
            let size = (item.rect.width * 10.0).round() as Width;
            rows.entry(row.to_string()).or_default().push((item.id.clone(), size));
        }
    }
    for (row, tiles) in rows {
        let mut counts: BTreeMap<Width, usize> = BTreeMap::new();
        // The focused tile is grown; the rest size comes from the others (a
        // row of two would otherwise tie between the grown and the plain size).
        for (_, size) in tiles.iter().filter(|(id, _)| *id != focused) {
            *counts.entry(*size).or_default() += 1;
        }
        let Some((&rest, _)) = counts.iter().max_by_key(|(_, n)| **n) else { continue };
        for (id, size) in &tiles {
            if *size != rest && *id != focused {
                return Err(format!(
                    "row {row}: {id} is {size:?} (width in tenths of px), the others {rest:?}; {focused} has the focus"
                ));
            }
        }
    }
    Ok(())
}

fn focused_on_screen(rig: &Rig) -> Result<String, String> {
    rig.app.borrow_mut().refresh_focus(false);
    let a = rig.app.borrow();
    let id = a.focused().ok_or("nothing focused")?;
    let item = a.items().into_iter().find(|i| i.id == id).ok_or(format!("{id} is not listed"))?;
    let (cx, cy) = item.rect.center();
    if !(0.0..=common::SIZE.0 as f32).contains(&cx) || !(0.0..=common::SIZE.1 as f32).contains(&cy) {
        return Err(format!("{id} is off screen at ({cx:.0}, {cy:.0})"));
    }
    Ok(id)
}

/// Places where fast presses may end elsewhere than slow ones for a known
/// reason (docs/testing.md, "Known findings"). Empty: the walk measures items
/// where a Glide or Fade (ui/core/focus.slint) is heading, not mid-motion.
const KNOWN_FAST_DIFFERENCES: [&str; 0] = [];

fn fast_navigation_ends_where_slow_navigation_ends() {
    let strategy = prop::collection::vec((0..ARROWS.len(), 0..=20u64), 50..=80);
    let frames = std::cell::RefCell::new(Vec::<f64>::new());
    let mut failures = Vec::new();
    for (n, place) in places().iter().enumerate() {
        let shrink = if KNOWN_FAST_DIFFERENCES.contains(&place.name.as_ref()) { 0 } else { 12 };
        let mut runner = random::runner_shrinking(1, shrink);
        let result = runner.run(&strategy, |presses| {
            // Each press allowed to finish.
            let slow = rig_at(place);
            for (k, _) in &presses {
                press(&slow, ARROWS[*k]);
                common::settle();
            }
            let want = focused_on_screen(&slow).map_err(TestCaseError::fail)?;
            drop(slow);

            // No time at all, or 1-20 ms, between presses.
            let fast = rig_at(place);
            let ui = fast.app.borrow().ui().clone_strong();
            for (i, (k, gap)) in presses.iter().enumerate() {
                press(&fast, ARROWS[*k]);
                mock_elapsed_time(Duration::from_millis(*gap));
                slint::platform::update_timers_and_animations();
                // The frame time, on the first place only (a frame costs much in a debug build).
                if n == 0 && i < 10 {
                    let t = Instant::now();
                    let _ = ui.window().take_snapshot();
                    frames.borrow_mut().push(t.elapsed().as_secs_f64() * 1000.0);
                }
            }
            common::settle();
            let got = focused_on_screen(&fast).map_err(TestCaseError::fail)?;
            nothing_half_grown(&fast, place.shell).map_err(TestCaseError::fail)?;
            if got != want {
                let keys: Vec<String> = presses.iter().map(|(k, g)| format!("{:?}+{g}ms", ARROWS[*k])).collect();
                return Err(TestCaseError::fail(format!(
                    "fast presses end on {got}, the same presses one at a time on {want}: {}",
                    keys.join(" ")
                )));
            }
            Ok(())
        });
        if let Err(e) = result {
            let line = format!("{}: {e}", place.name);
            if KNOWN_FAST_DIFFERENCES.contains(&place.name.as_ref()) && line.contains("one at a time on") {
                println!("KNOWN: {line}");
            } else {
                failures.push(line);
            }
        }
    }
    let mut frames = frames.into_inner();
    frames.sort_by(f64::total_cmp);
    if let Some(worst) = frames.last() {
        let avg = frames.iter().sum::<f64>() / frames.len() as f64;
        let p95 = frames[frames.len() * 95 / 100];
        println!(
            "FRAME TIME (software renderer, 1920x1080, during a burst; this PC, {} build): {} frames, average {avg:.1} ms, 95th percentile {p95:.1} ms, worst {worst:.1} ms",
            if cfg!(debug_assertions) { "debug" } else { "release" },
            frames.len(),
        );
    }
    assert!(failures.is_empty(), "{} fast-navigation failures:\n  {}", failures.len(), failures.join("\n  "));
}

/// Held keys whose end may differ from single presses for a known reason
/// (docs/testing.md, "Known findings"). Empty since the header became a Fade:
/// a header on its way out no longer takes the focus.
const KNOWN_HELD_DIFFERENCES: [(&str, Key); 0] = [];

/// A held arrow (Slint repeats KeyPressed every ~33 ms without a release)
/// moves as far as the same number of single presses.
fn a_held_key_repeats_like_single_presses() {
    let mut failures = Vec::new();
    // The home shells (the last place is Settings).
    for place in PLACES.iter().take(PLACES.len() - 1) {
        for (key, repeats) in [(Key::RightArrow, 30), (Key::DownArrow, 8)] {
            let slow = rig_at(place);
            for _ in 0..repeats {
                press(&slow, key);
                common::settle();
            }
            let want = focused_on_screen(&slow);
            drop(slow);
            let held = rig_at(place);
            let ui = held.app.borrow().ui().clone_strong();
            for _ in 0..repeats {
                ui.window().dispatch_event(WindowEvent::KeyPressed { text: key.into() });
                mock_elapsed_time(Duration::from_millis(33));
                slint::platform::update_timers_and_animations();
            }
            ui.window().dispatch_event(WindowEvent::KeyReleased { text: key.into() });
            common::settle();
            let got = focused_on_screen(&held);
            if let Err(e) = &got {
                failures.push(format!("{}: after holding {key:?}: {e}", place.name));
            } else if got != want {
                let line = format!(
                    "{}: {key:?} held for {repeats} repeats ends on {got:?}, single presses on {want:?}",
                    place.name
                );
                if KNOWN_HELD_DIFFERENCES.contains(&(place.name.as_ref(), key)) {
                    println!("KNOWN: {line}");
                } else {
                    failures.push(line);
                }
            }
            if let Err(e) = nothing_half_grown(&held, place.shell) {
                failures.push(format!("{}: after holding {key:?}: {e}", place.name));
            }
        }
    }
    assert!(failures.is_empty(), "{} held-key failures:\n  {}", failures.len(), failures.join("\n  "));
}
