//! Dream: one shape of light that folds into itself and slowly becomes
//! another. The published method of fractal flames, drawn by our own code: a
//! point jumps about by a few simple rules, millions of times, and where it
//! lands often it is bright. The rules turn all the time; the bass makes
//! them swell, a beat twists them.
//!
//! - A dream is three rules; the next dream is reached by mixing what the
//!   rules are made of (turn, size, lean), so no rule shrinks to nothing on
//!   the way.
//! - The camera keeps the shape in the middle and at the same size.
//! - The light of the last moments stays a little, and thin light is spread
//!   over its neighbors: few points give a soft picture, not a grainy one.

use std::f32::consts::{PI, TAU};

use super::canyon::{Sound, helpers, on_a_thread, smooth};

type Rgb = [f32; 3];
/// Red, green, blue and how many points.
type Light = [f32; 4];

const RULES: usize = 3;
/// Ways to bend the plane (see `bend`); a rule mixes them.
const BENDS: usize = 8;
/// The points of one picture, and of one in Lite mode.
const POINTS: usize = 1_500_000;
const POINTS_LITE: usize = 300_000;
/// The work is cut in this many walks, whatever the PC: the same music gives
/// the same film. Twelve can be shared evenly by one to four threads.
const WALKS: usize = 12;
/// The way from the last picture to this one is drawn in this many steps for
/// each walk: what moves fast is soft, not a row of copies.
const STEPS: usize = 2;
/// A dream stays this long, and takes this long to become the next.
const STAY: f32 = 11.0;
const TURN: f32 = 5.5;
/// How much of the light stays for the next picture, 30 times a second; and
/// while it plays live with the fewest points, when soft is better than grainy.
const STAYS: f32 = 0.40;
const STAYS_MOST: f32 = 0.70;
/// While it plays live, a picture may take this long (ms); a slower PC draws
/// fewer points.
const ROOM_MS: f32 = 15.0;
const FEWEST: f32 = 0.06;
/// The light is also kept 2, 4 and 8 times smaller. A place is shown from
/// the finest of these in which about `ENOUGH` points speak for it; `REACH`
/// is how many places one of the finer ones gathers.
const SMALLER: usize = 3;
const ENOUGH: f32 = 24.0;
const REACH: [f32; SMALLER] = [1.5, 13.0, 52.0];
/// A shape whose light reaches less of the picture than this is thin: loose
/// sparks, not a dream (see `Seen::spread`).
const THIN: f32 = 0.19;
/// How evenly the light of a usual dream fills the picture (see `Seen::fill`).
const FILLS: f32 = 0.25;
/// The points that are asked where the shape is.
const LOOKS: usize = 4096;

#[derive(Clone, Copy, Debug)]
struct Rule {
    /// The plane is turned, sized and leaned, moved by `to`, then bent.
    angle: f32,
    size: f32,
    lean: f32,
    to: [f32; 2],
    bends: [f32; BENDS],
    /// How often it is used, and the color it pulls to.
    weight: f32,
    tone: f32,
    /// Turns a minute, about.
    spin: f32,
}

type Rules = [Rule; RULES];

/// A rule as the walk uses it: x' = a x + b y + c; y' = d x + e y + f, bent.
struct Jump {
    place: [f32; 6],
    bends: [f32; BENDS],
    tone: f32,
}

/// The rules of one moment, and up to where on the dice each is taken.
struct Jumps {
    jump: [Jump; RULES],
    until: [f32; RULES],
}

/// A moment: the clock, the place among the dreams, the turn of each rule.
type Moment = [f32; 2 + RULES];

/// A small random source (xorshift), the same on every PC.
struct Dice(u32);

impl Dice {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }
    fn part(&mut self) -> f32 {
        (self.next() >> 8) as f32 / 16_777_216.0
    }
    fn between(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.part()
    }
}

/// The dream of this number.
fn rules(seed: u32) -> Rules {
    let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9) ^ 0x5bd1_e995 | 1);
    for _ in 0..8 {
        dice.next();
    }
    std::array::from_fn(|i| {
        let angle = dice.between(0.0, TAU);
        let size = dice.between(0.45, 1.0);
        let lean = dice.between(-0.45, 0.45);
        let mut bends = [0.0; BENDS];
        bends[0] = dice.between(0.0, 0.35);
        bends[1 + (dice.next() % (BENDS as u32 - 1)) as usize] += dice.between(0.6, 1.0);
        if dice.part() < 0.45 {
            bends[1 + (dice.next() % (BENDS as u32 - 1)) as usize] += dice.between(0.1, 0.5);
        }
        Rule {
            angle,
            size,
            lean,
            to: [dice.between(-1.0, 1.0), dice.between(-1.0, 1.0)],
            bends,
            weight: dice.between(0.6, 1.2),
            tone: i as f32 / (RULES - 1) as f32,
            spin: dice.between(0.5, 1.3) * if dice.part() < 0.5 { -1.0 } else { 1.0 },
        }
    })
}

/// A dream on its way to the next. The angle goes the short way round and
/// the size stays a size: mixing the numbers of the two planes instead would
/// shrink a rule to a point halfway between opposite turns.
fn mixed(a: &Rules, b: &Rules, t: f32) -> Rules {
    let mix = |a: f32, b: f32| a + (b - a) * t;
    std::array::from_fn(|i| {
        let (a, b) = (&a[i], &b[i]);
        let short = (b.angle - a.angle + PI).rem_euclid(TAU) - PI;
        Rule {
            angle: a.angle + short * t,
            size: mix(a.size, b.size),
            lean: mix(a.lean, b.lean),
            to: [mix(a.to[0], b.to[0]), mix(a.to[1], b.to[1])],
            bends: std::array::from_fn(|k| mix(a.bends[k], b.bends[k])),
            weight: mix(a.weight, b.weight),
            tone: mix(a.tone, b.tone),
            spin: mix(a.spin, b.spin),
        }
    })
}

/// Sine and cosine by short sums, good to a few millionths: quicker than the
/// library's, and the same on every PC.
#[inline]
fn sin_cos(angle: f32) -> (f32, f32) {
    // In turns, from -0.5 to 0.5.
    let turns = angle * (1.0 / TAU);
    let turns = turns - (turns + 0.5_f32.copysign(turns)) as i32 as f32;
    // Folded to a quarter turn either side, where the sums hold.
    let (x, side) = if turns > 0.25 {
        (0.5 - turns, -1.0)
    } else if turns < -0.25 {
        (-0.5 - turns, -1.0)
    } else {
        (turns, 1.0)
    };
    let x = x * TAU;
    let x2 = x * x;
    let sin = x * (1.0 + x2 * (-1.0 / 6.0 + x2 * (1.0 / 120.0 + x2 * (-1.0 / 5040.0 + x2 * (1.0 / 362_880.0)))));
    let cos =
        1.0 + x2 * (-0.5 + x2 * (1.0 / 24.0 + x2 * (-1.0 / 720.0 + x2 * (1.0 / 40_320.0 + x2 * (-1.0 / 3_628_800.0)))));
    (sin, cos * side)
}

/// The plane bent in eight ways at once, each by its share.
#[inline]
fn bend(x: f32, y: f32, w: &[f32; BENDS], coin: bool) -> (f32, f32) {
    let r2 = x * x + y * y + 1e-6;
    let (mut u, mut v) = (w[0] * x, w[0] * y);
    if w[1] != 0.0 {
        u += w[1] * sin_cos(x).0;
        v += w[1] * sin_cos(y).0;
    }
    if w[2] != 0.0 {
        u += w[2] * x / r2;
        v += w[2] * y / r2;
    }
    if w[3] != 0.0 {
        let (s, c) = sin_cos(r2);
        u += w[3] * (x * s - y * c);
        v += w[3] * (x * c + y * s);
    }
    if w[4] != 0.0 {
        let r = r2.sqrt();
        u += w[4] * (x - y) * (x + y) / r;
        v += w[4] * 2.0 * x * y / r;
    }
    if w[5] != 0.0 {
        // The root of a point, one of its two. Half its angle (counted from
        // the y axis) comes from roots alone, without asking for the angle.
        let r = r2.sqrt();
        let c = (0.5 + 0.5 * y / r).max(0.0).sqrt();
        let s = (0.5 - 0.5 * y / r).max(0.0).sqrt().copysign(x);
        let root = if coin { -r.sqrt() } else { r.sqrt() };
        u += w[5] * root * c;
        v += w[5] * root * s;
    }
    if w[6] != 0.0 {
        let angle = x.atan2(y) / PI;
        let (s, c) = sin_cos(PI * r2.sqrt());
        u += w[6] * angle * s;
        v += w[6] * angle * c;
    }
    if w[7] != 0.0 {
        let k = 4.0 / (r2 + 4.0);
        u += w[7] * k * x;
        v += w[7] * k * y;
    }
    (u, v)
}

pub const MOODS: usize = 5;
/// Each: the colors along the tone, dark to light being the light itself.
const COLORS: [[Rgb; 4]; MOODS] = [
    // Aurora.
    [[0.05, 0.35, 1.00], [0.05, 0.95, 0.75], [0.45, 0.25, 1.00], [1.00, 0.35, 0.80]],
    // Ember.
    [[1.00, 0.12, 0.03], [1.00, 0.45, 0.06], [0.75, 0.05, 0.30], [1.00, 0.82, 0.35]],
    // Orchid.
    [[0.55, 0.10, 1.00], [1.00, 0.15, 0.60], [0.15, 0.30, 1.00], [1.00, 0.60, 0.75]],
    // Lagoon.
    [[0.02, 0.45, 0.60], [0.10, 1.00, 0.55], [0.02, 0.25, 0.95], [0.85, 1.00, 0.45]],
    // Candy: all of it.
    [[1.00, 0.20, 0.35], [1.00, 0.75, 0.15], [0.10, 0.85, 0.80], [0.55, 0.25, 1.00]],
];

/// The dreams that are shown, in this order. Picked by eye from those that
/// are never thin, however their rules have turned; ordered so that no
/// change from one to the next is thin either (the tests check both).
pub const DREAMS: &[u32] = &[
    9, 286, 272, 186, 276, 283, 280, 294, 211, 169, 297, 298, 173, 230, 107, 3, 41, 50, 7, 38, 61, 256, 5, 55, 25, 53,
    43, 116, 70, 40, 124, 66, 159, 181, 167, 190,
];

/// What a few thousand points tell of the shape.
struct Seen {
    /// Its middle and how far it reaches.
    place: [f32; 3],
    /// How evenly its light fills the picture, 0 to 1: all in a few places
    /// is near 0, an even fog near 1.
    fill: f32,
    /// How much of the picture any of its light reaches, 0 to 1. Fine lines
    /// all over reach far, though they fill little; loose sparks do neither.
    spread: f32,
}

/// Where the shape of these rules is, and how well it fills a picture.
fn look(jumps: &Jumps) -> Seen {
    let mut dice = Dice(0x1234_5677);
    let mut walk = Walk::new(&mut dice);
    walk.settle(jumps, &mut dice);
    let points: Vec<(f32, f32)> = (0..LOOKS)
        .map(|_| {
            let (x, y, _) = walk.step(jumps, &mut dice);
            (x, y)
        })
        .collect();
    let span = |mut v: Vec<f32>| {
        v.sort_by(f32::total_cmp);
        (v[LOOKS * 6 / 100], v[LOOKS - 1 - LOOKS * 6 / 100])
    };
    let (x0, x1) = span(points.iter().map(|p| p.0).collect());
    let (y0, y1) = span(points.iter().map(|p| p.1).collect());
    let place = [(x0 + x1) / 2.0, (y0 + y1) / 2.0, ((x1 - x0) / 1.55).max(y1 - y0).max(0.05)];
    // The picture this camera gives, in 32 by 18 fields: how likely two
    // points share a field, against light spread evenly.
    let field = place[2] / 0.80 / 18.0;
    let mut fields = [0_u32; 32 * 18];
    for &(x, y) in &points {
        let (c, r) = ((x - place[0]) / field + 16.0, (y - place[1]) / field + 9.0);
        if c >= 0.0 && r >= 0.0 && c < 32.0 && r < 18.0 {
            fields[r as usize * 32 + c as usize] += 1;
        }
    }
    let inside: u32 = fields.iter().sum();
    let pairs: u32 = fields.iter().map(|&n| n * n.saturating_sub(1)).sum();
    let fill = if pairs == 0 {
        1.0
    } else {
        ((inside * inside.saturating_sub(1)) as f32 / (pairs as f32 * fields.len() as f32)).min(1.0)
    };
    let spread = fields.iter().filter(|&&n| n >= 2).count() as f32 / fields.len() as f32;
    Seen { place, fill, spread }
}

/// Runs `work` on every piece: the last one here, the others on threads of
/// their own.
fn spread<T: Send>(pieces: impl Iterator<Item = T>, work: impl Fn(usize, T) + Sync) {
    std::thread::scope(|s| {
        let work = &work;
        let mut last = None;
        for piece in pieces.enumerate() {
            if let Some((i, piece)) = last.replace(piece) {
                on_a_thread(s, move || work(i, piece));
            }
        }
        if let Some((i, piece)) = last {
            work(i, piece);
        }
    });
}

/// `from` at half the size: each place the mean of four.
fn halve(from: &[Light], w: usize, h: usize, to: &mut Vec<Light>) -> (usize, usize) {
    let (hw, hh) = (w.div_ceil(2), h.div_ceil(2));
    to.clear();
    for y in 0..hh {
        let (top, low) = (2 * y * w, (2 * y + 1).min(h - 1) * w);
        for x in 0..hw {
            let (left, right) = (2 * x, (2 * x + 1).min(w - 1));
            let (a, b, c, d) = (from[top + left], from[top + right], from[low + left], from[low + right]);
            to.push(std::array::from_fn(|k| (a[k] + b[k] + c[k] + d[k]) * 0.25));
        }
    }
    (hw, hh)
}

/// Where a place lies in a picture `by` times smaller that is `of` long: two
/// neighbors and how far it is from the first to the second.
type Tap = (usize, usize, f32);

fn tap(i: usize, by: f32, of: usize) -> Tap {
    let at = ((i as f32 + 0.5) / by - 0.5).clamp(0.0, of as f32 - 1.0);
    let whole = at as usize;
    (whole, (whole + 1).min(of - 1), at - whole as f32)
}

/// A smaller picture read at a place of the large one.
#[inline]
fn between<const N: usize>(from: &[[f32; N]], w: usize, x: Tap, y: Tap) -> [f32; N] {
    let (a, b, c, d) = (from[y.0 * w + x.0], from[y.0 * w + x.1], from[y.1 * w + x.0], from[y.1 * w + x.1]);
    std::array::from_fn(|k| {
        let (top, low) = (a[k] + (b[k] - a[k]) * x.2, c[k] + (d[k] - c[k]) * x.2);
        top + (low - top) * y.2
    })
}

/// The small picture at the size of the screen, with a little grain against
/// bands. As Canyon's `enlarge`, but the grain starts anew in every row: the
/// picture is the same however many threads share the rows.
fn enlarged(small: &[[i32; 3]], sw: usize, sh: usize, out: &mut [u8], w: usize, h: usize) {
    let across: Vec<Tap> = (0..w).map(|x| tap(x, w as f32 / sw as f32, sw)).collect();
    let rows = h.div_ceil(helpers().max(1));
    let all = out.len().min(w * h * 3);
    spread(out[..all].chunks_mut(rows * w * 3), |i, piece| {
        let mut line = vec![[0_i32; 3]; sw];
        for (y, row) in piece.chunks_exact_mut(w * 3).enumerate() {
            let y = i * rows + y;
            let (top, low, t) = tap(y, h as f32 / sh as f32, sh);
            let t = (t * 256.0) as i32;
            for (x, p) in line.iter_mut().enumerate() {
                let (a, b) = (small[top * sw + x], small[low * sw + x]);
                *p = [0, 1, 2].map(|k| a[k] + (((b[k] - a[k]) * t) >> 8));
            }
            let mut grain = Dice((y as u32).wrapping_mul(0x9E37_79B9) ^ 0x2545_F491 | 1);
            for (p, &(left, right, t)) in row.as_chunks_mut::<3>().0.iter_mut().zip(&across) {
                let (a, b, t) = (line[left], line[right], (t * 256.0) as i32);
                let g = (grain.next() & 0xFF) as i32;
                for k in 0..3 {
                    p[k] = ((a[k] + (((b[k] - a[k]) * t) >> 8) + g) >> 8).clamp(0, 255) as u8;
                }
            }
        }
    });
}

/// How far to believe a finer picture in which this many points speak for a
/// place: squared, so that a handful of points adds no grain.
#[inline]
fn trust(points: f32) -> f32 {
    let part = (points / ENOUGH).min(1.0);
    part * part
}

/// How a place shines: by the logarithm of the count, as the method has it.
/// `per` is one over the usual count of a place.
#[inline]
fn shown(p: &Light, per: f32, lift: f32) -> Rgb {
    if p[3] <= 0.0 {
        return [0.0; 3];
    }
    let n = p[3] * per;
    let bright = 0.36 * (1.0 + 3.2 * n).ln() * lift;
    let hot = (0.22 * (n / 12.0).min(3.0)).min(0.55);
    std::array::from_fn(|k| {
        let c = p[k] / (p[3] * 255.0);
        (c + (1.0 - c) * hot) * bright
    })
}

pub struct Dream {
    clock: f32,
    at: f32,
    /// Where the colors are in their own round.
    hue: f32,
    /// How far each rule has turned.
    turned: [f32; RULES],
    bass: f32,
    beat: f32,
    high: f32,
    pub fixed: Option<usize>,
    /// On a screen: keeps up with the clock. Else every picture has all its
    /// points (a film, a test).
    pub live: bool,
    share: f32,
    /// How thin the shape is just now, 0 to 1: a thin moment passes sooner.
    thin: f32,
    /// The moment of the last picture.
    before: Moment,
    pub list: Vec<u32>,
    /// What the camera aims at and what it shows: the middle of the shape,
    /// its reach, its fill and its spread, each followed slowly.
    eye: Option<[[f32; 5]; 2]>,
    frame: u32,
    light: Vec<Light>,
    /// How many points the light holds.
    weight: f32,
    /// The points of this picture, a sheet for each thread: whole numbers, so
    /// their sum is the same however many threads share the walks.
    walked: Vec<Vec<[u32; 4]>>,
    smaller: [Vec<Light>; SMALLER],
    tone: Vec<Rgb>,
    soft: Vec<Rgb>,
    pass: Vec<Rgb>,
    /// From light to what the screen shows, in steps of 1/256.
    curve: Vec<i32>,
    small: Vec<[i32; 3]>,
    size: (usize, usize),
}

impl Default for Dream {
    fn default() -> Dream {
        Dream {
            clock: 0.0,
            at: 0.0,
            hue: 0.0,
            turned: [0.0; RULES],
            bass: 0.0,
            beat: 0.0,
            high: 0.0,
            fixed: None,
            live: false,
            share: 1.0,
            thin: 0.0,
            before: [0.0; 2 + RULES],
            list: DREAMS.to_vec(),
            eye: None,
            frame: 0,
            light: Vec::new(),
            weight: 0.0,
            walked: Vec::new(),
            smaller: Default::default(),
            tone: Vec::new(),
            soft: Vec::new(),
            pass: Vec::new(),
            curve: Vec::new(),
            small: Vec::new(),
            size: (0, 0),
        }
    }
}

impl Dream {
    /// For a screen: keeps up with the clock.
    pub fn on_screen() -> Dream {
        Dream { live: true, ..Dream::default() }
    }

    #[cfg(test)]
    pub fn start_at(&mut self, dream: usize) {
        self.at = (dream % self.list().len()) as f32 * STAY;
        self.hue = (self.at / (STAY * 1.37)).rem_euclid(MOODS as f32);
    }

    pub fn advance(&mut self, dt: f32, speed: f32, sound: &Sound) {
        let toward = |now: &mut f32, to: f32, rise: f32, sink: f32| {
            let time = if to > *now { rise } else { sink };
            *now += (to - *now) * (1.0 - (-dt / time).exp());
        };
        let high = sound.bands[20..].iter().sum::<f32>() / 12.0;
        // A beat arrives over three pictures or so. Taken at once, its twist
        // smears every line within one picture, which reads as a flash.
        toward(&mut self.bass, sound.bass, 0.08, 0.25);
        toward(&mut self.beat, sound.beat, 0.08, 0.30);
        toward(&mut self.high, high, 0.03, 0.2);
        self.clock += dt * speed;
        let passed = dt * speed.max(0.4) * (1.0 + 2.0 * self.thin);
        self.at += passed;
        self.hue = (self.hue + passed / (STAY * 1.37)).rem_euclid(MOODS as f32);
        // Each rule keeps its own turn. One clock times the spin would whirl
        // a rule round whenever its spin changes from one dream to the next.
        let twist = dt * speed * (0.10 + 0.10 * self.bass + 0.30 * self.beat);
        let rules = self.dreamt(self.at);
        for (turned, rule) in self.turned.iter_mut().zip(&rules) {
            *turned += twist * rule.spin;
        }
        // The clocks start over where the picture is the same again: after
        // days they would be too large to count such small steps. The
        // moment of the last picture goes back with them.
        let mut now = self.moment();
        let rounds = [100.0 * TAU, STAY * self.list().len() as f32, TAU, TAU, TAU];
        for ((now, before), round) in now.iter_mut().zip(&mut self.before).zip(rounds) {
            if !(0.0..round).contains(now) {
                let back = now.rem_euclid(round) - *now;
                *now += back;
                *before += back;
            }
        }
        let [clock, at, turned @ ..] = now;
        (self.clock, self.at, self.turned) = (clock, at, turned);
    }

    fn list(&self) -> &[u32] {
        if self.list.is_empty() { DREAMS } else { &self.list }
    }

    /// The dream at this place among the dreams, or two of them mixed.
    fn dreamt(&self, at: f32) -> Rules {
        let at = at / STAY;
        let t = smooth((at.fract() * STAY - (STAY - TURN)) / TURN);
        let list = self.list();
        let dream = |i: usize| rules(list[i % list.len()]);
        mixed(&dream(at as usize), &dream((at as usize).wrapping_add(1)), t)
    }

    fn moment(&self) -> Moment {
        let [a, b, c] = self.turned;
        [self.clock, self.at, a, b, c]
    }

    /// The rules of this moment.
    fn jumps(&self, [clock, at, turned @ ..]: Moment) -> Jumps {
        let rules = self.dreamt(at);
        let weights: [f32; RULES] =
            std::array::from_fn(|i| rules[i].weight * if i == 1 { 1.0 + 0.5 * self.beat } else { 1.0 });
        let all: f32 = weights.iter().sum();
        let mut sum = 0.0;
        let until = weights.map(|w| {
            sum += w / all;
            sum
        });
        let jump = std::array::from_fn(|i| {
            let rule = &rules[i];
            let (sin, cos) = sin_cos(rule.angle);
            let (a, b) = (rule.size * cos, -rule.size * sin + rule.lean);
            let (d, e) = (rule.size * sin, rule.size * cos - rule.lean * 0.4);
            let (sin, cos) = sin_cos(turned[i]);
            let swell =
                1.0 + 0.10 * self.bass * if i == 0 { 1.0 } else { -0.5 } + 0.05 * (clock * 0.31 + i as f32).sin();
            Jump {
                place: [
                    swell * (a * cos - b * sin),
                    swell * (a * sin + b * cos),
                    rule.to[0] + 0.12 * (clock * 0.23 + 2.0 * i as f32).sin(),
                    swell * (d * cos - e * sin),
                    swell * (d * sin + e * cos),
                    rule.to[1] + 0.12 * (clock * 0.19 + 3.0 * i as f32).cos(),
                ],
                bends: rule.bends,
                tone: rule.tone,
            }
        });
        Jumps { jump, until }
    }

    fn colors(&self) -> [Rgb; 4] {
        match self.fixed {
            Some(i) => COLORS[i % MOODS],
            None => {
                let t = smooth((self.hue.fract() - 0.6) / 0.4);
                let (a, b) = (COLORS[self.hue as usize % MOODS], COLORS[(self.hue as usize + 1) % MOODS]);
                std::array::from_fn(|i| std::array::from_fn(|k| a[i][k] + (b[i][k] - a[i][k]) * t))
            }
        }
    }

    /// The way from the last picture to this one, and where the camera is
    /// for it.
    fn way(&mut self) -> (Vec<Jumps>, [f32; 5]) {
        let to = self.moment();
        let from = if self.frame == 0 { to } else { self.before };
        let ways: Vec<Jumps> = (0..WALKS * STEPS)
            .map(|i| {
                let part = (i as f32 + 1.0) / (WALKS * STEPS) as f32;
                self.jumps(std::array::from_fn(|k| from[k] + (to[k] - from[k]) * part))
            })
            .collect();
        let seen = look(&ways[ways.len() / 2]);
        let seen = [seen.place[0], seen.place[1], seen.place[2], seen.fill, seen.spread];
        // The camera follows in two steps, each a third of a second behind:
        // it starts and stops softly, also when the shape jumps.
        let near = 1.0 - (-(to[1] - from[1]).clamp(0.0, 0.25) / 0.35).exp();
        let [aim, view] = match self.eye {
            Some([aim, view]) => {
                let aim: [f32; 5] = std::array::from_fn(|i| aim[i] + (seen[i] - aim[i]) * near);
                [aim, std::array::from_fn(|i| view[i] + (aim[i] - view[i]) * near)]
            }
            None => [seen; 2],
        };
        self.eye = Some([aim, view]);
        self.thin = ((1.2 * THIN - view[4]) / (0.4 * THIN)).clamp(0.0, 1.0);
        self.frame = self.frame.wrapping_add(1);
        self.before = to;
        (ways, view)
    }

    /// The points of this picture, added to the light that stayed.
    fn shine(&mut self, w: usize, h: usize, lite: bool, ways: &[Jumps], view: [f32; 5]) {
        let stays = if self.live { STAYS + (STAYS_MOST - STAYS) * (1.0 - self.share) } else { STAYS };
        let points = if lite { POINTS_LITE } else { POINTS } as f32 * self.share;
        let each = (points as usize / (WALKS * STEPS)).max(1);
        self.weight = self.weight * stays + (each * WALKS * STEPS) as f32;
        let scale = h as f32 * 0.80 / view[2] * (1.0 + 0.05 * self.beat);
        let colors = self.colors();
        let palette: Vec<[u32; 4]> = (0..256)
            .map(|i| {
                let t = i as f32 / 255.0 * 2.999;
                let (c, t) = (t as usize, t.fract());
                let color = |k: usize| ((colors[c][k] + (colors[c + 1][k] - colors[c][k]) * t) * 255.0 + 0.5) as u32;
                [color(0), color(1), color(2), 1]
            })
            .collect();
        let frame = self.frame;
        let group = WALKS.div_ceil(helpers().clamp(1, WALKS));
        let mut walked = std::mem::take(&mut self.walked);
        walked.resize_with(WALKS.div_ceil(group), Vec::new);
        spread(walked.iter_mut(), |g, sheet| {
            sheet.clear();
            sheet.resize(w * h, [0; 4]);
            for number in g * group..((g + 1) * group).min(WALKS) {
                let mut dice = Dice((frame.wrapping_mul(0x9E37_79B9) ^ (number as u32).wrapping_mul(0x85EB_CA77)) | 1);
                let mut walk = Walk::new(&mut dice);
                for step in 0..STEPS {
                    // Every walk takes steps from the whole way.
                    let jumps = &ways[step * WALKS + number];
                    walk.settle(jumps, &mut dice);
                    for _ in 0..each {
                        let (x, y, tone) = walk.step(jumps, &mut dice);
                        let px = (x - view[0]) * scale + w as f32 / 2.0;
                        let py = (y - view[1]) * scale + h as f32 / 2.0;
                        if px >= 0.0 && py >= 0.0 && px < w as f32 && py < h as f32 {
                            let p = &mut sheet[py as usize * w + px as usize];
                            let color = &palette[(tone * 255.0) as usize & 255];
                            for k in 0..4 {
                                p[k] += color[k];
                            }
                        }
                    }
                }
            }
        });
        let rows = h.div_ceil(helpers().max(1)) * w;
        spread(self.light.chunks_mut(rows), |i, light| {
            for (n, p) in light.iter_mut().enumerate() {
                let mut new = [0_u32; 4];
                for sheet in &walked {
                    let q = sheet[i * rows + n];
                    for k in 0..4 {
                        new[k] += q[k];
                    }
                }
                // Light that has all but gone is put out: numbers that small
                // are slow to count with.
                let stays = if p[3] < 0.01 { 0.0 } else { stays };
                for k in 0..4 {
                    p[k] = p[k] * stays + new[k] as f32;
                }
            }
        });
        self.walked = walked;
    }

    pub fn picture(&mut self, w: usize, h: usize, lite: bool, out: &mut [u8]) {
        let sh = if lite { 180 } else { 400 }.min(h.max(16));
        let sw = (sh * w / h.max(1)).clamp(16, 960);
        let begun = launcher_core::clock::Instant::now();
        if self.size != (sw, sh) {
            self.size = (sw, sh);
            self.light.clear();
            self.light.resize(sw * sh, [0.0; 4]);
            self.weight = 0.0;
            self.eye = None;
        }
        if self.curve.is_empty() {
            self.curve = (0..=2048)
                .map(|i| {
                    let v = 1.0 - (-1.5 * i as f32 / 256.0).exp();
                    (v.powf(1.0 / 1.35) * 255.0 * 256.0) as i32
                })
                .collect();
        }
        let (ways, view) = self.way();
        self.shine(sw, sh, lite, &ways, view);

        // The light 2, 4 and 8 times smaller, for where it is thin.
        let mut dims = [(sw, sh); SMALLER];
        for l in 0..SMALLER {
            let (finer, coarser) = self.smaller.split_at_mut(l);
            let (from, (fw, fh)) = if l == 0 { (&self.light, (sw, sh)) } else { (&finer[l - 1], dims[l - 1]) };
            dims[l] = halve(from, fw, fh, &mut coarser[0]);
        }
        // A wide glow, made at a quarter of the size. A compact shape puts
        // more points on each place than a wide one: it is shown a little
        // darker, so neither burns out nor fades.
        let usual = self.weight / (sw * sh) as f32;
        let per = (view[3] / FILLS).clamp(0.3, 2.5).sqrt() / usual;
        let lift = 1.2 + 0.12 * self.bass + 0.08 * self.beat;
        self.tone.clear();
        self.tone.extend(self.smaller[1].iter().map(|p| shown(p, per, lift)));
        super::canyon::Canyon::blur(
            &self.tone,
            &mut self.soft,
            &mut self.pass,
            dims[1].0,
            dims[1].1,
            (sh / 26).div_ceil(4),
        );

        let glow = 0.42 + 0.3 * self.high;
        let across: [Vec<Tap>; SMALLER] =
            std::array::from_fn(|l| (0..sw).map(|x| tap(x, (2 << l) as f32, dims[l].0)).collect());
        let (light, smaller, soft, curve) = (&self.light, &self.smaller, &self.soft, &self.curve);
        let rows = sh.div_ceil(helpers().max(1));
        self.small.resize(sw * sh, [0; 3]);
        spread(self.small.chunks_mut(rows * sw), |i, piece| {
            for (y, row) in piece.chunks_mut(sw).enumerate() {
                let y = i * rows + y;
                let down: [Tap; SMALLER] = std::array::from_fn(|l| tap(y, (2 << l) as f32, dims[l].1));
                let (above, below) = (y.saturating_sub(1) * sw, (y + 1).min(sh - 1) * sw);
                for (x, p) in row.iter_mut().enumerate() {
                    // From the smallest picture towards the full one, as far
                    // as there are points enough to trust the finer one.
                    let mut d =
                        between(&smaller[SMALLER - 1], dims[SMALLER - 1].0, across[SMALLER - 1][x], down[SMALLER - 1]);
                    let mut around = d[3];
                    for l in (0..SMALLER - 1).rev() {
                        let trust = trust(around * REACH[l + 1]);
                        if trust <= 0.0 {
                            around = 0.0;
                            break;
                        }
                        let finer = between(&smaller[l], dims[l].0, across[l][x], down[l]);
                        around = finer[3];
                        d = std::array::from_fn(|k| d[k] + (finer[k] - d[k]) * trust);
                    }
                    let trust = trust(around * REACH[0]);
                    if trust > 0.0 {
                        let (left, right) = (x.saturating_sub(1), (x + 1).min(sw - 1));
                        let at = y * sw;
                        d = std::array::from_fn(|k| {
                            let sides =
                                light[at + left][k] + light[at + right][k] + light[above + x][k] + light[below + x][k];
                            let corners = light[above + left][k]
                                + light[above + right][k]
                                + light[below + left][k]
                                + light[below + right][k];
                            let fine = light[at + x][k] * 0.8 + sides * 0.032 + corners * 0.018;
                            d[k] + (fine - d[k]) * trust
                        });
                    }
                    let lit = shown(&d, per, lift);
                    let halo = between(soft, dims[1].0, across[1][x], down[1]);
                    *p = std::array::from_fn(|k| {
                        let at = ((lit[k] + halo[k] * glow) * 256.0).clamp(0.0, 2047.0);
                        let whole = at as usize;
                        curve[whole] + ((curve[whole + 1] - curve[whole]) as f32 * (at - whole as f32)) as i32
                    });
                }
            }
        });
        enlarged(&self.small, sw, sh, out, w, h);
        if self.live {
            let took = begun.elapsed().as_secs_f32() * 1000.0;
            self.share = (self.share * (ROOM_MS / took.max(1.0)).clamp(0.8, 1.06)).clamp(FEWEST, 1.0);
        }
    }
}

/// One point on its way.
struct Walk {
    x: f32,
    y: f32,
    tone: f32,
}

impl Walk {
    fn new(dice: &mut Dice) -> Walk {
        Walk { x: dice.between(-1.0, 1.0), y: dice.between(-1.0, 1.0), tone: 0.5 }
    }

    /// The first steps under new rules are not drawn: the point is not on
    /// their shape yet.
    fn settle(&mut self, jumps: &Jumps, dice: &mut Dice) {
        for _ in 0..30 {
            self.step(jumps, dice);
        }
    }

    #[inline]
    fn step(&mut self, jumps: &Jumps, dice: &mut Dice) -> (f32, f32, f32) {
        let at = dice.part();
        let i = if at < jumps.until[0] {
            0
        } else if at < jumps.until[1] {
            1
        } else {
            2
        };
        let jump = &jumps.jump[i];
        let [a, b, c, d, e, f] = jump.place;
        let (x, y) = (a * self.x + b * self.y + c, d * self.x + e * self.y + f);
        let (x, y) = bend(x, y, &jump.bends, dice.next() & 64 == 0);
        if x.abs() + y.abs() < 1.0e4 {
            (self.x, self.y) = (x, y);
        } else {
            (self.x, self.y) = (dice.between(-1.0, 1.0), dice.between(-1.0, 1.0));
        }
        self.tone = (self.tone + jump.tone) * 0.5;
        (self.x, self.y, self.tone)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The least that the light spreads, over moments of dream `a` at any
    /// turn of its rules, or of its change into `b`.
    pub(crate) fn thinnest(a: u32, b: u32, change: bool) -> f32 {
        let mut dream = Dream { list: vec![a, b], bass: 0.3, ..Dream::default() };
        let mut dice = Dice(0x2468_ACE1);
        let mut least = 1.0_f32;
        for i in 0..24 {
            let at = if change { STAY - TURN * [0.7, 0.5, 0.3][i % 3] } else { 0.0 };
            dream.beat = if i % 4 == 3 { 0.8 } else { 0.0 };
            let turned: [f32; RULES] = std::array::from_fn(|_| dice.between(0.0, TAU));
            least = least.min(look(&dream.jumps([i as f32 * 7.3, at, turned[0], turned[1], turned[2]])).spread);
        }
        least
    }

    #[test]
    fn no_dream_and_no_change_is_thin() {
        for (i, &a) in DREAMS.iter().enumerate() {
            let b = DREAMS[(i + 1) % DREAMS.len()];
            assert!(thinnest(a, a, false) >= THIN, "dream {a} is thin: {}", thinnest(a, a, false));
            assert!(thinnest(a, b, true) >= THIN, "from {a} to {b} is thin: {}", thinnest(a, b, true));
        }
    }

    #[test]
    fn any_size_draws_and_sizes_may_change() {
        let sound = Sound { bands: [0.5; 32], bass: 0.7, beat: 1.0 };
        let mut dream = Dream { live: true, ..Dream::default() };
        dream.start_at(usize::MAX);
        for (w, h) in [(16, 16), (17, 33), (333, 16), (16, 999), (641, 361), (16, 16)] {
            let mut out = vec![0_u8; w * h * 3];
            for lite in [false, true] {
                dream.advance(0.5, 1.0, &sound);
                dream.picture(w, h, lite, &mut out);
            }
            assert!(out.iter().any(|&v| v > 0), "{w} by {h} is black");
        }
    }

    #[test]
    fn after_a_month_the_clocks_step_as_on_the_first_day() {
        let sound = Sound { bands: [0.3; 32], bass: 0.3, beat: 0.2 };
        let steps = |played: f32| {
            let mut dream = Dream { clock: played, at: played, turned: [played * 0.2; RULES], ..Dream::default() };
            dream.advance(1.0 / 30.0, 1.0, &sound);
            let from = dream.moment();
            dream.advance(1.0 / 30.0, 1.0, &sound);
            let to = dream.moment();
            assert!(to[0] < 100.0 * TAU && to[1] < STAY * DREAMS.len() as f32 && to[2] < TAU, "{to:?}");
            [to[0] - from[0], to[1] - from[1], (to[2] - from[2]).abs()]
        };
        let fresh = steps(0.0);
        for hours in [8.0, 72.0, 720.0] {
            let late = steps(hours * 3600.0);
            assert!(
                (late[0] / fresh[0] - 1.0).abs() < 0.01 && (late[1] / fresh[1] - 1.0).abs() < 0.01,
                "{hours} h: {late:?}"
            );
            assert!(
                late[2] > fresh[2] * 0.3 && late[2] < fresh[2] * 3.0,
                "{hours} h: turn {} against {}",
                late[2],
                fresh[2]
            );
        }
    }

    #[test]
    fn short_sums_match_the_library() {
        for i in -4000..4000 {
            let angle = i as f32 * 0.0137;
            let (sin, cos) = sin_cos(angle);
            assert!((sin - angle.sin()).abs() < 2e-5 && (cos - angle.cos()).abs() < 2e-5, "{angle}");
        }
    }
}
