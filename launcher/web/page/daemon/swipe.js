// A finger on the picture. The page hears the touch before the canvas and keeps a drag from being a tap. What slides
// under the finger follows it and glides on after a flick (the interface moves it: launcher/slint/src/app/pull.rs).
// Where nothing slides, as on a carousel, a swipe is steps of the focus, as with a remote.

const SLOP = 8; // CSS pixels a tap may tremble
const STEP = { y: 44, x: 64 }; // the way for one place in a list, and in a row
const LOOK_MS = 100; // the speed is that of the last moment
const FLICK_MS = 150; // how far a flick of steps carries on, as time at that speed
const FLICK_MOST = 6;
const FLICK_GAP_MS = 50;
const QUICK_MS = 250; // a short, quick swipe is one step at least
const SLOWS = 0.998; // what is left of a glide's speed after each millisecond
const RESTS = 0.02; // CSS pixels a millisecond: too slow to see
const MOVES_ON = 0.15; // slower than this it looks still, and a touch is a tap
const MOVES = { y: ['down', 'up'], x: ['right', 'left'] };

/**
 * `listen(target, type, fn, capture)`; `canvas()`: the interface's canvas; `act(action)`: one press of a direction;
 * `native()`: the interface's own functions, null before it has started; `still()`: the person wants less movement.
 */
export function swipes({ listen, window, now, canvas, act, native = () => null, still = () => false }) {
  let finger = null;
  let flick = 0;
  let glide = 0;
  let speed = 0; // of the glide
  let byFinger = null;
  let lettingGo = false;

  /** Ends the touch for the interface, outside the picture: it opens what a finger is let go on. */
  function letGo({ pointerId }) {
    lettingGo = true;
    canvas().dispatchEvent(new window.PointerEvent('pointercancel', {
      pointerId, pointerType: 'touch', isPrimary: true, bubbles: true, clientX: -1000, clientY: -1000,
    }));
    lettingGo = false;
  }

  function pointsWith(type) {
    const isFinger = type === 'touch';
    if (byFinger === isFinger || !native()) return;
    byFinger = isFinger;
    native().touched(isFinger);
  }

  /** True when something was still seen to glide. */
  function stopGlide() {
    if (!glide) return false;
    window.cancelAnimationFrame(glide);
    glide = 0;
    native()?.pull_end();
    return Math.abs(speed) > MOVES_ON;
  }

  function down(event) {
    window.clearTimeout(flick);
    pointsWith(event.pointerType);
    if (event.pointerType !== 'touch' || !event.isPrimary || event.target !== canvas()) return;
    // A touch that stops a glide opens nothing, as on any phone.
    const stopped = stopGlide();
    finger = {
      id: event.pointerId, x: event.clientX, y: event.clientY, since: now(), axis: null, from: 0, seen: [], steps: 0,
      pulls: false, stopped,
    };
  }

  function choose(event, x, y) {
    finger.axis = y >= x ? 'y' : 'x';
    letGo(event);
    const { left = 0, top = 0 } = canvas().getBoundingClientRect?.() ?? {};
    finger.pulls = native()?.pull_start(finger.axis, finger.x - left, finger.y - top) ?? false;
    // A page starts from where the finger is now, so it never jumps; steps count the whole way.
    finger.from = finger.pulls ? place(event) : finger[finger.axis];
  }

  const place = (event) => (finger.axis === 'y' ? event.clientY : event.clientX);

  function move(event) {
    if (event.pointerType === 'mouse') pointsWith('mouse');
    if (!finger || event.pointerId !== finger.id) return;
    if (!finger.axis) {
      const [x, y] = [Math.abs(event.clientX - finger.x), Math.abs(event.clientY - finger.y)];
      if (Math.max(x, y) < SLOP) return;
      choose(event, x, y);
    }
    event.stopImmediatePropagation();
    const { axis } = finger;
    const at = place(event);
    finger.seen.push({ at, time: now() });
    if (finger.pulls) {
      if (at !== finger.from) native().pull_by(finger.from - at);
      finger.from = at;
      return;
    }
    const steps = Math.trunc((finger.from - at) / STEP[axis]);
    finger.from -= steps * STEP[axis];
    finger.steps += Math.abs(steps);
    for (let i = 0; i < Math.abs(steps); i += 1) act(MOVES[axis][steps > 0 ? 0 : 1]);
  }

  /** CSS pixels a millisecond at the end of the touch; up and left are more. */
  function speedOf(seen) {
    const recent = seen.filter(({ time }) => now() - time <= LOOK_MS);
    if (recent.length < 2) return 0;
    const [first, last] = [recent[0], recent.at(-1)];
    return (first.at - last.at) / Math.max(1, now() - first.time);
  }

  function up(event) {
    if (lettingGo || !finger || event.pointerId !== finger.id) return;
    const { axis, seen, pulls, stopped, steps, since } = finger;
    const way = axis ? finger[axis] - (axis === 'y' ? event.clientY : event.clientX) : 0;
    finger = null;
    if (!axis) {
      if (!stopped) return;
      letGo(event);
      event.stopImmediatePropagation();
      return;
    }
    event.stopImmediatePropagation();
    const pace = event.type === 'pointercancel' ? 0 : speedOf(seen);
    if (pulls) glideOn(pace);
    else if (event.type !== 'pointercancel') stepOn(axis, pace, steps === 0 && now() - since <= QUICK_MS ? way : 0);
  }

  function glideOn(from) {
    speed = still() ? 0 : from;
    let last = null;
    const frame = (time) => {
      const passed = last == null ? 16 : Math.min(64, time - last);
      last = time;
      const goes = Math.abs(speed) > RESTS && native().pull_by(speed * passed);
      speed *= SLOWS ** passed;
      if (goes) glide = window.requestAnimationFrame(frame);
      else {
        glide = 0;
        native().pull_end();
      }
    };
    if (Math.abs(speed) > RESTS) glide = window.requestAnimationFrame(frame);
    else native().pull_end();
  }

  function stepOn(axis, pace, short) {
    if (short) act(MOVES[axis][short > 0 ? 0 : 1]);
    let left = Math.min(FLICK_MOST, Math.floor((Math.abs(pace) * FLICK_MS) / STEP[axis]));
    if (short) left -= 1;
    const goOn = () => {
      if (left <= 0) return;
      left -= 1;
      act(MOVES[axis][pace > 0 ? 0 : 1]);
      flick = window.setTimeout(goOn, FLICK_GAP_MS);
    };
    flick = window.setTimeout(goOn, FLICK_GAP_MS);
  }

  listen(window, 'pointerdown', down, true);
  listen(window, 'pointermove', move, true);
  listen(window, 'pointerup', up, true);
  listen(window, 'pointercancel', up, true);
}
