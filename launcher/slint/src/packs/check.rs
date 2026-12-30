//! The pack self-check (spike 0.14): the shell contract rules run on a pack
//! before Tenfoot enables it. `tenfoot --check-pack <folder>` runs it in a
//! process of its own, headless, on Slint's testing backend with the
//! software renderer, so a pack that hangs or crashes takes only the check
//! down. Themes would run it on import and refuse the pack on any failure.
//!
//! Rules, in full and Lite mode and at 1.5x text:
//! - the folder, pack.json and source rules pass and the pack compiles (load.rs);
//! - there are focusable items, and "open-settings" is one of them;
//! - exactly one item is focused, and the core's ring (ui/pack-host/on) sits
//!   around it, on screen, showing in the focus colour in a rendered frame
//!   (the core draws it over the pack, so a pack cannot hide it; this proves
//!   the core's ring follows the focus);
//! - every item can be reached with the arrows, the focus always on screen;
//! - Home goes to the first item and tells the daemon;
//! - hovering an item focuses it (no element of the pack swallows the mouse);
//! - no text is clipped at 1.5x;
//! - with nothing pressed, nothing animates (plan §6.4 rule 7);
//! - speed: the median frame of a focus move (software renderer, 1920x1080,
//!   full redraws) takes at most `SPEED_FACTOR` times as long as the built-in
//!   Dock's on the same machine.
//!
//! `run_headless` also caps the check itself: `CHECK_TIMEOUT`, and
//! `CHECK_MEMORY` (a watch on the process's memory, plus a hard cap a little
//! above it), each with a plain message when hit.

use std::cell::OnceCell;
use std::collections::{BTreeSet, HashSet, VecDeque};
use std::path::Path;
use std::time::{Duration, Instant};

use i_slint_backend_testing::{ElementHandle, mock_elapsed_time};
use launcher_core::protocol::{Action, UiMessage};
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, LogicalPosition};

use crate::app::{AppRc, Options};
use crate::core::input::KeyPress;
use crate::skin::Display;
use crate::{Diagnostics, Tokens};

use super::manifest::Choices;

pub const SIZE: (u32, u32) = (1920, 1080);
const ARROWS: [Action; 4] = [Action::Up, Action::Down, Action::Left, Action::Right];
/// Share of the ring's outline that must show the focus colour.
const RING_SHOWN: f32 = 0.6;
/// The core's ring over a pack (ui/pack-host/on/pack-host.slint).
const CORE_RING: &str = "PackHost::core-ring";
const RING: &str = "FocusRing::ring";

/// How many times the built-in Dock's median focus-move frame a pack's
/// may take. From spike 0.14's numbers on the build laptop (release, software
/// renderer, full 1920x1080 frames): the test pack ran at 1.0-1.1x, Tall
/// List with screen-size PNG backdrops at 1.6-1.7x (fine on the laptop), and
/// Tall List's first version with full-screen SVG backdrops at 4.5-5x (a pack
/// that would crawl on the Wyse). 2x passes the first two and refuses the
/// third with room on both sides. A first guess: the real limit must be set on
/// the Dell Wyse 5020 (needs device test).
pub const SPEED_FACTOR: f64 = 2.0;
/// Measured moves (after one to warm up), and frames of 16 ms per move (the
/// 150 ms focus move takes about 9).
const SPEED_MOVES: usize = 6;
const SPEED_FRAMES: usize = 8;

/// The longest a `--check-pack` run may take, and the memory it may commit.
/// A check takes about 3 s and about 60-90 MB on the build laptop (release).
pub const CHECK_TIMEOUT: Duration = Duration::from_secs(120);
pub const CHECK_MEMORY: usize = 512 * 1024 * 1024;
/// The hard cap Windows enforces, a little above the watched one (a sudden
/// allocation the watch cannot see in time still ends the check).
const CHECK_MEMORY_HARD: usize = 640 * 1024 * 1024;

/// Median focus-move frames: the pack's and the built-in Dock's.
#[derive(Debug, Clone, Copy)]
pub struct Speed {
    pub pack: Duration,
    pub builtin: Duration,
}

impl Speed {
    pub fn factor(&self) -> f64 {
        self.pack.as_secs_f64() / self.builtin.as_secs_f64().max(f64::EPSILON)
    }
}

#[derive(Debug, Default)]
pub struct Report {
    pub failures: Vec<String>,
    pub warnings: Vec<String>,
    pub items: usize,
    pub compile: Duration,
    pub total: Duration,
    pub speed: Option<Speed>,
}

impl Report {
    pub fn passed(&self) -> bool {
        self.failures.is_empty()
    }
}

/// Lets every animation finish (the longest is a 200 ms screen move).
pub fn settle() {
    for _ in 0..4 {
        mock_elapsed_time(Duration::from_millis(150));
        slint::platform::update_timers_and_animations();
    }
}

/// Loads, activates and checks the pack in `folder`. The caller has set
/// Slint's testing backend (with a renderer) as the platform.
pub fn self_check(folder: &Path) -> Report {
    let started = Instant::now();
    let mut report = Report::default();
    let pack = match super::load(folder, &Choices::new()) {
        Ok(pack) => pack,
        Err(problems) => {
            report.failures = problems;
            return report;
        }
    };
    report.compile = pack.compile_time;
    report.warnings = pack.warnings.clone();
    super::activate(pack);
    let options = Options { shell: Some(super::SCREEN.into()), ..Options::default() };
    let app = match crate::offline_app(options, SIZE) {
        Ok(app) => app,
        Err(e) => {
            report.failures.push(format!("no window for the check ({e})"));
            return report;
        }
    };
    settle();
    if app.borrow().home_screen() != super::SCREEN {
        report.failures.push("the pack did not become the home screen".into());
        return report;
    }
    for (name, lite, scale) in [("full", false, 1.0), ("Lite", true, 1.0), ("1.5x text", false, 1.5)] {
        show(&app, Display { text_scale: scale, reduce_motion: false, lite });
        check_mode(&app, name, &mut report);
        if !report.failures.is_empty() {
            // One mode is enough to refuse the pack; the rest would repeat it.
            break;
        }
    }
    clipped_text(&app, &mut report.failures);
    if report.failures.is_empty() {
        speed(&app, &mut report);
    }
    report.total = started.elapsed();
    report
}

// ----- Speed -----

fn median(mut frames: Vec<Duration>) -> Duration {
    frames.sort();
    frames.get(frames.len() / 2).copied().unwrap_or_default()
}

/// The frames of focus moves back and forth (`arrows`), each drawn in full on
/// the software renderer: the median time a frame took.
pub fn move_frames(app: &AppRc, arrows: [Action; 2]) -> Duration {
    let ui = app.borrow().ui().clone_strong();
    let mut frames = Vec::new();
    // One move back and forth first: pictures and glyphs are prepared once.
    for i in 0..SPEED_MOVES + 2 {
        let started = Instant::now();
        app.borrow_mut().action(arrows[i % 2]);
        let input = started.elapsed();
        for f in 0..SPEED_FRAMES {
            let started = Instant::now();
            mock_elapsed_time(Duration::from_millis(16));
            slint::platform::update_timers_and_animations();
            let _ = ui.window().take_snapshot();
            let took = started.elapsed() + if f == 0 { input } else { Duration::ZERO };
            if i >= 2 {
                frames.push(took);
            }
        }
        settle();
    }
    median(frames)
}

thread_local! {
    /// The built-in Dock's median focus-move frame, measured once per process.
    static BUILTIN: OnceCell<Option<Duration>> = const { OnceCell::new() };
}

fn builtin_frame() -> Option<Duration> {
    BUILTIN.with(|b| {
        *b.get_or_init(|| {
            let app = crate::offline_app(
                Options { shell: Some(crate::screens::DEFAULT_HOME.into()), ..Options::default() },
                SIZE,
            )
            .ok()?;
            settle();
            app.borrow_mut().refresh_focus(false);
            Some(move_frames(&app, [Action::Right, Action::Left]))
        })
    })
}

/// The pack's focus moves against the built-in Dock's, in full mode.
fn speed(app: &AppRc, report: &mut Report) {
    let full = Display { text_scale: 1.0, reduce_motion: false, lite: false };
    // The first pair of arrows that moves the focus from the first item.
    let pair = [[Action::Right, Action::Left], [Action::Down, Action::Up]].into_iter().find(|pair| {
        show(app, full);
        let before = app.borrow().focused();
        app.borrow_mut().action(pair[0]);
        settle();
        app.borrow().focused() != before
    });
    let Some(pair) = pair else {
        report
            .warnings
            .push("speed: no arrow moves the focus from the first item, so focus moves were not timed".into());
        return;
    };
    show(app, full);
    let pack = move_frames(app, pair);
    let Some(builtin) = builtin_frame() else {
        report.warnings.push("speed: the built-in Dock could not be timed".into());
        return;
    };
    let speed = Speed { pack, builtin };
    report.speed = Some(speed);
    if speed.factor() > SPEED_FACTOR {
        report.failures.push(format!(
            "speed: a focus move takes {:.0} ms a frame, the built-in Dock {:.0} ms on this machine \
             ({:.1}x; at most {SPEED_FACTOR}x). Full-screen pictures as PNG or JPG at screen size, and \
             `visible: self.opacity > 0` on layers that fade out, help most.",
            ms(pack),
            ms(builtin),
            speed.factor()
        ));
    }
    show(app, full);
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

fn show(app: &AppRc, display: Display) {
    {
        let mut a = app.borrow_mut();
        a.set_display(display);
        a.show_view(super::SCREEN, "");
    }
    settle();
    app.borrow_mut().refresh_focus(false);
}

fn check_mode(app: &AppRc, name: &str, report: &mut Report) {
    let failures = &mut report.failures;
    let items = app.borrow().items();
    report.items = report.items.max(items.len());
    if items.is_empty() {
        failures.push(format!("{name}: no focusable items (is the pack transparent or hidden?)"));
        return;
    }
    if !items.iter().any(|i| i.id == crate::screens::pack::SETTINGS) {
        failures.push(format!("{name}: no \"open-settings\" item: nobody could reach Settings"));
    }
    let before = failures.len();
    one_focus(app, name, "on opening", failures);
    if failures.len() > before {
        return;
    }
    nothing_animates(app, name, failures);
    reachable(app, name, failures);
    home_works(app, name, failures);
    hover_focuses(app, name, failures);
}

/// Exactly one item focused, the core's ring around it, on screen and seen.
fn one_focus(app: &AppRc, name: &str, when: &str, failures: &mut Vec<String>) {
    app.borrow_mut().refresh_focus(false);
    let a = app.borrow();
    let Some(focused) = a.focused() else {
        failures.push(format!("{name}: nothing focused {when}"));
        return;
    };
    let Some(item) = a.items().into_iter().find(|i| i.id == focused) else {
        failures.push(format!("{name}: the focused item {focused} is not on screen {when}"));
        return;
    };
    let (cx, cy) = item.rect.center();
    if !(0.0..=SIZE.0 as f32).contains(&cx) || !(0.0..=SIZE.1 as f32).contains(&cy) {
        failures.push(format!("{name}: the focused item {focused} is off screen {when}"));
        return;
    }
    match core_ring_shows(a.ui()) {
        Err(problem) => failures.push(format!("{name}: {problem} {when}")),
        Ok((at, _)) if !near(at, item.rect) => failures.push(format!(
            "{name}: the core's ring is not around {focused} {when} (ring at {:?}, item at {:?})",
            at, item.rect
        )),
        Ok((_, shown)) if shown < RING_SHOWN => failures.push(format!(
            "{name}: the focus ring on {focused} is hidden or covered {when} ({:.0} % of it shows)",
            shown * 100.0
        )),
        Ok(_) => {}
    }
}

fn near(a: crate::core::navigation::Rect, b: crate::core::navigation::Rect) -> bool {
    [(a.x, b.x), (a.y, b.y), (a.width, b.width), (a.height, b.height)].iter().all(|(p, q)| (p - q).abs() <= 1.0)
}

/// The core's ring over a pack (exactly one): the rectangle it surrounds, and
/// the share of its outline that shows the focus colour in a rendered frame.
pub fn core_ring_shows(ui: &crate::AppWindow) -> Result<(crate::core::navigation::Rect, f32), String> {
    let cores: Vec<_> = ElementHandle::find_by_element_id(ui, CORE_RING).collect();
    if cores.len() != 1 {
        return Err(format!("{} core focus rings (one expected)", cores.len()));
    }
    let (pos, size) = (cores[0].absolute_position(), cores[0].size());
    let around = crate::core::navigation::Rect::new(pos.x, pos.y, size.width, size.height);
    let Some(ring) = cores[0].query_descendants().match_id(RING).find_first() else {
        return Err("the core's ring has no outline".into());
    };
    let Ok(frame) = ui.window().take_snapshot() else {
        return Err("no frame could be rendered".into());
    };
    let tokens = ui.global::<Tokens>();
    let (ring_size, ring_pos) = (ring.size(), ring.absolute_position());
    let ring = (ring_size.width - size.width) / 2.0 - tokens.get_focus_gap();
    let corner = ui.global::<crate::PackHostData>().get_ring_radius() + tokens.get_focus_gap() + ring;
    Ok((around, outline_shown(&frame, ring_pos, ring_size, (ring, corner), tokens.get_focus_color())))
}

/// The share of a ring's outline (sampled along its middle, the rounded
/// corners of outer radius `corner` left out) that has `colour` in `frame`.
fn outline_shown(
    frame: &slint::SharedPixelBuffer<slint::Rgba8Pixel>,
    ring_pos: LogicalPosition,
    ring_size: slint::LogicalSize,
    (ring, corner): (f32, f32),
    colour: slint::Color,
) -> f32 {
    let (x0, y0) = (ring_pos.x + ring / 2.0, ring_pos.y + ring / 2.0);
    let (x1, y1) = (ring_pos.x + ring_size.width - ring / 2.0, ring_pos.y + ring_size.height - ring / 2.0);
    let mut points = Vec::new();
    for i in 0..=40 {
        let t = i as f32 / 40.0;
        let x = x0 + (x1 - x0) * t;
        let y = y0 + (y1 - y0) * t;
        points.extend([(x, y0), (x, y1), (x0, y), (x1, y)]);
    }
    // Corners are rounded: leave out points near them.
    let radius = corner + 1.0;
    points.retain(|&(x, y)| {
        let near_x = (x - x0).abs() < radius || (x1 - x).abs() < radius;
        let near_y = (y - y0).abs() < radius || (y1 - y).abs() < radius;
        !(near_x && near_y)
    });
    let (w, h) = (frame.width() as f32, frame.height() as f32);
    let inside: Vec<_> = points.into_iter().filter(|&(x, y)| x >= 0.0 && y >= 0.0 && x < w && y < h).collect();
    let pixels = frame.as_slice();
    let seen = inside
        .iter()
        .filter(|&&(x, y)| {
            let p = pixels[y as usize * frame.width() as usize + x as usize];
            let d = |a: u8, b: u8| u32::from(a.abs_diff(b));
            d(p.r, colour.red()) + d(p.g, colour.green()) + d(p.b, colour.blue()) < 60
        })
        .count();
    if inside.is_empty() { 0.0 } else { seen as f32 / inside.len() as f32 }
}

/// Settled with nothing pressed: no animation is running.
fn nothing_animates(app: &AppRc, name: &str, failures: &mut Vec<String>) {
    settle();
    let ui = app.borrow().ui().clone_strong();
    let _ = ui.window().take_snapshot();
    mock_elapsed_time(Duration::from_millis(16));
    slint::platform::update_timers_and_animations();
    if ui.window().has_active_animations() {
        failures.push(format!("{name}: something keeps moving with nothing pressed (plan §6.4 rule 7)"));
    }
}

/// Every item that ever shows can be reached with the arrows. A pack may show
/// different items as the focus moves (a menu's sub-list), so each item is
/// reached again by replaying the arrows that first got there from Home.
fn reachable(app: &AppRc, name: &str, failures: &mut Vec<String>) {
    let display = current_display(app);
    let mut all: BTreeSet<String> = app.borrow().items().into_iter().map(|i| i.id).collect();
    let start = app.borrow().focused().unwrap_or_default();
    let mut seen = HashSet::from([start.clone()]);
    let mut queue = VecDeque::from([(start, Vec::<Action>::new())]);
    while let Some((from, path)) = queue.pop_front() {
        for arrow in ARROWS {
            show(app, display);
            for step in &path {
                app.borrow_mut().action(*step);
                settle();
            }
            if app.borrow().focused().as_deref() != Some(from.as_str()) {
                failures.push(format!("{name}: the same arrows did not lead to {from} again"));
                break;
            }
            app.borrow_mut().action(arrow);
            settle();
            one_focus(app, name, &format!("after {arrow:?} from {from}"), failures);
            let a = app.borrow();
            if a.current_screen() != super::SCREEN {
                failures.push(format!("{name}: {arrow:?} from {from} left the home screen"));
                continue;
            }
            all.extend(a.items().into_iter().map(|i| i.id));
            if let Some(to) = a.focused()
                && seen.insert(to.clone())
            {
                let mut next = path.clone();
                next.push(arrow);
                queue.push_back((to, next));
            }
        }
    }
    let missed: Vec<&String> = all.iter().filter(|id| !seen.contains(*id)).collect();
    if !missed.is_empty() {
        failures.push(format!("{name}: the arrows never reach {missed:?}"));
    }
}

fn current_display(app: &AppRc) -> Display {
    let ui = app.borrow().ui().clone_strong();
    let t = ui.global::<Tokens>();
    Display { text_scale: f64::from(t.get_user_text_scale()), reduce_motion: false, lite: t.get_lite() }
}

fn home_works(app: &AppRc, name: &str, failures: &mut Vec<String>) {
    show(app, current_display(app));
    let last = app.borrow().items().last().map(|i| i.id.clone());
    if let Some(last) = last {
        app.borrow_mut().focus(&last);
        settle();
    }
    let homes = |app: &AppRc| app.borrow().sent().iter().filter(|m| matches!(m, UiMessage::Home)).count();
    let before = homes(app);
    let used = app.borrow_mut().key(&KeyPress::key(Key::Home));
    settle();
    let a = app.borrow();
    if !used || a.current_screen() != super::SCREEN {
        failures.push(format!("{name}: Home did not come back to the pack"));
    }
    let first = a.items().first().map(|i| i.id.clone());
    if a.focused() != first {
        failures.push(format!("{name}: Home focused {:?}, not the first item {first:?}", a.focused()));
    }
    if homes(app) != before + 1 {
        failures.push(format!("{name}: Home did not tell the daemon"));
    }
}

fn hover_focuses(app: &AppRc, name: &str, failures: &mut Vec<String>) {
    show(app, current_display(app));
    let items = app.borrow().items();
    let Some(target) = items.iter().skip(1).find(|i| {
        let (x, y) = i.rect.center();
        x > 0.0 && y > 0.0 && x < SIZE.0 as f32 && y < SIZE.1 as f32
    }) else {
        return;
    };
    let (x, y) = target.rect.center();
    let ui = app.borrow().ui().clone_strong();
    ui.window().dispatch_event(WindowEvent::PointerMoved { position: LogicalPosition::new(x, y) });
    settle();
    if app.borrow().focused().as_deref() != Some(target.id.as_str()) {
        failures.push(format!("{name}: hovering {} did not focus it (something covers it)", target.id));
    }
    let _ = app.borrow_mut().key(&KeyPress::key(Key::Home));
    settle();
}

fn clipped_text(app: &AppRc, failures: &mut Vec<String>) {
    let clipped = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    let ui = app.borrow().ui().clone_strong();
    let diagnostics = ui.global::<Diagnostics>();
    diagnostics.set_check_text(false);
    let sink = clipped.clone();
    diagnostics.on_clipped(move |text| sink.borrow_mut().push(text.to_string()));
    for (mode, lite) in [("full", false), ("Lite", true)] {
        show(app, Display { text_scale: 1.5, reduce_motion: false, lite });
        diagnostics.set_check_text(true);
        settle();
        let _ = ui.window().take_snapshot();
        settle();
        let _ = ui.window().take_snapshot();
        diagnostics.set_check_text(false);
        settle();
        let mut texts = std::mem::take(&mut *clipped.borrow_mut());
        texts.dedup();
        if !texts.is_empty() {
            failures.push(format!("{mode}, 1.5x: clipped text {texts:?}"));
        }
    }
}

/// Ends this process with a plain message if the check runs longer than
/// `CHECK_TIMEOUT` or commits more than `CHECK_MEMORY` (a watch every 100 ms,
/// and a hard cap from Windows a little above it). Only for `run_headless`,
/// whose process does nothing but the check.
fn limit_the_check() -> std::sync::Arc<std::sync::atomic::AtomicUsize> {
    let peak = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    if !crate::platform::cap_memory(CHECK_MEMORY_HARD) {
        println!("  note: the hard memory cap could not be set; the check's memory is still watched");
    }
    let seen = peak.clone();
    let started = Instant::now();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_millis(100));
            if started.elapsed() > CHECK_TIMEOUT {
                println!(
                    "  FAILED: the check took longer than {} seconds, so it was stopped and the pack stays off.",
                    CHECK_TIMEOUT.as_secs()
                );
                std::process::exit(3);
            }
            let used = crate::platform::private_memory().unwrap_or(0);
            seen.fetch_max(used, std::sync::atomic::Ordering::Relaxed);
            if used > CHECK_MEMORY {
                println!(
                    "  FAILED: the check needed more than {} MB of memory, so it was stopped and the pack stays off.",
                    CHECK_MEMORY / (1024 * 1024)
                );
                std::process::exit(4);
            }
        }
    });
    peak
}

/// `tenfoot --check-pack <folder>`: the check in this process, headless.
/// Prints the report; returns whether the pack passed. Exit codes: 0 passed,
/// 1 failed, 3 too slow to check (`CHECK_TIMEOUT`), 4 too much memory.
pub fn run_headless(folder: &Path) -> bool {
    println!("Pack self-check: {}", folder.display());
    let peak = limit_the_check();
    let platform = i_slint_backend_testing::TestingBackend::new(i_slint_backend_testing::TestingBackendOptions {
        mock_time: true,
        threading: false,
        renderer_name: Some("software".into()),
    });
    if let Err(e) = slint::platform::set_platform(Box::new(platform)) {
        println!("MISSING: a headless window for the check ({e})  How to fix: run the check on its own");
        return false;
    }
    let report = self_check(folder);
    println!(
        "  compiled in {} ms, checked in {} ms, {} items, {} MB of memory at most",
        report.compile.as_millis(),
        report.total.as_millis(),
        report.items,
        peak.load(std::sync::atomic::Ordering::Relaxed).max(crate::platform::private_memory().unwrap_or(0))
            / (1024 * 1024)
    );
    if let Some(s) = report.speed {
        println!(
            "  speed: a focus move takes {:.1} ms a frame, the built-in Dock {:.1} ms here ({:.2}x; at most {SPEED_FACTOR}x)",
            ms(s.pack),
            ms(s.builtin),
            s.factor()
        );
    }
    for w in &report.warnings {
        println!("  warning: {w}");
    }
    if report.passed() {
        println!("  PASSED: the pack may be enabled.");
    } else {
        println!("  FAILED ({} problems): the pack stays off.", report.failures.len());
        for f in &report.failures {
            println!("  - {f}");
        }
    }
    report.passed()
}
