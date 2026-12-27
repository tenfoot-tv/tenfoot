// Puts the Linux or the Android package into a release that `npm run dist -- -TenfootOnly -Release` just built,
// before the manifest is signed, so one signature covers every system:
//
//   node installer/add-package.mjs <tenfoot_x.y.z_amd64.deb | tenfoot_x.y.z_android.apk> [dist folder]
//
// It copies the package next to the installer and writes its name, size and SHA-256 under "linux" or "android" in
// tenfoot-update.json. A signature made before that no longer fits, so it is removed.
import { createHash } from "node:crypto";
import { copyFileSync, existsSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { basename, dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const [given, dist = join(dirname(fileURLToPath(import.meta.url)), "..", "dist")] = process.argv.slice(2);
const stop = (what, how) => {
  console.error(`MISSING: ${what}  How to fix: ${how}`);
  process.exit(1);
};

if (!given || !existsSync(given)) stop("the package", "give the path of the .deb or .apk (docs/releasing.md)");
const manifestPath = join(dist, "tenfoot-update.json");
if (!existsSync(manifestPath)) stop(manifestPath, "npm run dist -- -TenfootOnly -Release");

const manifest = JSON.parse(readFileSync(manifestPath, "utf8"));
const file = basename(given);
const [, version, arch] = file.match(/^tenfoot_(\d+\.\d+\.\d+)_(?:(amd64|arm64)\.deb|android\.apk)$/) ?? [];
if (version !== manifest.version) {
  const names = `tenfoot_${manifest.version}_amd64.deb or tenfoot_${manifest.version}_android.apk`;
  stop(`a package called ${names} (this one: ${file})`, "build it from the same version");
}
const bytes = readFileSync(given);
const sha256 = createHash("sha256").update(bytes).digest("hex");
const entry = { file, size: bytes.length, sha256 };
if (arch) manifest.linux = { ...manifest.linux, [arch]: entry };
else manifest.android = entry;
const target = join(dist, file);
if (resolve(given) !== resolve(target)) copyFileSync(given, target);
writeFileSync(manifestPath, `${JSON.stringify(manifest, null, 2)}\n`);
rmSync(`${manifestPath}.minisig`, { force: true });
process.stdout.write(`${file} (${bytes.length} bytes) is in ${manifestPath}. Now sign that file (docs/releasing.md).\n`);
