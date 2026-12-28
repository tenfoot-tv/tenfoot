// The interface is one picture, which a screen reader can't read. So the page keeps the same screen in words over it,
// unseen: each item where it is drawn, the one in focus as the canvas's active one, and what the interface announces.

// After a press the screen changes at once, or when its movement or an answer has come.
const LOOKS_MS = [150, 800, 2500];
const ROLES = { button: 'button', textField: 'textbox', group: 'heading', image: 'img', progress: 'progressbar' };

/** Whether a text is only the name drawn on the button before it. */
function saidBefore({ label, rect: [x, y, width, height] }, items, index) {
  const button = items.slice(0, index).findLast(({ kind }) => kind !== 'text' && kind !== 'group');
  if (!button) return false;
  const [left, top, w, h] = button.rect;
  const inside = x >= left - 1 && y >= top - 1 && x + width <= left + w + 1 && y + height <= top + h + 1;
  return inside && [button.label, button.description, button.value].some((said) => said.includes(label));
}

export function create(ctx) {
  const { window, document } = ctx.env;
  const timers = [];
  let canvas = null;
  let words = null;
  let polite = null;
  let urgent = null;
  let shown = '';
  let announced = '';

  function make(tag, attributes) {
    const element = document.createElement(tag);
    for (const [name, value] of Object.entries(attributes)) element.setAttribute(name, value);
    return element;
  }

  function put(element, name, value) {
    if (value == null) element.removeAttribute(name);
    else if (element.getAttribute(name) !== value) element.setAttribute(name, value);
  }

  function write(element, item, index) {
    const { id, kind, label, description, value, checked, enabled, rect: [x, y, width, height] } = item;
    element.pressId = id;
    put(element, 'id', `tenfoot-said-${index}`);
    put(element, 'role', ROLES[kind] ?? null);
    put(element, 'aria-level', kind === 'group' ? '2' : null);
    // A text is its own words; everything else has a name.
    const text = kind === 'text' ? label : kind === 'textField' ? value : '';
    if (element.textContent !== text) element.textContent = text;
    put(element, 'aria-label', kind === 'text' ? null : label);
    put(element, 'aria-description', description || null);
    put(element, 'aria-pressed', checked == null ? null : String(checked));
    put(element, 'aria-disabled', enabled ? null : 'true');
    put(element, 'aria-valuetext', kind === 'progress' && value ? value : null);
    put(element, 'style', `left:${Math.round(x)}px;top:${Math.round(y)}px;width:${Math.round(width)}px;height:${Math.round(height)}px`);
  }

  function announce(items) {
    const live = items.filter((item) => item.live);
    const now = JSON.stringify(live.map(({ label }) => label));
    if (now === announced) return;
    announced = now;
    const say = (kind) => live.filter((item) => item.live === kind).map(({ label }) => label).join(' ');
    polite.textContent = say('polite');
    urgent.textContent = say('assertive');
  }

  function look() {
    const json = ctx.native?.read_screen?.();
    if (!json || json === shown) return;
    shown = json;
    ctx.emit('words', json);
    const { focused, items: all } = JSON.parse(json);
    const items = all.filter((item, index) => !(item.kind === 'text' && !item.live && saidBefore(item, all, index)));
    while (words.children.length > items.length) words.lastElementChild.remove();
    while (words.children.length < items.length) words.append(document.createElement('div'));
    items.forEach((item, index) => write(words.children[index], item, index));
    const at = items.findIndex(({ id }) => id !== '' && id === focused);
    put(canvas, 'aria-activedescendant', at < 0 ? null : `tenfoot-said-${at}`);
    announce(items);
  }

  function soon() {
    for (const timer of timers.splice(0)) window.clearTimeout(timer);
    for (const wait of LOOKS_MS) timers.push(window.setTimeout(look, wait));
  }

  function pressed({ target }) {
    const id = target.closest?.('#words > *')?.pressId;
    if (!id) return;
    // Within the press: a site opens in a new tab only then.
    ctx.native?.press(id);
    canvas.focus({ preventScroll: true });
    soon();
  }

  ctx.on('told', soon);
  return {
    handles: [],
    handle() {},
    start() {
      canvas = document.getElementById?.('canvas');
      if (!canvas?.parentElement) return;
      words = make('div', { id: 'words' });
      polite = make('div', { role: 'status', class: 'said' });
      urgent = make('div', { role: 'alert', class: 'said' });
      canvas.setAttribute('aria-owns', 'words');
      canvas.parentElement.append(words, polite, urgent);
      words.addEventListener('click', pressed);
      for (const event of ['keyup', 'pointerup', 'resize']) window.addEventListener(event, soon);
      soon();
    },
    stop() {
      for (const timer of timers.splice(0)) window.clearTimeout(timer);
      for (const event of ['keyup', 'pointerup', 'resize']) window.removeEventListener(event, soon);
      for (const element of [words, polite, urgent]) element?.remove();
    },
  };
}
