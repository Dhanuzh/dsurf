# Multi-tab RAM benchmark (Windows): N real pages in one window, measured
# after -Wait seconds, private working set summed over the process tree.
# dsurf runs in a throwaway profile seeded with the user's cached Shields
# lists; Chrome and Edge use throwaway profiles too. Only the process trees
# this script starts are stopped.
param(
  [string]$Dsurf = "$PSScriptRoot\..\target\bundle\dsurf.exe",
  [string[]]$Urls = @(
    'https://en.wikipedia.org/wiki/Web_browser', 'https://www.bbc.com/news', 'https://github.com/servo/servo',
    'https://news.ycombinator.com/', 'https://www.reddit.com/r/rust/', 'https://stackoverflow.com/questions',
    'https://timesofindia.indiatimes.com/', 'https://www.theverge.com/', 'https://developer.mozilla.org/en-US/',
    'https://www.amazon.in/'),
  [int]$Wait = 60,
  [string]$UrlFile = "",
  [string]$Out = "$PSScriptRoot\..\target\bench-tabs.md"
)
$ErrorActionPreference = 'Stop'
if ($UrlFile) { $Urls = Get-Content $UrlFile | Where-Object { $_ -match '^https?://' } }
$tmp = Join-Path $env:TEMP 'dsurf-bench-tabs'
Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $tmp | Out-Null
$shields = Join-Path $env:LOCALAPPDATA 'dsurf\User Data\Shields'
if (Test-Path $shields) {
  Copy-Item -Recurse $shields (Join-Path $tmp 'dsurf\Shields')
  Copy-Item -Recurse $shields (Join-Path $tmp 'dsurf-live\Shields')
}
$o = Get-CimInstance Win32_OperatingSystem
$usedPct = [math]::Round((1 - $o.FreePhysicalMemory / $o.TotalVisibleMemorySize) * 100)

function Measure-Tree([int]$rootId) {
  $all = Get-CimInstance Win32_Process
  $ids = New-Object System.Collections.Generic.HashSet[int]; [void]$ids.Add($rootId)
  do { $added = $false; foreach ($p in $all) { if ($ids.Contains([int]$p.ParentProcessId) -and $ids.Add([int]$p.ProcessId)) { $added = $true } } } while ($added)
  $perf = @{}; Get-CimInstance Win32_PerfFormattedData_PerfProc_Process | ForEach-Object { $perf[[int]$_.IDProcess] = $_.WorkingSetPrivate }
  $sum = 0; foreach ($id in $ids) { if ($perf.ContainsKey($id)) { $sum += $perf[$id] } }
  [pscustomobject]@{ MB = [math]::Round($sum / 1MB, 1); Procs = $ids.Count; Ids = $ids }
}

$joined = $Urls -join '|'
$browsers = [ordered]@{
  # Governor pinned to "no memory pressure": every tab stays loaded, so this
  # row is the equal-work comparison. The next row lets the governor react
  # to the machine's real memory pressure.
  'dsurf (all tabs live)' = @{ Exe = (Resolve-Path $Dsurf).Path; Env = '0'; Args = "--user-data-dir=$tmp\dsurf-live `"--url=$joined`"" }
  'dsurf (governor on)'  = @{ Exe = (Resolve-Path $Dsurf).Path; Args = "--user-data-dir=$tmp\dsurf `"--url=$joined`"" }
  'Chrome' = @{ Exe = 'C:\Program Files\Google\Chrome\Application\chrome.exe'; Args = "--user-data-dir=$tmp\chrome --no-first-run --no-default-browser-check $($Urls -join ' ')" }
  'Edge'   = @{ Exe = 'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe'; Args = "--user-data-dir=$tmp\edge --no-first-run --no-default-browser-check $($Urls -join ' ')" }
}
$rows = @()
foreach ($name in $browsers.Keys) {
  $b = $browsers[$name]
  if (-not (Test-Path $b.Exe)) { Write-Warning "$name not found"; continue }
  if ($b.Env) { $env:DSURF_FORCE_PRESSURE = $b.Env } else { Remove-Item Env:DSURF_FORCE_PRESSURE -ErrorAction SilentlyContinue }
  $p = Start-Process -FilePath $b.Exe -ArgumentList $b.Args -PassThru
  Start-Sleep -Seconds $Wait
  $m = Measure-Tree $p.Id
  foreach ($id in $m.Ids) { Stop-Process -Id $id -Force -ErrorAction SilentlyContinue }
  Start-Sleep -Seconds 3
  Write-Host ("{0,-8} {1,8} MB {2,3} procs" -f $name, $m.MB, $m.Procs)
  $rows += [pscustomobject]@{ Browser = $name; MB = $m.MB; Procs = $m.Procs }
}
$md = @("# dsurf multi-tab RAM ($($Urls.Count) tabs, $Wait s)", "", "System memory in use before the run: $usedPct %.", "", "| Browser | MB | Processes |", "|---|---:|---:|")
$md += $rows | ForEach-Object { "| $($_.Browser) | $($_.MB) | $($_.Procs) |" }
$md -join "`n" | Set-Content -Encoding utf8 $Out
Write-Host "wrote $Out"
