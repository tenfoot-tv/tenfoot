# Installs one package from the Windows app store for "Add an app" on the TV
# (plan amendment "App search and install from the TV", owner's request of
# 12 December 2026). Run by launcherd, never by the UI (CONTRIBUTING.md rule 1),
# after the viewer chose the package in a Find-Package.ps1 list. By hand:
#
#   powershell -NoProfile -ExecutionPolicy Bypass -File Install-Package.ps1 -Id VideoLAN.VLC -Source winget [-DryRun]
#
# winget installs it silently, for this user only (--scope user on winget's
# own source; Store apps are always per user), with no administrator: a
# package that can only be installed for everyone is refused plainly, never
# raised to an administrator prompt on the TV. winget checks the installer's
# hash against its manifest before running it.
#
# Output (the contract in SetupCommon.psm1): STAGE lines, indented info lines,
# then one last line
#   RESULT: {"component":"package","ok":true|false,"message":"...","dryRun":false,"name":"..."}
# (name: the package's full name, as winget found it, when it said so).
# The ID is checked first: winget IDs are letters, digits and . - _ + starting
# with a letter or digit; Store IDs are 12 or 14 capitals and digits.
param(
    [Parameter(Mandatory = $true)][string]$Id,
    [ValidateSet('winget', 'msstore')][string]$Source = 'winget',
    [switch]$DryRun
)
$ErrorActionPreference = 'Stop'
Import-Module (Join-Path $PSScriptRoot 'SetupCommon.psm1') -Force

# winget's results (AppInstallerCLI error codes, as signed 32-bit numbers).
$UpdateNotApplicable = -1978335189   # 0x8A15002B: already there, nothing newer
$AlreadyInstalled = -1978335135      # 0x8A150061
$NoApplicableInstaller = -1978335216 # 0x8A150010: none for this user (or this PC)
$NoPackageFound = -1978335212        # 0x8A150014

function Write-PackageResult([bool]$Ok, [string]$Message, [string]$Name = '', [bool]$Dry = $false) {
    $o = [ordered]@{ component = 'package'; ok = $Ok; message = $Message; dryRun = $Dry }
    if ($Name) { $o.name = $Name }
    Write-Output ("RESULT: {0}" -f (ConvertTo-AsciiJson (New-Object psobject -Property $o)))
}

Initialize-Setup
Write-Output ("Tenfoot: installing {0} from the Windows app store ({1})" -f $Id, $Source)
$pattern = '^[A-Za-z0-9][A-Za-z0-9.\-_+]*$'
if ($Source -eq 'msstore') { $pattern = '^[0-9A-Z]{12}([0-9A-Z]{2})?$' }
if ($Id.Length -gt 128 -or $Id -cnotmatch $pattern) {
    Write-Stage failed
    Write-PackageResult $false 'That is not an app Tenfoot can install.'
    exit 2
}
$winget = Find-Winget
if (-not $winget) {
    Write-Stage failed
    Write-Missing 'winget (App Installer)' 'Install App Installer from the Microsoft Store, or from https://aka.ms/getwinget.'
    Write-PackageResult $false "This PC has no winget, so Tenfoot can't install apps from the Windows app store."
    exit 1
}
$wingetArgs = @('install', '--id', $Id, '--exact', '--source', $Source, '--silent',
    '--accept-package-agreements', '--accept-source-agreements', '--disable-interactivity')
if ($Source -eq 'winget') { $wingetArgs += @('--scope', 'user') }

if ($DryRun) {
    Write-Info 'Dry run: nothing is downloaded, installed or started.'
    Write-Info ("winget: {0}" -f $winget)
    Write-Info ("Would run: winget {0}" -f ($wingetArgs -join ' '))
    Write-PackageResult $true ("Dry run: {0} would be installed." -f $Id) '' $true
    exit 0
}

Set-Utf8Console
Write-Stage downloading
$script:Name = ''
$script:Installing = $false
& $winget @wingetArgs | ForEach-Object {
    $line = ConvertTo-PlainLine ([string]$_)
    if (-not $line.Trim()) { return }
    # "Found VLC media player [VideoLAN.VLC] Version 3.0.24" (English winget).
    if (-not $script:Name -and $line -match '^Found (.+) \[([^\]]+)\]') { $script:Name = $Matches[1].Trim() }
    if (-not $script:Installing -and $line -match 'Starting package install|Installing') {
        $script:Installing = $true
        Write-Stage installing
    }
    Write-Info ($line -replace '[^\x20-\x7E]', '')
}
$code = $LASTEXITCODE
$shown = $Id
if ($script:Name) { $shown = $script:Name }

switch ($code) {
    0 {
        Write-Stage done
        Write-PackageResult $true ("{0} is installed." -f $shown) $script:Name
        exit 0
    }
    { $_ -eq $UpdateNotApplicable -or $_ -eq $AlreadyInstalled } {
        Write-Stage done
        Write-PackageResult $true ("{0} was already on this PC." -f $shown) $script:Name
        exit 0
    }
    $NoApplicableInstaller {
        $message = "{0} can only be installed for everyone on this PC, which needs an administrator. Install it from the desktop instead." -f $shown
        Write-Stage failed
        Write-PackageResult $false $message $script:Name
        exit 1
    }
    $NoPackageFound {
        Write-Stage failed
        Write-PackageResult $false ("{0} is no longer in the Windows app store." -f $shown) $script:Name
        exit 1
    }
    default {
        Write-Stage failed
        Write-PackageResult $false ("{0} could not be installed (winget stopped with code {1})." -f $shown, $code) $script:Name
        exit 1
    }
}
