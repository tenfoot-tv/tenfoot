#!/usr/bin/env node
// A whole release with one command, on the maintainer's build PC (docs/releasing.md):
//
//   node scripts/release.mjs          check, build everything, sign, publish
//   node scripts/release.mjs build    check and build only; no key is needed
//   node scripts/release.mjs try      everything with throwaway keys and a pretend GitHub; publishes nothing
//
// It stops at the first thing that goes wrong, and nothing is published before
// the maintainer types yes. Started again, it goes on where it stopped: what
// was finished for the same commit is not done twice. The signing programs ask
// for the passwords themselves; this script never sees one.
import { spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import * as fs from "node:fs";
import { homedir } from "node:os";
import { basename, delimiter, dirname, join, resolve } from "node:path";
import { createInterface } from "node:readline/promises";
import { fileURLToPath } from "node:url";

const root = resolve(fileURLToPath(new URL("..", import.meta.url)));
const mode = process.argv[2] ?? "publish";
const trying = mode === "try";
const REPO = "tenfoot-tv/tenfoot";
/** The certificate of the app TVs already have. Android refuses an update signed with another key. */
const ANDROID_CERTIFICATE = "64ac363e8e91e1f8496daac551c2a1ea3d17d3da581eb0600121addca713dfc9";
/** Builds stop before the disk is this full, in GB. */
const DISK_START = 40;
const DISK_STOP = 8;

function stop(what, how) {
  console.error(`\nSTOPPED: ${what}\n  How to fix: ${how}\n  Nothing was published. Start the same command again to go on from here.`);
  process.exit(1);
}
const env = (name, or) => process.env[name] ?? or;
const read = (path) => fs.readFileSync(path, "utf8");
const sha256 = (path) => createHash("sha256").update(fs.readFileSync(path)).digest("hex");
const freeGb = () => {
  const disk = fs.statfsSync(root);
  return (disk.bavail * disk.bsize) / 2 ** 30;
};
/** A quick question to a program; its answer, or null when it failed. */
function ask(program, args, more = {}) {
  const ran = spawnSync(program, args, { cwd: root, encoding: "utf8", maxBuffer: 2 ** 28, ...more });
  return ran.status === 0 ? ran.stdout.trim() : null;
}
const git = (...args) => ask("git", args) ?? stop(`git ${args[0]} did not work`, "run it by hand to see why");
/** GitHub, or in a try the program named in TENFOOT_PRETEND_GITHUB. */
const github = trying ? [process.execPath, [env("TENFOOT_PRETEND_GITHUB", "")]] : ["gh", []];
const gh = (...args) => ask(github[0], [...github[1], ...args]);

// ----- what is being released ------------------------------------------------

if (!["publish", "build", "try"].includes(mode)) stop(`there is no "${mode}"`, "leave it out, or use build or try");
if (process.platform !== "win32") stop("this is not Windows", "the installer is built on a Windows PC");
const versionIn = (path) => read(join(root, path)).match(/^\s*"?version"?\s*[=:]\s*"(\d+\.\d+\.\d+)"/m)?.[1];
const version = versionIn("crates/launcherd/Cargo.toml");
for (const path of ["crates/core/Cargo.toml", "launcher/slint/Cargo.toml", "launcher/android/Cargo.toml", "package.json"]) {
  if (versionIn(path) !== version) stop(`${path} says ${versionIn(path)}, launcherd ${version}`, "make them the same");
}
const commit = git("rev-parse", "HEAD");
if (git("status", "--porcelain", "--untracked-files=no") !== "") stop("there are changes that are not committed", "commit or undo them");
const tag = `v${version}`;
const section = read(join(root, "CHANGELOG.md")).split(/^## /m).find((part) => part.startsWith(`${version} `));
const dated = section?.match(/^\S+ \(\d{1,2} \w+ \d{4}\)/);
if (!section || (mode === "publish" && !dated)) {
  stop(`CHANGELOG.md has no "## ${version} (date)"`, "write it and commit it to main");
}
if (mode !== "build") {
  if (gh("auth", "status") === null) stop("GitHub does not know you here", "run: gh auth login");
  if (gh("api", `repos/${REPO}/git/ref/tags/${tag}`) !== null) {
    stop(`${version} is published already`, "nothing to do, unless main should have a newer version");
  }
}
if (mode === "publish") git("fetch", "-q", "origin", "main");
if (mode === "publish" && spawnSync("git", ["merge-base", "--is-ancestor", commit, "origin/main"], { cwd: root }).status !== 0) {
  stop("this version is not in main yet", "merge it first");
}

// ----- what this PC needs ----------------------------------------------------

const need = (path, what, how) => (path && fs.existsSync(path) ? path : stop(`MISSING: ${what} (${path})`, how));
const newest = (dir) => {
  const names = fs.existsSync(dir) ? fs.readdirSync(dir) : [];
  return join(dir, names.sort((a, b) => a.localeCompare(b, "en", { numeric: true })).at(-1) ?? "");
};
/** A variable can still name a folder that is long gone. */
const there = (name, or) => (fs.existsSync(env(name, "")) ? process.env[name] : or);
// The tools folder belongs to the main checkout, which every worktree shares.
const main = dirname(resolve(root, git("rev-parse", "--git-common-dir")));
const toolsFolder = env("TENFOOT_TOOLS", join(main, ".tools"));
const nsis = need(join(toolsFolder, "nsis-3.13"), "NSIS", "run installer\\get-nsis.ps1");
const java = need(there("JAVA_HOME", "C:\\Program Files\\Android\\Android Studio\\jbr"), "a JDK, 17 or newer", "set JAVA_HOME");
const sdk = need(there("ANDROID_HOME", join(env("LOCALAPPDATA", ""), "Android\\Sdk")), "the Android SDK", "set ANDROID_HOME");
const apksigner = need(join(newest(join(sdk, "build-tools")), "apksigner.bat"), "apksigner", "install the SDK's build-tools");
const gradles = join(homedir(), ".gradle/wrapper/dists");
const unpacked = newest(join(gradles, fs.existsSync(gradles) ? (fs.readdirSync(gradles).filter((n) => /^gradle-9/.test(n)).sort().at(-1) ?? "") : ""));
const gradle = need(env("GRADLE", ask("where", ["gradle.bat"])?.split(/\r?\n/)[0] ?? join(newestFolder(unpacked), "bin/gradle.bat")), "Gradle 9", "set GRADLE to its gradle.bat");
const linux = env("TENFOOT_WSL", "Ubuntu");
if (ask("wsl", ["-d", linux, "--", "true"]) === null) stop(`MISSING: ${linux} inside Windows`, "wsl --list, then set TENFOOT_WSL");

const androidKey = env("TENFOOT_ANDROID_KEY", trying ? "" : join(homedir(), "tenfoot-android.keystore"));
const releaseKey = env("TENFOOT_RELEASE_KEY", trying ? "" : join(homedir(), "tenfoot-release-key\\tenfoot-release.key"));
const minisign = env("MINISIGN", join(toolsFolder, "minisign-dl\\x\\minisign-win64\\x86_64\\minisign.exe"));
if (mode !== "build") {
  // Now, not after an hour of building.
  need(androidKey, "the Android key", "docs/releasing.md, \"The Android key, once\"");
  need(releaseKey, "the release key", "docs/releasing.md, \"Once: make the release key\"");
  need(minisign, "minisign", "docs/releasing.md, \"Once: make the release key\"");
}
const verifyWith = trying ? ["--key", need(env("TENFOOT_RELEASE_PUB", ""), "the throwaway public key", "set TENFOOT_RELEASE_PUB")] : [];

function newestFolder(dir) {
  const names = fs.existsSync(dir) ? fs.readdirSync(dir).filter((n) => fs.statSync(join(dir, n)).isDirectory()) : [];
  return join(dir, names.sort().at(-1) ?? "");
}

// ----- what is done already --------------------------------------------------

const out = env("TENFOOT_RELEASE_OUT", join(homedir(), `tenfoot-release-${version}${trying ? "-try" : ""}`));
const parts = join(out, "do-not-publish");
fs.mkdirSync(join(parts, "logs"), { recursive: true });
const stateFile = join(parts, "state.json");
let done = fs.existsSync(stateFile) ? JSON.parse(read(stateFile)) : {};
if (done.commit !== commit) done = { commit, steps: {} };
const save = () => fs.writeFileSync(stateFile, JSON.stringify(done, null, 2));
/** Finished for this commit, with every file still as it was made. */
const finished = (step) => {
  const files = done.steps[step];
  return files && Object.entries(files).every(([f, sum]) => fs.existsSync(join(out, f)) && sha256(join(out, f)) === sum);
};
const finish = (step, files = []) => {
  done.steps[step] = Object.fromEntries(files.map((f) => [f, sha256(join(out, f))]));
  save();
};

/** Runs a long step with its words in a log file, and says now and then that it is still going. */
function long(step, title, program, args, more = {}, input = null) {
  const log = join(parts, "logs", `${step}.log`);
  const started = Date.now();
  const minutes = () => Math.round((Date.now() - started) / 60_000);
  console.log(`\n${title}`);
  const file = fs.openSync(log, "w");
  const shell = /\.(bat|cmd)$/i.test(program) || program === "npm";
  // Quoted, npm.cmd would look for itself in this folder.
  const name = program === "npm" ? program : `"${program}"`;
  const quoted = shell ? [`${name} ${args.map((a) => `"${a}"`).join(" ")}`] : [program, args];
  const child = spawn(...quoted, { cwd: root, shell, stdio: [input === null ? "ignore" : "pipe", file, file], env: { ...process.env, ...more } });
  if (input !== null) child.stdin.end(input);
  return new Promise((over) => {
    let full = false;
    const watch = setInterval(() => {
      if (freeGb() > DISK_STOP || full) return;
      full = true;
      spawnSync("taskkill", ["/T", "/F", "/PID", String(child.pid)]);
    }, 5_000);
    const say = setInterval(() => console.log(`  still going, ${minutes()} min`), 5 * 60_000);
    const end = (code, error) => {
      clearInterval(watch);
      clearInterval(say);
      fs.closeSync(file);
      if (code === 0 && !full) {
        console.log(`  done, ${minutes()} min`);
        return over();
      }
      const last = read(log).split(/\r?\n/).filter(Boolean).slice(-15).join("\n");
      console.error(`\n${last}\n`);
      if (full) stop(`the disk is nearly full (${Math.floor(freeGb())} GB free)`, "free some space");
      stop(`${title} (${error ?? `exit ${code}`})`, `the whole story is in ${log}`);
    };
    child.on("error", (e) => end(1, e.message));
    child.on("exit", (code) => end(code ?? 1));
  });
}
/** Copies a finished file into the release folder. */
const bring = (from, name) => {
  need(from, basename(from), "the build above did not make it; see its log");
  fs.copyFileSync(from, join(out, name));
};

// ----- check and build -------------------------------------------------------

const installer = `Tenfoot-Setup-${version}.exe`;
const deb = `tenfoot_${version}_amd64.deb`;
const tv = `tenfoot_${version}_android.apk`;
const phone = `tenfoot-remote_${version}_phone.apk`;
const unsigned = { [tv]: "do-not-publish/tv-unsigned.apk", [phone]: "do-not-publish/phone-unsigned.apk" };
const plainManifest = "do-not-publish/manifest-unsigned.json";
const launcherctl = join(parts, "launcherctl.exe");

const steps = ["check", "windows", "linux", "tv", "phone"];
console.log(`Tenfoot ${version}, commit ${commit.slice(0, 8)}${trying ? " (a try: nothing is published)" : ""}`);
console.log(`Files: ${out}`);
const left = steps.filter((s) => !finished(s));
if (left.length > 0) {
  console.log(`To do first: ${left.join(", ")}.`);
  if (freeGb() < DISK_START) stop(`only ${Math.floor(freeGb())} GB free on this disk`, `the builds need ${DISK_START} GB for a while`);
  if (!fs.existsSync(join(root, "node_modules"))) await long("npm", "Getting the check's own tools", "npm", ["ci"]);
}
const cargo = { CARGO_INCREMENTAL: "0", CARGO_TARGET_DIR: join(root, "target") };
// No folder names of this PC in what people download.
const noNames = (...folders) => folders.map(([from, to]) => `--remap-path-prefix=${from}=${to}`).join(" ");
const here = noNames([join(homedir(), ".cargo"), "cargo"], [root, "tenfoot"]);

if (!finished("check")) {
  // Without debug information, or the tests' programs alone fill a disk.
  const small = { CARGO_PROFILE_DEV_DEBUG: "0", CARGO_PROFILE_TEST_DEBUG: "0", RUSTFLAGS: "-C target-feature=+crt-static -C link-arg=/DEBUG:NONE" };
  await long("check", "Full check (over an hour)", "npm", ["run", "check"], { ...cargo, ...small, CARGO_TARGET_DIR: join(root, "target/check") });
  // By far the largest build output, and nothing below uses it.
  fs.rmSync(join(root, "target/check"), { recursive: true, force: true });
  finish("check");
}
if (!finished("windows")) {
  const more = { ...cargo, RUSTFLAGS: `-C target-feature=+crt-static ${here}`, PATH: `${process.env.PATH}${delimiter}${nsis}` };
  await long("windows", "Windows: programs and installer", "npm", ["run", "dist", "--", "-TenfootOnly", "-Release"], more);
  bring(join(root, "dist", installer), installer);
  bring(join(root, "dist/tenfoot-update.json"), plainManifest);
  bring(join(root, "dist/tenfoot/launcherctl.exe"), "do-not-publish/launcherctl.exe");
  finish("windows", [installer, plainManifest, "do-not-publish/launcherctl.exe"]);
}
if (!finished("linux")) {
  const source = join(parts, "source.tar");
  const asLinux = (path) => `/mnt/${path[0].toLowerCase()}${path.slice(2).replaceAll("\\", "/")}`;
  git("-c", "core.autocrlf=false", "archive", "-o", source, commit);
  const script = `set -e
work=$HOME/.cache/tenfoot-release
rm -rf "$work/source" "$work/dist"; mkdir -p "$work/source"; cd "$work/source"
tar xf '${asLinux(source)}'
export TENFOOT_RELEASE=1 CARGO_INCREMENTAL=0 CARGO_TARGET_DIR="$work/target"
export RUSTFLAGS="--remap-path-prefix=$HOME/.cargo=cargo --remap-path-prefix=$work/source=tenfoot --remap-path-prefix=$work/target=target"
cargo build --release --locked -p tenfoot-ui -p launcherd </dev/null
sh installer/linux/build-deb.sh "$CARGO_TARGET_DIR/release" "$work/dist" </dev/null
cp "$work/dist/${deb}" '${asLinux(join(out, deb))}'
`;
  await long("linux", "Linux: programs and package", "wsl", ["-d", linux, "--", "bash", "-l"], {}, script);
  fs.rmSync(source);
  finish("linux", [deb]);
}
const android = { JAVA_HOME: java, ANDROID_HOME: sdk };
if (!finished("tv")) {
  const target = join(root, "target/android-build");
  await long("tv", "Android TV: the app", process.execPath, ["launcher/android/build.mjs", "aarch64", "--unsigned"], { ...cargo, ...android, CARGO_TARGET_DIR: target, RUSTFLAGS: here });
  bring(join(target, `android/aarch64/tenfoot_${version}_android-unsigned.apk`), unsigned[tv]);
  finish("tv", [unsigned[tv]]);
}
if (!finished("phone")) {
  await long("phone", "Android phone: the remote's app and its tests", gradle, ["--no-daemon", "-p", join(root, "phone/android"), "testDebugUnitTest", "assembleRelease"], android);
  bring(join(root, "phone/android/app/build/outputs/apk/release/app-release-unsigned.apk"), unsigned[phone]);
  finish("phone", [unsigned[phone]]);
}
const notes = read(join(root, "docs/release-notes.md")).replaceAll("{V}", version).replace("{NEW}", () => section.split(/\r?\n/).slice(1).join("\n").trim());
fs.writeFileSync(join(out, "NOTES.md"), notes);
if (mode === "build") {
  console.log("\nEverything is checked and built. Only signing and publishing are left.");
  process.exit(0);
}

// ----- sign ------------------------------------------------------------------

/** Runs a program the maintainer types a password into. A typing mistake gets two more goes. */
function signing(title, program, args, good) {
  for (let go = 1; go <= 3; go++) {
    console.log(`\n${title}`);
    const shell = /\.bat$/i.test(program);
    const quoted = shell ? [`"${program}" ${args.map((a) => `"${a}"`).join(" ")}`] : [program, args];
    const ran = spawnSync(...quoted, { cwd: out, shell, stdio: "inherit", env: { ...process.env, ...android } });
    if (ran.status === 0 && good()) return;
    console.log(go < 3 ? "That did not work. Once more:" : "");
  }
  stop("the file could not be signed", "check which key and password belong together; never send anyone a password");
}
const certificate = (file) => {
  const quoted = `"${apksigner}" verify --print-certs "${join(out, file)}"`;
  return ask(quoted, [], { shell: true, env: { ...process.env, ...android } })?.match(/certificate SHA-256 digest: ([0-9a-f]{64})/)?.[1];
};
const rightKey = (file) => {
  const found = certificate(file);
  if (!found) return false;
  if (!trying && found !== ANDROID_CERTIFICATE) stop("that is not the key Tenfoot's Android apps are signed with", "use the first tenfoot-android.keystore; TVs refuse any other");
  return true;
};
const apks = Object.entries(unsigned);
if (!finished("signed apks")) {
  for (const [i, [file, from]] of apks.entries()) {
    const title = `ANDROID KEY, ${i + 1} of ${apks.length}: type its password (${file})`;
    signing(title, apksigner, ["sign", "--ks", androidKey, "--v4-signing-enabled", "false", "--out", join(out, file), join(out, from)], () => rightKey(file));
  }
  finish("signed apks", [tv, phone]);
}
const manifest = "tenfoot-update.json";
const signature = `${manifest}.minisig`;
/** Every file against the signed list, with the key built into Tenfoot. */
const verified = (dir) => {
  const said = ask(launcherctl, ["update", "verify", dir, ...verifyWith]);
  const all = [installer, deb, tv].every((file) => said?.split(/\r?\n/).some((line) => line.startsWith(`${file} `)));
  if (said && all) console.log(said);
  return Boolean(said) && all;
};
if (!finished("signed list") || !verified(out)) {
  fs.copyFileSync(join(out, plainManifest), join(out, manifest));
  for (const file of [deb, tv]) {
    const added = ask(process.execPath, ["installer/add-package.mjs", join(out, file), out]);
    if (added === null) stop(`${file} could not be put in the update list`, "run installer/add-package.mjs by hand to see why");
  }
  signing("RELEASE KEY: type its password", minisign, ["-S", "-m", manifest, "-x", signature, "-s", releaseKey], () => verified(out));
  finish("signed list", [installer, deb, tv, phone, manifest, signature]);
}

// ----- publish ---------------------------------------------------------------

const files = [installer, deb, tv, phone, manifest, signature];
const title = `Tenfoot ${version} (beta on Linux and Android TV)`;
const failed = (what) => stop(what, "check the internet connection and: gh auth status");
console.log("\nUploading a draft that only you can see…");
// A draft from an earlier start may hold older files.
if (gh("release", "view", tag, "-R", REPO, "--json", "isDraft", "--jq", ".isDraft") === "true") {
  if (gh("release", "delete", tag, "-R", REPO, "--yes") === null) failed("the old draft could not be replaced");
}
const create = ["release", "create", tag, ...files.map((f) => join(out, f)), "-R", REPO, "--target", commit, "--draft"];
if (gh(...create, "--title", title, "--notes-file", join(out, "NOTES.md")) === null) failed("the draft could not be uploaded");
const back = join(parts, "downloaded");
fs.rmSync(back, { recursive: true, force: true });
if (gh("release", "download", tag, "-R", REPO, "-D", back) === null) failed("the draft could not be downloaded again");
const same = files.every((f) => fs.existsSync(join(back, f)) && sha256(join(back, f)) === sha256(join(out, f)));
if (!same || !verified(back)) stop("what arrived on GitHub is not what was signed", "start again; the draft is replaced");
fs.rmSync(back, { recursive: true, force: true });

console.log(`\nThe draft is uploaded and checked. Everyone with Tenfoot is offered ${version} once you publish.`);
const line = createInterface({ input: process.stdin, output: process.stdout });
const closed = new Promise((over) => line.once("close", () => over("")));
const answer = await Promise.race([line.question("Type yes to publish it now: "), closed]);
line.close();
if (answer.trim().toLowerCase() !== "yes") {
  console.log("Not published. The draft waits on GitHub. Start the same command again to publish it.");
  process.exit(0);
}
if (gh("release", "edit", tag, "-R", REPO, "--draft=false", "--prerelease=false", "--latest") === null) failed("GitHub did not publish it");
console.log(`\nPUBLISHED: https://github.com/${REPO}/releases/tag/${tag}`);
if (trying) process.exit(0);

// What Tenfoot on every TV reads from now on.
let offered = false;
for (let go = 0; go < 12 && !offered; go++) {
  if (go > 0) await new Promise((over) => setTimeout(over, 5_000));
  const got = await fetch(`https://github.com/${REPO}/releases/latest/download/${manifest}`).then((r) => r.text()).catch(() => "");
  offered = got === read(join(out, manifest));
}
console.log(offered ? "TVs are offered it now." : "GitHub does not show it as the latest release yet. Look again in a few minutes.");
for (const folder of ["target/release", "target/android-build", "dist", "phone/android/build", "phone/android/app/build"]) {
  fs.rmSync(join(root, folder), { recursive: true, force: true });
}
ask("wsl", ["-d", linux, "--", "sh", "-c", 'rm -rf "$HOME/.cache/tenfoot-release"']);
console.log("The build files are deleted.");
