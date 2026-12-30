//! Timings for spike 0.14 on Slint's testing backend with the software
//! renderer, 1920x1080: compiling a pack (first and repeated), building and
//! drawing the first frame (pack and built-in), and drawing the frames of a
//! focus move (pack and built-in). Each result is appended to
//! spikes/0.14-shell-packs/results/bench.txt as soon as it is measured.
//!
//!   cargo test --release -p tenfoot-ui --features shell-packs --test pack_bench -- --ignored --nocapture
//!   TENFOOT_BENCH_LABEL="2 cores, below normal" ...   (a label for the run)
//!
//! Frames are full redraws (`take_snapshot`), so they cost more than the
//! window's partial redraws on a real screen: compare pack and built-in, not
//! the numbers with a frame budget. Not the Wyse.

#![cfg(feature = "shell-packs")]

mod common;

use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use i_slint_backend_testing::mock_elapsed_time;
use launcher_core::protocol::Action;
use slint::ComponentHandle;
use tenfoot_ui::app::{AppRc, Options};
use tenfoot_ui::packs;

const MOVES: usize = 20;
const FRAMES_PER_MOVE: usize = 12;

fn spike() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../spikes/0.14-shell-packs")
}

fn record(line: &str) {
    println!("{line}");
    let dir = spike().join("results");
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("bench.txt")) {
        let _ = writeln!(f, "{line}");
    }
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

fn stats(mut v: Vec<f64>) -> String {
    v.sort_by(f64::total_cmp);
    let at = |q: f64| v[((v.len() - 1) as f64 * q).round() as usize];
    format!("median {:.2} ms, p95 {:.2} ms, max {:.2} ms (n={})", at(0.5), at(0.95), at(1.0), v.len())
}

fn first_frame(options: Options) -> (AppRc, Duration) {
    let started = Instant::now();
    let app = tenfoot_ui::offline_app(options, common::SIZE).expect("the window");
    let _ = app.borrow().ui().window().take_snapshot().expect("a frame");
    (app, started.elapsed())
}

/// Every frame of `MOVES` focus moves (Right, Left, ...), 16 ms apart.
fn move_frames(app: &AppRc, arrows: [Action; 2]) -> Vec<f64> {
    common::settle();
    app.borrow_mut().refresh_focus(false);
    let ui = app.borrow().ui().clone_strong();
    let _ = ui.window().take_snapshot();
    let mut frames = Vec::new();
    for i in 0..MOVES {
        let started = Instant::now();
        app.borrow_mut().action(arrows[i % 2]);
        let input = started.elapsed();
        for f in 0..FRAMES_PER_MOVE {
            let started = Instant::now();
            mock_elapsed_time(Duration::from_millis(16));
            slint::platform::update_timers_and_animations();
            let _ = ui.window().take_snapshot();
            let mut t = started.elapsed();
            if f == 0 {
                t += input;
            }
            frames.push(ms(t));
        }
    }
    frames
}

#[test]
#[ignore = "timings; run with --release --ignored"]
fn pack_timings() {
    common::init();
    let label = std::env::var("TENFOOT_BENCH_LABEL").unwrap_or_else(|_| "this laptop, all cores".into());
    let profile = if cfg!(debug_assertions) { "debug" } else { "release" };
    record(&format!("\n## {label} ({profile}, testing backend, software renderer, 1920x1080, not the Wyse)"));

    // Compiling.
    for name in ["living-room", "tall-list"] {
        let folder = spike().join("packs").join(name);
        let first = packs::load(&folder, &Default::default()).expect("the pack loads");
        record(&format!(
            "compile {name}: first in this process {:.1} ms (+ checks {:.1} ms)",
            ms(first.compile_time),
            ms(first.check_time)
        ));
        let again: Vec<f64> =
            (0..5).map(|_| ms(packs::load(&folder, &Default::default()).expect("loads").compile_time)).collect();
        record(&format!("compile {name}: again x5 {}", stats(again)));
    }

    // The built-in default home screen: first frame and focus moves.
    let (builtin, took) = first_frame(Options::default());
    record(&format!("first frame built-in home screen: {:.1} ms (window, layout, first full draw)", ms(took)));
    let frames = move_frames(&builtin, [Action::Right, Action::Left]);
    record(&format!("focus-move frames built-in home screen: {}", stats(frames)));
    drop(builtin);

    for (name, arrows) in [("living-room", [Action::Right, Action::Left]), ("tall-list", [Action::Down, Action::Up])] {
        let folder = spike().join("packs").join(name);
        let started = Instant::now();
        let pack = packs::load(&folder, &Default::default()).expect("the pack loads");
        let compile = started.elapsed();
        packs::activate(pack);
        let (app, took) = first_frame(Options { shell: Some(packs::SCREEN.into()), ..Options::default() });
        record(&format!(
            "first frame pack {name}: {:.1} ms after a {:.1} ms load (compile to first frame {:.1} ms)",
            ms(took),
            ms(compile),
            ms(took + compile)
        ));
        let frames = move_frames(&app, arrows);
        record(&format!("focus-move frames pack {name}: {}", stats(frames)));
        drop(app);
        packs::deactivate();
    }
}
