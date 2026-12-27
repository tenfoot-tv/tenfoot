<#
.SYNOPSIS
  Mutation testing (cargo-mutants) of the code whose mistakes hurt most:
  the focus walk, the settings-code gate, the config and catalog parsers,
  the TVL1/TVL2 theme codes and the button mapping (docs/testing/mutants.md).

.DESCRIPTION
  cargo-mutants changes one thing at a time in the code (a `<` into `<=`, a
  function body into `Default::default()`) and runs the tests: a change the
  tests do not notice ("missed") is code no test really checks. Each run is
  scoped to a few files and to the tests that cover them, so it stays one
  moderate job (two builds at a time by default). It never touches the
  working tree: cargo-mutants copies the source to a temporary folder and
  builds there; the copies are deleted when it ends.

  Runs, each writing to <Out>\<name>\mutants.out:
    core   launcher-core (crates/core): admin.rs (Gate, the code hash),
           config.rs and apps.rs (config, app and rows files), catalog.rs
           (the app library), theme/code.rs (TVL1) and theme/share.rs (TVL2),
           buttons.rs (the button map; the display names are left out).
           Tests: the crate's unit tests.
    focus  tenfoot-ui: core/focus.rs, core/navigation.rs and walk.rs's marker
           parsers. Tests: the crate's unit tests.
    gate   tenfoot-ui: Shared::gate, Ctx::needs_code / open_guarded /
           code_is_right / open_tile in screens/mod.rs. Tests: settings_code.

  At the end it writes a summary (caught, missed, unviable, timeouts, and
  every missed mutant) to <Out>\summary.txt. Missed mutants are explained or
  covered in docs/testing/mutants.md.

  Safety (CONTRIBUTING.md): this is a heavy job; run nothing else heavy at the same
  time. On the Wyse, run it with -Jobs 1 from a copy of the repository, or
  better on a build PC: the Wyse's small flash drive may not hold the copies.

.PARAMETER Runs
  Which runs (default: core, focus, gate).
.PARAMETER Jobs
  Builds at a time (default 2).
.PARAMETER Out
  Where the results go (default: mutants-results in the temp folder).
.PARAMETER Iterate
  Test again only what was not caught in the last run into the same -Out
  (after adding tests for the missed mutants).
.EXAMPLE
  powershell -File scripts\mutants.ps1 -Runs core -Jobs 1
#>
param(
    [string[]]$Runs = @("core", "focus", "gate"),
    [int]$Jobs = 2,
    [string]$Out = (Join-Path $env:TEMP "mutants-results"),
    [switch]$Iterate
)

$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent $PSScriptRoot
# `powershell -File` passes "focus,gate" as one string.
$Runs = @($Runs | ForEach-Object { $_ -split "," } | ForEach-Object { $_.Trim() } | Where-Object { $_ })

$cargo = (Get-Command cargo -ErrorAction SilentlyContinue).Source
if (-not $cargo) { $cargo = Join-Path $env:USERPROFILE ".cargo\bin\cargo.exe" }
if (-not (Test-Path $cargo)) { Write-Host "MISSING: cargo  How to fix: install Rust from https://rustup.rs"; exit 1 }
& $cargo mutants --version *> $null
if ($LASTEXITCODE -ne 0) {
    Write-Host "MISSING: cargo-mutants  How to fix: cargo install cargo-mutants --locked"
    exit 1
}

$definitions = @{
    core  = @{
        Package = "launcher-core"
        Files   = @(
            "crates/core/src/admin.rs", "crates/core/src/config.rs", "crates/core/src/apps.rs",
            "crates/core/src/catalog.rs", "crates/core/src/theme/code.rs", "crates/core/src/theme/share.rs",
            "crates/core/src/buttons.rs")
        Include = $null
        # Names shown to people, not the mapping itself.
        Exclude = "key_name|hid_name|button_name|action_name|PadButton::name"
        Tests   = @("--lib")
    }
    focus = @{
        Package = "tenfoot-ui"
        Files   = @("launcher/slint/src/core/focus.rs", "launcher/slint/src/core/navigation.rs",
            "launcher/slint/src/core/walk.rs")
        # walk.rs: only the marker parsers; the walk itself reads a live Slint
        # window and is covered by the contract test, too slow per mutant.
        Include = "core/(focus|navigation)\.rs|walk\.rs.*(glide_target|fade_target)"
        Exclude = $null
        Tests   = @("--lib")
    }
    gate  = @{
        Package = "tenfoot-ui"
        Files   = @("launcher/slint/src/screens/mod.rs")
        Include = "Shared::gate|code_is_right|needs_code|open_guarded|open_tile"
        Exclude = $null
        Tests   = @("--test", "settings_code")
    }
}

New-Item -ItemType Directory -Force -Path $Out | Out-Null
$summary = Join-Path $Out "summary.txt"
$utf8 = New-Object System.Text.UTF8Encoding $false
[System.IO.File]::WriteAllText($summary, "cargo-mutants on Tenfoot, $(Get-Date -Format 'yyyy-MM-dd HH:mm'), $Jobs job(s)`r`n", $utf8)

# Builds in the copies: incremental (each copy rebuilds one crate per mutant).
$env:CARGO_INCREMENTAL = "1"
if (-not $env:CARGO_BUILD_JOBS) { $env:CARGO_BUILD_JOBS = "3" }

foreach ($name in $Runs) {
    $d = $definitions[$name]
    if (-not $d) { throw "unknown run $name (core, focus, gate)" }
    $dir = Join-Path $Out $name
    $cmd = @("mutants", "--package", $d.Package, "--jobs", "$Jobs", "--output", $dir, "--no-shuffle", "--colors", "never")
    foreach ($f in $d.Files) { $cmd += @("--file", $f) }
    if ($d.Include) { $cmd += @("--re", $d.Include) }
    if ($d.Exclude) { $cmd += @("--exclude-re", $d.Exclude) }
    if ($Iterate) { $cmd += "--iterate" }
    $cmd += "--"
    $cmd += $d.Tests
    $started = Get-Date
    Write-Host "=== $name : cargo $($cmd -join ' ')"
    Push-Location $repo
    try {
        $ErrorActionPreference = "Continue"
        & $cargo @cmd 2>&1 | ForEach-Object { "$_" } | Write-Host
    } finally { $ErrorActionPreference = "Stop"; Pop-Location }
    $minutes = [math]::Round(((Get-Date) - $started).TotalMinutes, 1)

    $results = Join-Path $dir "mutants.out"
    $count = { param($file) $p = Join-Path $results $file; if (Test-Path $p) { @(Get-Content $p | Where-Object { $_ }).Count } else { 0 } }
    $caught = & $count "caught.txt"
    $missed = & $count "missed.txt"
    $unviable = & $count "unviable.txt"
    $timeout = & $count "timeout.txt"
    $line = "$name ($($d.Package)): $caught caught, $missed missed, $unviable unviable, $timeout timeouts in $minutes min"
    Write-Host $line
    [System.IO.File]::AppendAllText($summary, "`r`n$line`r`n", $utf8)
    foreach ($kind in "missed", "timeout") {
        $p = Join-Path $results "$kind.txt"
        if (Test-Path $p) {
            Get-Content $p | Where-Object { $_ } | ForEach-Object {
                [System.IO.File]::AppendAllText($summary, "  $($kind.ToUpper()): $_`r`n", $utf8)
            }
        }
    }
}
Write-Host "Summary: $summary"
