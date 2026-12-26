<#
.SYNOPSIS
  Real-window test: the real launcherd and tenfoot.exe start a harmless app
  from a tile, Home comes back through Tenfoot's own channel, and read-only
  Windows queries check that Tenfoot is in front with the focus on the right
  tile (docs/testing.md, "Real-window test"). A baseline on a build PC; the
  Wyse decides (CONTRIBUTING.md rule 6).

.DESCRIPTION
  Builds (release) launcherd, launcherctl, tenfoot.exe and the test app
  (launcher/slint/examples/test_app.rs, a plain window titled "Tenfoot test
  app", so nothing of the owner's opens). Starts launcherd ONLY in laptop-test
  mode (TV_LAUNCHER_LAPTOP_TEST=1, TV_LAUNCHER_WINDOWED=1, a fresh temporary
  TV_LAUNCHER_CONFIG) with three tiles of the test app. TENFOOT_TEST_STATE
  makes tenfoot.exe write its screen, focused item and visibility to a file.

  Everything is driven through Tenfoot's own channel: `launcherctl inject`
  (the daemon passes the button to the window as a remote's would). Nothing
  is sent to the desktop; the checks only read (GetForegroundWindow,
  GetWindowThreadProcessId, window titles, UI Automation's focused element,
  `launcherctl status`).

    A  Right to the second tile, OK -> the test app runs and the window hides;
       Home -> the app is closed, Tenfoot is in front, the focus on the home
       screen's first item (Home's rule).
    B  The third tile, OK -> a test app that ends by itself after 3 s -> back
       home with the focus on the tile that was opened.

  Results go to a file after every step. At the end (also on failure) it stops
  every process it started and deletes the temporary folder.

  On the Wyse: copy target\release\{launcherd,launcherctl,tenfoot}.exe and
  examples\test_app.exe next to this script's repository layout, or run it from
  a build with -NoBuild.

.PARAMETER NoBuild
  Use the programs already in target\release.
.PARAMETER Results
  The results file (default: tenfoot-real-window.txt in the temp folder).
#>
param(
    [switch]$NoBuild,
    [string]$Results = (Join-Path $env:TEMP "tenfoot-real-window.txt")
)

$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent $PSScriptRoot
$bin = Join-Path $repo "target\release"
$daemonExe = Join-Path $bin "launcherd.exe"
$ctlExe = Join-Path $bin "launcherctl.exe"
$uiExe = Join-Path $bin "tenfoot.exe"
$appExe = Join-Path $bin "examples\test_app.exe"
$temp = Join-Path $env:TEMP ("tenfoot-real-window-" + [guid]::NewGuid().ToString("N").Substring(0, 8))
$stateFile = Join-Path $temp "tenfoot-state.json"
$started = @()
$failed = 0
$unchecked = 0
$utf8 = New-Object System.Text.UTF8Encoding $false

# Read-only window queries.
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class TenfootReadOnly {
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowText(IntPtr hwnd, StringBuilder text, int max);
    public static uint ForegroundPid() { uint pid; GetWindowThreadProcessId(GetForegroundWindow(), out pid); return pid; }
    public static string ForegroundTitle() { var b = new StringBuilder(512); GetWindowText(GetForegroundWindow(), b, 512); return b.ToString(); }
}
"@
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes

function Write-Result([string]$line) {
    $stamp = (Get-Date).ToString("HH:mm:ss")
    Write-Host "$stamp  $line"
    [System.IO.File]::AppendAllText($Results, "$stamp  $line`r`n", $utf8)
}

function Test-Step([string]$name, [bool]$ok, [string]$detail) {
    if ($ok) { Write-Result "PASS  $name  $detail" }
    else { Write-Result "FAIL  $name  $detail"; $script:failed++ }
}

function Get-Status {
    $json = & $ctlExe status 2>$null
    if ($LASTEXITCODE -ne 0) { return $null }
    try { return ($json -join "`n") | ConvertFrom-Json } catch { return $null }
}

function Get-StateName($status) {
    if ($null -eq $status) { return "(no answer)" }
    return $status.state.name
}

function Wait-State([string]$want, [int]$seconds = 30) {
    $deadline = (Get-Date).AddSeconds($seconds)
    do {
        $s = Get-Status
        if ((Get-StateName $s) -eq $want) { return $s }
        Start-Sleep -Milliseconds 250
    } while ((Get-Date) -lt $deadline)
    return $s
}

# What tenfoot.exe says about itself (TENFOOT_TEST_STATE).
function Get-UiState {
    if (-not (Test-Path $stateFile)) { return $null }
    try { return [System.IO.File]::ReadAllText($stateFile) | ConvertFrom-Json } catch { return $null }
}

# Waits until the window's state passes $test (a script block on the state).
function Wait-Ui([scriptblock]$test, [int]$seconds = 15) {
    $deadline = (Get-Date).AddSeconds($seconds)
    do {
        $u = Get-UiState
        if ($null -ne $u -and (& $test $u)) { return $u }
        Start-Sleep -Milliseconds 150
    } while ((Get-Date) -lt $deadline)
    return $u
}

function Send-Button([string]$button) {
    & $ctlExe inject $button | Out-Null
    if ($LASTEXITCODE -ne 0) { Write-Result "      launcherctl inject $button failed" }
}

function Get-Ours([string]$path) {
    Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.Path -and ($_.Path -ieq $path) }
}

function Write-Json($value, [string]$path) {
    [System.IO.File]::WriteAllText($path, ($value | ConvertTo-Json -Depth 5), $utf8)
}

# Who is in front (read only): process id, its program and the window title.
function Get-Front {
    $foregroundPid = [TenfootReadOnly]::ForegroundPid()
    $p = Get-Process -Id $foregroundPid -ErrorAction SilentlyContinue
    return [pscustomobject]@{ Pid = $foregroundPid; Name = $(if ($p) { $p.ProcessName } else { "?" }); Title = [TenfootReadOnly]::ForegroundTitle() }
}

# The element UI Automation reports focused (read only), if it is Tenfoot's.
function Get-UiaFocus([int]$uiPid) {
    try {
        $e = [System.Windows.Automation.AutomationElement]::FocusedElement
        if ($null -eq $e) { return "(none)" }
        $c = $e.Current
        if ($c.ProcessId -ne $uiPid) { return "(another program: process $($c.ProcessId))" }
        return "$($c.AutomationId) `"$($c.Name)`""
    } catch { return "(UI Automation failed: $($_.Exception.Message))" }
}

# Tenfoot in front, its focus on $want (its own state and UI Automation).
function Test-Home([string]$step, [string]$want) {
    $u = Wait-Ui { param($u) $u.visible -and $u.focused -eq $want } 10
    Test-Step "$step focus on $want" ($null -ne $u -and $u.visible -and $u.focused -eq $want) "window says: screen $($u.screen), focused $($u.focused), visible $($u.visible)"
    # The daemon brings the launcher to the front; give it a moment.
    $deadline = (Get-Date).AddSeconds(5)
    do {
        $front = Get-Front
        if ($front.Pid -eq $u.pid) { break }
        Start-Sleep -Milliseconds 250
    } while ((Get-Date) -lt $deadline)
    if ($front.Pid -eq 0) {
        # No foreground window at all: the desktop is locked, asleep or on
        # another session. Nothing can be in front, so this is not a result.
        Write-Result "NOT CHECKED  $step Tenfoot in front: Windows reports no foreground window (locked or sleeping screen); run again with the desktop in use"
        $script:unchecked++
    } else {
        Test-Step "$step Tenfoot in front" ($front.Pid -eq $u.pid) "foreground: $($front.Name) (process $($front.Pid)) `"$($front.Title)`"; tenfoot.exe is process $($u.pid)"
    }
    $uia = Get-UiaFocus $u.pid
    if ($front.Pid -eq $u.pid) {
        Test-Step "$step UI Automation focus" ($uia -like "$want *") "focused element: $uia"
    } else {
        Write-Result "INFO  $step UI Automation focus not checked (Tenfoot is not in front): $uia"
    }
}

[System.IO.File]::WriteAllText($Results, "", $utf8)
Write-Result "Tenfoot real-window test (baseline)"

try {
    # ----- Safety checks before anything starts -----
    if (Get-Process -Name launcherd -ErrorAction SilentlyContinue) {
        throw "launcherd is already running. Stop it first; this script starts its own."
    }
    if (Get-Process -Name tenfoot -ErrorAction SilentlyContinue) { throw "tenfoot.exe is already running. Close it first." }
    if (Get-Process -Name test_app -ErrorAction SilentlyContinue) { throw "a test_app is already running. Close it first." }

    if (-not $NoBuild) {
        Write-Result "building launcherd, launcherctl, tenfoot.exe and the test app (release)"
        Push-Location $repo
        try {
            if (-not $env:CARGO_BUILD_JOBS) { $env:CARGO_BUILD_JOBS = "3" }
            $cargo = (Get-Command cargo -ErrorAction SilentlyContinue).Source
            if (-not $cargo) { $cargo = Join-Path $env:USERPROFILE ".cargo\bin\cargo.exe" }
            if (-not (Test-Path $cargo)) { throw "MISSING: cargo  How to fix: install Rust from https://rustup.rs" }
            $ErrorActionPreference = "Continue"
            & $cargo build --release -p launcherd --bin launcherd --bin launcherctl 2>&1 | ForEach-Object { "$_" } | Write-Host
            if ($LASTEXITCODE -ne 0) { throw "the build failed" }
            & $cargo build --release -p tenfoot-ui --bin tenfoot --example test_app 2>&1 | ForEach-Object { "$_" } | Write-Host
            if ($LASTEXITCODE -ne 0) { throw "the build failed" }
        } finally { $ErrorActionPreference = "Stop"; Pop-Location }
    }
    foreach ($exe in $daemonExe, $ctlExe, $uiExe, $appExe) {
        if (-not (Test-Path $exe)) { throw "MISSING: $exe  How to fix: run without -NoBuild" }
    }

    # ----- A fresh config folder with three tiles of the test app -----
    New-Item -ItemType Directory -Force -Path (Join-Path $temp "apps") | Out-Null
    $tiles = @(
        @{ id = "test-first"; name = "First test tile"; args = @() },
        @{ id = "test-app"; name = "Test app"; args = @() },
        @{ id = "test-exits"; name = "Test app that ends"; args = @("--exit-after", "3000") }
    )
    foreach ($t in $tiles) {
        $app = [ordered]@{
            schema     = 1
            id         = $t.id
            name       = $t.name
            launch     = [ordered]@{ kind = "program"; command = $appExe; args = $t.args }
            fullscreen = "off"
        }
        Write-Json $app (Join-Path $temp "apps\$($t.id).json")
    }
    $rows = [ordered]@{ schema = 1; rows = @([ordered]@{ id = "watch"; title = "Watch"; apps = @($tiles | ForEach-Object { $_.id }) }) }
    Write-Json $rows (Join-Path $temp "rows.json")

    # ----- The daemon, laptop-test mode only -----
    $env:TV_LAUNCHER_LAPTOP_TEST = "1"
    $env:TV_LAUNCHER_WINDOWED = "1"
    $env:TV_LAUNCHER_CONFIG = $temp
    $env:TV_LAUNCHER_UI = $uiExe
    $env:TENFOOT_TEST_STATE = $stateFile
    if ($env:TV_LAUNCHER_LAPTOP_TEST -ne "1" -or $env:TV_LAUNCHER_WINDOWED -ne "1" -or $env:TV_LAUNCHER_CONFIG -ne $temp) {
        throw "laptop-test mode is not set; not starting the daemon"
    }
    $log = Join-Path $temp "launcherd.log"
    $daemon = Start-Process -FilePath $daemonExe -PassThru -WindowStyle Hidden `
        -RedirectStandardError $log -RedirectStandardOutput (Join-Path $temp "launcherd.out")
    $started += $daemon
    Write-Result "launcherd started (process $($daemon.Id)), laptop-test mode, temporary config"

    $s = Wait-State "home" 40
    Test-Step "0 home after start" ((Get-StateName $s) -eq "home") "state $(Get-StateName $s)"
    $u = Wait-Ui { param($u) $u.visible -and $u.focused } 20
    $first = $u.focused
    Test-Step "0 the window reports its focus" ($null -ne $first -and $u.screen -eq "living-room") "screen $($u.screen), focused $first, process $($u.pid)"
    $front = Get-Front
    Write-Result "INFO  0 in front after start: $($front.Name) (process $($front.Pid)) `"$($front.Title)`""

    # ----- A: launch from the second tile, Home through the daemon -----
    for ($i = 0; $i -lt 4 -and (Get-UiState).focused -ne "tile-0-1"; $i++) {
        Send-Button "right"
        Start-Sleep -Milliseconds 400
    }
    $u = Get-UiState
    Test-Step "A1 Right reaches the second tile" ($u.focused -eq "tile-0-1") "focused $($u.focused)"
    Send-Button "ok"
    $s = Wait-State "app" 25
    $apps = @(Get-Ours $appExe)
    Test-Step "A2 OK starts the test app" ((Get-StateName $s) -eq "app" -and $apps.Count -eq 1) "state $(Get-StateName $s), running [$($s.running -join ', ')], test apps $($apps.Count)"
    $u = Wait-Ui { param($u) -not $u.visible } 10
    Test-Step "A2 the launcher hides" ($null -ne $u -and -not $u.visible) "visible $($u.visible)"
    Start-Sleep -Milliseconds 1000
    $front = Get-Front
    Write-Result "INFO  A2 in front while the app runs: $($front.Name) (process $($front.Pid)) `"$($front.Title)`""
    Send-Button "home"
    $s = Wait-State "home" 15
    Start-Sleep -Milliseconds 500
    $apps = @(Get-Ours $appExe)
    Test-Step "A3 Home -> home, the app closed" ((Get-StateName $s) -eq "home" -and $apps.Count -eq 0) "state $(Get-StateName $s), test apps $($apps.Count), daemon's foreground: $($s.foreground)"
    Test-Home "A3" $first

    # ----- B: an app that ends by itself goes back to its tile -----
    for ($i = 0; $i -lt 4 -and (Get-UiState).focused -ne "tile-0-2"; $i++) {
        Send-Button "right"
        Start-Sleep -Milliseconds 400
    }
    $u = Get-UiState
    Test-Step "B1 Right reaches the third tile" ($u.focused -eq "tile-0-2") "focused $($u.focused)"
    Send-Button "ok"
    $s = Wait-State "app" 25
    Test-Step "B2 OK starts the test app that ends" ((Get-StateName $s) -eq "app") "state $(Get-StateName $s)"
    $s = Wait-State "home" 20
    $apps = @(Get-Ours $appExe)
    Test-Step "B3 it ended -> home" ((Get-StateName $s) -eq "home" -and $apps.Count -eq 0) "state $(Get-StateName $s), test apps $($apps.Count)"
    Test-Home "B3" "tile-0-2"
}
catch {
    Write-Result "ERROR $($_.Exception.Message)"
    $failed++
}
finally {
    # Stop only what this script started: the daemon, our tenfoot.exe, our test apps.
    foreach ($p in $started) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue }
    Start-Sleep -Milliseconds 500
    Get-Ours $uiExe | Stop-Process -Force -ErrorAction SilentlyContinue
    Get-Ours $appExe | Stop-Process -Force -ErrorAction SilentlyContinue
    if (Test-Path (Join-Path $temp "launcherd.log")) {
        Copy-Item (Join-Path $temp "launcherd.log") ($Results -replace '\.txt$', '-launcherd.log') -Force -ErrorAction SilentlyContinue
    }
    Remove-Item -Recurse -Force $temp -ErrorAction SilentlyContinue
    foreach ($v in "TV_LAUNCHER_LAPTOP_TEST", "TV_LAUNCHER_WINDOWED", "TV_LAUNCHER_CONFIG", "TV_LAUNCHER_UI", "TENFOOT_TEST_STATE") {
        Remove-Item "Env:$v" -ErrorAction SilentlyContinue
    }
    $left = @(Get-Ours $daemonExe) + @(Get-Ours $uiExe) + @(Get-Ours $appExe)
    Write-Result ("cleaned up: temporary folder removed, {0} of our processes left" -f $left.Count)
    $verdict = if ($failed -eq 0) { "all checked steps passed" } else { "$failed step(s) failed" }
    if ($unchecked -gt 0) { $verdict += ", $unchecked not checked (no foreground window)" }
    Write-Result "RESULT: $verdict"
}
exit $failed
