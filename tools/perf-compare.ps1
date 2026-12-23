# Compare a speed measurement (a row written by tools/perf.ps1) with the
# median of the five releases before it, and warn when one got worse.
#   -New      file whose last row is the new measurement
#   -History  files with earlier rows (any order, repeats allowed);
#             docs/perf-ci.md when left out
#   -Summary  file to append a Markdown table to (GitHub's step summary)
# Prints one "::warning" line per number that is worse than the limit;
# never fails.
param(
  [Parameter(Mandatory)][string]$New,
  [string[]]$History = @(),
  [string]$Summary = '',
  [int]$Percent = 12
)
$ErrorActionPreference = 'Stop'
if (-not $History) { $History = @("$PSScriptRoot\..\docs\perf-ci.md") }
$names = @('Sidebar ready (ms)', 'First page (ms)', '1 tab (MB)', 'All tabs (MB)', 'Per extra tab (MB)')

function Read-Rows([string]$file) {
  if (-not (Test-Path $file)) { return }
  foreach ($line in Get-Content $file) {
    if ($line -notmatch '^\|\s*(\d+\.\d+\.\d+)\s*\|') { continue }
    $c = $line.Trim('|', ' ').Split('|') | ForEach-Object { $_.Trim() }
    $n = @($c[3..7] | ForEach-Object { $v = 0.0; if ([double]::TryParse($_, [ref]$v)) { $v } else { 0.0 } })
    if ($n.Count -eq 5) { [pscustomobject]@{ Version = [version]$c[0]; N = $n } }
  }
}

$now = @(Read-Rows $New)[-1]
if (-not $now) { 'No measurement to compare'; return }
$old = @{}
foreach ($f in $History) { foreach ($r in @(Read-Rows $f)) { if ($r.Version -lt $now.Version) { $old["$($r.Version)"] = $r } } }
$last = @($old.Values | Sort-Object Version | Select-Object -Last 5)
if (-not $last.Count) { 'Nothing earlier to compare with'; return }

$table = @("## Speed of $($now.Version)", '', "Compared with the median of $(($last | ForEach-Object { $_.Version }) -join ', ').", '',
  '| | Now | Before | Change |', '|---|---|---|---|')
for ($i = 0; $i -lt 5; $i++) {
  $sorted = @($last | ForEach-Object { $_.N[$i] } | Where-Object { $_ -gt 0 } | Sort-Object)
  if (-not $sorted.Count -or $now.N[$i] -le 0) { continue }
  $before = $sorted[[int][math]::Floor(($sorted.Count - 1) / 2)]
  $change = [math]::Round(100 * ($now.N[$i] / $before - 1))
  $table += "| $($names[$i]) | $($now.N[$i]) | $before | $(if ($change -gt 0) { '+' })$change% |"
  if ($change -gt $Percent) { "::warning title=dsurf got slower or heavier::$($names[$i]): $($now.N[$i]), was $before (+$change%)" }
}
$table
if ($Summary) { $table | Add-Content $Summary }
