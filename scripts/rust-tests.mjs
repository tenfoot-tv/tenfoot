#!/usr/bin/env node
// The Rust tests, every test program at once (`npm run check`'s "Rust tests").
//
// `cargo test` runs one test program after another, and each Slint UI test
// file is one long test (Slint's testing backend is set once per process), so
// most of the run used one core. This builds the tests once, then runs every
// program as its own process, as many at a time as there are cores, each from
// its crate's folder like `cargo test` does. Test folders carry the process id,
// so programs running side by side never share one. Doc tests run last.
//
//   node scripts/rust-tests.mjs            all tests
//   node scripts/rust-tests.mjs --jobs 4   at most 4 programs at once

import { spawn, spawnSync } from "node:child_process";
import { availableParallelism } from "node:os";
import { dirname, basename, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(fileURLToPath(new URL("..", import.meta.url)));
// Half the cores by default: the UI test programs each open a window on the
// software renderer, and a smaller PC must stay usable while they run.
const jobsArg = process.argv.indexOf("--jobs");
const jobs = jobsArg > 0 ? Number(process.argv[jobsArg + 1]) : Math.max(1, Math.floor(availableParallelism() / 2));
if (!Number.isInteger(jobs) || jobs < 1) {
  console.log("--jobs needs a whole number of at least 1.");
  process.exit(2);
}

console.log("Building the tests…");
const build = spawnSync("cargo", ["test", "--workspace", "--no-run", "--message-format=json-render-diagnostics"], {
  cwd: root,
  encoding: "utf8",
  maxBuffer: 256 * 1024 * 1024,
  stdio: ["ignore", "pipe", "inherit"],
});
if (build.status !== 0) {
  console.log("FAILED: the tests did not build.");
  process.exit(1);
}

const programs = [];
for (const line of build.stdout.split("\n")) {
  if (!line.startsWith("{")) continue;
  const m = JSON.parse(line);
  if (m.reason === "compiler-artifact" && m.profile?.test && m.executable) {
    const dir = dirname(m.manifest_path);
    programs.push({ name: `${basename(dir)} ${m.target.kind[0]} ${m.target.name}`, exe: m.executable, dir });
  }
}
// The long ones first, so none of them ends the run alone.
const slow = (p) => (/ (contract_\w+|stress|memory|behaviour|ui_settings|lavender|one_row|dock|a11y_buttons)$/.test(p.name) ? 0 : 1);
programs.sort((a, b) => slow(a) - slow(b));
if (programs.length === 0) {
  console.log("FAILED: no test programs were found.");
  process.exit(1);
}
console.log(`${programs.length} test programs, ${jobs} at a time.`);

function run(p) {
  return new Promise((done) => {
    const started = Date.now();
    const child = spawn(p.exe, ["--quiet"], {
      cwd: p.dir,
      env: { ...process.env, CARGO_MANIFEST_DIR: p.dir },
    });
    let out = "";
    child.on("error", (e) => {
      console.log(`FAIL ${p.name}: could not start (${e.message})`);
      done(false);
    });
    child.stdout.on("data", (d) => (out += d));
    child.stderr.on("data", (d) => (out += d));
    child.on("close", (code) => {
      const seconds = ((Date.now() - started) / 1000).toFixed(0);
      const summary = out.match(/test result: .*/g)?.at(-1) ?? "";
      console.log(`${code === 0 ? "ok  " : "FAIL"} ${p.name} (${seconds} s) ${summary}`);
      if (code !== 0) console.log(out);
      done(code === 0);
    });
  });
}

const queue = [...programs];
const results = [];
await Promise.all(
  Array.from({ length: Math.max(1, jobs) }, async () => {
    while (queue.length) results.push(await run(queue.shift()));
  }),
);

console.log("Doc tests…");
const doc = spawnSync("cargo", ["test", "--workspace", "--doc", "--quiet"], { cwd: root, stdio: "inherit" });

const failed = results.filter((ok) => !ok).length + (doc.status === 0 ? 0 : 1);
if (failed) {
  console.log(`FAILED: ${failed} test program(s).`);
  process.exit(1);
}
console.log("All Rust tests passed.");
