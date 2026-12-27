# Shared helpers for the component installers in scripts\setup\ (first-time
# setup wizard, step 2). The daemon (launcherd) runs these scripts; the UI never
# does (CONTRIBUTING.md rule 1). Windows PowerShell 5.1 compatible.
#
# Output contract, one line each, read by the daemon:
#   STAGE: downloading | checking | installing | done | failed
#   MISSING: <what>  How to fix: <how>
#   RESULT: {"component":"...","ok":true|false,"message":"...","dryRun":false,"path":"..."}
#           (path: what was found, the program's path or, for WebView2, its version)
# The RESULT line is always the last line. Exit codes: 0 ready (installed or
# already there), 1 failed, 2 refused because a check failed (signature, hash,
# download source), 3 not enough free space.
#
# Security rules for every download:
# - only from the official source (or winget, which checks the hash in its manifest);
# - HTTPS only, and the final host after redirects must be on the component's list;
# - Authenticode signature with the expected publisher checked before anything runs;
#   where the publisher does not sign (mpv, Stremio Service, VacuumTube), the
#   SHA-256 published by GitHub for the release asset is the check, and the
#   output says so plainly;
# - each download goes into its own new folder under %TEMP%\tenfoot-setup, which
#   is deleted afterwards.

Set-StrictMode -Version 2.0

$script:ExitReady = 0
$script:ExitFailed = 1
$script:ExitRefused = 2
$script:ExitNoSpace = 3
$script:LastExit = 0

# The exit code of the last Invoke-ComponentSetup (scripts end with: exit (Get-SetupExitCode)).
function Get-SetupExitCode { return $script:LastExit }

function Initialize-Setup {
    # Windows PowerShell 5.1 defaults to TLS 1.0 on older builds.
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    # The progress bar makes Invoke-WebRequest many times slower in 5.1.
    $global:ProgressPreference = 'SilentlyContinue'
}

function Write-Stage([ValidateSet('downloading', 'checking', 'installing', 'done', 'failed')][string]$Stage, [string]$Text = '') {
    Write-Output ("STAGE: {0}" -f $Stage)
    if ($Text) { Write-Output ("  {0}" -f $Text) }
}

function Write-Info([string]$Text) { Write-Output ("  {0}" -f $Text) }

function Write-Missing([string]$What, [string]$HowToFix) {
    Write-Output ("MISSING: {0}  How to fix: {1}" -f $What, $HowToFix)
}

function Write-Result([string]$Component, [bool]$Ok, [string]$Message, [string]$Path = '', [bool]$DryRun = $false) {
    $o = [ordered]@{ component = $Component; ok = $Ok; message = $Message; dryRun = $DryRun }
    if ($Path) { $o.path = $Path }
    Write-Output ("RESULT: {0}" -f (New-Object psobject -Property $o | ConvertTo-Json -Compress))
}

# The Wyse has a small flash drive: check before downloading.
function Assert-FreeSpace([string]$Folder, [int]$NeededMB) {
    $root = [IO.Path]::GetPathRoot([IO.Path]::GetFullPath($Folder))
    $drive = Get-CimInstance Win32_LogicalDisk -Filter ("DeviceID='{0}'" -f $root.TrimEnd('\'))
    if (-not $drive) { return }
    $freeMB = [math]::Floor($drive.FreeSpace / 1MB)
    if ($freeMB -lt $NeededMB) {
        throw ("Not enough space: {0} needs about {1} MB free and has {2} MB. Delete films, downloads or old programs, then try again." -f $root, $NeededMB, $freeMB)
    }
}

function New-DownloadFolder {
    $base = Join-Path $env:TEMP 'tenfoot-setup'
    $dir = Join-Path $base ([guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $dir -Force | Out-Null
    return $dir
}

function Remove-DownloadFolder([string]$Dir) {
    if ($Dir -and (Test-Path $Dir)) { Remove-Item -Recurse -Force $Dir -ErrorAction SilentlyContinue }
}

function Test-HostAllowed([string]$HostName, [string[]]$AllowedDomains) {
    foreach ($d in $AllowedDomains) {
        if ($HostName -eq $d -or $HostName.EndsWith('.' + $d)) { return $true }
    }
    return $false
}

# Downloads over HTTPS and refuses a file that ended up on a host not on the list.
function Save-Download([string]$Url, [string]$Path, [string[]]$AllowedDomains) {
    $uri = [Uri]$Url
    if ($uri.Scheme -ne 'https' -or -not (Test-HostAllowed $uri.Host $AllowedDomains)) {
        throw ("Refused: {0} is not an official download address." -f $Url)
    }
    $response = Invoke-WebRequest -UseBasicParsing -Uri $Url -OutFile $Path -PassThru
    # 5.1: BaseResponse is a HttpWebResponse; 7.x: an HttpResponseMessage.
    $final = $null
    if ($response.BaseResponse.PSObject.Properties['ResponseUri']) { $final = $response.BaseResponse.ResponseUri }
    elseif ($response.BaseResponse.PSObject.Properties['RequestMessage']) { $final = $response.BaseResponse.RequestMessage.RequestUri }
    if ($final -and ($final.Scheme -ne 'https' -or -not (Test-HostAllowed $final.Host $AllowedDomains))) {
        Remove-Item -Force $Path -ErrorAction SilentlyContinue
        throw ("Refused: the download was redirected to {0}, which is not an official address." -f $final.Host)
    }
}

# Valid Authenticode signature whose signer's organisation is the expected publisher.
function Test-Publisher([string]$Path, [string]$Publisher) {
    $sig = Get-AuthenticodeSignature -FilePath $Path
    $subject = ''
    if ($sig.SignerCertificate) { $subject = $sig.SignerCertificate.Subject }
    $org = ''
    # O="Brave Software, Inc." is quoted because of its comma; O=Google LLC is not.
    if ($subject -match '(?:^|,\s*)O=(?:"([^"]+)"|([^,]+))') {
        if ($Matches[1]) { $org = $Matches[1] } else { $org = $Matches[2].Trim() }
    }
    return [pscustomobject]@{
        Ok      = ($sig.Status -eq 'Valid' -and $org -eq $Publisher)
        Status  = [string]$sig.Status
        Signer  = $org
        Subject = $subject
    }
}

function Assert-Publisher([string]$Path, [string]$Publisher) {
    $check = Test-Publisher $Path $Publisher
    if (-not $check.Ok) {
        throw ("Refused: the installer's signature is not valid for {0} (status {1}, signer '{2}'). It was not run." -f $Publisher, $check.Status, $check.Signer)
    }
    Write-Info ("Signature checked: {0}" -f $check.Signer)
}

function Assert-Sha256([string]$Path, [string]$Expected) {
    $want = ($Expected -replace '^sha256:', '').ToUpperInvariant()
    if ($want -notmatch '^[0-9A-F]{64}$') { throw 'Refused: GitHub published no SHA-256 for this file, so it cannot be checked.' }
    $got = (Get-FileHash -Algorithm SHA256 -Path $Path).Hash.ToUpperInvariant()
    if ($got -ne $want) { throw ("Refused: the file's SHA-256 ({0}) is not the one GitHub published ({1}). It was not used." -f $got, $want) }
    Write-Info ('SHA-256 matches the value GitHub published for this release file.')
}

# The newest release asset whose name matches, with GitHub's own SHA-256.
# -TagPattern: for repositories with several products (BackWhenTV has Android and
# Windows releases), the newest published, non-draft, non-prerelease release whose
# tag matches, instead of releases/latest.
function Get-GitHubAsset([string]$Repo, [string]$NamePattern, [string]$TagPattern = '') {
    $headers = @{ Accept = 'application/vnd.github+json' }
    if ($TagPattern) {
        $all = Invoke-RestMethod -UseBasicParsing -Uri ("https://api.github.com/repos/{0}/releases?per_page=50" -f $Repo) -Headers $headers
        $release = @($all) | Where-Object { -not $_.draft -and -not $_.prerelease -and $_.tag_name -match $TagPattern } |
            Sort-Object { [datetime]$_.published_at } -Descending | Select-Object -First 1
        if (-not $release) { throw ("{0} has no release whose tag matches {1}." -f $Repo, $TagPattern) }
    } else {
        $release = Invoke-RestMethod -UseBasicParsing -Uri ("https://api.github.com/repos/{0}/releases/latest" -f $Repo) -Headers $headers
    }
    $asset = $release.assets | Where-Object { $_.name -match $NamePattern } | Select-Object -First 1
    if (-not $asset) { throw ("The latest {0} release ({1}) has no file matching {2}." -f $Repo, $release.tag_name, $NamePattern) }
    $digest = ''
    if ($asset.PSObject.Properties['digest'] -and $asset.digest) { $digest = [string]$asset.digest }
    return [pscustomobject]@{
        Tag    = [string]$release.tag_name
        Name   = [string]$asset.name
        Url    = [string]$asset.browser_download_url
        Digest = $digest
        SizeMB = [math]::Ceiling($asset.size / 1MB)
    }
}

$script:GitHubDomains = @('github.com', 'githubusercontent.com')

function Find-Winget {
    $cmd = Get-Command winget.exe -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    return $null
}

# winget checks the installer's hash against its manifest before running it.
function Invoke-WingetInstall([string]$Id, [switch]$UserScope) {
    $winget = Find-Winget
    if (-not $winget) { throw 'winget is not on this computer.' }
    $wingetArgs = @('install', '--id', $Id, '--exact', '--silent', '--source', 'winget',
        '--accept-package-agreements', '--accept-source-agreements', '--disable-interactivity')
    if ($UserScope) { $wingetArgs += @('--scope', 'user') }
    & $winget @wingetArgs | ForEach-Object { Write-Info $_ }
    if ($LASTEXITCODE -ne 0) { throw ("winget could not install {0} (exit code {1})." -f $Id, $LASTEXITCODE) }
}

# winget writes UTF-8 when the console's code page says so. Hidden under the
# daemon there may be no console to set: then nothing changes.
function Set-Utf8Console {
    try { [Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false } catch { }
}

# One line of winget's output as plain text: a spinner or progress bar redraws
# its line with CR, so only what follows the last CR counts; spinner frames
# and progress bars come back empty.
function ConvertTo-PlainLine([string]$Line) {
    $cr = $Line.LastIndexOf([char]13)
    if ($cr -ge 0) { $Line = $Line.Substring($cr + 1) }
    $Line = $Line.TrimEnd()
    if ($Line -match '^\s*[-\\|/]\s*$') { return '' }
    # The progress bar's blocks (U+2588, U+2592).
    if ($Line.IndexOf([char]0x2588) -ge 0 -or $Line.IndexOf([char]0x2592) -ge 0) { return '' }
    return $Line
}

# JSON with every character past ASCII written as \uXXXX, so the daemon reads
# it the same whatever the console's code page is.
function ConvertTo-AsciiJson($Object) {
    $json = $Object | ConvertTo-Json -Compress -Depth 5
    $sb = New-Object System.Text.StringBuilder
    foreach ($c in $json.ToCharArray()) {
        if ([int]$c -gt 126) { [void]$sb.AppendFormat('\u{0:x4}', [int]$c) } else { [void]$sb.Append($c) }
    }
    return $sb.ToString()
}

function Invoke-Installer([string]$Path, [string[]]$Arguments, [int]$TimeoutMinutes = 20) {
    $p = Start-Process -FilePath $Path -ArgumentList $Arguments -PassThru -WindowStyle Hidden
    if (-not $p.WaitForExit($TimeoutMinutes * 60 * 1000)) {
        throw ("The installer did not finish within {0} minutes." -f $TimeoutMinutes)
    }
    return $p.ExitCode
}

# Unzips a checked archive into a per-user program folder, replacing an older copy.
function Install-ZipToFolder([string]$Zip, [string]$Target) {
    $staging = $Target + '.new'
    if (Test-Path $staging) { Remove-Item -Recurse -Force $staging }
    Expand-Archive -Path $Zip -DestinationPath $staging -Force
    # Some archives hold one top folder; use its contents.
    $items = @(Get-ChildItem $staging)
    if ($items.Count -eq 1 -and $items[0].PSIsContainer) { $staging = $items[0].FullName }
    if (Test-Path $Target) { Remove-Item -Recurse -Force $Target }
    New-Item -ItemType Directory -Force -Path (Split-Path $Target -Parent) | Out-Null
    Move-Item -Path $staging -Destination $Target
    if (Test-Path ($Target + '.new')) { Remove-Item -Recurse -Force ($Target + '.new') }
}

# -DisplayName may hold wildcards ("BackWhenTV *": its entry carries the version).
function Get-UninstallEntry([string]$DisplayName) {
    $keys = @(
        'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*',
        'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*',
        'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*'
    )
    foreach ($k in $keys) {
        $hit = Get-ItemProperty $k -ErrorAction SilentlyContinue |
            Where-Object { $_.PSObject.Properties['DisplayName'] -and $_.DisplayName -like $DisplayName } |
            Select-Object -First 1
        if ($hit) { return $hit }
    }
    return $null
}

# ---- Detection (also used by Test-Components.ps1 for the wizard's system check) ----

function Get-WebView2Version {
    $guid = '{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
    $keys = @(
        "HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\$guid",
        "HKLM:\SOFTWARE\Microsoft\EdgeUpdate\Clients\$guid",
        "HKCU:\Software\Microsoft\EdgeUpdate\Clients\$guid"
    )
    foreach ($k in $keys) {
        $pv = (Get-ItemProperty $k -ErrorAction SilentlyContinue)
        if ($pv -and $pv.PSObject.Properties['pv'] -and $pv.pv -and $pv.pv -ne '0.0.0.0') { return [string]$pv.pv }
    }
    return $null
}

function Find-FirstFile([string[]]$Candidates) {
    foreach ($c in $Candidates) { if ($c -and (Test-Path $c)) { return $c } }
    return $null
}

function Find-BrowserExe([ValidateSet('Edge', 'Helium', 'Brave', 'Chrome')][string]$Name) {
    $pf86 = ${env:ProgramFiles(x86)}
    switch ($Name) {
        'Edge' { return Find-FirstFile @("$pf86\Microsoft\Edge\Application\msedge.exe", "$env:ProgramFiles\Microsoft\Edge\Application\msedge.exe") }
        'Helium' { return Find-FirstFile @("$env:LOCALAPPDATA\imput\Helium\Application\chrome.exe", "$env:ProgramFiles\imput\Helium\Application\chrome.exe") }
        'Brave' { return Find-FirstFile @("$env:LOCALAPPDATA\BraveSoftware\Brave-Browser\Application\brave.exe", "$env:ProgramFiles\BraveSoftware\Brave-Browser\Application\brave.exe", "$pf86\BraveSoftware\Brave-Browser\Application\brave.exe") }
        'Chrome' { return Find-FirstFile @("$env:LOCALAPPDATA\Google\Chrome\Application\chrome.exe", "$env:ProgramFiles\Google\Chrome\Application\chrome.exe", "$pf86\Google\Chrome\Application\chrome.exe") }
    }
}

# A Chromium browser's major version from its program's file version; $null for
# Helium (its own version, not Chromium's) or when it cannot be read.
# Under 96 is too old for streaming sites (WebAssembly reference types; see
# launcher_core::browsers::OLDEST_CHROMIUM).
function Get-BrowserMajor([string]$Name, [string]$Exe) {
    if ($Name -eq 'Helium' -or -not $Exe) { return $null }
    try {
        $v = (Get-Item -LiteralPath $Exe -ErrorAction Stop).VersionInfo.ProductVersion
        if ($v -match '^(\d+)\.') { return [int]$Matches[1] }
    } catch { }
    return $null
}

function Find-StremioService {
    return Find-FirstFile @(
        "$env:LOCALAPPDATA\Programs\StremioService\stremio-service.exe",
        "$env:LOCALAPPDATA\Programs\stremio-service\stremio-service.exe",
        "$env:ProgramFiles\Stremio Service\stremio-service.exe",
        "${env:ProgramFiles(x86)}\Stremio Service\stremio-service.exe"
    )
}

function Find-Mpv {
    $hit = Find-FirstFile @("$env:LOCALAPPDATA\Programs\mpv\mpv.exe", "$env:ProgramFiles\mpv\mpv.exe")
    if ($hit) { return $hit }
    $cmd = Get-Command mpv.exe -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    return $null
}

# VacuumTube's per-user NSIS install (electron-builder): the uninstall entry, or the usual path.
function Find-VacuumTube {
    $default = "$env:LOCALAPPDATA\Programs\VacuumTube\VacuumTube.exe"
    $entry = Get-UninstallEntry 'VacuumTube'
    if ($entry -and $entry.PSObject.Properties['InstallLocation'] -and $entry.InstallLocation) {
        $exe = Join-Path $entry.InstallLocation 'VacuumTube.exe'
        if (Test-Path $exe) { return $exe }
    }
    if (Test-Path $default) { return $default }
    return $null
}

# BackWhenTV's per-user NSIS install. Its uninstall entry has no InstallLocation;
# the program is named in DisplayIcon ("...\BackWhenTV.exe,0"). Verified 6 Dec 2026, v1.1.0.
function Find-BackWhenTV {
    $default = "$env:LOCALAPPDATA\Programs\backwhentv-windows\BackWhenTV.exe"
    $entry = Get-UninstallEntry 'BackWhenTV*'
    if ($entry -and $entry.PSObject.Properties['DisplayIcon'] -and $entry.DisplayIcon) {
        $exe = ($entry.DisplayIcon -replace ',\d+$', '').Trim('"')
        if (Test-Path $exe) { return $exe }
    }
    if (Test-Path $default) { return $default }
    return $null
}

# The display adapter and whether a real driver is in use (not Microsoft's basic one).
function Get-GraphicsStatus {
    # A real graphics card (PCI) before virtual displays from streaming or
    # remote-desktop tools, which Windows may list first.
    $gpu = Get-CimInstance Win32_VideoController -ErrorAction SilentlyContinue |
        Sort-Object { if ([string]$_.PNPDeviceID -like 'PCI\*') { 0 } else { 1 } } |
        Select-Object -First 1
    if (-not $gpu) { return [pscustomobject]@{ Present = $false; Name = 'No display adapter found' } }
    $basic = $gpu.Name -match 'Basic Display|Basic Render' -or -not $gpu.DriverVersion
    # The maker comes from the hardware ID, which Windows keeps even with its
    # basic driver (then the name is only "Microsoft Basic Display Adapter").
    $vendor = switch -Regex ([string]$gpu.PNPDeviceID) {
        'VEN_1002' { 'AMD'; break }
        'VEN_10DE' { 'NVIDIA'; break }
        'VEN_8086' { 'Intel'; break }
        default { '' }
    }
    return [pscustomobject]@{
        Present = -not $basic; Name = [string]$gpu.Name; Driver = [string]$gpu.DriverVersion; Vendor = $vendor
    }
}

# ---- The common flow of every installer script ----
#
# -Detect   returns the installed path/version, or $null
# -Official installs from the official download (gets a fresh download folder)
# -WingetId used when -Source Winget, or as the fallback with -Source Auto
# -Plan     lines printed by -DryRun (nothing is downloaded or run)
function Invoke-ComponentSetup {
    param(
        [string]$Component,
        [string]$Name,
        [scriptblock]$Detect,
        [scriptblock]$Official,
        [string]$WingetId = '',
        [switch]$WingetUserScope,
        [string[]]$Plan,
        [string]$HowToFixByHand,
        [switch]$DryRun,
        [ValidateSet('Auto', 'Official', 'Winget')][string]$Source = 'Auto',
        [switch]$Force
    )
    Initialize-Setup
    Write-Output ("Tenfoot setup: {0}" -f $Name)
    $found = & $Detect
    if ($found -and -not $Force) {
        Write-Info ("Already installed: {0}" -f $found)
        Write-Stage done
        Write-Result $Component $true ("{0} is already installed." -f $Name) ([string]$found) ([bool]$DryRun)
        $script:LastExit = $script:ExitReady
        return
    }
    if ($DryRun) {
        Write-Info 'Dry run: nothing is downloaded, installed or started.'
        foreach ($line in $Plan) { Write-Info $line }
        if ($WingetId) {
            if (Find-Winget) { Write-Info ("winget is present; fallback: winget install --id {0}" -f $WingetId) }
            else { Write-Info 'winget is not present; only the official download would be used.' }
        }
        Write-Result $Component $true ("Dry run: {0} would be installed." -f $Name) '' $true
        $script:LastExit = $script:ExitReady
        return
    }

    $dir = $null
    try {
        $useWinget = $Source -eq 'Winget'
        if (-not $useWinget) {
            try {
                $dir = New-DownloadFolder
                & $Official $dir
            } catch {
                $message = $_.Exception.Message
                # A failed check is never retried another way.
                if ($message -like 'Refused:*' -or $Source -eq 'Official' -or -not $WingetId -or -not (Find-Winget)) { throw }
                Write-Info ("The official download did not work ({0}). Trying winget." -f $message)
                $useWinget = $true
            }
        }
        if ($useWinget) {
            if (-not $WingetId) { throw ("{0} is not offered through winget here." -f $Name) }
            Write-Stage installing ("winget install --id {0}" -f $WingetId)
            Invoke-WingetInstall $WingetId -UserScope:$WingetUserScope
        }
        $after = & $Detect
        if (-not $after) { throw ("The installer finished, but {0} was not found afterwards." -f $Name) }
        Write-Stage done
        Write-Result $Component $true ("{0} is installed." -f $Name) ([string]$after)
        $script:LastExit = $script:ExitReady
    } catch {
        $message = $_.Exception.Message
        Write-Stage failed $message
        Write-Missing $Name $HowToFixByHand
        Write-Result $Component $false $message
        if ($message -like 'Refused:*') { $script:LastExit = $script:ExitRefused }
        elseif ($message -like 'Not enough space*') { $script:LastExit = $script:ExitNoSpace }
        else { $script:LastExit = $script:ExitFailed }
    } finally {
        Remove-DownloadFolder $dir
    }
}

Export-ModuleMember -Function * -Variable ExitReady, ExitFailed, ExitRefused, ExitNoSpace, GitHubDomains
