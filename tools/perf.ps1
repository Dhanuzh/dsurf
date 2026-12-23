# dsurf speed check, run before each release: startup time (sidebar ready,
# first page loaded) and memory per tab (private working set of the whole
# process tree: dsurf + its WebView2 processes). Appends a row to
# docs/perf.md. Runs dsurf in a throwaway profile; your own dsurf and its
# data are not touched. Only the process trees this script starts are
# stopped.
param(
  [string]$Dsurf = "$PSScriptRoot\..\target\win\release\dsurf.exe",
  [int]$Runs = 3,
  [int]$Tabs = 10,
  [int]$Settle = 30,
  [string]$Out = "$PSScriptRoot\..\docs\perf.md"
)
$ErrorActionPreference = 'Stop'
if (-not (Test-Path $Dsurf)) { throw "No dsurf at $Dsurf (build it, or pass -Dsurf)" }
$Dsurf = (Resolve-Path $Dsurf).Path
$urls = @('https://en.wikipedia.org/wiki/Web_browser', 'https://en.wikipedia.org/wiki/Rainbow',
  'https://en.wikipedia.org/wiki/Rust_(programming_language)', 'https://en.wikipedia.org/wiki/Chromium_(web_browser)',
  'https://en.wikipedia.org/wiki/Microsoft_Edge', 'https://en.wikipedia.org/wiki/Firefox',
  'https://en.wikipedia.org/wiki/Windows_11', 'https://en.wikipedia.org/wiki/HTML',
  'https://en.wikipedia.org/wiki/CSS', 'https://en.wikipedia.org/wiki/JavaScript',
  'https://en.wikipedia.org/wiki/WebAssembly', 'https://en.wikipedia.org/wiki/HTTP')

function New-Profile {
  $p = Join-Path $env:TEMP ("dsurf-perf-" + [guid]::NewGuid().ToString('N').Substring(0, 8))
  New-Item -ItemType Directory -Force $p | Out-Null
  Set-Content (Join-Path $p 'welcome-done') 1
  $p
}
function Tree-Ids([int]$rootId) {
  $all = Get-CimInstance Win32_Process
  $ids = New-Object System.Collections.Generic.HashSet[int]; [void]$ids.Add($rootId)
  do { $added = $false; foreach ($p in $all) { if ($ids.Contains([int]$p.ParentProcessId) -and $ids.Add([int]$p.ProcessId)) { $added = $true } } } while ($added)
  , $ids
}
function Tree-MB([int]$rootId) {
  $ids = Tree-Ids $rootId
  $perf = @{}; Get-CimInstance Win32_PerfFormattedData_PerfProc_Process | ForEach-Object { $perf[[int]$_.IDProcess] = $_.WorkingSetPrivate }
  $sum = 0; foreach ($id in $ids) { if ($perf.ContainsKey($id)) { $sum += $perf[$id] } }
  [math]::Round($sum / 1MB, 1)
}
function Stop-Tree([int]$rootId) {
  $ids = Tree-Ids $rootId
  foreach ($id in $ids) { Stop-Process -Id $id -Force -ErrorAction SilentlyContinue }
}
function Start-Dsurf([string]$prof, [string]$url, [string]$report = "") {
  $a = @("--user-data-dir=$prof", "--no-single-instance")
  if ($report) { $a += "--perf-report=$report" }
  $a += $url
  Start-Process $Dsurf -ArgumentList $a -PassThru
}

# Startup: median of $Runs cold-ish starts (fresh profile each time).
$side = @(); $page = @()
for ($i = 0; $i -lt $Runs; $i++) {
  $prof = New-Profile; $rep = Join-Path $prof 'perf.json'
  $p = Start-Dsurf $prof 'https://example.com/' $rep
  $t = 0; while (-not (Test-Path $rep) -and $t -lt 60) { Start-Sleep -Milliseconds 250; $t += 0.25 }
  if (Test-Path $rep) { $j = Get-Content $rep | ConvertFrom-Json; $side += $j.sidebar_ms; $page += $j.first_page_ms; $ver = $j.version }
  Stop-Tree $p.Id; Start-Sleep 2; Remove-Item -Recurse -Force $prof -ErrorAction SilentlyContinue
}
function Median($xs) { if (-not $xs.Count) { return 'n/a' }; $s = $xs | Sort-Object; $s[[int][math]::Floor(($s.Count - 1) / 2)] }
$sideMs = Median $side; $pageMs = Median $page

# Memory: one tab, then $Tabs tabs, each measured after $Settle seconds.
$prof = New-Profile
$p = Start-Dsurf $prof $urls[0]; Start-Sleep $Settle; $one = Tree-MB $p.Id; Stop-Tree $p.Id; Start-Sleep 2
Remove-Item -Recurse -Force $prof -ErrorAction SilentlyContinue
$prof = New-Profile
$p = Start-Dsurf $prof ("--url=" + (($urls | Select-Object -First $Tabs) -join '|'))
Start-Sleep ($Settle + $Tabs * 2); $many = Tree-MB $p.Id; Stop-Tree $p.Id; Start-Sleep 2
Remove-Item -Recurse -Force $prof -ErrorAction SilentlyContinue
$perTab = [math]::Round(($many - $one) / [math]::Max(1, $Tabs - 1), 1)

$build = if ($Dsurf -match '\\debug\\') { 'debug' } elseif ($Dsurf -match '\\prof\\') { 'prof' } elseif ($Dsurf -match '\\release\\|\\bundle\\') { 'release' } else { 'installed' }
if (-not (Test-Path $Out)) {
  Set-Content $Out @"
# dsurf speed

Measured with ``tools/perf.ps1`` before each release on the same PC: startup
is the median of $Runs starts with a fresh profile; memory is the private
working set of dsurf and its WebView2 processes, Wikipedia pages, after
the pages settle.

| Version | Date | Build | Sidebar ready (ms) | First page (ms) | 1 tab (MB) | $Tabs tabs (MB) | Per extra tab (MB) |
|---|---|---|---|---|---|---|---|
"@
}
$row = "| $ver | $(Get-Date -Format 'yyyy-MM-dd') | $build | $sideMs | $pageMs | $one | $many | $perTab |"
Add-Content $Out $row
$row
# Say when this version is slower or heavier than those before it.
& "$PSScriptRoot\perf-compare.ps1" -New $Out -History $Out
