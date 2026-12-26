# Searches the Windows app store for "Add an app" on the TV (plan amendment
# "App search and install from the TV", owner's request of 12 December 2026):
# winget's own source and the Microsoft Store (msstore). Run by launcherd,
# never by the UI (CONTRIBUTING.md rule 1). Nothing is installed. By hand:
#
#   powershell -NoProfile -ExecutionPolicy Bypass -File Find-Package.ps1 -Query vlc [-Count 8]
#   powershell -NoProfile -ExecutionPolicy Bypass -File Find-Package.ps1 -SelfTest
#
# Output (the contract in SetupCommon.psm1): info lines, then one last line
#   RESULT: {"ok":true,"packages":[{"name":"...","id":"...","version":"...","source":"winget|msstore"}]}
# Without winget: a MISSING line and a RESULT with ok false and a plain message.
# The query may hold letters, digits, spaces and . - + _ only, and starts with a
# letter or digit, so nothing typed on the TV reaches winget as an option.
# -SelfTest checks the table reader on winget's real output and exits 0 or 1.
param(
    [string]$Query = '',
    [ValidateRange(1, 20)][int]$Count = 8,
    [switch]$SelfTest
)
$ErrorActionPreference = 'Stop'
Import-Module (Join-Path $PSScriptRoot 'SetupCommon.psm1') -Force

$WingetIdPattern = '^[A-Za-z0-9][A-Za-z0-9.\-_+]*$'
$StoreIdPattern = '^[0-9A-Z]{12}([0-9A-Z]{2})?$'

# winget's table: a header (Name, Id, Version, then Match or Source), a dashed
# line, one package a line, cut at the header's column starts (the header's
# words may be in another language, so their places count, not their names).
# A name cut short ends in an ellipsis; the "<additional entries truncated>"
# note, spinner frames and lines too short are left out.
function ConvertFrom-WingetTable([string[]]$Lines, [string]$Source) {
    $found = New-Object System.Collections.ArrayList
    $clean = @($Lines | ForEach-Object { ConvertTo-PlainLine ([string]$_) })
    $header = -1
    for ($i = 0; $i -lt $clean.Count - 1; $i++) {
        if ($clean[$i + 1] -match '^-{10,}$' -and $clean[$i].Trim()) { $header = $i; break }
    }
    if ($header -lt 0 -or $header + 2 -ge $clean.Count) { return $found.ToArray() }
    $h = $clean[$header]
    $starts = @([regex]::Matches($h, '(?<=^|\s)\S') | ForEach-Object { $_.Index })
    if ($starts.Count -lt 3) { return $found.ToArray() }
    $idPattern = $WingetIdPattern
    if ($Source -eq 'msstore') { $idPattern = $StoreIdPattern }
    foreach ($line in $clean[($header + 2)..($clean.Count - 1)]) {
        if (-not $line -or $line.TrimStart().StartsWith('<') -or $line.Length -le $starts[2]) { continue }
        $name = $line.Substring(0, $starts[1]).Trim()
        $id = $line.Substring($starts[1], $starts[2] - $starts[1]).Trim()
        $versionEnd = $line.Length
        if ($starts.Count -gt 3 -and $starts[3] -lt $line.Length) { $versionEnd = $starts[3] }
        $version = $line.Substring($starts[2], $versionEnd - $starts[2]).Trim()
        if (-not $name -or $id -cnotmatch $idPattern) { continue }
        if (-not $version -or $version -eq 'Unknown') { $version = $null }
        [void]$found.Add([ordered]@{ name = $name; id = $id; version = $version; source = $Source })
    }
    return $found.ToArray()
}

function Invoke-SelfTest {
    $e = [char]0x2026
    $winget = @(
        "   - `r   \ `r",
        'Name             Id                    Version    Match',
        '--------------------------------------------------------------',
        'VLC media player VideoLAN.VLC          3.0.24     Moniker: vlc',
        ('VLC media pl{0}    VideoLAN.VLC.Nightly  4.0.0      Tag: vlc' -f $e),
        'Streamlink       Streamlink.Streamlink 8.6.3-1    Tag: vlc',
        '<additional entries truncated due to result limit>'
    )
    $store = @(
        'Name    Id             Version',
        '------------------------------',
        'VLC     XPDM1ZW6815MQM Unknown',
        'VLC UWP 9NBLGGH4VVNH   Unknown'
    )
    $none = @('No package found matching input criteria.')
    $bad = 0
    $w = @(ConvertFrom-WingetTable $winget 'winget')
    $s = @(ConvertFrom-WingetTable $store 'msstore')
    $n = @(ConvertFrom-WingetTable $none 'winget')
    $checks = @(
        @('three winget packages', ($w.Count -eq 3)),
        @('the first name', ($w[0].name -eq 'VLC media player')),
        @('the first id', ($w[0].id -eq 'VideoLAN.VLC')),
        @('the first version', ($w[0].version -eq '3.0.24')),
        @('a name cut short', ($w[1].name -eq ('VLC media pl{0}' -f $e))),
        @('two Store packages', ($s.Count -eq 2)),
        @('a Store id', ($s[1].id -eq '9NBLGGH4VVNH')),
        @('no Store version', ($null -eq $s[0].version)),
        @('nothing found', ($n.Count -eq 0)),
        @('a query with a space', (Test-Query 'vlc player')),
        @('an option refused', (-not (Test-Query '--id'))),
        @('a semicolon refused', (-not (Test-Query 'vlc;calc'))),
        @('ASCII JSON', ((ConvertTo-AsciiJson @{ n = ('a{0}' -f $e) }) -eq '{"n":"a\u2026"}'))
    )
    foreach ($c in $checks) {
        if (-not $c[1]) { Write-Output ("SELF-TEST FAILED: {0}" -f $c[0]); $bad++ }
    }
    if ($bad) { exit 1 }
    Write-Output ("SELF-TEST: all {0} checks passed" -f $checks.Count)
    exit 0
}

function Test-Query([string]$Text) {
    $t = $Text.Trim()
    return ($t.Length -ge 1 -and $t.Length -le 60 -and $t -match '^[\p{L}\p{Nd}][\p{L}\p{Nd} .+_-]*$')
}

function Write-PackageResult([bool]$Ok, [object[]]$Packages, [string]$Message = '') {
    $o = [ordered]@{ ok = $Ok; packages = @($Packages) }
    if ($Message) { $o.message = $Message }
    Write-Output ("RESULT: {0}" -f (ConvertTo-AsciiJson (New-Object psobject -Property $o)))
}

if ($SelfTest) { Invoke-SelfTest }

Write-Output 'Tenfoot: searching the Windows app store'
if (-not (Test-Query $Query)) {
    Write-PackageResult $false @() 'Search the Windows app store with letters and numbers only.'
    exit 2
}
$winget = Find-Winget
if (-not $winget) {
    Write-Missing 'winget (App Installer)' 'Install App Installer from the Microsoft Store, or from https://aka.ms/getwinget.'
    Write-PackageResult $false @() "This PC has no winget, so Tenfoot can't look in the Windows app store."
    exit 1
}
Set-Utf8Console
$all = New-Object System.Collections.ArrayList
foreach ($source in @('winget', 'msstore')) {
    $wingetArgs = @('search', '--query', $Query.Trim(), '--source', $source, '--count', $Count,
        '--accept-source-agreements', '--disable-interactivity')
    $lines = @(& $winget @wingetArgs)
    $code = $LASTEXITCODE
    $found = @(ConvertFrom-WingetTable $lines $source)
    Write-Info ("{0}: {1} found (winget exit code {2})" -f $source, $found.Count, $code)
    foreach ($p in $found) { [void]$all.Add($p) }
}
Write-PackageResult $true $all.ToArray()
exit 0
