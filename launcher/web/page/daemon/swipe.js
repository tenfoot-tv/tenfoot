// A finger on the picture. The interface moves a focus and scrolls to it, as with a remote, and does not follow a drag,
// so a swipe becomes steps of that focus. The page hears the touch before the canvas and keeps a swipe from being a tap.

const SLOP = 12; // CSS pixels a tap may tremble
const STEP = { y: 44, x: 64 }; // the way for one place in a list, and in a row
const FLICK_LOOK_MS = 100; // the speed is that of the last moment
const FLICK_MS = 150; // how far a flick carries on, as time at that speed
const FLICK_MOST = 6;
const FLICK_GAP_MS = 50;
const MOVES = { y: ['down', 'up'], x: ['right', 'left'] };

/** `listen(target, type, fn, capture)`; `canvas()`: the interface's canvas; `act(action)`: one press of a direction. */
export function swipes({ listen, window, now, canvas, act }) {
  let finger = null;
  let flick = 0;
  let lettingGo = false;

  /** Ends the touch for the interface, outside the picture: it opens what a finger is let go on. */
  function letGo({ pointerId }) {
    lettingGo = true;
    canvas().dispatchEvent(new window.PointerEvent('pointercancel', {
      pointerId, pointerType: 'touch', isPrimary: true, bubbles: true, clientX: -1000, clientY: -1000,
    }));
    lettingGo = false;
  }

  function down(event) {
    window.clearTimeout(flick);
    if (event.pointerType !== 'touch' || !event.isPrimary || event.target !== canvas()) return;
    finger = { id: event.pointerId, x: event.clientX, y: event.clientY, axis: null, from: 0, seen: [] };
  }

  function move(event) {
    if (!finger || event.pointerId !== finger.id) return;
    if (!finger.axis) {
      const [x, y] = [Math.abs(event.clientX - finger.x), Math.abs(event.clientY - finger.y)];
      if (Math.max(x, y) < SLOP) return;
      finger.axis = y >= x ? 'y' : 'x';
      finger.from = finger[finger.axis];
      letGo(event);
    }
    event.stopImmediatePropagation();
    const { axis } = finger;
    const at = axis === 'y' ? event.clientY : event.clientX;
    finger.seen.push({ at, time: now() });
    const steps = Math.trunc((finger.from - at) / STEP[axis]);
    finger.from -= steps * STEP[axis];
    for (let i = 0; i < Math.abs(steps); i += 1) act(MOVES[axis][steps > 0 ? 0 : 1]);
  }

  function up(event) {
    if (lettingGo || !finger || event.pointerId !== finger.id) return;
    const { axis, seen } = finger;
    finger = null;
    if (!axis) return;
    event.stopImmediatePropagation();
    if (event.type === 'pointercancel') return;
    const recent = seen.filter(({ time }) => now() - time <= FLICK_LOOK_MS);
    if (recent.length < 2) return;
    const [first, last] = [recent[0], recent.at(-1)];
    const speed = (first.at - last.at) / Math.max(1, last.time - first.time);
    let left = Math.min(FLICK_MOST, Math.floor((Math.abs(speed) * FLICK_MS) / STEP[axis]));
    const goOn = () => {
      if (left <= 0) return;
      left -= 1;
      act(MOVES[axis][speed > 0 ? 0 : 1]);
      flick = window.setTimeout(goOn, FLICK_GAP_MS);
    };
    flick = window.setTimeout(goOn, FLICK_GAP_MS);
  }

  listen(window, 'pointerdown', down, true);
  listen(window, 'pointermove', move, true);
  listen(window, 'pointerup', up, true);
  listen(window, 'pointercancel', up, true);
}
