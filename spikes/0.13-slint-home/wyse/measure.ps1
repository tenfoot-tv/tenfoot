# Runs each Slint build full screen, moves the focus 20 times from inside the

# program (no key presses are sent to Windows), and records the program's own

# timings plus its memory. Results: results-wyse.txt next to this script.

param([switch]$LaptopCheck)  # build laptop: software only, small window, no OpenGL
$ErrorActionPreference = 'Continue'

Set-Location $PSScriptRoot

$out = Join-Path $PSScriptRoot 'results-wyse.txt'

"Tenfoot Slint test on $env:COMPUTERNAME, $(Get-Date -Format 'yyyy-MM-dd HH:mm')" | Set-Content $out

$cpu = (Get-CimInstance Win32_Processor).Name; $gpu = (Get-CimInstance Win32_VideoController | ForEach-Object { "$($_.Name) driver $($_.DriverVersion)" }) -join '; '

"CPU: $cpu" | Add-Content $out; "GPU: $gpu" | Add-Content $out

$os = Get-CimInstance Win32_OperatingSystem; "Windows: $($os.Caption) $($os.Version), RAM $([math]::Round($os.TotalVisibleMemorySize/1MB,1)) GB" | Add-Content $out

$runs = @(

    @{ Name = 'software full'; Exe = 'tenfoot-slint-software.exe'; Args = @() },

    @{ Name = 'software lite'; Exe = 'tenfoot-slint-software.exe'; Args = @('--lite') },

    @{ Name = 'opengl full'; Exe = 'tenfoot-slint-femtovg.exe'; Args = @() },

    @{ Name = 'opengl lite'; Exe = 'tenfoot-slint-femtovg.exe'; Args = @('--lite') }

)

if ($LaptopCheck) { $runs = @($runs[0]) }
foreach ($r in $runs) {

    "" | Add-Content $out; "== $($r.Name)" | Add-Content $out

    Write-Host "Measuring $($r.Name)..."

    $log = Join-Path $env:TEMP "tenfoot-slint-$([guid]::NewGuid()).txt"

    $argList = $(if ($LaptopCheck) { @('--size', '800x450') } else { @('--fullscreen') }) + $r.Args + @('--bench-focus', '20')

    $p = Start-Process -FilePath (Join-Path $PSScriptRoot $r.Exe) -ArgumentList $argList -RedirectStandardOutput $log -PassThru -WindowStyle Normal

    # Poll every 100 ms: CPU time after start-up (1.5 s), the peak memory, and

    # the last CPU time seen before the program ends after its 20 focus moves.

    $sw = [Diagnostics.Stopwatch]::StartNew(); $cpuStart = $null; $cpuLast = $null; $ws = 0; $priv = 0

    while (-not $p.HasExited -and $sw.Elapsed.TotalSeconds -lt 60) {

        try {

            $p.Refresh()

            $c = $p.TotalProcessorTime.TotalMilliseconds

            if ($null -eq $cpuStart -and $sw.Elapsed.TotalSeconds -ge 1.5) { $cpuStart = $c }

            $cpuLast = $c

            if ($p.WorkingSet64 -gt $ws) { $ws = $p.WorkingSet64 }

            if ($p.PrivateMemorySize64 -gt $priv) { $priv = $p.PrivateMemorySize64 }

        } catch { }

        Start-Sleep -Milliseconds 100

    }

    if (-not $p.HasExited) { "did not finish in 60 s; stopped" | Add-Content $out; Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue }

    else { "exit code $($p.ExitCode)" | Add-Content $out }

    "memory (peak): working set $([math]::Round($ws/1MB,1)) MB, private $([math]::Round($priv/1MB,1)) MB" | Add-Content $out

    if ($null -ne $cpuStart) {

        $ms = $cpuLast - $cpuStart

        "CPU time during the 20 focus moves: $([math]::Round($ms)) ms, about $([math]::Round($ms/20)) ms per move (each move animates for 150 ms; well under 150 means it keeps up)" | Add-Content $out

    }

    if (Test-Path $log) { Get-Content $log | Add-Content $out; Remove-Item $log -ErrorAction SilentlyContinue }

}

Write-Host "Saved $out"

