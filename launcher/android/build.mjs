// Builds Tenfoot's Android TV app (docs/android-tv-plan.md), without Gradle:
//
//   node launcher/android/build.mjs [x86_64|aarch64|armv7] [--release]    for testing, one processor
//   node launcher/android/build.mjs --key <keystore>                      a release, for every TV (docs/releasing.md)
//   node launcher/android/build.mjs --unsigned                            the same, to be signed later
//   node launcher/android/build.mjs aarch64 --unsigned                    only for TVs with 64-bit Android (README.md)
//
// Needs the Android SDK (ANDROID_HOME) with the NDK, build-tools and platform
// 36, a JDK 17 or newer (JAVA_HOME), and Rust's target for the processor. A
// test app is signed with a throwaway key. For a release, apksigner asks for the
// keystore's password itself; this script never sees it.
import { spawnSync } from "node:child_process";
import { copyFileSync, cpSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, "../..");
const args = process.argv.slice(2);
const keyAt = args.indexOf("--key");
const releaseKey = keyAt < 0 ? null : (args[keyAt + 1] ?? "");
const toSign = args.includes("--unsigned");
const everyTv = releaseKey !== null || toSign;
const release = everyTv || args.includes("--release");
const asked = args.filter((a, i) => !a.startsWith("--") && (keyAt < 0 || i !== keyAt + 1));
const kinds = asked.length > 0 ? asked : everyTv ? ["aarch64", "armv7"] : ["aarch64"];
const name = kinds.length > 1 ? "tv" : kinds[0];
const API = 26;
const PLATFORM = "android-36";
const KINDS = {
  x86_64: { target: "x86_64-linux-android", clang: "x86_64-linux-android", abi: "x86_64" },
  aarch64: { target: "aarch64-linux-android", clang: "aarch64-linux-android", abi: "arm64-v8a" },
  armv7: { target: "armv7-linux-androideabi", clang: "armv7a-linux-androideabi", abi: "armeabi-v7a" },
};
const windows = process.platform === "win32";
const exe = windows ? ".exe" : "";
const bat = windows ? ".bat" : "";
const cmd = windows ? ".cmd" : "";

function missing(what, how) {
  console.error(`MISSING: ${what}  How to fix: ${how}`);
  process.exit(1);
}
function run(program, list, env = {}) {
  // Windows starts .bat and .cmd files through its command line only.
  const shell = /\.(bat|cmd)$/.test(program);
  const quoted = shell ? [`"${program}"`, list.map((a) => `"${a}"`)] : [program, list];
  const ran = spawnSync(...quoted, { cwd: root, stdio: "inherit", shell, env: { ...process.env, ...env } });
  if (ran.status !== 0) {
    console.error(`FAIL: ${program} (${ran.error?.message ?? `exit ${ran.status}`})`);
    process.exit(1);
  }
}
/** The newest version folder in `dir`. */
function newest(dir) {
  const byNumber = (a, b) => a.localeCompare(b, "en", { numeric: true });
  return existsSync(dir) ? join(dir, readdirSync(dir).sort(byNumber).at(-1) ?? "") : "";
}

if (releaseKey !== null && !existsSync(releaseKey)) missing(`the keystore ${releaseKey}`, "docs/releasing.md, \"Once: make the Android key\"");
for (const kind of kinds) {
  if (!KINDS[kind]) missing(`a processor called ${kind}`, `choose one of ${Object.keys(KINDS).join(", ")}`);
}
const version = readFileSync(join(here, "Cargo.toml"), "utf8").match(/^version = "(\d+)\.(\d+)\.(\d+)"/m).slice(1).map(Number);
const daemon = readFileSync(join(root, "crates/launcherd/Cargo.toml"), "utf8").match(/^version = "(.+)"/m)[1];
if (daemon !== version.join(".")) missing("one version", `launcherd says ${daemon}, the app says ${version.join(".")}: make them the same`);
const sdk = process.env.ANDROID_HOME ?? missing("ANDROID_HOME", "set it to the Android SDK's folder");
const java = process.env.JAVA_HOME ?? missing("JAVA_HOME", "set it to a JDK, version 17 or newer");
if (!existsSync(join(java, "bin", `javac${exe}`))) missing(`a JDK in ${java}`, "point JAVA_HOME at a JDK, version 17 or newer");
const ndk = process.env.ANDROID_NDK_ROOT ?? newest(join(sdk, "ndk"));
if (!existsSync(join(ndk, "toolchains"))) missing("the Android NDK", "install it with the SDK manager");
const tools = newest(join(sdk, "build-tools"));
const platform = join(sdk, "platforms", PLATFORM, "android.jar");
if (!existsSync(platform)) missing(`the Android platform ${PLATFORM}`, "install it with the SDK manager");
const host = newest(join(ndk, "toolchains/llvm/prebuilt"));
const target = process.env.CARGO_TARGET_DIR ?? join(root, "target");
const out = join(target, "android", name);
rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });

for (const k of kinds.map((kind) => KINDS[kind])) {
  const clang = join(host, "bin", `${k.clang}${API}-clang`);
  const env = {
    ANDROID_NDK_ROOT: ndk,
    ANDROID_PLATFORM: PLATFORM,
    // A release without the real update key could never update itself: launcherd's build.rs refuses it.
    ...(everyTv && { TENFOOT_RELEASE: "1" }),
    [`CARGO_TARGET_${k.target.toUpperCase().replaceAll("-", "_")}_LINKER`]: clang + cmd,
    [`CC_${k.target.replaceAll("-", "_")}`]: clang + cmd,
    [`CXX_${k.target.replaceAll("-", "_")}`]: `${clang}++${cmd}`,
    [`AR_${k.target.replaceAll("-", "_")}`]: join(host, "bin", `llvm-ar${exe}`),
  };
  run("cargo", ["build", "-p", "tenfoot-android", "--target", k.target, ...(release ? ["--release"] : [])], env);
  mkdirSync(join(out, "lib", k.abi), { recursive: true });
  const built = join(target, k.target, release ? "release" : "debug", "libtenfoot_android.so");
  copyFileSync(built, join(out, "lib", k.abi, "libtenfoot_android.so"));
}
// What the app unpacks at its start (`ASSET_FOLDERS` in src/lib.rs).
for (const folder of ["themes/default/wallpapers", "resources/icons", "resources/logos"]) {
  cpSync(join(root, folder), join(out, "assets", folder), { recursive: true, filter: (f) => !f.endsWith(".py") });
}
// The licenses travel with every copy.
copyFileSync(join(root, "LICENSE"), join(out, "assets/LICENSE"));
copyFileSync(join(root, "resources/licenses/THIRD-PARTY-NOTICES.html"), join(out, "assets/THIRD-PARTY-NOTICES.html"));

const jar = join(java, "bin", `jar${exe}`);
const unsigned = join(out, "unsigned.apk");
const aligned = join(out, "aligned.apk");
const resources = join(out, "resources.zip");
run(join(tools, `aapt2${exe}`), ["compile", "--dir", join(here, "res"), "-o", resources]);
const manifest = join(here, "AndroidManifest.xml");
const numbers = ["--version-name", version.join("."), "--version-code", String(version[0] * 1e6 + version[1] * 1e3 + version[2])];
const link = ["link", "-I", platform, "--manifest", manifest, ...numbers, "-o", unsigned, resources];
run(join(tools, `aapt2${exe}`), link);

// The one Java class, as Android's own code format.
const withJava = { PATH: `${join(java, "bin")}${windows ? ";" : ":"}${process.env.PATH}` };
const classes = join(out, "classes");
const sources = join(here, "java/tv/tenfoot/launcher");
const files = readdirSync(sources).map((f) => join(sources, f));
run(join(java, "bin", `javac${exe}`), ["--release", "8", "-Xlint:-options", "-classpath", platform, "-d", classes, ...files]);
const compiled = readdirSync(join(classes, "tv/tenfoot/launcher")).map((f) => join(classes, "tv/tenfoot/launcher", f));
run(join(tools, `d8${bat}`), ["--release", "--min-api", String(API), "--lib", platform, "--output", out, ...compiled], withJava);

// Not with aapt2's -A: on Windows it writes "assets/themes\\default", which Android can't find.
run(jar, ["uf", unsigned, "-C", out, "assets", "-C", out, "lib", "-C", out, "classes.dex"]);
run(join(tools, `zipalign${exe}`), ["-f", "-P", "16", "4", unsigned, aligned]);

if (toSign) {
  const ready = join(out, `tenfoot_${version.join(".")}_android-unsigned.apk`);
  copyFileSync(aligned, ready);
  process.stdout.write(`\nReady for the maintainer to sign: ${ready}\n`);
  process.exit(0);
}
if (releaseKey !== null) {
  const app = join(out, `tenfoot_${version.join(".")}_android.apk`);
  run(join(tools, `apksigner${bat}`), ["sign", "--ks", resolve(releaseKey), "--out", app, aligned], withJava);
  process.stdout.write(`\nThe Android package: ${app}\nNext: node installer/add-package.mjs ${app}\n`);
  process.exit(0);
}
const app = join(out, `tenfoot-${name}.apk`);
const key = join(target, "android", "debug.keystore");
const pass = "android";
if (!existsSync(key)) {
  const who = ["-dname", "CN=Tenfoot test build", "-alias", "test", "-keyalg", "RSA", "-validity", "3650"];
  run(join(java, "bin", `keytool${exe}`), ["-genkeypair", "-keystore", key, "-storepass", pass, ...who]);
}
run(join(tools, `apksigner${bat}`), ["sign", "--ks", key, "--ks-pass", `pass:${pass}`, "--out", app, aligned], withJava);
process.stdout.write(`\nThe test app: ${app}\n`);
