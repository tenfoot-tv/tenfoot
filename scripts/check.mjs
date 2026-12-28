#!/usr/bin/env node
// One command for every check of plan §9.5 (no CI for now: run it locally).
//
//   npm run check            all checks
//   npm run check -- --shots also run the Playwright picture check
//
// Stops at nothing: every check runs, then a summary lists what failed.

import { spawnSync } from "node:child_process";
import { readdirSync, statSync } from "node:fs";
import { join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(fileURLToPath(new URL("..", import.meta.url)));
const withShots = process.argv.includes("--shots");

function powershellFiles(dir, found = []) {
  for (const name of readdirSync(dir)) {
    if (name.startsWith(".") || ["node_modules", "target", "dist"].includes(name)) continue;
    const path = join(dir, name);
    if (statSync(path).isDirectory()) powershellFiles(path, found);
    else if (/\.(ps1|psm1)$/i.test(name)) found.push(relative(root, path));
  }
  return found;
}

// Parses every PowerShell script with Windows PowerShell 5.1 (the version on the
// Wyse) and fails on syntax errors, without running anything.
const psFiles = powershellFiles(root);
const psList = psFiles.map((f) => `'${f.replaceAll("'", "''")}'`).join(",");
const psCheck = `$bad = 0; foreach ($f in @(${psList})) { $t = $null; $e = $null; [void][System.Management.Automation.Language.Parser]::ParseFile((Resolve-Path $f).Path, [ref]$t, [ref]$e); foreach ($x in $e) { Write-Host ("{0}:{1}: {2}" -f $f, $x.Extent.StartLineNumber, $x.Message); $bad++ } }; if ($bad) { exit 1 } else { Write-Host ("{0} PowerShell files parse cleanly" -f ${psFiles.length}) }`;

const steps = [
  ["Rust formatting", "cargo fmt --all --check"],
  ["Spike 0.1 page build (needed by the Tauri build)", "npm run --silent build:spike01-ui"],
  ["Launcher UI build (embedded by tv-launcher)", "npm run --silent build:ui"],
  ["Clippy, warnings as errors", "cargo clippy --workspace --all-targets -- -D warnings"],
  ["Dependencies: licences, security advisories, sources (cargo-deny)", "cargo deny check"],
  ["Rust tests (every test program at once)", "node scripts/rust-tests.mjs"],
  ["Phone remote page (a hidden browser and a pretend TV)", "node scripts/phone-page.mjs"],
  ["Oxlint", "npx oxlint --deny-warnings"],
  ["TypeScript type check (spike 0.1)", "npx tsc --noEmit -p spikes/0.1-home-screen/ui/tsconfig.json"],
  ["TypeScript type check (launcher UI)", "npx tsc --noEmit -p launcher/ui/tsconfig.json"],
  ["Token check (colours, sizes, durations, easing)", "python -I scripts/check_tokens.py spikes/0.1-home-screen/ui/src launcher/ui/src launcher/slint"],
  ["Map check (the map and the feature list name real paths)", "python -I scripts/check_map.py"],
  ["Browser test for the TV PC (its own tests, no browser)", "python -B -m unittest discover -s scripts/linux"],
  ["PowerShell syntax (Windows PowerShell 5.1)", ["powershell", ["-NoProfile", "-Command", psCheck]]],
];
if (withShots) steps.push(["Picture check (Playwright)", "node scripts/shots.mjs --no-tour"]);

const failed = [];
for (const [name, command] of steps) {
  console.log(`\n=== ${name}`);
  const result = Array.isArray(command)
    ? spawnSync(command[0], command[1], { cwd: root, stdio: "inherit" })
    : spawnSync(command, { cwd: root, stdio: "inherit", shell: true });
  if (result.status !== 0) failed.push(name);
}

console.log("\n=== Summary");
if (failed.length) {
  console.log(`FAILED: ${failed.join("; ")}`);
  process.exit(1);
}
console.log(`All ${steps.length} checks passed.`);
