# Runs Windows Flow on a real Windows desktop, does what people do, and takes pictures.
# The build uses it on GitHub's machines. Run it at home only if you like being clicked at.
param([string]$Exe, [string]$Out = "out")
$ErrorActionPreference = "Stop"
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
$Exe = (Resolve-Path $Exe).Path
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices;
public static class U {
  public struct R { public int L, T, Rt, B; }
  public delegate bool E(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr h, int n);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h, int x, int y, int w, int g, bool p);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, uint d, UIntPtr e);
  [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, UIntPtr e);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [StructLayout(LayoutKind.Sequential)] struct Bar { public int cb; public IntPtr h; public uint m, e; public R r; public IntPtr l; }
  [DllImport("shell32.dll")] static extern IntPtr SHAppBarMessage(uint m, ref Bar b);
  // 1 hides by itself, 2 always there; -1 only asks.
  public static int Taskbar(IntPtr h, int set) { var b = new Bar(); b.cb = Marshal.SizeOf(b); b.h = h; if (set < 0) return (int)SHAppBarMessage(4, ref b); b.l = (IntPtr)set; SHAppBarMessage(10, ref b); return set; }
  [DllImport("user32.dll")] static extern bool GetLayeredWindowAttributes(IntPtr h, out uint k, out byte a, out uint f);
  // Can anything of this window be seen on the screen?
  public static bool Shows(IntPtr h) { R r; GetWindowRect(h, out r); uint k, f; byte a; if (!GetLayeredWindowAttributes(h, out k, out a, out f) || (f & 2) == 0) a = 255; return IsWindowVisible(h) && a > 0 && r.T < 766; }
  [DllImport("user32.dll")] public static extern bool EnumWindows(E f, IntPtr l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", EntryPoint="SystemParametersInfoW")] public static extern bool Pv(uint a, uint b, IntPtr c, uint d);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr SendMessageTimeout(IntPtr h, uint m, IntPtr w, string l, uint f, uint t, out IntPtr r);
  [DllImport("user32.dll")] public static extern bool SystemParametersInfo(uint a, uint b, int[] c, uint d);
}
"@
[U]::SetProcessDPIAware() | Out-Null
$data = "$env:APPDATA\Windows Flow"
$script:bad = 0
function Say($t) { Write-Host $t; Add-Content "$Out\log.txt" $t }
function Check($name, $ok) { if ($ok) { Say "ok    $name" } else { Say "WRONG $name"; $script:bad++ } }
function Picture($name) {
  $s = [System.Windows.Forms.SystemInformation]::VirtualScreen
  $b = New-Object System.Drawing.Bitmap $s.Width, $s.Height
  $g = [System.Drawing.Graphics]::FromImage($b)
  $g.CopyFromScreen($s.X, $s.Y, 0, 0, $b.Size); $g.Dispose()
  $b.Save("$Out\$name.png"); $b.Dispose()
}
# Many small pictures of a movement, side by side in one file.
function Film($name, $act, $count = 16) {
  $s = [System.Windows.Forms.SystemInformation]::VirtualScreen
  $all = @(); & $act; $t = [Diagnostics.Stopwatch]::StartNew(); $times = @()
  for ($i = 0; $i -lt $count; $i++) {
    $b = New-Object System.Drawing.Bitmap $s.Width, $s.Height
    $g = [System.Drawing.Graphics]::FromImage($b); $g.CopyFromScreen($s.X, $s.Y, 0, 0, $b.Size); $g.Dispose()
    $all += $b; $times += $t.ElapsedMilliseconds; Start-Sleep -Milliseconds 12
  }
  $w = [int]($s.Width * 0.45); $h = [int]($s.Height * 0.45); $rows = [Math]::Ceiling($count / 4)
  $sheet = New-Object System.Drawing.Bitmap ($w * 4), ($h * $rows)
  $g = [System.Drawing.Graphics]::FromImage($sheet)
  for ($i = 0; $i -lt $count; $i++) { $g.DrawImage($all[$i], ($i % 4) * $w, [Math]::Floor($i / 4) * $h, $w, $h); $all[$i].Dispose() }
  $g.Dispose(); $sheet.Save("$Out\$name.png"); $sheet.Dispose(); Say "film $name at $($times -join ' ') ms"
}
function Click($x, $y, $right) {
  [U]::SetCursorPos($x, $y) | Out-Null; Start-Sleep -Milliseconds 120
  $d, $u = if ($right) { 8, 16 } else { 2, 4 }
  [U]::mouse_event($d, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 30; [U]::mouse_event($u, 0, 0, 0, [UIntPtr]::Zero)
}
function Key($k, $up) { [U]::keybd_event($k, 0, $(if ($up) { 2 } else { 0 }), [UIntPtr]::Zero) }
function Press([byte[]]$keys) { foreach ($k in $keys) { Key $k; Start-Sleep -Milliseconds 30 }; [array]::Reverse($keys); foreach ($k in $keys) { Key $k $true }; Start-Sleep -Milliseconds 60 }
function Rect($h) { $r = New-Object U+R; [U]::GetWindowRect($h, [ref]$r) | Out-Null; $r }
function Ours($title) { [U]::FindWindow("WindowsFlowWindow", $title) }
function Main-Window($p) { for ($i = 0; $i -lt 40; $i++) { $p.Refresh(); if ($p.MainWindowHandle -ne 0) { return $p.MainWindowHandle }; Start-Sleep -Milliseconds 250 }; throw "no window" }
# Animations are off on servers. On, as on people's computers.
function Animations-On { [U]::Pv(0x1043, 0, [IntPtr]1, 3) | Out-Null; [U]::SystemParametersInfo(0x49, 8, [int[]](8, 1), 3) | Out-Null }
# Switch Windows between light and dark, as its settings do.
function Light($on) {
  $k = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"
  "AppsUseLightTheme", "SystemUsesLightTheme" | ForEach-Object { Set-ItemProperty $k $_ ([int]$on) -Type DWord }
  $r = [IntPtr]::Zero
  [U]::SendMessageTimeout([IntPtr]0xffff, 0x1A, [IntPtr]::Zero, "ImmersiveColorSet", 2, 2000, [ref]$r) | Out-Null
}
# How bright the screen is at one place, 0 to 1.
function Bright($x, $y) {
  $b = New-Object System.Drawing.Bitmap 1, 1; $g = [System.Drawing.Graphics]::FromImage($b)
  $g.CopyFromScreen($x, $y, 0, 0, $b.Size); $g.Dispose(); $c = $b.GetPixel(0, 0).GetBrightness(); $b.Dispose(); $c
}
function Animation { $a = [int[]](8, 0); [U]::SystemParametersInfo(0x48, 8, $a, 0) | Out-Null; $a[1] }

Say "$((Get-CimInstance Win32_OperatingSystem).Caption), session $((Get-Process -Id $PID).SessionId), screen $([System.Windows.Forms.SystemInformation]::VirtualScreen.Size)"
Animations-On
Say "display: $((Get-CimInstance Win32_VideoController).Name -join ', '); minimise animation of Windows: $(Animation)"
. "$PSScriptRoot\scenes.ps1"
Get-ChildItem $data -ErrorAction SilentlyContinue | Where-Object Extension -eq ".txt" | Copy-Item -Destination $Out
Check "no crash" (-not (Test-Path "$data\crash.txt"))
Say "$script:bad wrong"
exit $(if ($script:bad) { 1 } else { 0 })
