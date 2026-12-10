# Drives the tenon window: focuses it, then optionally clicks at window-relative physical
# pixel coordinates and/or sends keys (System.Windows.Forms.SendKeys syntax, e.g. "^p" for
# Ctrl+P, "{ENTER}", "^{ENTER}", "{DOWN}"), then optionally takes a screenshot.
# Usage: input.ps1 [-Click "x,y"] [-Drag "x,y"] [-DoubleClick] [-Clicks N] [-RightClick] [-Keys "^p"] [-Hover "x,y"] [-Out shot.png] [-Wait ms]
param([string]$Click = "", [string]$Drag = "", [switch]$DoubleClick, [int]$Clicks = 1, [switch]$RightClick, [string]$Keys = "", [string]$Hover = "", [int]$Scroll = 0, [string]$Out = "", [int]$Wait = 700, [string]$Name = "tenon-dev")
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
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
  [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(POINT p);
  [DllImport("user32.dll")] public static extern IntPtr GetAncestor(IntPtr h, uint flags);
  public struct POINT { public int X, Y; }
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
# On top while driven (Windows may not bring it to the front); undone at the end.
[W32]::SetWindowPos($h, [IntPtr](-1), 0, 0, 0, 0, 0x13) | Out-Null
Start-Sleep -Milliseconds 300
# Never send input to another window. Windows may refuse to bring this one to the front
# while the user works in another app; a click on it brings it there, so keys without a
# click first click its title (a drag area, harmless).
$r0 = New-Object W32+RECT
[W32]::GetWindowRect($h, [ref]$r0) | Out-Null
$saved = [System.Windows.Forms.Cursor]::Position
function Send-Click([int]$x, [int]$y, [uint32]$down, [uint32]$up, [int]$count) {
  $p = New-Object W32+POINT; $p.X = $x; $p.Y = $y
  if ([W32]::GetAncestor([W32]::WindowFromPoint($p), 2) -ne $h) { Write-Error "($x,$y) is not on $Name; no click sent"; [W32]::SetWindowPos($h, [IntPtr](-2), 0, 0, 0, 0, 0x13) | Out-Null; exit 1 }
  [W32]::SetCursorPos($x, $y) | Out-Null; Start-Sleep -Milliseconds 80
  for ($i = 0; $i -lt $count; $i++) {
    if ($i -gt 0) { Start-Sleep -Milliseconds 60 }
    [W32]::mouse_event($down, 0, 0, 0, [IntPtr]::Zero); [W32]::mouse_event($up, 0, 0, 0, [IntPtr]::Zero)
  }
}
if ($Click -eq "" -and $Keys -ne "" -and [W32]::GetForegroundWindow() -ne $h) {
  Send-Click ([int](($r0.Left + $r0.Right) / 2)) ($r0.Top + 12) 0x2 0x4 1
  Start-Sleep -Milliseconds 200
}
$r = New-Object W32+RECT
[W32]::GetWindowRect($h, [ref]$r) | Out-Null
if ($Click -ne "") {
  $xy = $Click.Split(","); $x = $r.Left + [int]$xy[0]; $y = $r.Top + [int]$xy[1]
  $down = 0x2; $up = 0x4
  if ($RightClick) { $down = 0x8; $up = 0x10 }
  if ($DoubleClick -and $Clicks -lt 2) { $Clicks = 2 }
  if ($Drag -ne "") {
    # Press at -Click, move to -Drag in steps, release there.
    $p = New-Object W32+POINT; $p.X = $x; $p.Y = $y
    if ([W32]::GetAncestor([W32]::WindowFromPoint($p), 2) -ne $h) { Write-Error "($x,$y) is not on $Name; no drag sent"; [W32]::SetWindowPos($h, [IntPtr](-2), 0, 0, 0, 0, 0x13) | Out-Null; exit 1 }
    $to = $Drag.Split(","); $x2 = $r.Left + [int]$to[0]; $y2 = $r.Top + [int]$to[1]
    [W32]::SetCursorPos($x, $y) | Out-Null; Start-Sleep -Milliseconds 80
    [W32]::mouse_event(0x2, 0, 0, 0, [IntPtr]::Zero)
    for ($i = 1; $i -le 20; $i++) {
      [W32]::SetCursorPos([int]($x + ($x2 - $x) * $i / 20), [int]($y + ($y2 - $y) * $i / 20)) | Out-Null
      Start-Sleep -Milliseconds 15
    }
    [W32]::mouse_event(0x4, 0, 0, 0, [IntPtr]::Zero)
  } else {
    Send-Click $x $y $down $up $Clicks
  }
  Start-Sleep -Milliseconds 200
}
if ($Keys -ne "" -and [W32]::GetForegroundWindow() -ne $h) { Write-Error "$Name is not in the foreground; no keys sent"; [W32]::SetWindowPos($h, [IntPtr](-2), 0, 0, 0, 0, 0x13) | Out-Null; [W32]::SetCursorPos($saved.X, $saved.Y) | Out-Null; exit 1 }
if ($Keys -ne "") { [System.Windows.Forms.SendKeys]::SendWait($Keys) }
# -Hover leaves the pointer over the window until the screenshot is taken, to see hover states.
if ($Hover -ne "") {
  $x, $y = $Hover.Split(",") | ForEach-Object { [int]$_ }
  $x += $r.Left; $y += $r.Top
  $p = New-Object W32+POINT; $p.X = $x; $p.Y = $y
  if ([W32]::GetAncestor([W32]::WindowFromPoint($p), 2) -ne $h) { Write-Error "($x,$y) is not on $Name; no hover"; [W32]::SetWindowPos($h, [IntPtr](-2), 0, 0, 0, 0, 0x13) | Out-Null; [W32]::SetCursorPos($saved.X, $saved.Y) | Out-Null; exit 1 }
  [W32]::SetCursorPos($x, $y) | Out-Null
  # -Scroll turns the wheel there: N notches, positive down.
  for ($i = 0; $i -lt [Math]::Abs($Scroll); $i++) {
    $notch = if ($Scroll -gt 0) { -120 } else { 120 }
    [W32]::mouse_event(0x0800, 0, 0, [BitConverter]::ToUInt32([BitConverter]::GetBytes([int]$notch), 0), [IntPtr]::Zero)
    Start-Sleep -Milliseconds 40
  }
} else {
  [W32]::SetCursorPos($saved.X, $saved.Y) | Out-Null
}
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
if ($Hover -ne "") { [W32]::SetCursorPos($saved.X, $saved.Y) | Out-Null }
[W32]::SetWindowPos($h, [IntPtr](-2), 0, 0, 0, 0, 0x13) | Out-Null
