// The visualizer's numbers from the person's own songs. The sums are those of
// crates/core/src/levels.rs, on the samples AnalyserNode hears: its own spectrum
// is smoothed and windowed differently, so only its samples are used.

export const BANDS = 32;
const LOWEST_HZ = 40;
const HIGHEST_HZ = 16000;
export const WINDOW = 4096;
const RANGE_DB = 42;
const TILT_DB = 2.2;
const SILENCE_DB = -66;
const QUIETEST_TOP_DB = -42;
const FORGET_DB = 1.5;
const RISE = 0.012;
const SINK = 0.16;
const PULSE = 0.18;
const BEAT_OVER = 1.35;
const BEAT_LEAST = 0.25;
const BEAT_GAP = 0.25;
const AVERAGE = 0.8;
const FRAME_MS = 33;
const CANNOT_HEAR = "The browser can't hear this sound, so the picture moves by itself.";

const clamp = (v, low, high) => Math.min(high, Math.max(low, v));
const byte = (v) => Math.round(clamp(v, 0, 1) * 255);

export const bandEdge = (i) => LOWEST_HZ * (HIGHEST_HZ / LOWEST_HZ) ** (i / BANDS);

export class Analyser {
  constructor(rate) {
    const bin = (hz) => Math.min((hz * WINDOW) / Math.max(rate, 8000), WINDOW / 2 - 1);
    this.window = Float32Array.from({ length: WINDOW }, (_, i) => 0.5 - 0.5 * Math.cos((2 * Math.PI * i) / WINDOW));
    this.spans = Array.from({ length: BANDS }, (_, i) => [bin(bandEdge(i)), bin(bandEdge(i + 1))]);
    this.bands = new Array(BANDS).fill(0);
    this.pulse = 0;
    this.topDb = QUIETEST_TOP_DB;
    this.bassAverage = 0;
    this.bassBefore = 0;
    this.sinceBeat = BEAT_GAP;
    this.re = new Float32Array(WINDOW);
    this.im = new Float32Array(WINDOW);
  }

  /** The levels of these samples (the last 4096), `seconds` after the last frame. */
  frame(samples, seconds) {
    const dt = clamp(seconds, 0.001, 0.5);
    for (let i = 0; i < WINDOW; i++) {
      this.re[i] = (Number.isFinite(samples[i]) ? samples[i] : 0) * this.window[i];
      this.im[i] = 0;
    }
    fft(this.re, this.im);

    const db = this.spans.map((span, i) => {
      const octave = Math.log2(Math.sqrt(bandEdge(i) * bandEdge(i + 1))) - Math.log2(1000);
      return 20 * Math.log10(Math.max(this.strength(span), 1e-6)) + TILT_DB * clamp(octave, -3, 4);
    });
    this.topDb = Math.max(this.topDb - FORGET_DB * dt, ...db, QUIETEST_TOP_DB);

    const rise = 1 - Math.exp(-dt / RISE);
    const sink = 1 - Math.exp(-dt / SINK);
    db.forEach((d, i) => {
      const to = (d < SILENCE_DB ? 0 : clamp(1 + (d - this.topDb) / RANGE_DB, 0, 1)) ** 1.35;
      this.bands[i] += (to - this.bands[i]) * (to > this.bands[i] ? rise : sink);
    });
    const part = (from, to) => {
      const some = this.bands.slice(from, to);
      return 0.5 * Math.max(...some) + (0.5 * some.reduce((a, b) => a + b, 0)) / some.length;
    };
    const bass = part(0, 7);
    this.beat(bass, dt);
    return {
      bands: this.bands.map(byte),
      bass: byte(bass),
      mid: byte(part(7, 21)),
      high: byte(part(21, BANDS)),
      beat: byte(this.pulse),
    };
  }

  beat(bass, dt) {
    this.sinceBeat += dt;
    this.pulse *= Math.exp(-dt / PULSE);
    const grows = bass > this.bassBefore;
    this.bassBefore = bass;
    if (grows && bass > BEAT_LEAST && bass > BEAT_OVER * this.bassAverage && this.sinceBeat >= BEAT_GAP) {
      this.pulse = 1;
      this.sinceBeat = 0;
    }
    this.bassAverage += (bass - this.bassAverage) * (1 - Math.exp(-dt / AVERAGE));
  }

  // The low bands are narrower than a bin, so places between bins count too.
  strength([from, to]) {
    const at = (bin) => Math.hypot(this.re[bin], this.im[bin]) / (WINDOW / 4);
    const between = (place) => {
      const low = Math.min(Math.floor(place), WINDOW / 2 - 2);
      const part = place - low;
      return at(low) * (1 - part) + at(low + 1) * part;
    };
    let most = Math.max(between(from), between(to), between((from + to) / 2));
    for (let bin = Math.ceil(from); bin <= Math.floor(to); bin++) most = Math.max(most, at(bin));
    return most;
  }
}

function fft(re, im) {
  const n = re.length;
  for (let i = 1, j = 0; i < n; i++) {
    let bit = n >> 1;
    while (j & bit) {
      j ^= bit;
      bit >>= 1;
    }
    j |= bit;
    if (i < j) {
      [re[i], re[j]] = [re[j], re[i]];
      [im[i], im[j]] = [im[j], im[i]];
    }
  }
  for (let len = 2; len <= n; len *= 2) {
    const half = len / 2;
    for (let k = 0; k < half; k++) {
      const cos = Math.cos((-2 * Math.PI * k) / len);
      const sin = Math.sin((-2 * Math.PI * k) / len);
      for (let a = k; a < n; a += len) {
        const b = a + half;
        const x = re[b] * cos - im[b] * sin;
        const y = re[b] * sin + im[b] * cos;
        re[b] = re[a] - x;
        im[b] = im[a] - y;
        re[a] += x;
        im[a] += y;
      }
    }
  }
}

export function create(ctx) {
  const { env } = ctx;
  let audio, node, element, analyser, timer, last;
  let pictureOn = false;
  let barsOn = false;
  let radio = false;
  let radioSaid = false;
  let visible = env.document?.visibilityState !== 'hidden';
  const samples = new Float32Array(WINDOW);

  // An element can be wired to Web Audio only once, and then sounds only through it.
  function wire() {
    if (node || !element) return;
    const Context = env.window.AudioContext ?? env.window.webkitAudioContext;
    if (!Context) return;
    audio = new Context();
    node = audio.createAnalyser();
    node.fftSize = WINDOW;
    audio.createMediaElementSource(element).connect(node);
    node.connect(audio.destination);
    analyser = new Analyser(audio.sampleRate);
  }

  function frame() {
    node.getFloatTimeDomainData(samples);
    const now = env.now();
    say(analyser.frame(samples, (now - last) / 1000));
    last = now;
  }

  function say(levels) {
    if (pictureOn) ctx.send({ type: 'visualiser', reply: { kind: 'levels', levels } });
    if (barsOn) {
      const bands = Array.from({ length: 16 }, (_, i) => Math.max(levels.bands[2 * i], levels.bands[2 * i + 1]));
      ctx.send({ type: 'audioLevels', bands });
    }
  }

  function sayRadio() {
    if (!radio || !pictureOn || radioSaid) return;
    radioSaid = true;
    ctx.limit('visualiserRadio');
    ctx.send({ type: 'visualiser', reply: { kind: 'failed', message: CANNOT_HEAR } });
  }

  // The timer runs only while there is a song to hear and someone to see it.
  function update() {
    const wanted = pictureOn || barsOn;
    if (wanted) {
      wire();
      sayRadio();
    }
    const runs = wanted && visible && !radio && node && !element.paused;
    if (runs && timer === undefined) {
      wakeAudio();
      last = env.now();
      timer = env.window.setInterval(frame, FRAME_MS);
    } else if (!runs && timer !== undefined) {
      env.window.clearInterval(timer);
      timer = undefined;
      // Otherwise the picture would stand still at its last height.
      analyser = new Analyser(audio.sampleRate);
      if (wanted) say(analyser.frame(new Float32Array(WINDOW), FRAME_MS / 1000));
    }
  }

  // Once wired, the song sounds only through this, so it may never stay held back.
  function wakeAudio() {
    if (audio && audio.state !== 'running') audio.resume().catch(() => {});
  }

  // From media.js, inside the key press that starts the song.
  ctx.on('songElement', (given) => {
    if (element !== given) {
      element = given;
      for (const event of ['play', 'pause']) element.addEventListener(event, update);
    }
    wakeAudio();
    update();
  });
  ctx.on('gesture', wakeAudio);
  ctx.on('visible', (shown) => {
    visible = shown;
    update();
  });
  ctx.on('sound', (sound) => {
    radio = sound?.owner === 'radio';
    update();
  });

  return {
    handles: ['visualiser', 'audioLevels'],
    handle(message) {
      if (message.type === 'visualiser') pictureOn = message.on;
      else barsOn = message.on;
      update();
    },
    stop() {
      pictureOn = barsOn = false;
      update();
    },
  };
}
