param([Parameter(Mandatory=$true)][string]$Exe)
$ErrorActionPreference = 'Stop'
$exePath = (Resolve-Path -LiteralPath $Exe).Path
$root = Split-Path -Parent $PSScriptRoot
$results = @()
foreach ($mode in @('--static', '--isolated')) {
    $log = [IO.Path]::GetTempFileName()
    $errors = [IO.Path]::GetTempFileName()
    try {
        $p = Start-Process -FilePath $exePath -ArgumentList $mode -WorkingDirectory $root -WindowStyle Hidden -PassThru -RedirectStandardOutput $log -RedirectStandardError $errors
        $rows = @()
        $watch = [Diagnostics.Stopwatch]::StartNew()
        while ($true) {
            Start-Sleep -Milliseconds 500
            $p.Refresh()
            if ($p.HasExited) { break }
            $rows += [pscustomobject]@{
                t = $watch.Elapsed.TotalSeconds
                ws_mib = $p.WorkingSet64 / 1MB
                private_mib = $p.PrivateMemorySize64 / 1MB
                cpu_seconds = $p.TotalProcessorTime.TotalSeconds
                handles = $p.HandleCount
            }
        }
        $p.WaitForExit()
        if ($p.ExitCode -ne 0) { throw (Get-Content -Raw -LiteralPath $errors) }
        if ($rows.Count -lt 2) { throw 'Probe stopped before sufficient samples were taken.' }
        $first, $last = $rows[0], $rows[-1]
        $pct = 100 * ($last.cpu_seconds - $first.cpu_seconds) / (($last.t - $first.t) * [Environment]::ProcessorCount)
        $results += [pscustomobject]@{
            mode = $mode
            message = (Get-Content -Raw -LiteralPath $log).Trim()
            cpu_pct_machine = [math]::Round($pct, 4)
            ws_peak_mib = [math]::Round(($rows.ws_mib | Measure-Object -Maximum).Maximum, 3)
            private_peak_mib = [math]::Round(($rows.private_mib | Measure-Object -Maximum).Maximum, 3)
            samples = $rows
        }
    } finally {
        if ($p) { $p.Dispose() }
        Remove-Item -LiteralPath $log,$errors -ErrorAction SilentlyContinue
    }
}
$data = [ordered]@{
    os = [Environment]::OSVersion.VersionString
    logical_cpu = [Environment]::ProcessorCount
    cpu_id = $env:PROCESSOR_IDENTIFIER
    measured_utc = [DateTime]::UtcNow.ToString('o')
    exe_bytes = (Get-Item -LiteralPath $exePath).Length
    sample_interval_ms = 500
    runs = $results
}
$data | ConvertTo-Json -Depth 6 | Set-Content -Encoding utf8 -LiteralPath (Join-Path $root 'research/benchmark.json')
$results | Select-Object mode,message,cpu_pct_machine,ws_peak_mib,private_peak_mib | Format-Table -AutoSize
