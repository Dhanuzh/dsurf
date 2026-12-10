<#
.SYNOPSIS
  RAM benchmark: dsurf (Shields on/off) vs Chrome vs Edge, Windows.

.DESCRIPTION
  For each browser x page, launches a fresh instance (separate profile for
  Chrome/Edge), waits, sums private working set over the browser's process
  tree (PLAN.md §3: never sum working set / RSS), kills it. Repeats
  -Samples times and reports the median. Live pages vary between runs (ads
  rotate); treat results as indicative until replayed pages (WPR) are used.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File tools\bench-windows.ps1 -Samples 3
#>
param(
  [string]$Dsurf = "$PSScriptRoot\..\target\bundle\dsurf.exe",
  [string[]]$Urls = @('https://example.com/', 'https://en.wikipedia.org/wiki/Web_browser', 'https://timesofindia.indiatimes.com/'),
  [int]$Samples = 1,
  [int]$Wait = 30,
  [string]$Out = "$PSScriptRoot\..\target\bench-windows.md"
)
$ErrorActionPreference = 'Stop'
$tmp = Join-Path $env:TEMP 'dsurf-bench'
New-Item -ItemType Directory -Force $tmp | Out-Null

$browsers = [ordered]@{
  'dsurf (Shields on)'  = @{ Exe = (Resolve-Path $Dsurf).Path; Args = { param($u) "--url=$u" } }
  'dsurf (Shields off)' = @{ Exe = (Resolve-Path $Dsurf).Path; Args = { param($u) "--url=$u --shields=off" } }
  'Chrome'              = @{ Exe = 'C:\Program Files\Google\Chrome\Application\chrome.exe'; Args = { param($u) "--user-data-dir=$tmp\chrome --no-first-run --no-default-browser-check $u" } }
  'Edge'                = @{ Exe = 'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe'; Args = { param($u) "--user-data-dir=$tmp\edge --no-first-run --no-default-browser-check $u" } }
}

function Measure-Tree([int]$rootId) {
  $all = Get-CimInstance Win32_Process
  $ids = New-Object System.Collections.Generic.HashSet[int]; [void]$ids.Add($rootId)
  do { $added = $false; foreach ($p in $all) { if ($ids.Contains([int]$p.ParentProcessId) -and $ids.Add([int]$p.ProcessId)) { $added = $true } } } while ($added)
  $perf = @{}; Get-CimInstance Win32_PerfFormattedData_PerfProc_Process | ForEach-Object { $perf[[int]$_.IDProcess] = $_.WorkingSetPrivate }
  $sum = 0; foreach ($id in $ids) { if ($perf.ContainsKey($id)) { $sum += $perf[$id] } }
  [pscustomobject]@{ MB = [math]::Round($sum / 1MB, 1); Procs = $ids.Count; Ids = $ids }
}

$rows = @()
foreach ($url in $Urls) {
  foreach ($name in $browsers.Keys) {
    $b = $browsers[$name]
    if (-not (Test-Path $b.Exe)) { Write-Warning "$name not found, skipped"; continue }
    $mbs = @(); $procs = 0
    for ($i = 0; $i -lt $Samples; $i++) {
      $p = Start-Process -FilePath $b.Exe -ArgumentList (& $b.Args $url) -PassThru
      Start-Sleep -Seconds $Wait
      $m = Measure-Tree $p.Id
      foreach ($id in $m.Ids) { Stop-Process -Id $id -Force -ErrorAction SilentlyContinue }
      Start-Sleep -Seconds 2
      $mbs += $m.MB; $procs = $m.Procs
    }
    $median = ($mbs | Sort-Object)[[int][math]::Floor($mbs.Count / 2)]
    Write-Host ("{0,-22} {1,-45} {2,8} MB  {3,3} procs" -f $name, $url, $median, $procs)
    $rows += [pscustomobject]@{ Page = $url; Browser = $name; MedianMB = $median; Processes = $procs }
  }
}

$md = @("# dsurf RAM benchmark (Windows)", "", "$(Get-Date -Format s), $Samples sample(s), $Wait s after launch, private working set summed over the process tree.", "",
        "| Page | Browser | Median MB | Processes |", "|---|---|---:|---:|")
$md += $rows | ForEach-Object { "| $($_.Page) | $($_.Browser) | $($_.MedianMB) | $($_.Processes) |" }
New-Item -ItemType Directory -Force (Split-Path $Out) | Out-Null
$md -join "`n" | Set-Content -Encoding utf8 $Out
Write-Host "wrote $Out"
