// Builds the browser version: node launcher/web/build.mjs
// 1. compiles the interface to WebAssembly, 2. makes its JavaScript side in page/pkg,
// 3. copies the bundled files into page/ and lists them, 4. puts the finished page in dist/.
// With --page it skips 1 and 2 and uses the page/pkg that is there.

import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { cpSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { dirname, join, relative, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, "..", "..");
const page = join(here, "page");
const dist = join(here, "dist");
const TARGET = "wasm32-unknown-unknown";
const PROFILE = "web"; // in the workspace's Cargo.toml

// From the repository to page/assets, where the interface reads them as /assets/...
const ASSETS = [
  ["resources/catalog.json", "catalog.json"],
  ["resources/icons", "icons", ".svg"],
  ["resources/logos/simple-icons.tsv.gz", "logos/simple-icons.tsv.gz"],
  ["themes/default/wallpapers", "themes/default/wallpapers", ".jpg"],
];
// The websites' own icons, found once by crates/core/examples/site_icons.rs and kept here (not in the repository).
// Delete the folder to find them again.
const SITE_ICONS = join(here, "site-icons");
const FONTS = ["atkinson-450.ttf", "OFL-atkinson-hyperlegible-next.txt"];

function stop(what, fix) {
  console.error(`MISSING: ${what}  How to fix: ${fix}`);
  process.exit(1);
}

function run(program, args) {
  console.log(`${program} ${args.join(" ")}`);
  execFileSync(program, args, { cwd: root, stdio: "inherit" });
}

/** Every file below a folder, as paths from it with forward slashes. */
function filesIn(folder) {
  return readdirSync(folder, { recursive: true })
    .map(String)
    .filter((name) => statSync(join(folder, name)).isFile())
    .map((name) => name.split(sep).join("/"))
    .sort();
}

function bindgenVersion() {
  try {
    return execFileSync("wasm-bindgen", ["--version"], { encoding: "utf8" }).trim().split(" ").pop();
  } catch {
    return null;
  }
}

function compile() {
  const wanted = /^wasm-bindgen = "=([\d.]+)"$/m.exec(readFileSync(join(here, "Cargo.toml"), "utf8"))[1];
  if (bindgenVersion() !== wanted) {
    stop(`wasm-bindgen ${wanted}`, `cargo install wasm-bindgen-cli --version ${wanted} --locked`);
  }
  run("cargo", ["build", "-p", "tenfoot-web", "--lib", "--target", TARGET, "--profile", PROFILE]);
  const target = resolve(root, process.env.CARGO_TARGET_DIR ?? "target");
  const wasm = join(target, TARGET, PROFILE, "tenfoot_web.wasm");
  if (!existsSync(wasm)) stop(relative(root, wasm), "look at what cargo printed above");
  const pkg = join(page, "pkg");
  rmSync(pkg, { recursive: true, force: true });
  run("wasm-bindgen", [
    "--target", "web", "--no-typescript", "--remove-name-section", "--remove-producers-section",
    "--out-dir", pkg, wasm,
  ]);
}

function findSiteIcons() {
  if (existsSync(join(SITE_ICONS, "index.json"))) return;
  try {
    run("cargo", ["run", "-p", "launcher-core", "--example", "site_icons", "--", SITE_ICONS]);
  } catch {
    console.warn("The websites' own icons could not be fetched: the tiles show plain logos.");
  }
}

function copyBundled() {
  const assets = join(page, "assets");
  rmSync(assets, { recursive: true, force: true });
  findSiteIcons();
  if (existsSync(join(SITE_ICONS, "index.json"))) cpSync(SITE_ICONS, join(assets, "site-icons"), { recursive: true });
  for (const [from, to, ending] of ASSETS) {
    const source = join(root, from);
    if (!existsSync(source)) stop(from, "get the whole repository");
    const names = ending ? readdirSync(source).filter((name) => name.endsWith(ending)) : [""];
    for (const name of names) {
      const target = join(assets, to, name);
      mkdirSync(dirname(target), { recursive: true });
      cpSync(join(source, name), target);
    }
  }
  writeFileSync(join(page, "assets.json"), `${JSON.stringify(filesIn(assets))}\n`);

  mkdirSync(join(page, "fonts"), { recursive: true });
  for (const name of FONTS) cpSync(join(root, "site", "fonts", name), join(page, "fonts", name));
}

function finish() {
  rmSync(dist, { recursive: true, force: true });
  cpSync(page, dist, { recursive: true });
  // sw.js never lists itself: the browser looks after that file.
  const list = filesIn(dist)
    .filter((url) => url !== "sw.js")
    .map((url) => ({ url, hash: createHash("sha256").update(readFileSync(join(dist, url))).digest("hex").slice(0, 16) }));
  const worker = readFileSync(join(page, "sw.js"), "utf8");
  if (worker.split("/* PRECACHE */").length !== 2) stop("one /* PRECACHE */ in page/sw.js", "put it back in its list");
  const entries = list.map((file) => JSON.stringify(file)).join(",\n  ");
  writeFileSync(join(dist, "sw.js"), worker.replace("/* PRECACHE */", () => `\n  ${entries},\n`));

  const size = list.reduce((sum, { url }) => sum + statSync(join(dist, url)).size, 0);
  console.log(`${list.length} files, ${(size / 1e6).toFixed(1)} MB in ${relative(root, dist)}`);
}

if (!process.argv.includes("--page")) compile();
else if (!existsSync(join(page, "pkg", "tenfoot_web.js"))) stop("page/pkg", "run this once without --page");
copyBundled();
finish();
