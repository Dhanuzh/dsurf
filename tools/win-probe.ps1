param([string]$Exe, [string]$ArgLine, [int]$Wait = 20, [string]$Label)
$ErrorActionPreference = 'Stop'
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class Tok {
  [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(uint a, bool b, int pid);
  [DllImport("advapi32.dll", SetLastError=true)] static extern bool OpenProcessToken(IntPtr p, uint a, out IntPtr t);
  [DllImport("advapi32.dll", SetLastError=true)] static extern bool GetTokenInformation(IntPtr t, int c, IntPtr buf, int len, out int ret);
  [DllImport("advapi32.dll")] static extern IntPtr GetSidSubAuthority(IntPtr sid, uint i);
  [DllImport("advapi32.dll")] static extern IntPtr GetSidSubAuthorityCount(IntPtr sid);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  public static string Integrity(int pid) {
    IntPtr p = OpenProcess(0x1000, false, pid); if (p == IntPtr.Zero) return "no-access";
    IntPtr t; if (!OpenProcessToken(p, 0x8, out t)) { CloseHandle(p); return "token-denied"; }
    int len; GetTokenInformation(t, 25, IntPtr.Zero, 0, out len);
    IntPtr buf = Marshal.AllocHGlobal(len);
    try {
      if (!GetTokenInformation(t, 25, buf, len, out len)) return "?";
      IntPtr sid = Marshal.ReadIntPtr(buf);
      int n = Marshal.ReadByte(GetSidSubAuthorityCount(sid));
      int rid = Marshal.ReadInt32(GetSidSubAuthority(sid, (uint)(n-1)));
      switch (rid) { case 0: return "Untrusted"; case 0x1000: return "Low"; case 0x2000: return "Medium"; case 0x2100: return "Medium+"; case 0x3000: return "High"; case 0x4000: return "System"; default: return "0x"+rid.ToString("x"); }
    } finally { Marshal.FreeHGlobal(buf); CloseHandle(t); CloseHandle(p); }
  }
}
"@
$root = Start-Process -FilePath $Exe -ArgumentList $ArgLine -PassThru
Start-Sleep -Seconds $Wait
$all = Get-CimInstance Win32_Process
$ids = New-Object System.Collections.Generic.HashSet[int]; [void]$ids.Add($root.Id)
do { $added = $false; foreach ($p in $all) { if ($ids.Contains([int]$p.ParentProcessId) -and $ids.Add([int]$p.ProcessId)) { $added = $true } } } while ($added)
$perf = @{}; Get-CimInstance Win32_PerfFormattedData_PerfProc_Process | ForEach-Object { $perf[[int]$_.IDProcess] = $_.WorkingSetPrivate }
$rows = foreach ($p in $all | Where-Object { $ids.Contains([int]$_.ProcessId) }) {
  $type = if ($p.CommandLine -match '--type=([\w-]+)') { $Matches[1] } else { 'browser' }
  if ($p.CommandLine -match '--utility-sub-type=([\w.]+)') { $type += ':' + ($Matches[1] -split '\.')[-1] }
  [pscustomobject]@{ PID = $p.ProcessId; Type = $type; Integrity = [Tok]::Integrity([int]$p.ProcessId);
    NoSandboxFlag = [bool]($p.CommandLine -match '--no-sandbox'); PrivateWS_MB = [math]::Round($perf[[int]$p.ProcessId] / 1MB, 1) }
}
"=== $Label ==="
$rows | Sort-Object Type | Format-Table -AutoSize | Out-String -Width 200
"TOTAL private working set: {0} MB across {1} processes" -f [math]::Round(($rows | Measure-Object PrivateWS_MB -Sum).Sum, 1), @($rows).Count
foreach ($id in $ids) { Stop-Process -Id $id -Force -ErrorAction SilentlyContinue }
