// A stand-in for the wasm: draws on the canvas the way the interface sizes it, and answers a few messages.
export const received = (window.received = []);
export default async function init() {}
export function receive(json) {
  if (window.inSend) window.reentered = true;
  received.push(JSON.parse(json));
}
export function theme_export() { return ""; }
export function theme_import() { return "{}"; }
export function start(options) {
  window.startOptions = options;
  if (new URL(location).searchParams.has("broken")) throw new Error("stand-in: no start");
  const canvas = document.getElementById("canvas");
  const say = (message) => {
    window.inSend = true;
    window.tenfoot.send(JSON.stringify(message));
    window.inSend = false;
  };
  window.say = say;
  window.keys = [];
  canvas.addEventListener("keydown", (event) => { event.preventDefault(); window.keys.push(event.key); });
  new ResizeObserver(([entry]) => {
    const { width, height } = entry.contentRect;
    canvas.width = Math.round(width * devicePixelRatio);
    canvas.height = Math.round(height * devicePixelRatio);
    canvas.style.width = `${width}px`;
    canvas.style.height = `${height}px`;
    const c = canvas.getContext("2d");
    c.scale(devicePixelRatio, devicePixelRatio);
    c.fillStyle = "#14213d";
    c.fillRect(0, 0, width, height);
    c.strokeStyle = "#fff";
    c.lineWidth = 4;
    c.strokeRect(24, height - 160, 220, 130);
  }).observe(canvas);
  say({ type: "ready" });
}
