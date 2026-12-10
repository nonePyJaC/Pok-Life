param(
    [Parameter(Mandatory=$true)][string]$Exe,
    [ValidateSet('static','walk','sleep','hidden')][string[]]$Scenario = @('static','walk','sleep','hidden'),
    [ValidateRange(5,86400)][int]$Seconds = 15,
    [ValidateRange(0,120)][int]$Warmup = 3,
    [string]$Output
)

$ErrorActionPreference = 'Stop'
if ($Warmup -ge $Seconds) { throw 'Warmup must be shorter than Seconds.' }
if (-not $Output) { $Output = Join-Path (Get-Location) ('benchmark-play-' + (Get-Date -Format 'yyyyMMdd-HHmmss') + '.json') }
$exePath = (Resolve-Path -LiteralPath $Exe).Path
$root = Split-Path -Parent $PSScriptRoot
$oldData = $env:POKELIFE_DATA_DIR
$temp = Join-Path ([IO.Path]::GetTempPath()) ('pokelife-bench-' + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $temp | Out-Null
$runs = @()

try {
    $env:POKELIFE_DATA_DIR = $temp
    foreach ($case in $Scenario) {
        $stdout = Join-Path $temp "$case.out"
        $stderr = Join-Path $temp "$case.err"
        $start = @{
            FilePath = $exePath; ArgumentList = @('--smoke-play',$case,$Seconds)
            WorkingDirectory = $root; WindowStyle = 'Hidden'; PassThru = $true
            RedirectStandardOutput = $stdout; RedirectStandardError = $stderr
        }
        $process = Start-Process @start
        $watch = [Diagnostics.Stopwatch]::StartNew()
        $records = [Collections.Generic.List[object]]::new()
        try {
            while (-not $process.WaitForExit(500)) {
                $process.Refresh()
                if ($watch.Elapsed.TotalSeconds -lt $Warmup) { continue }
                try {
                    $records.Add([pscustomobject]@{
                        t = $watch.Elapsed.TotalSeconds
                        working_set_mb = $process.WorkingSet64 / 1e6
                        private_mb = $process.PrivateMemorySize64 / 1e6
                        cpu_seconds = $process.TotalProcessorTime.TotalSeconds
                        handles = $process.HandleCount
                        threads = $process.Threads.Count
                    })
                } catch {
                    if (-not $process.HasExited) { throw }
                }
            }
            if ($process.ExitCode -ne 0) { throw (Get-Content -Raw -LiteralPath $stderr) }
        } finally {
            if (-not $process.HasExited) { Stop-Process -Id $process.Id }
            $process.Dispose()
        }
        if ($records.Count -lt 2) { throw 'Not enough samples.' }
        $sorted = @($records.working_set_mb | Sort-Object)
        $p95 = [int][Math]::Ceiling(0.95 * $sorted.Count) - 1
        $first = $records[0]
        $last = $records[$records.Count - 1]
        $runs += [pscustomobject]@{
            scenario = $case
            window_result = (Get-Content -Raw -LiteralPath $stdout).Trim()
            cpu_pct_machine = 100 * ($last.cpu_seconds - $first.cpu_seconds) / (($last.t - $first.t) * [Environment]::ProcessorCount)
            working_set_p95_mb = $sorted[$p95]
            working_set_peak_mb = $sorted[-1]
            private_peak_mb = ($records.private_mb | Measure-Object -Maximum).Maximum
            samples = $records.ToArray()
        }
    }
    [ordered]@{
        os = [Environment]::OSVersion.VersionString
        cpu = $env:PROCESSOR_IDENTIFIER
        logical_cpus = [Environment]::ProcessorCount
        measured_utc = [DateTime]::UtcNow.ToString('o')
        exe_sha256 = (Get-FileHash -Algorithm SHA256 -LiteralPath $exePath).Hash
        seconds = $Seconds
        warmup = $Warmup
        runs = $runs
    } | ConvertTo-Json -Depth 6 | Set-Content -Encoding utf8 -LiteralPath $Output
    $runs | Format-Table scenario, window_result, cpu_pct_machine, working_set_p95_mb, working_set_peak_mb
} finally {
    $env:POKELIFE_DATA_DIR = $oldData
    Remove-Item -LiteralPath $temp -Recurse
}
