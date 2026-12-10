# Drives the tenon window: focuses it, then optionally clicks at window-relative physical
# pixel coordinates and/or sends keys (System.Windows.Forms.SendKeys syntax, e.g. "^p" for
# Ctrl+P, "{ENTER}", "^{ENTER}", "{DOWN}"), then optionally takes a screenshot.
# Usage: input.ps1 [-Click "x,y"] [-DoubleClick] [-RightClick] [-Keys "^p"] [-Out shot.png] [-Wait ms]
param([string]$Click = "", [switch]$DoubleClick, [switch]$RightClick, [string]$Keys = "", [string]$Out = "", [int]$Wait = 700, [string]$Name = "tenon-dev")
Add-Type @"
using System; using System.Runtime.InteropServices;
public class W32 {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc f, IntPtr l);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, uint d, IntPtr e);
  public struct RECT { public int Left, Top, Right, Bottom; }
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
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
[W32]::SetProcessDPIAware() | Out-Null
$pids = [uint32[]]@(Get-Process $Name -ErrorAction Stop | ForEach-Object { $_.Id })
$h = [W32]::Largest($pids)
[W32]::SetForegroundWindow($h) | Out-Null
Start-Sleep -Milliseconds 300
$r = New-Object W32+RECT
[W32]::GetWindowRect($h, [ref]$r) | Out-Null
if ($Click -ne "") {
  $xy = $Click.Split(","); $x = $r.Left + [int]$xy[0]; $y = $r.Top + [int]$xy[1]
  [W32]::SetCursorPos($x, $y) | Out-Null; Start-Sleep -Milliseconds 80
  $down = 0x2; $up = 0x4
  if ($RightClick) { $down = 0x8; $up = 0x10 }
  [W32]::mouse_event($down, 0, 0, 0, [IntPtr]::Zero); [W32]::mouse_event($up, 0, 0, 0, [IntPtr]::Zero)
  if ($DoubleClick) { Start-Sleep -Milliseconds 60; [W32]::mouse_event($down, 0, 0, 0, [IntPtr]::Zero); [W32]::mouse_event($up, 0, 0, 0, [IntPtr]::Zero) }
  Start-Sleep -Milliseconds 200
}
if ($Keys -ne "") { [System.Windows.Forms.SendKeys]::SendWait($Keys) }
Start-Sleep -Milliseconds $Wait
if ($Out -ne "") {
  [W32]::GetWindowRect($h, [ref]$r) | Out-Null
  $w = $r.Right - $r.Left; $hgt = $r.Bottom - $r.Top
  $bmp = New-Object System.Drawing.Bitmap $w, $hgt
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen($r.Left, $r.Top, 0, 0, $bmp.Size)
  $bmp.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)
  "$w x $hgt"
}
