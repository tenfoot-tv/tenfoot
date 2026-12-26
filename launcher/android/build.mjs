// Builds Tenfoot's Android TV app for testing (docs/android-tv-plan.md), without Gradle:
//
//   node launcher/android/build.mjs [x86_64|aarch64|armv7] [--release]
//
// Needs the Android SDK (ANDROID_HOME) with the NDK, build-tools and platform
// 36, a JDK 17 or newer (JAVA_HOME), and Rust's target for the processor. The
// app is signed with a throwaway debug key: for testing only.
import { spawnSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, readdirSync, rmSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, "../..");
const args = process.argv.slice(2);
const release = args.includes("--release");
const kind = args.find((a) => !a.startsWith("--")) ?? "aarch64";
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

const k = KINDS[kind] ?? missing(`a processor called ${kind}`, `choose one of ${Object.keys(KINDS).join(", ")}`);
const sdk = process.env.ANDROID_HOME ?? missing("ANDROID_HOME", "set it to the Android SDK's folder");
const java = process.env.JAVA_HOME ?? missing("JAVA_HOME", "set it to a JDK, version 17 or newer");
if (!existsSync(join(java, "bin", `javac${exe}`))) missing(`a JDK in ${java}`, "point JAVA_HOME at a JDK, version 17 or newer");
const ndk = process.env.ANDROID_NDK_ROOT ?? newest(join(sdk, "ndk"));
if (!existsSync(join(ndk, "toolchains"))) missing("the Android NDK", "install it with the SDK manager");
const tools = newest(join(sdk, "build-tools"));
const platform = join(sdk, "platforms", PLATFORM, "android.jar");
if (!existsSync(platform)) missing(`the Android platform ${PLATFORM}`, "install it with the SDK manager");
const host = newest(join(ndk, "toolchains/llvm/prebuilt"));
const clang = join(host, "bin", `${k.clang}${API}-clang`);

const env = {
  ANDROID_NDK_ROOT: ndk,
  ANDROID_PLATFORM: PLATFORM,
  [`CARGO_TARGET_${k.target.toUpperCase().replaceAll("-", "_")}_LINKER`]: clang + cmd,
  [`CC_${k.target.replaceAll("-", "_")}`]: clang + cmd,
  [`CXX_${k.target.replaceAll("-", "_")}`]: `${clang}++${cmd}`,
  [`AR_${k.target.replaceAll("-", "_")}`]: join(host, "bin", `llvm-ar${exe}`),
};
run("cargo", ["build", "-p", "tenfoot-android", "--target", k.target, ...(release ? ["--release"] : [])], env);

const target = process.env.CARGO_TARGET_DIR ?? join(root, "target");
const built = join(target, k.target, release ? "release" : "debug", "libtenfoot_android.so");
const out = join(target, "android", kind);
rmSync(out, { recursive: true, force: true });
mkdirSync(join(out, "lib", k.abi), { recursive: true });
mkdirSync(join(out, "assets/themes/default/wallpapers"), { recursive: true });
copyFileSync(built, join(out, "lib", k.abi, "libtenfoot_android.so"));
const pictures = join(root, "themes/default/wallpapers");
for (const file of readdirSync(pictures).filter((f) => /\.(jpg|png|webp)$/.test(f))) {
  copyFileSync(join(pictures, file), join(out, "assets/themes/default/wallpapers", file));
}

const jar = join(java, "bin", `jar${exe}`);
const unsigned = join(out, "unsigned.apk");
const aligned = join(out, "aligned.apk");
const app = join(out, `tenfoot-${kind}.apk`);
const resources = join(out, "resources.zip");
run(join(tools, `aapt2${exe}`), ["compile", "--dir", join(here, "res"), "-o", resources]);
const manifest = join(here, "AndroidManifest.xml");
const link = ["link", "-I", platform, "--manifest", manifest, "-A", join(out, "assets"), "-o", unsigned, resources];
run(join(tools, `aapt2${exe}`), link);
run(jar, ["uf", unsigned, "-C", out, "lib"]);
run(join(tools, `zipalign${exe}`), ["-f", "-P", "16", "4", unsigned, aligned]);

const key = join(target, "android", "debug.keystore");
const pass = "android";
if (!existsSync(key)) {
  const who = ["-dname", "CN=Tenfoot test build", "-alias", "test", "-keyalg", "RSA", "-validity", "3650"];
  run(join(java, "bin", `keytool${exe}`), ["-genkeypair", "-keystore", key, "-storepass", pass, ...who]);
}
run(join(tools, `apksigner${bat}`), ["sign", "--ks", key, "--ks-pass", `pass:${pass}`, "--out", app, aligned], {
  PATH: `${join(java, "bin")}${windows ? ";" : ":"}${process.env.PATH}`,
});
process.stdout.write(`\nThe test app: ${app}\n`);
