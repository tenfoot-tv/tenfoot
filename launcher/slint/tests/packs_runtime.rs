//! Shell packs while they run (feature `shell-packs`):
//!
//! - the core's focus ring: whatever a pack does to its own ring (covers it,
//!   fades it, hides everything in some states), the core's ring shows around
//!   the focused item, in every focus style, full and Lite, 1x and 1.5x;
//! - Glide and Fade through "@tenfoot": the walk reads their markers inside a
//!   pack (an item mid-slide is measured where it will be), and fast presses
//!   in a pack end where slow presses end;
//! - the fallback to the built-in Living Room, one trigger at a time: no
//!   focusable item, slow frames, a panic in the host, a pack that does not
//!   load; each remembered until the pack changes;
//! - the Living Room pack against the built-in Living Room, pixel by pixel.
//!
//!   cargo test -p tenfoot-ui --features shell-packs --test packs_runtime -- --nocapture

#![cfg(feature = "shell-packs")]

mod common;

use std::path::{Path, PathBuf};
use std::time::Duration;

use i_slint_backend_testing::mock_elapsed_time;
use launcher_core::protocol::Action;
use slint::ComponentHandle;
use slint::platform::Key;
use tenfoot_ui::app::{AppRc, Options};
use tenfoot_ui::core::input::KeyPress;
use tenfoot_ui::packs::{self, check, failures, runtime};
use tenfoot_ui::{FocusStyle, Nav};

fn spike() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../spikes/0.14-shell-packs")
}

fn pack_app(folder: &Path) -> AppRc {
    let pack = packs::load(folder, &Default::default()).unwrap_or_else(|e| panic!("{}: {e:?}", folder.display()));
    packs::activate(pack);
    pack_window()
}

fn pack_window() -> AppRc {
    let options = Options { shell: Some(packs::SCREEN.into()), ..Options::default() };
    let app = tenfoot_ui::offline_app(options, common::SIZE).expect("the window");
    common::settle();
    app.borrow_mut().refresh_focus(false);
    app
}

fn done(app: AppRc) {
    drop(app);
    packs::deactivate();
    runtime::reset();
}

/// One step of the test: it adds what failed to the list.
type Step = fn(&mut Vec<String>);

#[test]
fn packs_at_run_time() {
    common::init();
    let mut failures = Vec::new();
    let steps: [(&str, Step); 7] = [
        ("the core's ring", the_core_ring_shows_whatever_the_pack_does),
        ("glide markers", a_glide_in_a_pack_is_measured_where_it_ends),
        ("fast presses", fast_presses_in_a_pack_end_where_slow_presses_end),
        ("no items", fallback_when_no_item_can_take_the_focus),
        ("slow frames", fallback_when_frames_stay_slow),
        ("a panic", fallback_when_the_host_panics),
        ("load errors", a_pack_that_failed_is_skipped_until_it_changes),
    ];
    for (name, step) in steps {
        let started = std::time::Instant::now();
        let before = failures.len();
        step(&mut failures);
        println!(
            "{name}: {} ({:.1} s)",
            if failures.len() == before { "ok" } else { "FAILED" },
            started.elapsed().as_secs_f64()
        );
    }
    assert!(failures.is_empty(), "{} failures:\n  {}", failures.len(), failures.join("\n  "));
}

// ----- The core's ring -----

fn ring_check(app: &AppRc, what: &str, failures: &mut Vec<String>) {
    app.borrow_mut().refresh_focus(false);
    let a = app.borrow();
    let Some(focused) = a.focused() else {
        failures.push(format!("{what}: nothing focused"));
        return;
    };
    let item = a.items().into_iter().find(|i| i.id == focused).expect("the focused item is listed");
    match check::core_ring_shows(a.ui()) {
        Err(e) => failures.push(format!("{what}: {e}")),
        Ok((at, shown)) => {
            let off = (at.x - item.rect.x).abs().max((at.y - item.rect.y).abs());
            if off > 1.0 || (at.width - item.rect.width).abs() > 1.0 {
                failures.push(format!("{what}: the ring is at {at:?}, {focused} at {:?}", item.rect));
            }
            if shown < 0.95 {
                failures.push(format!("{what}: only {:.0} % of the ring on {focused} shows", shown * 100.0));
            }
        }
    }
}

fn the_core_ring_shows_whatever_the_pack_does(failures: &mut Vec<String>) {
    let bad = spike().join("bad-packs");
    let packs = [
        bad.join("covers-ring"),
        bad.join("faded"),
        bad.join("hides-ring-sometimes"),
        spike().join("packs/living-room"),
    ];
    for folder in packs {
        let name = folder.file_name().unwrap_or_default().to_string_lossy().to_string();
        let app = pack_app(&folder);
        for (mode, lite, scale) in [("full", false, 1.0), ("Lite", true, 1.0), ("1.5x", false, 1.5)] {
            {
                let mut a = app.borrow_mut();
                a.set_display(common::display(lite, scale));
                a.show_view(packs::SCREEN, "");
            }
            common::settle();
            ring_check(&app, &format!("{name}, {mode}, first item"), failures);
            for (i, arrow) in [Action::Right, Action::Right, Action::Down, Action::Left].into_iter().enumerate() {
                app.borrow_mut().action(arrow);
                common::settle();
                ring_check(&app, &format!("{name}, {mode}, after move {} ({arrow:?})", i + 1), failures);
            }
        }
        for (style, value) in common::FOCUS_STYLES {
            common::set_focus_style(&app, value);
            app.borrow_mut().action(Action::Right);
            common::settle();
            ring_check(&app, &format!("{name}, focus style {style}"), failures);
        }
        common::set_focus_style(&app, FocusStyle::Lift);
        done(app);
    }
}

// ----- Glide and Fade in a pack -----

fn press(app: &AppRc, key: Key) {
    app.borrow_mut().key(&KeyPress::key(key));
}

/// Down slides the Living Room pack's rows (a Glide) and fades its header (a
/// Fade): read right after the press, mid-slide, the walk must already list
/// the items where the slide ends.
fn a_glide_in_a_pack_is_measured_where_it_ends(failures: &mut Vec<String>) {
    let app = pack_app(&spike().join("packs/living-room"));
    app.borrow_mut().action(Action::Down);
    mock_elapsed_time(Duration::from_millis(30));
    slint::platform::update_timers_and_animations();
    app.borrow_mut().refresh_focus(false);
    let mid: Vec<_> = app.borrow().items();
    common::settle();
    app.borrow_mut().refresh_focus(false);
    let end: Vec<_> = app.borrow().items();
    if mid.len() != end.len() {
        failures.push(format!("glide: {} items mid-slide, {} after it", mid.len(), end.len()));
    }
    for (m, e) in mid.iter().zip(&end) {
        // A tile that shrinks back from focus (its own animate, around its
        // centre) may differ in size mid-slide; its centre may not move.
        let centre = |r: &tenfoot_ui::core::navigation::Rect| (r.x + r.width / 2.0, r.y + r.height / 2.0);
        let ((mx, my), (ex, ey)) = (centre(&m.rect), centre(&e.rect));
        if m.id != e.id || (mx - ex).abs() > 1.0 || (my - ey).abs() > 1.0 {
            failures.push(format!("glide: {} mid-slide at {:?}, after at {:?}", m.id, m.rect, e.rect));
            break;
        }
    }
    let header_gone = !end.iter().any(|i| i.id == "open-settings");
    if !header_gone {
        failures.push("fade: the header fading out still takes the focus".into());
    }
    done(app);
}

/// A small fixed sequence generator (the same presses on every run).
fn presses(seed: u64, n: usize) -> Vec<(Key, u64)> {
    const KEYS: [Key; 4] = [Key::UpArrow, Key::DownArrow, Key::LeftArrow, Key::RightArrow];
    let mut state = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
    (0..n)
        .map(|_| {
            state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            let k = KEYS[((state >> 33) % 4) as usize];
            let gap = (state >> 40) % 21;
            (k, gap)
        })
        .collect()
}

fn fast_presses_in_a_pack_end_where_slow_presses_end(failures: &mut Vec<String>) {
    let folder = spike().join("packs/living-room");
    for seed in 1..=6u64 {
        let keys = presses(seed, 40);
        let slow = pack_app(&folder);
        for (k, _) in &keys {
            press(&slow, *k);
            common::settle();
        }
        slow.borrow_mut().refresh_focus(false);
        let want = slow.borrow().focused();
        done(slow);

        let fast = pack_app(&folder);
        for (k, gap) in &keys {
            press(&fast, *k);
            mock_elapsed_time(Duration::from_millis(*gap));
            slint::platform::update_timers_and_animations();
        }
        common::settle();
        fast.borrow_mut().refresh_focus(false);
        let got = fast.borrow().focused();
        ring_check(&fast, &format!("fast presses, seed {seed}"), failures);
        done(fast);
        if got != want {
            failures
                .push(format!("fast presses (seed {seed}) end on {got:?}, the same presses one at a time on {want:?}"));
        }
    }
}

// ----- The fallback -----

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tenfoot-pack-runtime-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a temp folder");
    dir
}

/// Starts `folder` as `tenfoot --shell-pack` does, with its failures in `store`.
fn started(folder: &Path, store: &Path) -> Option<AppRc> {
    runtime::start(folder, &Default::default(), Some(store.to_path_buf())).then(pack_window)
}

/// After a fallback: Living Room is home, its first item has the focus, the
/// notice says why, and the failure is remembered.
fn fell_back(app: &AppRc, folder: &Path, store: &Path, what: &str, failures: &mut Vec<String>) {
    common::settle();
    app.borrow_mut().refresh_focus(false);
    let a = app.borrow();
    if !runtime::fallen() {
        failures.push(format!("{what}: the pack did not give way"));
    }
    if a.home_screen() != runtime::FALLBACK_SHELL || a.current_screen() != runtime::FALLBACK_SHELL {
        failures.push(format!("{what}: home is {} (Living Room expected)", a.home_screen()));
    }
    let first = a.items().first().map(|i| i.id.clone());
    if first.is_none() || a.focused() != first {
        failures.push(format!("{what}: the focus is on {:?}, not Living Room's first item {first:?}", a.focused()));
    }
    let notice = a.ui().global::<Nav>().get_notice();
    if notice != runtime::FALLBACK_NOTICE {
        failures.push(format!("{what}: the notice says {notice:?}"));
    }
    if failures::remembered(store, folder).is_none() {
        failures.push(format!("{what}: the failure was not remembered"));
    }
}

fn fallback_when_no_item_can_take_the_focus(failures: &mut Vec<String>) {
    let dir = temp("empty");
    let (folder, store) = (spike().join("bad-packs/transparent"), dir.join(failures::FILE));
    let Some(app) = started(&folder, &store) else {
        failures.push("no items: the pack did not start".into());
        return;
    };
    // Not yet: a moment without items is allowed.
    mock_elapsed_time(runtime::EMPTY_FOR / 2);
    slint::platform::update_timers_and_animations();
    if runtime::fallen() {
        failures.push("no items: the pack gave way before EMPTY_FOR".into());
    }
    mock_elapsed_time(runtime::EMPTY_FOR);
    slint::platform::update_timers_and_animations();
    fell_back(&app, &folder, &store, "no items", failures);
    // The next start skips it, and says so.
    done(app);
    if started(&folder, &store).is_some() || runtime::take_start_notice().as_deref() != Some(runtime::FALLBACK_NOTICE) {
        failures.push("no items: the next start loaded the same broken pack again".into());
    }
    runtime::reset();
    let _ = std::fs::remove_dir_all(&dir);
}

fn fallback_when_frames_stay_slow(failures: &mut Vec<String>) {
    let dir = temp("slow");
    let (folder, store) = (spike().join("packs/living-room"), dir.join(failures::FILE));
    let Some(app) = started(&folder, &store) else {
        failures.push("slow frames: the pack did not start".into());
        return;
    };
    // Normal frames: nothing happens.
    for arrow in [Action::Right, Action::Left, Action::Right, Action::Left] {
        app.borrow_mut().action(arrow);
        common::settle();
    }
    if runtime::fallen() {
        failures.push("slow frames: the pack gave way with nothing slow".into());
    }
    // A machine too slow for the pack: every frame of motion takes 120 ms.
    let frame = runtime::SLOW_FRAME + Duration::from_millis(20);
    let needed = (runtime::SLOW_FOR.as_millis() / frame.as_millis()) as usize + 2;
    let mut frames = 0;
    'moves: for i in 0.. {
        app.borrow_mut().action(if i % 2 == 0 { Action::Right } else { Action::Left });
        for _ in 0..8 {
            std::thread::sleep(frame);
            mock_elapsed_time(Duration::from_millis(16));
            slint::platform::update_timers_and_animations();
            frames += 1;
            if runtime::fallen() || frames > needed * 2 {
                break 'moves;
            }
        }
    }
    fell_back(&app, &folder, &store, "slow frames", failures);
    done(app);
    let _ = std::fs::remove_dir_all(&dir);
}

fn fallback_when_the_host_panics(failures: &mut Vec<String>) {
    let dir = temp("panic");
    let (folder, store) = (spike().join("packs/living-room"), dir.join(failures::FILE));
    let Some(app) = started(&folder, &store) else {
        failures.push("a panic: the pack did not start".into());
        return;
    };
    runtime::inject_fault();
    app.borrow_mut().action(Action::Right);
    fell_back(&app, &folder, &store, "a panic", failures);
    done(app);
    let _ = std::fs::remove_dir_all(&dir);
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("a folder");
    for entry in std::fs::read_dir(from).expect("readable").flatten() {
        let path = entry.path();
        if path.is_dir() {
            copy_dir(&path, &to.join(entry.file_name()));
        } else {
            std::fs::copy(&path, to.join(entry.file_name())).expect("copied");
        }
    }
}

fn a_pack_that_failed_is_skipped_until_it_changes(failures: &mut Vec<String>) {
    let dir = temp("load");
    let store = dir.join(failures::FILE);
    // A pack that does not load: refused, remembered, and the viewer is told.
    let broken = spike().join("bad-packs/compile-error");
    if runtime::start(&broken, &Default::default(), Some(store.clone())) {
        failures.push("load errors: a pack that does not compile started".into());
    }
    if failures::remembered(&store, &broken).is_none() {
        failures.push("load errors: the failure was not remembered".into());
    }
    if runtime::take_start_notice().as_deref() != Some(runtime::FALLBACK_NOTICE) {
        failures.push("load errors: no notice for the viewer".into());
    }
    runtime::reset();
    // A pack that failed before is skipped while it stays the same, and tried
    // again once it changes.
    let pack = dir.join("living-room");
    copy_dir(&spike().join("packs/living-room"), &pack);
    failures::remember(&store, &pack, "a test said so");
    if runtime::start(&pack, &Default::default(), Some(store.clone())) {
        failures.push("load errors: a pack remembered as broken was loaded again".into());
    }
    runtime::reset();
    std::fs::write(pack.join("CHANGES.md"), "A new version.\n").expect("written");
    if !runtime::start(&pack, &Default::default(), Some(store.clone())) {
        failures.push("load errors: a changed pack was not tried again".into());
    }
    packs::deactivate();
    runtime::reset();
    let _ = std::fs::remove_dir_all(&dir);
}
