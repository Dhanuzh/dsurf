# Hands-off UI screenshots (Windows, debug build): each scene starts dsurf
# in a throwaway profile over this script's own striped window (so glass is
# visible), runs dsurf commands through DSURF_TEST_CMD (debug builds only)
# and captures dsurf's window. No keys or mouse input are sent anywhere;
# the only window messages go to the dsurf this script started. Output:
# target/ui-shots/<scene>.png and index.html to compare releases.
param(
  [string]$Dsurf = "$PSScriptRoot\..\target\win\debug\dsurf.exe",
  [string]$Out = "$PSScriptRoot\..\target\ui-shots",
  [string[]]$Only = @()
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @"
using System; using System.Runtime.InteropServices;
public class UiShot { public delegate bool EP(IntPtr h, IntPtr l);
 [DllImport("user32.dll")] public static extern bool EnumWindows(EP f, IntPtr l);
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
 [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int cx, int cy, uint f);
 [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
 public struct R { public int L, T, Ri, B; }
 public static IntPtr Biggest(uint pid) { IntPtr best = IntPtr.Zero; long area = 0; EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (p == pid && IsWindowVisible(h)) { R r; GetWindowRect(h, out r); long a = (long)(r.Ri - r.L) * (r.B - r.T); if (a > area) { area = a; best = h; } } return true; }, IntPtr.Zero); return best; }
 // Draw dsurf's windows as active (glass is solid while inactive).
 public static void ActiveLook(uint pid) { EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (p == pid && IsWindowVisible(h)) SendMessage(h, 0x86, (IntPtr)1, IntPtr.Zero); return true; }, IntPtr.Zero); } }
"@
# name, url, commands (run 7 s after start, one per second), seconds to wait
$scenes = @(
  @('sidebar', 'https://en.wikipedia.org/wiki/Rainbow', '', 10),
  @('command-bar', 'https://en.wikipedia.org/wiki/Rainbow', 'palette', 10),
  @('right-click-menu', 'https://en.wikipedia.org/wiki/Rainbow', 'debug_right_click,debug_right_click,debug_right_click', 11),
  @('settings', 'https://example.com/', 'open_settings', 11),
  @('library', 'https://example.com/', 'open_library', 11),
  @('calendar', 'https://example.com/', 'open_calendar', 11),
  @('start-page', 'https://example.com/', 'new_tab', 11),
  @('agent-code', 'https://example.com/', 'toggle_agent,noop,debug_dock_eval', 13),
  @('tab-switcher', 'https://en.wikipedia.org/wiki/Rainbow', '[{"cmd":"navigate","text":"https://github.com/","new_tab":true},{"cmd":"navigate","text":"https://www.youtube.com/","new_tab":true},{"cmd":"navigate","text":"https://duckduckgo.com/?q=a+very+long+search+query+that+goes+on+and+on","new_tab":true},{"cmd":"debug_switcher"}]', 24)
)
if (-not (Test-Path $Dsurf)) { throw "No debug dsurf at $Dsurf" }
New-Item -ItemType Directory -Force $Out | Out-Null
$f = New-Object System.Windows.Forms.Form
$f.FormBorderStyle = 'None'; $f.StartPosition = 'Manual'; $f.Location = New-Object System.Drawing.Point(0, 0); $f.Size = New-Object System.Drawing.Size(1500, 950); $f.ShowInTaskbar = $false
$f.Add_Paint({ param($s, $e) for ($x = 0; $x -lt 1500; $x += 80) { $e.Graphics.FillRectangle([System.Drawing.Brushes]::Red, $x, 0, 40, 950); $e.Graphics.FillRectangle([System.Drawing.Brushes]::Yellow, $x + 40, 0, 40, 950) } })
$f.Show(); [System.Windows.Forms.Application]::DoEvents()
function Pump([int]$ms) { $t = 0; while ($t -lt $ms) { Start-Sleep -Milliseconds 100; [System.Windows.Forms.Application]::DoEvents(); $t += 100 } }
$done = @()
foreach ($s in $scenes) {
  $name, $url, $cmds, $secs = $s
  if ($Only.Count -and $Only -notcontains $name) { continue }
  $prof = Join-Path $env:TEMP "dsurf-ui-shots-$name"
  Remove-Item -Recurse -Force $prof -ErrorAction SilentlyContinue; New-Item -ItemType Directory $prof | Out-Null; Set-Content "$prof\welcome-done" 1
  if ($name -eq 'agent-code') { $env:DSURF_DEBUG_DOCK_JS = 'const r=document.createElement(''div'');document.getElementById(''empty'')?.remove();r.className=''msg agent'';r.append(markdown(''Paste these into your page:\n\n```html\n<script src="https://example.com/resources/addon-chat/assets/js/agents-chatkit.js" type="module"></script>\n\n<agents-chatkit config=\''{\n  "id":"x1Y2z3ExampleExampleExampleExampleIdThatIsLongEnoughToWrapAcrossLines00"\n}\''></agents-chatkit>\n```\n\nThis renders a **chat bubble**.''));document.getElementById(''thread'').append(r);' }
  if ($cmds) { $env:DSURF_TEST_CMD = $cmds } else { Remove-Item Env:DSURF_TEST_CMD -ErrorAction SilentlyContinue }
  $p = Start-Process $Dsurf -ArgumentList "--user-data-dir=$prof", '--no-single-instance', $url -PassThru
  $h = [IntPtr]::Zero; $t = 0
  while ($h -eq [IntPtr]::Zero -and $t -lt 30000) { Pump 200; $t += 200; $h = [UiShot]::Biggest([uint32]$p.Id) }
  [UiShot]::SetWindowPos($h, [IntPtr]0, 60, 60, 1100, 700, 0x0040) | Out-Null
  Pump ([math]::Max(0, $secs * 1000 - $t))
  [UiShot]::ActiveLook([uint32]$p.Id); Pump 800
  $r = New-Object UiShot+R; [UiShot]::GetWindowRect($h, [ref]$r) | Out-Null
  $bmp = New-Object System.Drawing.Bitmap ($r.Ri - $r.L + 40), ($r.B - $r.T + 40)
  $g = [System.Drawing.Graphics]::FromImage($bmp); $g.CopyFromScreen($r.L - 20, $r.T - 20, 0, 0, $bmp.Size)
  $bmp.Save("$Out\$name.png"); $g.Dispose(); $bmp.Dispose()
  Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue; Pump 1500
  Remove-Item -Recurse -Force $prof -ErrorAction SilentlyContinue
  $done += $name; "shot $name"
}
$f.Close(); Remove-Item Env:DSURF_TEST_CMD -ErrorAction SilentlyContinue
$cards = ($done | ForEach-Object { "<figure><img src='$_.png' alt='$_'><figcaption>$_</figcaption></figure>" }) -join "`n"
Set-Content "$Out\index.html" "<!doctype html><meta charset=utf-8><title>dsurf UI shots</title><style>body{font:14px system-ui;margin:24px;background:#111;color:#ddd}figure{display:inline-block;margin:0 16px 24px 0;width:560px}img{width:100%;border-radius:8px}</style><h1>dsurf UI shots $(Get-Date -Format 'yyyy-MM-dd HH:mm')</h1>`n$cards"
"index: $Out\index.html"
