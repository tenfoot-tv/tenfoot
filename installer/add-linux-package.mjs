// Puts the Linux package into a release that `npm run dist -- -TenfootOnly -Release` just built, before the
// manifest is signed, so one signature covers Windows and Linux:
//
//   node installer/add-linux-package.mjs <tenfoot_x.y.z_amd64.deb> [dist folder]
//
// It copies the package next to the installer and writes its name, size and SHA-256 under "linux" in
// tenfoot-update.json. A signature made before that no longer fits, so it is removed.
import { createHash } from "node:crypto";
import { copyFileSync, existsSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { basename, dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const [deb, dist = join(dirname(fileURLToPath(import.meta.url)), "..", "dist")] = process.argv.slice(2);
const stop = (what, how) => {
  console.error(`MISSING: ${what}  How to fix: ${how}`);
  process.exit(1);
};

if (!deb || !existsSync(deb)) stop("the Linux package", "sh installer/linux/build-deb.sh on Ubuntu 24.04, then give its path");
const manifestPath = join(dist, "tenfoot-update.json");
if (!existsSync(manifestPath)) stop(manifestPath, "npm run dist -- -TenfootOnly -Release");

const manifest = JSON.parse(readFileSync(manifestPath, "utf8"));
const file = basename(deb);
const arch = file.match(/^tenfoot_(\d+\.\d+\.\d+)_(amd64|arm64)\.deb$/);
if (!arch || arch[1] !== manifest.version) {
  stop(`a package called tenfoot_${manifest.version}_<arch>.deb (this one: ${file})`, "build it from the same version");
}
const bytes = readFileSync(deb);
const sha256 = createHash("sha256").update(bytes).digest("hex");
manifest.linux = { ...manifest.linux, [arch[2]]: { file, size: bytes.length, sha256 } };
const target = join(dist, file);
if (resolve(deb) !== resolve(target)) copyFileSync(deb, target);
writeFileSync(manifestPath, `${JSON.stringify(manifest, null, 2)}\n`);
rmSync(`${manifestPath}.minisig`, { force: true });
process.stdout.write(`${file} (${bytes.length} bytes) is in ${manifestPath}. Now sign that file (docs/releasing.md).\n`);
