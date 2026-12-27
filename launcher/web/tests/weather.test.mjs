import { test } from 'node:test';
import assert from 'node:assert/strict';
import { countries, create, placeFromWire, placesInCountry } from '../page/daemon/weather.js';

const settle = async () => { for (let i = 0; i < 10; i++) await new Promise((r) => setImmediate(r)); };
const NOW = 1_800_000_000;
const lyon = { name: 'Lyon', region: 'Rhône', country: 'France', latitude: 45.75, longitude: 4.85 };
const forecast = {
  current: { temperature_2m: 12.3, weather_code: 2, is_day: 0 },
  daily: { time: ['2026-12-26', '2026-12-27'], weather_code: [3, null], temperature_2m_max: [14, 15], temperature_2m_min: [5, 6] },
};
const found = (name, more = {}) => ({ name, latitude: 1, longitude: 2, country_code: 'US', country: 'United States', admin1: 'Ohio', population: 5, ...more });

function world({ config, answer = () => forecast } = {}) {
  const w = { sent: [], asked: [], now: NOW, files: new Map(), listeners: {} };
  if (config !== undefined) w.files.set('/config/config.json', typeof config === 'string' ? config : JSON.stringify(config));
  w.fetch = async (url) => {
    w.asked.push(url);
    const body = answer(url);
    if (body instanceof Error) throw body;
    return { ok: true, status: 200, text: async () => JSON.stringify(body) };
  };
  w.weather = create({
    send: (m) => w.sent.push(m),
    store: { files: { read: (p) => w.files.get(p) ?? null, write: (p, t) => { w.files.set(p, t); }, list: () => [] } },
    on: (name, fn) => { w.listeners[name] = fn; },
    emit: () => {},
    env: { window: { setInterval: (fn) => { w.tick = fn; return 1; }, clearInterval: () => { w.tick = null; } }, fetch: w.fetch, now: () => w.now * 1000 },
  });
  w.ask = async (action, more = {}) => { w.weather.handle({ type: 'weather', action, ...more }); await settle(); };
  w.config = () => JSON.parse(w.files.get('/config/config.json'));
  w.cache = () => JSON.parse(w.files.get('/config/weather.json'));
  return w;
}

test('a town search answers with places, the biggest first', async () => {
  const w = world({ answer: () => ({ results: [found('Small'), found('Big', { population: 900, admin1: undefined })] }) });
  await w.ask('search', { name: ' São Paulo ', country: 'br' });
  assert.equal(w.asked[0], 'https://geocoding-api.open-meteo.com/v1/search?name=S%C3%A3o%20Paulo&count=20&language=en&format=json&countryCode=BR');
  assert.deepEqual(w.sent, [{ type: 'weatherPlaces', places: [
    { name: 'Big', region: '', country: 'United States', latitude: 1, longitude: 2 },
    { name: 'Small', region: 'Ohio', country: 'United States', latitude: 1, longitude: 2 }] }]);
});

test('"Columbus Ohio" finds the town and prefers the state', async () => {
  const w = world({ answer: (url) => (/name=Columbus&/.test(url) ? { results: [found('Columbus', { admin1: 'Georgia', population: 99 }), found('Columbus')] } : {}) });
  await w.ask('search', { name: 'Columbus, ohio' });
  assert.deepEqual(w.sent[0].places.map((p) => p.region), ['Ohio']);
});

test('a failed search says what to do, without technical text', async () => {
  const w = world({ answer: () => new Error('Failed to fetch') });
  await w.ask('search', { name: 'x' });
  await w.ask('search', { name: 'Paris' });
  assert.deepEqual(w.sent, [
    { type: 'notice', message: 'The place could not be found: type at least two letters of the place.' },
    { type: 'notice', message: 'The place could not be found: check your connection and try again.' }]);
  for (const body of ['<html>', { results: 'x' }, null]) {
    const odd = world({ answer: () => body });
    await odd.ask('search', { name: 'Paris' });
    assert.deepEqual(odd.sent, [{ type: 'notice', message: 'The place could not be found: check your connection and try again.' }]);
  }
  await assert.rejects(placesInCountry('BE', null, async () => { throw new Error('signal timed out'); }), { message: 'check your connection and try again' });
});

test('choosing a place keeps the other settings and fetches the forecast', async () => {
  const w = world({ config: { textScale: 1.2, temperatureUnit: 'celsius' } });
  await w.ask('set', { place: lyon });
  assert.deepEqual(w.config(), { textScale: 1.2, temperatureUnit: 'celsius', weather: { name: 'Lyon, Rhône, France', latitude: 45.75, longitude: 4.85 } });
  assert.equal(w.asked[0], 'https://api.open-meteo.com/v1/forecast?latitude=45.7500&longitude=4.8500&current=temperature_2m,weather_code,is_day&daily=weather_code,temperature_2m_max,temperature_2m_min&forecast_days=5&timezone=auto&temperature_unit=celsius');
  assert.deepEqual(w.cache(), {
    schema: 1, place: w.config().weather, unit: 'celsius', lastAttempt: NOW, fetchedAt: NOW,
    forecast: { temperature: 12.3, code: 2, night: true, days: [{ date: '2026-12-26', code: 3, high: 14, low: 5 }] } });
  assert.deepEqual(w.sent, Array(2).fill({ type: 'configChanged', what: 'config' }));
});

test('changing the unit asks again; the default is Fahrenheit', async () => {
  const w = world();
  await w.ask('set', { place: lyon });
  assert.match(w.asked[0], /temperature_unit=fahrenheit$/);
  await w.ask('unit', { unit: 'celsius' });
  assert.equal(w.cache().unit, 'celsius');
});

test('at most one forecast each 30 minutes, and a failure keeps the old one', async () => {
  let down = false;
  const w = world({ answer: () => (down ? new Error('down') : forecast) });
  await w.ask('set', { place: lyon });
  w.weather.start();
  w.now += 29 * 60;
  w.tick(); await settle();
  assert.equal(w.asked.length, 1);
  down = true;
  w.now += 60;
  w.tick(); await settle();
  assert.equal(w.asked.length, 2);
  assert.equal(w.cache().fetchedAt, NOW);
  assert.equal(w.cache().lastAttempt, NOW + 1800);
  assert.equal(w.cache().forecast.temperature, 12.3);
});

test('without any answer yet it tries again after five minutes', async () => {
  const w = world({ answer: () => new Error('down') });
  await w.ask('set', { place: lyon });
  assert.equal('forecast' in w.cache(), false);
  w.weather.start();
  w.now += 299;
  w.tick(); await settle();
  assert.equal(w.asked.length, 1);
  w.now += 1;
  w.tick(); await settle();
  assert.equal(w.asked.length, 2);
});

test('nothing is asked without a town or while the page is hidden', async () => {
  const none = world();
  none.weather.start(); await settle();
  assert.equal(none.asked.length, 0);
  const w = world({ config: { weather: placeFromWire(lyon) } });
  w.listeners.visible(false);
  w.weather.start(); await settle();
  assert.equal(w.asked.length, 0);
  w.listeners.visible(true); await settle();
  assert.equal(w.asked.length, 1);
});

test('a place chosen while the old one is fetched wins', async () => {
  const w = world();
  w.weather.handle({ type: 'weather', action: 'set', place: lyon });
  await w.ask('set', { place: { ...lyon, name: 'Nice', region: '' } });
  assert.equal(w.cache().place.name, 'Nice, France');
});

test('settings that do not read are not written over', async () => {
  const w = world({ config: '{broken' });
  await w.ask('set', { place: lyon });
  assert.equal(w.files.get('/config/config.json'), '{broken');
  assert.equal(w.sent[0].message, 'The settings could not be saved. Reload the page and try again.');
});

test('the setup lists: countries and their towns', async () => {
  assert.deepEqual(countries()[0], { code: 'AR', name: 'Argentina' });
  assert.equal(countries().length, 27);
  const w = world({ answer: (url) => ({ results: [found(decodeURIComponent(/name=([^&]*)/.exec(url)[1]), { country_code: 'BE' })] }) });
  const towns = await placesInCountry('be', null, w.fetch);
  assert.deepEqual(towns.map((t) => t.name), ['Brussels', 'Antwerp', 'Ghent', 'Charleroi', 'Liège', 'Bruges']);
  await assert.rejects(placesInCountry('XX', null, w.fetch), { message: 'there is no list of towns for XX; search for the town by name' });
});
