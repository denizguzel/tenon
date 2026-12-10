# Saves a screenshot of the largest visible window of process $Name (default tenon-dev, what run-tenon.sh starts).
# Usage: shot.ps1 -Out C:\path\shot.png [-Name tenon] [-Timeout SECONDS] [-Settle MS] [-Maximize]
#   -Timeout waits up to that long for the window to appear (a process just started);
#   -Settle then waits before capturing, so the content can load.
#   -Maximize moves the window to the secondary monitor (the user's "monitor 2"; the primary
#   one if there is no other) and maximizes it; run-tenon.sh always passes it.
# The window is kept on top while it is captured, since Windows may not let it come to the
# front while the user works in another app.
param([string]$Out, [string]$Name = "tenon-dev", [double]$Timeout = 0, [int]$Settle = 0, [switch]$Maximize)
Add-Type @"
using System; using System.Collections.Generic; using System.Runtime.InteropServices;
public class Win32 {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc f, IntPtr l);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
  public struct RECT { public int Left, Top, Right, Bottom; }
  // The largest visible top-level window of any of the given processes.
  public static IntPtr Largest(uint[] pids) {
    IntPtr best = IntPtr.Zero; long bestArea = 0;
    EnumWindows((h, l) => {
      uint pid; GetWindowThreadProcessId(h, out pid);
      if (Array.IndexOf(pids, pid) < 0 || !IsWindowVisible(h)) return true;
      RECT r; GetWindowRect(h, out r);
      long area = (long)(r.Right - r.Left) * (r.Bottom - r.Top);
      if (area > bestArea) { bestArea = area; best = h; }
      return true;
    }, IntPtr.Zero);
    return best;
  }
}
"@
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms
[Win32]::SetProcessDPIAware() | Out-Null
$deadline = (Get-Date).AddSeconds($Timeout)
while ($true) {
  $pids = [uint32[]]@(Get-Process $Name -ErrorAction SilentlyContinue | ForEach-Object { $_.Id })
  $h = if ($pids.Count) { [Win32]::Largest($pids) } else { [IntPtr]::Zero }
  if ($h -ne [IntPtr]::Zero -or (Get-Date) -gt $deadline) { break }
  Start-Sleep -Milliseconds 50
}
if ($h -eq [IntPtr]::Zero) { Write-Error "no visible window of $Name"; exit 1 }
if ($Maximize) {
  $screens = [System.Windows.Forms.Screen]::AllScreens
  $screen = $screens | Where-Object { -not $_.Primary } | Select-Object -First 1
  if (-not $screen) { $screen = [System.Windows.Forms.Screen]::PrimaryScreen }
  $b = $screen.WorkingArea
  [Win32]::ShowWindow($h, 9) | Out-Null  # SW_RESTORE, so it can move
  [Win32]::SetWindowPos($h, [IntPtr]::Zero, $b.X + 50, $b.Y + 50, 1200, 800, 0x14) | Out-Null  # NOZORDER|NOACTIVATE
  [Win32]::ShowWindow($h, 3) | Out-Null  # SW_MAXIMIZE, on that monitor
}
if ($Settle -gt 0) { Start-Sleep -Milliseconds $Settle }
if ([Win32]::IsIconic($h)) { [Win32]::ShowWindow($h, 9) | Out-Null; Start-Sleep -Milliseconds 600 }  # SW_RESTORE
[Win32]::SetForegroundWindow($h) | Out-Null
[Win32]::SetWindowPos($h, [IntPtr](-1), 0, 0, 0, 0, 0x13) | Out-Null  # TOPMOST, NOSIZE|NOMOVE|NOACTIVATE
Start-Sleep -Milliseconds 400
$r = New-Object Win32+RECT
[Win32]::GetWindowRect($h, [ref]$r) | Out-Null
$w = $r.Right - $r.Left; $hgt = $r.Bottom - $r.Top
$bmp = New-Object System.Drawing.Bitmap $w, $hgt
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($r.Left, $r.Top, 0, 0, $bmp.Size)
$bmp.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)
[Win32]::SetWindowPos($h, [IntPtr](-2), 0, 0, 0, 0, 0x13) | Out-Null  # NOTOPMOST
"$w x $hgt"
