import assert from 'node:assert/strict';
import { test } from 'node:test';
import { create } from '../page/daemon/reader.js';

class Element {
  constructor(id = '') { this.id = id; this.attributes = {}; this.children = []; this.textContent = ''; this.on = {}; this.focused = 0; }
  setAttribute(name, value) { this.attributes[name] = value; }
  getAttribute(name) { return this.attributes[name] ?? null; }
  removeAttribute(name) { delete this.attributes[name]; }
  append(...elements) { for (const element of elements) { element.parentElement = this; this.children.push(element); } }
  remove() { this.parentElement.children.splice(this.parentElement.children.indexOf(this), 1); }
  get lastElementChild() { return this.children.at(-1); }
  addEventListener(name, fn) { this.on[name] = fn; }
  closest() { return this; }
  focus() { this.focused += 1; }
}

const item = (id, label, more = {}) => ({
  id, label, kind: 'button', description: '', value: '', checked: null, enabled: true, live: null, rect: [1.4, 2, 30, 40], ...more,
});

function setup() {
  const [stage, canvas] = [new Element(), new Element('canvas')];
  stage.append(canvas);
  const world = { screen: null, pressed: [], timers: new Map(), canvas, stage };
  let next = 0;
  const window = {
    setTimeout: (fn) => { world.timers.set(next += 1, fn); return next; },
    clearTimeout: (id) => world.timers.delete(id),
    addEventListener() {}, removeEventListener() {},
  };
  const document = { createElement: () => new Element(), getElementById: () => canvas };
  const native = { read_screen: () => JSON.stringify(world.screen), press: (id) => world.pressed.push(id) };
  const emit = (event, json) => { world.heard = json; assert.equal(event, 'words'); };
  create({ env: { window, document }, native, emit, on: (_, fn) => { world.told = fn; } }).start();
  world.show = (focused, ...items) => {
    world.screen = { focused, items };
    world.told();
    for (const fn of [...world.timers.values()]) fn();
  };
  [, world.words, world.polite, world.urgent] = stage.children;
  return world;
}

test('each item has its name, its role and its place, and the canvas points at the one in focus', () => {
  const w = setup();
  w.show('b', item('', 'Watch', { kind: 'group' }), item('a', 'YouTube'), item('b', 'Rain', { checked: true, description: 'What moves' }));
  assert.deepEqual(w.words.children.map(({ attributes: a }) => [a.role, a['aria-label']]), [['heading', 'Watch'], ['button', 'YouTube'], ['button', 'Rain']]);
  const rain = w.words.children[2].attributes;
  assert.deepEqual([rain['aria-pressed'], rain['aria-description'], rain.style], ['true', 'What moves', 'left:1px;top:2px;width:30px;height:40px']);
  assert.equal(w.canvas.attributes['aria-activedescendant'], rain.id);
  w.show('a', item('a', 'YouTube'));
  assert.equal(w.words.children.length, 1);
  assert.equal(w.words.children[0].attributes['aria-pressed'], undefined);
});

test('a text field says what it holds, and plain words are text', () => {
  const w = setup();
  w.show('name', item('name', 'Name', { kind: 'textField', value: 'Films' }), item('', 'Your apps', { kind: 'text' }));
  assert.deepEqual(w.words.children.map((e) => [e.attributes.role, e.textContent]), [['textbox', 'Films'], [undefined, 'Your apps']]);
});

test('the name drawn on a button is not said twice, and other parts hear the words', () => {
  const w = setup();
  const name = item('', 'YouTube', { kind: 'text', rect: [5, 20, 10, 10] });
  w.show('a', item('a', 'YouTube'), name, item('', 'YouTube', { kind: 'text', rect: [90, 20, 10, 10] }));
  assert.equal(w.words.children.length, 2);
  assert.match(w.heard, /YouTube/);
});

test('news is announced once, an urgent one apart', () => {
  const w = setup();
  w.show('', item('', 'Saved', { kind: 'text', live: 'polite' }), item('', 'Wrong code', { kind: 'text', live: 'assertive' }));
  assert.deepEqual([w.polite.textContent, w.urgent.textContent], ['Saved', 'Wrong code']);
  w.show('');
  assert.equal(w.polite.textContent, '');
});

test('a press by the screen reader chooses that item, and the keys stay with the interface', () => {
  const w = setup();
  w.show('a', item('a', 'YouTube'), item('', 'Words', { kind: 'text' }));
  w.words.on.click({ target: w.words.children[0] });
  w.words.on.click({ target: w.words.children[1] });
  assert.deepEqual([w.pressed, w.canvas.focused], [['a'], 1]);
});
