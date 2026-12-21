# Builds every Phase 0 spike on this Windows laptop and collects them in dist\,
# ready to copy to the Wyse by USB stick or over the network, and stages
# Tenfoot itself in dist\tenfoot\ for the installer (installer\build.ps1).
#
#   npm run dist                      build and collect
#   npm run dist -- -TestMedia        also make 1080p test videos for spike 0.11 (needs ffmpeg)
#   npm run dist -- -Zip              also make dist-phase0.zip
#   npm run dist -- -SkipBuild        collect what is already built
#   npm run dist -- -Voice            build launcherd with speech recognition (whisper.cpp; needs
#                                     CMake and libclang named by CMAKE and LIBCLANG_PATH)
#   npm run dist -- -TenfootOnly      only Tenfoot (tenfoot.exe, launcherd, launcherctl), no spikes
#   npm run dist -- -Installer        also build the installer and its update manifest (installer\build.ps1)
#   npm run dist -- -Release          a build to publish: refuses the placeholder release key
#                                     (TENFOOT_RELEASE=1; docs/releasing.md); implies -Installer
#
# Layout of dist\:
#   run-spike.cmd 0.5        one command to run any spike
#   spike-0.N\run.cmd        one command to run that spike
#   spike-0.N\cleanup.cmd    removes its browser profiles and test files (results are kept);
#                            cleanup.cmd -RemoveSpike deletes the spike's program too
#   common\                  shared PowerShell module
#   results\                 everything the spikes record (created on the Wyse)
#   RESULTS-TEMPLATE.md      the sheet to fill in
#   RUNBOOK.md               how to run Phase 0 on the Wyse
#   tenfoot\                 the installer's stage folder (installer\README.md)
param([switch]$TestMedia, [switch]$Zip, [switch]$SkipBuild, [switch]$Voice, [switch]$TenfootOnly, [switch]$Installer, [switch]$Release)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$dist = Join-Path $root 'dist'
Set-Location $root

$spikes = @(
    @{ Id = '0.1'; Folder = 'spikes\0.1-home-screen'; Exe = @('spike-home-screen.exe'); Extra = @() },
    @{ Id = '0.2'; Folder = 'spikes\0.2-browser-matrix'; Exe = @(); Extra = @() },
    @{ Id = '0.3'; Folder = 'spikes\0.3-streaming'; Exe = @(); Extra = @() },
    @{ Id = '0.4'; Folder = 'spikes\0.4-youtube-h264'; Exe = @(); Extra = @() },
    @{ Id = '0.5'; Folder = 'spikes\0.5-launch-return'; Exe = @('spike-launch-return.exe'); Extra = @('launch-uwp.ps1') },
    @{ Id = '0.6'; Folder = 'spikes\0.6-background-input'; Exe = @('spike-background-input.exe'); Extra = @() },
    @{ Id = '0.7'; Folder = 'spikes\0.7-usb'; Exe = @('spike-usb.exe'); Extra = @() },
    @{ Id = '0.8'; Folder = 'spikes\0.8-existing-launchers'; Exe = @(); Extra = @('checklist.md') },
    @{ Id = '0.9'; Folder = 'spikes\0.9-typing'; Exe = @(); Extra = @('checklist.md') },
    @{ Id = '0.10'; Folder = 'spikes\0.10-without-desktop'; Exe = @(); Extra = @('shell-session.ps1', 'shell-session.cmd', 'checklist.md') },
    @{ Id = '0.11'; Folder = 'spikes\0.11-local-playback'; Exe = @(); Extra = @() },
    @{ Id = '0.12'; Folder = 'spikes\0.12-now-playing'; Exe = @(); Extra = @('checklist.md') }
)

function Invoke-Step([string]$Title, [scriptblock]$Block) {
    Write-Host "==> $Title"
    & $Block
    if ($LASTEXITCODE -and $LASTEXITCODE -ne 0) { throw "$Title failed (exit $LASTEXITCODE)" }
}

if ($Release) {
    $Installer = $true
    # launcherd's build.rs refuses the placeholder release key when this is set.
    $env:TENFOOT_RELEASE = '1'
}

if (-not $SkipBuild) {
    if (-not $TenfootOnly) {
        Invoke-Step 'Building the spike 0.1 page' { npm run --silent build:spike01-ui }
        Invoke-Step 'Building the spike programs (release)' {
            cargo build --release -p spike-home-screen -p spike-launch-return -p spike-background-input -p spike-usb
        }
    }
    # The Slint UI (tenfoot.exe) replaced the Tauri one (Wave 4): no web page, no WebView2.
    Invoke-Step 'Building Tenfoot (Slint), launcherd and launcherctl (release)' {
        if ($Voice) { cargo build --release -p tenfoot-ui -p launcherd --features launcherd/voice }
        else { cargo build --release -p tenfoot-ui -p launcherd }
    }
}

if (Test-Path $dist) { Remove-Item -Recurse -Force $dist }
New-Item -ItemType Directory -Path $dist | Out-Null
if ($TenfootOnly) { $spikes = @() } else {
Copy-Item -Recurse (Join-Path $root 'spikes\common\ps') (Join-Path $dist 'common')

$runCmd = @'
@echo off
rem One command to run this spike. Options are passed on, for example: run.cmd -Runs 5
where powershell >nul 2>nul
if errorlevel 1 (
  echo MISSING: Windows PowerShell ^(powershell.exe^)
  echo   How to fix: this Windows build removed it. The spikes need Windows PowerShell 5.1.
  exit /b 1
)
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0run.ps1" %*
'@

foreach ($s in $spikes) {
    $name = "spike-$($s.Id)"
    $target = Join-Path $dist $name
    New-Item -ItemType Directory -Path $target | Out-Null
    Copy-Item (Join-Path $root "$($s.Folder)\run.ps1") $target
    foreach ($extra in $s.Extra) { Copy-Item (Join-Path $root "$($s.Folder)\$extra") $target }
    foreach ($exe in $s.Exe) {
        $built = Join-Path $root "target\release\$exe"
        if (-not (Test-Path $built)) { throw "$exe is not built; run without -SkipBuild" }
        Copy-Item $built $target
    }
    Set-Content -Path (Join-Path $target 'run.cmd') -Value $runCmd -Encoding ASCII
    $cleanup = "@echo off`r`nrem Removes this spike's browser profiles and test files; results are kept.`r`nrem cleanup.cmd -RemoveSpike also deletes this spike's program.`r`npowershell -NoProfile -ExecutionPolicy Bypass -File `"%~dp0..\common\cleanup.ps1`" -Spike $name -SpikeFolder `"%~dp0.`" %*`r`n"
    Set-Content -Path (Join-Path $target 'cleanup.cmd') -Value $cleanup -Encoding ASCII -NoNewline
}

$dispatcher = @'
@echo off
rem Runs one spike: run-spike.cmd 0.5 [options]
if "%~1"=="" (
  echo Usage: run-spike.cmd ^<spike^> [options]   for example: run-spike.cmd 0.5
  dir /b /ad "%~dp0spike-*"
  exit /b 1
)
if not exist "%~dp0spike-%~1\run.cmd" (
  echo There is no spike %~1 in this folder.
  exit /b 1
)
call "%~dp0spike-%~1\run.cmd" %2 %3 %4 %5 %6 %7 %8 %9
'@
Set-Content -Path (Join-Path $dist 'run-spike.cmd') -Value $dispatcher -Encoding ASCII
Copy-Item (Join-Path $root 'docs\phase0-results.md') (Join-Path $dist 'RESULTS-TEMPLATE.md')
Copy-Item (Join-Path $root 'docs\phase0-runbook.md') (Join-Path $dist 'RUNBOOK.md')
New-Item -ItemType Directory -Path (Join-Path $dist 'results') | Out-Null
}

# Tenfoot's stage folder for the installer.
$stage = Join-Path $dist 'tenfoot'
New-Item -ItemType Directory -Path (Join-Path $stage 'setup') | Out-Null
foreach ($exe in @('tenfoot.exe', 'launcherd.exe', 'launcherctl.exe')) {
    $built = Join-Path $root "target\release\$exe"
    if (-not (Test-Path $built)) { throw "$exe is not built; run without -SkipBuild" }
    Copy-Item $built $stage
}
Copy-Item (Join-Path $root 'scripts\setup\*') (Join-Path $stage 'setup')
New-Item -ItemType Directory -Path (Join-Path $stage 'resources') | Out-Null
Copy-Item -Recurse (Join-Path $root 'resources\icons') (Join-Path $stage 'resources\icons')
# The app logos (Simple Icons, CC0; scripts\make_logo_pack.py makes the file).
Copy-Item -Recurse (Join-Path $root 'resources\logos') (Join-Path $stage 'resources\logos')
# The app library's list (a copy is also built into the programs; this one can be updated in place).
Copy-Item (Join-Path $root 'resources\catalog.json') (Join-Path $stage 'resources\catalog.json')
# The bundled wallpapers (tenfoot.exe finds themes\default\wallpapers next to itself) and their licences.
New-Item -ItemType Directory -Path (Join-Path $stage 'themes\default\wallpapers') | Out-Null
Copy-Item (Join-Path $root 'themes\default\wallpapers\*.jpg') (Join-Path $stage 'themes\default\wallpapers')
Copy-Item (Join-Path $root 'themes\default\LICENSES.md') (Join-Path $stage 'themes\default')
# The fonts are built into tenfoot.exe; their licences ship next to it.
New-Item -ItemType Directory -Path (Join-Path $stage 'licenses') | Out-Null
Copy-Item (Join-Path $root 'launcher\slint\ui\fonts\OFL-*.txt') (Join-Path $stage 'licenses')
# The Rust libraries' notices (npm run notices regenerates them after a dependency change).
Copy-Item (Join-Path $root 'resources\licenses\THIRD-PARTY-NOTICES.html') (Join-Path $stage 'licenses')

if ($TestMedia -and -not $TenfootOnly) {
    $ffmpeg = Get-Command ffmpeg.exe -ErrorAction SilentlyContinue
    if (-not $ffmpeg) {
        Write-Warning 'ffmpeg is not installed on this laptop, so no test videos were made. Put your own files in dist\spike-0.11\media.'
    } else {
        $media = Join-Path $dist 'spike-0.11\media'
        New-Item -ItemType Directory -Path $media | Out-Null
        $source = '-f lavfi -i testsrc2=size=1920x1080:rate=30 -f lavfi -i sine=frequency=440 -t 40'
        Invoke-Step 'Making the H.264 test video' { cmd /c "ffmpeg -hide_banner -loglevel error -y $source -c:v libx264 -preset fast -b:v 6M -c:a aac `"$media\test-1080p-h264.mp4`"" }
        Invoke-Step 'Making the VP9 test video' { cmd /c "ffmpeg -hide_banner -loglevel error -y $source -c:v libvpx-vp9 -deadline realtime -cpu-used 8 -b:v 5M -c:a libopus `"$media\test-1080p-vp9.webm`"" }
        Invoke-Step 'Making the HEVC test video' { cmd /c "ffmpeg -hide_banner -loglevel error -y $source -c:v libx265 -preset ultrafast -b:v 4M -c:a aac `"$media\test-1080p-hevc.mp4`"" }
    }
}

Write-Host ''
Write-Host 'Size of each spike folder (the Wyse has a small flash drive):'
$total = 0
foreach ($dir in Get-ChildItem $dist -Directory) {
    $bytes = (Get-ChildItem $dir.FullName -Recurse -File | Measure-Object Length -Sum).Sum
    if (-not $bytes) { $bytes = 0 }
    $total += $bytes
    Write-Host ('  {0,-12} {1,8:N1} MB' -f $dir.Name, ($bytes / 1MB))
}
Write-Host ('  {0,-12} {1,8:N1} MB' -f 'total', ($total / 1MB))

if ($Zip) {
    $zipPath = Join-Path $root 'dist-phase0.zip'
    if (Test-Path $zipPath) { Remove-Item $zipPath }
    Compress-Archive -Path (Join-Path $dist '*') -DestinationPath $zipPath
    Write-Host "Zip: $zipPath"
}
if ($Installer) {
    $installerArgs = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $root 'installer\build.ps1'), '-Stage', $stage)
    if ($Release) { $installerArgs += '-Release' }
    Invoke-Step 'Building the installer' { & powershell.exe @installerArgs }
}
Write-Host "Done: $dist. Copy the whole folder to the Wyse and read RUNBOOK.md."
