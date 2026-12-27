//! Canyon: a land of liquid metal that the music makes. What is heard rises
//! at the horizon as mountains, the same on both sides, and rolls towards the
//! viewer; the camera banks and rises over it. Pure math: the moment and the
//! levels in, pixels out, so the same music always gives the same film.
//!
//! - The ground is a grid of heights. Each row is the sound of one moment;
//!   rows are added far away and come nearer.
//! - Each column of the picture looks along the ground from near to far and
//!   paints what is not hidden (no triangles, no depth buffer).
//! - The ground mirrors a sky that has one narrow band of light: so edges
//!   glow, and slopes that face the viewer stay dark.
//! - It is painted small, made soft (out of focus near and far, light that
//!   spills over), then enlarged: cheap, and the look itself.

const BANDS: usize = 32;
/// The ground: rows from near to far, columns from left to right.
const ROWS: usize = 88;
const COLS: usize = 97;
/// How far apart they are, in lengths of the land.
const ROW_STEP: f32 = 0.17;
const HALF_WIDE: f32 = 7.5;
/// The nearest and the farthest the eye sees, and the looks between them.
const NEAR: f32 = 0.45;
const FAR: f32 = 13.6;
const LOOKS: usize = 320;
/// How fast the land comes nearer at speed 1, in lengths a second.
const TRAVEL: f32 = 2.5;
/// A mood stays this long, and takes this long to become the next.
const MOOD: f32 = 13.0;
const MOOD_TURN: f32 = 5.0;
/// A world picked by hand comes sooner, but never as a cut.
const PICK_TURN: f32 = 1.4;

type Rgb = [f32; 3];

/// The colors of a moment, as light (0 is none, 1 is full).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Mood {
    sky: Rgb,
    /// The mountains at the horizon.
    ridge: Rgb,
    /// The ground, where it mirrors the dim part of the sky.
    ground: Rgb,
    /// Where it catches the light.
    hot: Rgb,
    /// How bright the whole ground is: a misty mood, or a dark one.
    mist: f32,
    /// How high the walls at both sides stand: 0 is open land.
    walls: f32,
    /// Streaks along the way, as wind leaves in sand.
    streaks: f32,
}

impl Mood {
    /// On the way to another world.
    fn toward(&self, to: &Mood, t: f32) -> Mood {
        Mood {
            sky: mix3(self.sky, to.sky, t),
            ridge: mix3(self.ridge, to.ridge, t),
            ground: mix3(self.ground, to.ground, t),
            hot: mix3(self.hot, to.hot, t),
            mist: mix(self.mist, to.mist, t),
            walls: mix(self.walls, to.walls, t),
            streaks: mix(self.streaks, to.streaks, t),
        }
    }
}

pub const MOODS: usize = 8;
const COLORS: [Mood; MOODS] = [
    // Lava.
    Mood {
        sky: [0.050, 0.003, 0.002],
        ridge: [1.50, 0.24, 0.02],
        ground: [0.50, 0.085, 0.010],
        hot: [2.5, 1.05, 0.34],
        mist: 0.0,
        walls: 0.0,
        streaks: 0.0,
    },
    // Ice: a valley at night.
    Mood {
        sky: [0.002, 0.010, 0.050],
        ridge: [0.04, 0.55, 1.30],
        ground: [0.010, 0.17, 0.42],
        hot: [0.45, 1.75, 2.3],
        mist: 0.0,
        walls: 1.0,
        streaks: 0.25,
    },
    // Gold over red.
    Mood {
        sky: [0.13, 0.006, 0.003],
        ridge: [0.85, 0.06, 0.015],
        ground: [0.60, 0.29, 0.035],
        hot: [2.1, 1.30, 0.42],
        mist: 0.16,
        walls: 0.15,
        streaks: 0.3,
    },
    // Dunes by day.
    Mood {
        sky: [0.44, 0.60, 0.56],
        ridge: [0.16, 0.16, 0.12],
        ground: [0.33, 0.30, 0.13],
        hot: [1.25, 1.15, 0.72],
        mist: 0.30,
        walls: 0.0,
        streaks: 1.0,
    },
    // Violet haze.
    Mood {
        sky: [0.06, 0.012, 0.12],
        ridge: [0.95, 0.10, 1.15],
        ground: [0.30, 0.12, 0.62],
        hot: [1.9, 0.85, 2.3],
        mist: 0.12,
        walls: 0.35,
        streaks: 0.0,
    },
    // Jade: a deep valley of fine lines.
    Mood {
        sky: [0.001, 0.004, 0.008],
        ridge: [0.02, 0.50, 0.40],
        ground: [0.006, 0.12, 0.10],
        hot: [0.70, 2.2, 1.45],
        mist: 0.0,
        walls: 1.35,
        streaks: 0.15,
    },
    // Meadow.
    Mood {
        sky: [0.06, 0.34, 0.29],
        ridge: [0.10, 0.24, 0.08],
        ground: [0.18, 0.31, 0.030],
        hot: [0.95, 1.20, 0.34],
        mist: 0.22,
        walls: 0.3,
        streaks: 0.7,
    },
    // Ocean.
    Mood {
        sky: [0.004, 0.006, 0.05],
        ridge: [0.03, 0.22, 1.50],
        ground: [0.015, 0.11, 0.46],
        hot: [0.50, 1.45, 2.5],
        mist: 0.0,
        walls: 0.0,
        streaks: 0.0,
    },
];

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn mix3(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [mix(a[0], b[0], t), mix(a[1], b[1], t), mix(a[2], b[2], t)]
}

/// A time or a way that only goes into waves, kept small: after hours a large
/// number would move in jerks. Every wave here turns a whole number of times in
/// this length (their speeds have two decimals), so the start over is unseen.
fn wave_place(v: f64) -> f32 {
    v.rem_euclid(200.0 * std::f64::consts::PI) as f32
}

pub(super) fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A hill of 1 at 0 that is gone about two `x` away: cheap, no `exp`.
fn hill(x: f32) -> f32 {
    let q = 1.0 / (1.0 + x * x);
    q * q
}

/// What it hears: 0 to 1 each.
#[derive(Clone, Copy, Debug)]
pub struct Sound {
    pub bands: [f32; BANDS],
    pub bass: f32,
    pub beat: f32,
}

pub struct Canyon {
    clock: f64,
    /// How far the land has come, in rows.
    travelled: f64,
    born: usize,
    /// The heights of each row from the middle outwards, newest last, a ring.
    rows: Vec<[f32; BANDS]>,
    /// The shape now: the levels, a little slower.
    shape: [f32; BANDS],
    bass: f32,
    beat: f32,
    /// How loud the last seconds were: the camera rises when it is quiet.
    loud: f32,
    /// The land under the camera, followed slowly: it never flies into a hill.
    under: f32,
    /// The colors: which, or all in turn, and where in the turn.
    pub fixed: Option<usize>,
    /// The pick that is shown, what was there before it, and for how long.
    shown: Option<usize>,
    leaving: Option<(Mood, f32)>,
    mood_at: f64,
    // Painted into again each time.
    height: Vec<[f32; 3]>,
    light: Vec<Rgb>,
    soft: Vec<Rgb>,
    spill: Vec<Rgb>,
    pass: Vec<Rgb>,
    small: Vec<[i32; 3]>,
}

impl Default for Canyon {
    fn default() -> Canyon {
        Canyon {
            clock: 0.0,
            travelled: 0.0,
            born: 0,
            rows: vec![[0.0; BANDS]; ROWS],
            shape: [0.0; BANDS],
            bass: 0.0,
            beat: 0.0,
            loud: 0.4,
            under: 0.0,
            fixed: None,
            shown: None,
            leaving: None,
            mood_at: 0.0,
            height: vec![[0.0; 3]; ROWS * COLS],
            light: Vec::new(),
            soft: Vec::new(),
            spill: Vec::new(),
            pass: Vec::new(),
            small: Vec::new(),
        }
    }
}

impl Canyon {
    /// The next moment. `speed`: 1 is the usual, 0 stands still.
    pub fn advance(&mut self, dt: f32, speed: f32, sound: &Sound) {
        self.clock += f64::from(dt * speed.clamp(0.0, 2.0));
        if self.fixed != self.shown {
            // Before the first step there is nothing to leave.
            self.leaving = (self.travelled > 0.0).then(|| (self.mood(), 0.0));
            self.shown = self.fixed;
        }
        if let Some((_, gone)) = &mut self.leaving {
            *gone += dt;
            if *gone >= PICK_TURN {
                self.leaving = None;
            }
        }
        self.mood_at = (self.mood_at + f64::from(dt)) % f64::from(MOOD * MOODS as f32);
        let toward = |now: &mut f32, to: f32, rise: f32, sink: f32| {
            let time = if to > *now { rise } else { sink };
            *now += (to - *now) * (1.0 - (-dt / time).exp());
        };
        // What stands out over its neighbors makes a peak: loud music with
        // every band full is still a land, not a wall.
        let mean = sound.bands.iter().sum::<f32>() / BANDS as f32;
        for (i, shape) in self.shape.iter_mut().enumerate() {
            let near = |j: usize| sound.bands[j.min(BANDS - 1)];
            let b = 0.5 * near(i) + 0.25 * (near(i.saturating_sub(1)) + near(i + 1));
            let peak = (b - 0.55 * mean).max(0.0) * 1.35;
            toward(shape, peak * (0.35 + 0.65 * b), 0.030, 0.17);
        }
        // Over a few pictures: in one step the whole land would flash.
        toward(&mut self.bass, sound.bass, 0.07, 0.26);
        toward(&mut self.beat, sound.beat, 0.06, 0.24);
        toward(&mut self.loud, mean, 1.6, 2.4);
        let ahead = (6..22).map(|r| self.rows[(self.born + 1 + r) % ROWS][0]).fold(0.0, f32::max);
        toward(&mut self.under, ahead, 0.9, 1.8);
        self.travelled += f64::from(dt * speed * TRAVEL / ROW_STEP);
        while self.born < self.travelled as usize {
            self.born += 1;
            let at = self.born % ROWS;
            self.rows[at] = self.shape;
        }
    }

    fn mood(&self) -> Mood {
        let now = self.picked(self.shown);
        match self.leaving {
            Some((before, gone)) => before.toward(&now, smooth(gone / PICK_TURN)),
            None => now,
        }
    }

    /// The world of this pick, or the one whose turn it is.
    fn picked(&self, pick: Option<usize>) -> Mood {
        let (from, to, t) = match pick {
            Some(i) => (i % MOODS, i % MOODS, 0.0),
            None => {
                let at = self.mood_at as f32 / MOOD;
                let t = smooth((at.fract() * MOOD - (MOOD - MOOD_TURN)) / MOOD_TURN);
                (at as usize % MOODS, (at as usize + 1) % MOODS, t)
            }
        };
        COLORS[from].toward(&COLORS[to], t)
    }

    /// `row` seen at `side` lengths from the middle: bass there, the highs
    /// far out.
    fn across(row: &[f32; BANDS], side: f32) -> f32 {
        let at = (side.abs() * 3.9 + 0.2).min(BANDS as f32 - 1.001);
        let (i, t) = (at as usize, at.fract());
        let get = |i: usize| row[i.min(BANDS - 1)];
        // A smooth curve through the bands.
        let (p0, p1, p2, p3) = (get(i.saturating_sub(1)), get(i), get(i + 1), get(i + 2));
        let v = p1 + 0.5 * t * (p2 - p0 + t * (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3 + t * (3.0 * (p1 - p2) + p3 - p0)));
        v.max(0.0)
    }

    /// How high a wall of the valley is, `side` lengths from the middle.
    fn wall(side: f32) -> f32 {
        let out = (side.abs() - 0.9).max(0.0);
        1.9 * out * out / (1.6 + out)
    }

    /// The land now: heights, and how steep it is to the side and ahead.
    fn raise(&mut self) {
        let t = wave_place(self.clock);
        let walls = self.mood().walls;
        for r in 0..ROWS {
            // Row 0 is the oldest, nearest to the eye.
            let age = ROWS - 1 - r;
            let row = if age <= self.born { self.rows[(self.born - age) % ROWS] } else { [0.0; BANDS] };
            // Its own place in the land, so ripples travel with it.
            let z = wave_place((self.born as f64 - age as f64) * f64::from(ROW_STEP));
            for c in 0..COLS {
                let x = (c as f32 / (COLS - 1) as f32 * 2.0 - 1.0) * HALF_WIDE;
                let ripple = 0.050 * (x * 1.9 + 0.8 * (z * 0.9).sin() + t * 0.5).sin() * (z * 2.3 - t * 0.35).sin()
                    + 0.034 * (z * 4.1 + 1.6 * (x * 0.8 - t * 0.3).sin()).sin()
                    + 0.10 * (x * 0.55 - z * 0.31).sin() * (z * 0.47 + 1.3).sin();
                let side = x + 0.22 * (z * 0.6).sin();
                self.height[r * COLS + c][0] =
                    1.02 * Self::across(&row, side) + ripple + walls * Self::wall(side) * (1.0 + 2.0 * ripple);
            }
        }
        let dx = 2.0 * HALF_WIDE / (COLS - 1) as f32;
        for r in 0..ROWS {
            for c in 0..COLS {
                let at = |r: usize, c: usize| self.height[r * COLS + c][0];
                let (c0, c1) = (c.saturating_sub(1), (c + 1).min(COLS - 1));
                let (r0, r1) = (r.saturating_sub(1), (r + 1).min(ROWS - 1));
                let steep_x = (at(r, c1) - at(r, c0)) / ((c1 - c0) as f32 * dx);
                let steep_z = (at(r1, c) - at(r0, c)) / ((r1 - r0) as f32 * ROW_STEP);
                self.height[r * COLS + c][1] = steep_x;
                self.height[r * COLS + c][2] = steep_z;
            }
        }
    }

    /// The land at `x` to the side and `z` ahead of the nearest row.
    fn land(&self, x: f32, z: f32) -> [f32; 3] {
        let c = ((x / HALF_WIDE + 1.0) * 0.5 * (COLS - 1) as f32).clamp(0.0, COLS as f32 - 1.001);
        let r = (z / ROW_STEP).clamp(0.0, ROWS as f32 - 1.001);
        let (ci, ri, ct, rt) = (c as usize, r as usize, c.fract(), r.fract());
        let at = ri * COLS + ci;
        let (a, b) = (self.height[at], self.height[at + 1]);
        let (p, q) = (self.height[at + COLS], self.height[at + COLS + 1]);
        mix3(mix3(a, b, ct), mix3(p, q, ct), rt)
    }

    /// Paints the moment as `w` by `h` light into `self.light`, column after
    /// column.
    fn paint(&mut self, w: usize, h: usize) {
        self.raise();
        let mut light = std::mem::take(&mut self.light);
        light.resize(w * h, [0.0; 3]);
        let part = w.div_ceil(helpers());
        std::thread::scope(|s| {
            let this = &*self;
            for (i, columns) in light.chunks_mut(part * h).enumerate() {
                on_a_thread(s, move || this.columns(columns, i * part, w, h));
            }
        });
        self.light = light;
    }

    /// Paints some columns of the picture, from `first` on.
    fn columns(&self, light: &mut [Rgb], first: usize, w: usize, h: usize) {
        let mood = self.mood();
        let t = wave_place(self.clock);
        let (fw, fh) = (w as f32, h as f32);
        // The camera: it banks from side to side, and rises when it is quiet.
        let bank = 0.105 * (t * 0.23).sin() + 0.05 * (t * 0.61 + 1.0).sin();
        let eye = 1.12
            + 0.10 * mood.walls
            + 0.62 * self.under
            + 0.20 * (t * 0.17).sin()
            + 0.30 * (0.5 - self.loud).clamp(-0.4, 0.5);
        let aside = 0.75 * (t * 0.13 + 0.6).sin();
        let turn = 0.13 * (t * 0.19).sin();
        let horizon = fh * (0.385 + 0.045 * (t * 0.21 + 2.0).sin()) + fh * 0.012 * self.beat;
        let focal = fh * 0.86;
        // The land moves between two rows as well.
        let way = wave_place(self.travelled * f64::from(ROW_STEP));
        let part = self.travelled.fract() as f32 * ROW_STEP;
        let power = 0.62 + 0.55 * self.bass + 0.45 * self.beat;
        let grow = (FAR / NEAR).powf(1.0 / (LOOKS - 1) as f32);
        for (i, column) in light.chunks_exact_mut(h).enumerate() {
            let px = first + i;
            let sx = (px as f32 + 0.5 - fw / 2.0) / focal;
            let tilt = bank * (px as f32 - fw / 2.0);
            let far_y = horizon + tilt;
            // The sky, and the mountains that are the music right now.
            let side = (sx * 4.6 + aside * 0.5 + turn * 4.0).clamp(-7.4, 7.4);
            let top = Self::across(&self.shape, side) * (1.0 - 0.045 * side.abs());
            let top_y = far_y - fh * (0.03 + 0.33 * top + 0.12 * mood.walls * Self::wall(side * 0.8).min(2.2));
            for (py, p) in column.iter_mut().enumerate() {
                let y = py as f32;
                let up = ((far_y - y) / (fh * 0.5)).clamp(0.0, 1.0);
                let sky = 1.0 - 0.75 * up;
                let inside = smooth((y - top_y) / (fh * 0.085) + 0.5);
                let down = ((y - top_y) / (fh * 0.24)).clamp(0.0, 1.0);
                let glow = inside
                    * (1.0 - 0.93 * smooth(down))
                    * (0.45 + 0.6 * power)
                    * (0.10 + 1.35 * top.min(0.8) + 0.22 * mood.walls);
                for k in 0..3 {
                    p[k] = mood.sky[k] * sky + mood.ridge[k] * glow;
                }
            }
            // The ground, from the feet to the horizon.
            let mut lowest = fh;
            let mut last = (fh + 1.0, [0.0; 3]);
            let mut d = NEAR;
            for look in 0..LOOKS {
                let x = aside + (sx + turn) * d;
                let [height, steep_x, steep_z] = self.land(x, d - NEAR + part);
                let fine = 1.0 / (1.0 + (d / 7.0).powi(2));
                let (mut steep_x, steep_z) = (steep_x * fine, steep_z * fine);
                if mood.streaks > 0.01 {
                    let z = d + way;
                    let wind = (x * 31.0 + 2.0 * (z * 0.9).sin()).sin() * (x * 17.3 - z * 0.7).sin()
                        + 0.6 * (x * 53.0 + z * 0.4).sin();
                    steep_x += 0.17 * mood.streaks * wind * fine * fine;
                }
                // Flat towards the horizon, where the live mountains stand.
                let calm = 1.0 - 0.75 * smooth((d - 8.5) / 5.0);
                let y = far_y + focal * (eye - height * calm) / d;
                let color = {
                    let (vx, vy) = (sx, (height * calm - eye) / d);
                    let v = 1.0 / (1.0 + vx * vx + vy * vy).sqrt();
                    let n = 1.0 / (1.0 + steep_x * steep_x + steep_z * steep_z).sqrt();
                    // The way up of what the ground mirrors.
                    let facing = v * n * (vy - vx * steep_x - steep_z);
                    let up = vy * v - 2.0 * facing * n;
                    let aslant = (1.0 + facing.min(0.0)).powi(2);
                    // Far off the band is wider: no single bright dots.
                    let broad = 0.13 + 0.016 * d;
                    let band = hill((up - 0.17) / broad);
                    let wide = hill((up - 0.30) / 0.27);
                    let hot = band * band * (0.10 + 1.05 * aslant) * power * 2.1 * (0.105 / broad).sqrt();
                    let dim =
                        wide * wide * (0.25 + 0.95 * power) * (0.45 + 0.55 * aslant) + mood.mist * (0.4 + 0.6 * power);
                    let air = 1.0 - 1.0 / (1.0 + (d / 8.0).powi(3));
                    let mut c = [0.0; 3];
                    for k in 0..3 {
                        let lit = mood.ground[k] * dim + mood.hot[k] * hot + mood.ridge[k] * 0.06 * height.max(0.0);
                        c[k] = mix(lit, mood.sky[k] * 1.5 + mood.ridge[k] * 0.07, 0.8 * air);
                    }
                    c
                };
                if y < lowest {
                    let (from, span) = (y.max(0.0).ceil() as usize, (last.0 - y).max(1e-3));
                    for (py, p) in column.iter_mut().enumerate().take(lowest.ceil().max(0.0) as usize).skip(from) {
                        let s = ((last.0 - py as f32) / span).clamp(0.0, 1.0);
                        *p = if look == 0 { color } else { mix3(last.1, color, s) };
                    }
                    // The edge covers a part of the pixel over it.
                    if y > 0.0 && from > 0 && from <= h {
                        let p = &mut column[from - 1];
                        *p = mix3(*p, color, from as f32 - y);
                    }
                    lowest = y;
                }
                last = (y, color);
                d *= grow;
            }
        }
    }

    /// `from` made soft into `to`: a running mean, across and down, twice.
    pub(super) fn blur(from: &[Rgb], to: &mut Vec<Rgb>, pass: &mut Vec<Rgb>, w: usize, h: usize, reach: usize) {
        to.clear();
        to.extend_from_slice(from);
        pass.resize(w * h, [0.0; 3]);
        for _ in 0..2 {
            Self::means(to, pass, w, h, reach);
            Self::means(pass, to, h, w, reach);
        }
    }

    /// The mean of `reach` neighbors along each line, turned on its side.
    fn means(from: &[Rgb], to: &mut [Rgb], w: usize, h: usize, reach: usize) {
        let share = 1.0 / (2 * reach + 1) as f32;
        for y in 0..h {
            let line = &from[y * w..(y + 1) * w];
            let mut sum = [0.0_f32; 3];
            for i in 0..=2 * reach {
                let p = line[i.saturating_sub(reach).min(w - 1)];
                (0..3).for_each(|k| sum[k] += p[k]);
            }
            for x in 0..w {
                to[x * h + y] = sum.map(|v| v * share);
                let (new, old) = (line[(x + reach + 1).min(w - 1)], line[x.saturating_sub(reach)]);
                (0..3).for_each(|k| sum[k] += new[k] - old[k]);
            }
        }
    }

    /// The moment as a picture of `w` by `h`, red, green and blue in turn.
    /// `lite` looks less closely.
    pub fn picture(&mut self, w: usize, h: usize, lite: bool, out: &mut [u8]) {
        let sh = if lite { 120 } else { 240 }.min(h.max(16));
        let sw = (sh * w / h.max(1)).clamp(16, 640);
        self.paint(sw, sh);
        let (light, soft, spill, pass) = (&self.light, &mut self.soft, &mut self.spill, &mut self.pass);
        // Column after column, so width and height change places.
        Self::blur(light, soft, pass, sh, sw, (sh / 110).max(1));
        Self::blur(soft, spill, pass, sh, sw, sh / 11);
        self.small.resize(sw * sh, [0; 3]);
        for y in 0..sh {
            let at = y as f32 / sh as f32;
            // Softer at the feet.
            let near = 0.12 + 0.5 * smooth((at - 0.72) / 0.3);
            for x in 0..sw {
                let i = x * sh + y;
                let aside = (x as f32 / sw as f32 - 0.5) * 2.0;
                let edge = 1.0 - 0.28 * aside * aside * aside * aside;
                self.small[y * sw + x] = std::array::from_fn(|k| {
                    let v = mix(soft[i][k], spill[i][k], near) + 0.30 * spill[i][k];
                    // Light to screen: bright parts bend towards white.
                    let v = 1.0 - (-1.4 * v * edge).exp();
                    (v.max(0.0).powf(1.0 / 1.55) * 255.0 * 256.0) as i32
                });
            }
        }
        enlarge(&self.small, sw, sh, out, w, h);
    }
}

/// Enlarges smoothly, with a grain under one step so nothing shows bands.
fn enlarge(small: &[[i32; 3]], sw: usize, sh: usize, out: &mut [u8], w: usize, h: usize) {
    let place = |i: usize, n: usize, of: usize| {
        let at = ((i as f32 + 0.5) * of as f32 / n as f32 - 0.5).clamp(0.0, of as f32 - 1.0);
        let whole = (at as usize).min(of.saturating_sub(2));
        (whole, ((at - whole as f32) * 256.0) as i32)
    };
    let across: Vec<(usize, i32)> = (0..w).map(|x| place(x, w, sw)).collect();
    let part = h.div_ceil(helpers());
    std::thread::scope(|s| {
        for (i, rows) in out[..w * h * 3].chunks_mut(part * w * 3).enumerate() {
            let across = &across;
            on_a_thread(s, move || {
                let mut line = vec![[0_i32; 3]; sw];
                let mut grain = 0x2545_F491_u32.wrapping_add((i as u32).wrapping_mul(0x9E37_79B9));
                for (y, row) in rows.chunks_exact_mut(w * 3).enumerate() {
                    let (r, t) = place(i * part + y, h, sh);
                    for (x, p) in line.iter_mut().enumerate() {
                        let (a, b) = (small[r * sw + x], small[(r + 1) * sw + x]);
                        *p = [0, 1, 2].map(|k| a[k] + (((b[k] - a[k]) * t) >> 8));
                    }
                    for (p, &(c, t)) in row.as_chunks_mut::<3>().0.iter_mut().zip(across) {
                        grain ^= grain << 13;
                        grain ^= grain >> 17;
                        grain ^= grain << 5;
                        let g = (grain & 0xFF) as i32;
                        let (a, b) = (line[c], line[c + 1]);
                        for k in 0..3 {
                            p[k] = ((a[k] + (((b[k] - a[k]) * t) >> 8) + g) >> 8).clamp(0, 255) as u8;
                        }
                    }
                }
            });
        }
    });
}

/// Runs a piece of the work on a thread of its own; a browser has one thread,
/// so there it runs here, before the next piece.
pub(super) fn on_a_thread<'scope>(scope: &'scope std::thread::Scope<'scope, '_>, work: impl FnOnce() + Send + 'scope) {
    #[cfg(not(target_arch = "wasm32"))]
    scope.spawn(work);
    #[cfg(target_arch = "wasm32")]
    {
        let _ = scope;
        work();
    }
}

/// How many threads paint: never all of a PC's, at most four.
pub(super) fn helpers() -> usize {
    static COUNT: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *COUNT.get_or_init(|| std::thread::available_parallelism().map_or(1, |n| n.get().saturating_sub(1)).clamp(1, 4))
}
