# Switches Windows between light (1) and dark (0) apps and tells running apps, like the
# Settings app does; for checking that Tenon's System theme follows it live.
# Usage (from WSL): powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$(wslpath -w scripts/dev/set-theme.ps1)" -Light 1
param([int]$Light)
$k = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'
Set-ItemProperty $k -Name AppsUseLightTheme -Value $Light
Add-Type -Namespace W -Name N -MemberDefinition @'
[DllImport("user32.dll", CharSet=CharSet.Unicode)]
public static extern System.IntPtr SendMessageTimeout(System.IntPtr h, uint m, System.UIntPtr w, string l, uint f, uint t, out System.UIntPtr r);
'@
$r = [UIntPtr]::Zero
# WM_SETTINGCHANGE with "ImmersiveColorSet": what apps listen for.
[W.N]::SendMessageTimeout([IntPtr]0xffff, 0x1A, [UIntPtr]::Zero, 'ImmersiveColorSet', 2, 3000, [ref]$r) | Out-Null
