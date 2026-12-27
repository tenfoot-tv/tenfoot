// The weather: towns, and the forecast kept in weather.json, which the interface reads.
// The same requests, times and sentences as `crates/core/src/weather.rs`.

const CONFIG = '/config/config.json';
const CACHE = '/config/weather.json';
const REFRESH_EVERY_SECS = 30 * 60;
const RETRY_WITHOUT_DATA_SECS = 5 * 60;
const LOOK_EVERY_MS = 60 * 1000;
const TIMEOUT_MS = 15000;
const FORECAST_DAYS = 5;

// Code, country, larger towns (looked up by name, so there are no coordinates here).
const COUNTRIES = [
  ['AR', 'Argentina', ['Buenos Aires', 'Córdoba', 'Rosario', 'Mendoza', 'La Plata', 'Mar del Plata']],
  ['AU', 'Australia', ['Sydney', 'Melbourne', 'Brisbane', 'Perth', 'Adelaide', 'Canberra', 'Hobart', 'Darwin']],
  ['AT', 'Austria', ['Vienna', 'Graz', 'Linz', 'Salzburg', 'Innsbruck']],
  ['BE', 'Belgium', ['Brussels', 'Antwerp', 'Ghent', 'Charleroi', 'Liège', 'Bruges']],
  ['BR', 'Brazil', ['São Paulo', 'Rio de Janeiro', 'Brasília', 'Salvador', 'Fortaleza', 'Belo Horizonte']],
  ['CA', 'Canada', ['Toronto', 'Montreal', 'Vancouver', 'Calgary', 'Edmonton', 'Ottawa', 'Winnipeg', 'Quebec City', 'Halifax']],
  ['DK', 'Denmark', ['Copenhagen', 'Aarhus', 'Odense', 'Aalborg']],
  ['FI', 'Finland', ['Helsinki', 'Espoo', 'Tampere', 'Turku', 'Oulu']],
  ['FR', 'France', ['Paris', 'Marseille', 'Lyon', 'Toulouse', 'Nice', 'Nantes', 'Strasbourg', 'Bordeaux', 'Lille']],
  ['DE', 'Germany', ['Berlin', 'Hamburg', 'Munich', 'Cologne', 'Frankfurt', 'Stuttgart', 'Düsseldorf', 'Leipzig']],
  ['GR', 'Greece', ['Athens', 'Thessaloniki', 'Patras', 'Heraklion']],
  ['IN', 'India', ['Mumbai', 'Delhi', 'Bengaluru', 'Hyderabad', 'Chennai', 'Kolkata', 'Pune', 'Ahmedabad']],
  ['IE', 'Ireland', ['Dublin', 'Cork', 'Limerick', 'Galway', 'Waterford']],
  ['IT', 'Italy', ['Rome', 'Milan', 'Naples', 'Turin', 'Palermo', 'Genoa', 'Bologna', 'Florence']],
  ['JP', 'Japan', ['Tokyo', 'Yokohama', 'Osaka', 'Nagoya', 'Sapporo', 'Fukuoka', 'Kobe', 'Kyoto']],
  ['MX', 'Mexico', ['Mexico City', 'Guadalajara', 'Monterrey', 'Puebla', 'Tijuana', 'Mérida']],
  ['NL', 'Netherlands', ['Amsterdam', 'Rotterdam', 'The Hague', 'Utrecht', 'Eindhoven', 'Groningen']],
  ['NZ', 'New Zealand', ['Auckland', 'Wellington', 'Christchurch', 'Hamilton', 'Dunedin']],
  ['NO', 'Norway', ['Oslo', 'Bergen', 'Trondheim', 'Stavanger', 'Tromsø']],
  ['PL', 'Poland', ['Warsaw', 'Kraków', 'Łódź', 'Wrocław', 'Poznań', 'Gdańsk']],
  ['PT', 'Portugal', ['Lisbon', 'Porto', 'Braga', 'Coimbra', 'Faro']],
  ['ZA', 'South Africa', ['Johannesburg', 'Cape Town', 'Durban', 'Pretoria', 'Port Elizabeth']],
  ['ES', 'Spain', ['Madrid', 'Barcelona', 'Valencia', 'Seville', 'Zaragoza', 'Málaga', 'Bilbao']],
  ['SE', 'Sweden', ['Stockholm', 'Gothenburg', 'Malmö', 'Uppsala', 'Umeå']],
  ['CH', 'Switzerland', ['Zurich', 'Geneva', 'Basel', 'Bern', 'Lausanne', 'Lugano']],
  ['GB', 'United Kingdom', ['London', 'Birmingham', 'Manchester', 'Glasgow', 'Leeds', 'Liverpool', 'Edinburgh', 'Bristol', 'Cardiff', 'Belfast']],
  ['US', 'United States', ['New York', 'Los Angeles', 'Chicago', 'Houston', 'Phoenix', 'Philadelphia', 'San Antonio', 'San Diego', 'Dallas', 'Jacksonville', 'Seattle', 'Denver', 'Boston', 'Atlanta', 'Miami', 'Minneapolis']],
];

const encode = (text) =>
  encodeURIComponent(text).replace(/[!'()*]/g, (c) => `%${c.charCodeAt(0).toString(16).toUpperCase()}`);
const letters = (text) => Array.from(text).length;
const isNumber = (value) => typeof value === 'number' && Number.isFinite(value);

// Ends "The place could not be found: ..." and "The towns could not be loaded: ...".
const NO_ANSWER = 'check your connection and try again';

async function getJson(url, fetch) {
  try {
    const response = await fetch(url, { signal: AbortSignal.timeout(TIMEOUT_MS), referrerPolicy: 'no-referrer' });
    if (response.ok) return JSON.parse(await response.text());
  } catch { /* the reason is technical; people get what to do */ }
  throw new Error(NO_ANSWER);
}

// ----- towns

export const countries = () => COUNTRIES.map(([code, name]) => ({ code, name }));

/** The place config.json keeps: "Name, Region, Country". */
export function placeFromWire(place) {
  const more = [place.region, place.country].filter((part) => part && part !== place.name);
  return { name: [place.name, ...more].join(', '), latitude: place.latitude, longitude: place.longitude };
}

const toWire = (p) => ({
  name: p.name, region: p.admin1 ?? '', country: p.country ?? '', latitude: p.latitude, longitude: p.longitude,
});

async function askPlaces(name, country, fetch) {
  let url = `https://geocoding-api.open-meteo.com/v1/search?name=${encode(name.trim())}&count=20&language=en&format=json`;
  if (/^[a-z]{2}$/i.test(country ?? '')) url += `&countryCode=${country.toUpperCase()}`;
  const answer = await getJson(url, fetch);
  const list = answer?.results ?? [];
  if (!answer || typeof answer !== 'object' || !Array.isArray(list)) throw new Error(NO_ANSWER);
  return list.sort((a, b) => (b.population ?? 0) - (a.population ?? 0));
}

// "Columbus, OH" and "Columbus Ohio": the town, and the rest.
function splitTown(name) {
  const text = name.trim();
  const at = text.includes(',') ? text.indexOf(',') : text.lastIndexOf(' ');
  if (at < 0) return null;
  const [town, rest] = [text.slice(0, at).trim(), text.slice(at + 1).trim()];
  return letters(town) >= 2 && rest ? [town, rest.toLowerCase()] : null;
}

async function searchPlaces(name, country, fetch) {
  if (letters(name.trim()) < 2) throw new Error('type at least two letters of the place');
  const found = await askPlaces(name, country, fetch);
  const split = found.length ? null : splitTown(name);
  if (!split) return found;
  const [town, rest] = split;
  const all = await askPlaces(town, country, fetch);
  const matching = all.filter((p) => [p.admin1, p.country].some((f) => f?.toLowerCase().startsWith(rest)));
  return matching.length ? matching : all;
}

/** A country's larger towns, or the places matching `name` there (the setup's `weatherPlaces`). */
export async function placesInCountry(country, name, fetch) {
  const code = country.toUpperCase();
  if (name?.trim()) return (await searchPlaces(name, code, fetch)).map(toWire);
  const entry = COUNTRIES.find(([c]) => c === code);
  if (!entry) throw new Error(`there is no list of towns for ${country}; search for the town by name`);
  const answers = await Promise.allSettled(entry[2].map((town) => searchPlaces(town, code, fetch)));
  const towns = answers.flatMap((a) => a.value?.find((p) => p.country_code === code) ?? []).map(toWire);
  const failure = answers.findLast((a) => a.status === 'rejected');
  if (!towns.length && failure) throw failure.reason;
  return towns;
}

// ----- the forecast

function forecastUrl(place, unit) {
  return `https://api.open-meteo.com/v1/forecast?latitude=${place.latitude.toFixed(4)}&longitude=${place.longitude.toFixed(4)}`
    + '&current=temperature_2m,weather_code,is_day&daily=weather_code,temperature_2m_max,temperature_2m_min'
    + `&forecast_days=${FORECAST_DAYS}&timezone=auto&temperature_unit=${unit}`;
}

function parseForecast({ current, daily }) {
  if (!isNumber(current?.temperature_2m)) throw new Error('the weather answer has no temperature');
  const days = daily.time
    .map((date, i) => ({ date, code: daily.weather_code[i], high: daily.temperature_2m_max[i], low: daily.temperature_2m_min[i] }))
    .filter((d) => isNumber(d.code) && isNumber(d.high) && isNumber(d.low))
    .slice(0, FORECAST_DAYS);
  if (!days.length) throw new Error('the weather answer has no forecast days');
  return { temperature: current.temperature_2m, code: current.weather_code ?? 3, night: current.is_day === 0, days };
}

const isFor = (cache, place, unit) => cache?.unit === unit && cache.place?.name === place.name
  && cache.place.latitude === place.latitude && cache.place.longitude === place.longitude;

function isDue(cache, place, unit, now) {
  if (!isFor(cache, place, unit)) return true;
  return now - cache.lastAttempt >= (cache.forecast ? REFRESH_EVERY_SECS : RETRY_WITHOUT_DATA_SECS);
}

export function create(ctx) {
  const { env } = ctx;
  const { files } = ctx.store;
  const fetch = (...request) => {
    const { fetch: ask } = env;
    return ask(...request);
  };
  let visible = true;
  let busy = false;
  let again = false;
  let timer = null;

  const notice = (message) => ctx.send({ type: 'notice', message });
  const tell = () => ctx.send({ type: 'configChanged', what: 'config' });
  const seconds = () => Math.floor(env.now() / 1000);

  function wanted() {
    const config = JSON.parse(files.read(CONFIG) ?? '{}');
    return { place: config.weather, unit: config.temperatureUnit ?? 'fahrenheit' };
  }

  function readCache() {
    try {
      return JSON.parse(files.read(CACHE));
    } catch {
      return null;
    }
  }

  async function refreshOnce() {
    const { place, unit } = wanted();
    if (!place || !isDue(readCache(), place, unit, seconds())) return;
    let forecast = null;
    try {
      forecast = parseForecast(await getJson(forecastUrl(place, unit), fetch));
    } catch { /* the old forecast stays */ }
    const latest = wanted();
    if (!latest.place || !isFor(latest, place, unit)) {
      again = true;
      return;
    }
    const now = seconds();
    const cache = { schema: 1, place, unit, lastAttempt: now };
    const old = readCache();
    if (forecast) Object.assign(cache, { fetchedAt: now, forecast });
    else if (isFor(old, place, unit) && old.forecast) Object.assign(cache, { fetchedAt: old.fetchedAt, forecast: old.forecast });
    files.write(CACHE, JSON.stringify(cache, null, 2));
    tell();
  }

  async function refresh() {
    if (!visible) return;
    if (busy) {
      again = true;
      return;
    }
    busy = true;
    try {
      do {
        again = false;
        await refreshOnce();
      } while (again);
    } catch { /* settings that do not read: nothing to ask for */ } finally {
      busy = false;
    }
  }

  function save(change) {
    try {
      const config = JSON.parse(files.read(CONFIG) ?? '{}');
      files.write(CONFIG, JSON.stringify({ ...config, ...change }, null, 2));
    } catch {
      return notice('The settings could not be saved. Reload the page and try again.');
    }
    tell();
    return refresh();
  }

  async function search({ name, country }) {
    try {
      ctx.send({ type: 'weatherPlaces', places: (await searchPlaces(name, country, fetch)).map(toWire) });
    } catch (why) {
      notice(`The place could not be found: ${why.message}.`);
    }
  }

  ctx.on('visible', (now) => {
    visible = now;
    refresh();
  });

  return {
    handles: ['weather'],
    handle(message) {
      switch (message.action) {
        case 'search': return search(message);
        case 'set': return save({ weather: placeFromWire(message.place) });
        case 'unit': return save({ temperatureUnit: message.unit });
      }
    },
    start() {
      // Each minute, so a town chosen in the setup gets its weather soon; a
      // request goes out only when one is due.
      timer = env.window.setInterval(refresh, LOOK_EVERY_MS);
      refresh();
    },
    stop() {
      env.window.clearInterval(timer);
    },
  };
}
