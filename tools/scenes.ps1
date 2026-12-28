$env:FLOW_WARP = 1
# What try.ps1 does and checks, in order. The screen there is 1024 x 768.
$bar = [U]::FindWindow("Shell_TrayWnd", $null)
$down = "$env:USERPROFILE\Downloads"
"a","report","photo list" | ForEach-Object { Set-Content "$down\$_.txt" "x" }
New-Item -ItemType Directory -Force $data | Out-Null
Set-Content "$data\config.txt" "corner_top_right = mission_control`nbattery_percent = true`nkeep_taskbar = true"
Start-Process $Exe; Start-Sleep 6
Check "the dock is there" ((Ours "Windows Flow Dock") -ne 0)
Check "the minimise animation of Windows is off" ((Animation) -eq 0)
# Middle of the dock icon with this number; Apps is 0.
function Icon($i) { 337 + [int](55.7 * $i) + $(if ($i -gt 4) { 15 } else { 0 }) }

$n = Start-Process notepad -PassThru; $h = Main-Window $n
[U]::MoveWindow($h, 80, 70, 700, 420, $true) | Out-Null
[U]::SetForegroundWindow($h) | Out-Null; Start-Sleep 2
Picture "02-desktop"
Film "03-minimise" { [U]::ShowWindowAsync($h, 6) | Out-Null }
Start-Sleep 1
Check "minimised" ([U]::IsIconic($h))
Film "04-dock-click" { Click (Icon 4) 680 }
Start-Sleep 1
Check "open again" (-not [U]::IsIconic($h))
[U]::SetCursorPos(500, 300) | Out-Null
[U]::ShowWindowAsync($h, 6) | Out-Null; Start-Sleep 2
Film "05-restore-by-windows" { [U]::ShowWindowAsync($h, 9) | Out-Null }
Start-Sleep 1
Film "06-maximise" { [U]::ShowWindowAsync($h, 3) | Out-Null }
Start-Sleep 1
Film "07-unmaximise" { [U]::ShowWindowAsync($h, 9) | Out-Null }
Start-Sleep 1
Check "no stage is left over" ((Ours "Windows Flow Window") -eq 0)

Film "10-mission" { Press 0x11, 0x5B, 0x26 } 8
Check "Mission Control is open" ((Ours "Mission Control") -ne 0)
[U]::SetCursorPos(300, 350) | Out-Null; Start-Sleep 1; Picture "11-mission"
Press 0x1B; Start-Sleep 1
Check "Escape closes it" ((Ours "Mission Control") -eq 0)
[U]::SetCursorPos(600, 300) | Out-Null; Start-Sleep -Milliseconds 300
[U]::SetCursorPos(1023, 0) | Out-Null; [U]::mouse_event(1, 5, -5, 0, [UIntPtr]::Zero); Start-Sleep 1
Check "the hot corner opens it" ((Ours "Mission Control") -ne 0)
Press 0x1B; Start-Sleep 1

Click (Icon 0) 680; Start-Sleep 3; Picture "20-apps"
Press 0x4E; Press 0x4F; Press 0x54; Start-Sleep 1; Picture "21-apps-typed"
Press 0x1B; Press 0x1B; Start-Sleep 1
Click (Icon 5) 680; Start-Sleep 2; Picture "22-downloads"; Press 0x1B; Start-Sleep 1

Click 28 14; Start-Sleep 1; Picture "30-wave"; Press 0x1B; Start-Sleep 1
Click 28 14; Start-Sleep 1; Click 90 104; Start-Sleep 2; Picture "31-settings"
$s = Ours "Windows Flow Settings"
Check "settings are open" ([U]::IsWindowVisible($s))
[U]::SetForegroundWindow($h) | Out-Null; Start-Sleep 1; Picture "32-settings-behind"
Check "another window can cover the settings" ([U]::GetForegroundWindow() -eq $h)
[U]::keybd_event(0x12, 0, 0, [UIntPtr]::Zero); Press 0x09; Start-Sleep 1; Picture "33-alt-tab"
[U]::keybd_event(0x12, 0, 2, [UIntPtr]::Zero); Start-Sleep 1
Check "Alt+Tab goes to the settings" ([U]::GetForegroundWindow() -eq $s)

$r = Rect $s; Say "settings at $($r.L) $($r.T)"
# The pages are 34 apart, the first at 34 (shadow) + 74.
foreach ($t in 0..5) { Click ($r.L + 120) ($r.T + 108 + 34 * $t); Start-Sleep 1; Picture "34-settings-$t" }
# The colour of the page beside its title, with Windows light and then dark.
$x, $y = ($r.L + 480), ($r.T + 60)
$light = Bright $x $y; Light $false; Start-Sleep 3; $dark = Bright $x $y; Picture "35-dark"; Light $true; Start-Sleep 3
Say "brightness: light $light, dark $dark, light again $(Bright $x $y)"
Check "the look follows Windows" ($light -gt $dark + 0.2 -and (Bright $x $y) -gt $dark + 0.2)
Click ($r.L + 34 + 20) ($r.T + 34 + 24); Start-Sleep 1
Check "the red dot closes the settings" (-not [U]::IsWindowVisible($s))

Click 28 14; Start-Sleep 1; Click 90 212; Start-Sleep 2; Picture "40-force-quit"; Press 0x1B; Start-Sleep 1
Click 28 14; Start-Sleep 1; Click 90 189; Start-Sleep 3; Picture "41-recent"; Press 0x1B; Start-Sleep 1

# Take the third icon to the left of the second.
function Pins { (Select-String "$data\config.txt" -Pattern "^pin = ").Line -join " | " }
$before = Pins
[U]::SetCursorPos((Icon 2), 680) | Out-Null; Start-Sleep -Milliseconds 400
[U]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 100
foreach ($x in 1..12) { [U]::SetCursorPos((Icon 2) - 7 * $x, 680) | Out-Null; Start-Sleep -Milliseconds 40 }
Start-Sleep -Milliseconds 200; Picture "42-dragging"
[U]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep 1
Say "pins before: $before"; Say "pins after: $(Pins)"
Check "dragging changes the order" ((Pins) -ne $before)
Click (Icon 4) 680 $true; Start-Sleep 1; Picture "43-dock-menu"; Press 0x1B; Start-Sleep 1

# Notepad is the first in the list.
Click 28 14; Start-Sleep 1; Click 90 212; Start-Sleep 1; Click 50 82; Start-Sleep 1
$ask = [U]::FindWindow("#32770", "Force Quit")
Check "Force Quit asks first" ($ask -ne 0)
# Windows does not always put the question in the same place.
$q = Rect $ask; Click ($q.L + 264) ($q.T + 130); Start-Sleep 2
Picture "44-after-force-quit"; Check "Force Quit ends the program" ($n.HasExited)
$n = Start-Process notepad -PassThru; $h = Main-Window $n; Start-Sleep 1

# Pictures for the README, without the window this runs in.
(New-Object -ComObject Shell.Application).MinimizeAll(); Start-Sleep 2; [U]::ShowWindowAsync($h, 9) | Out-Null; Start-Sleep 2
Start-Process explorer.exe "$env:SystemRoot\Media"; Start-Sleep 4
$w = Start-Process charmap -PassThru; $m = Main-Window $w; Start-Sleep 1
[U]::MoveWindow($h, 60, 60, 560, 380, $true) | Out-Null
[U]::SetCursorPos(560, 440) | Out-Null; Start-Sleep 1; Picture "90-readme-desktop"
Press 0x11, 0x5B, 0x26; Start-Sleep 1; [U]::SetCursorPos(280, 300) | Out-Null; Start-Sleep 1; Picture "91-readme-mission"
Press 0x1B; Start-Sleep 1
Click (Icon 0) 680; Start-Sleep 9; Picture "92-readme-apps"; Press 0x1B; Start-Sleep 1

# A click on a window in Mission Control goes to it.
[U]::SetForegroundWindow($m) | Out-Null; Start-Sleep 1
Press 0x11, 0x5B, 0x26; Start-Sleep 2; Picture "44-mission"; Click 560 110; Start-Sleep 2; Picture "44-mission-clicked"
$f = [U]::GetForegroundWindow(); Check "a click in Mission Control goes to that window" ($f -ne $m -and $f -ne 0)

# Out of the dock: carry the second icon away and let go. One icon more made the dock wider.
$before = (Pins).Length
[U]::SetCursorPos(((Icon 1) - 28), 680) | Out-Null; Start-Sleep -Milliseconds 400
[U]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 100
foreach ($y in 1..15) { [U]::SetCursorPos(((Icon 1) - 28), 680 - 20 * $y) | Out-Null; Start-Sleep -Milliseconds 40 }
Start-Sleep -Milliseconds 300; Picture "45-carried-out"
[U]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep 1
Check "an icon carried away leaves the dock" ((Pins).Length -lt $before)

# A timer from the search, as a live activity.
Press 0x12, 0x20; Start-Sleep 1
foreach ($k in 0x54, 0x49, 0x4D, 0x45, 0x52, 0x20, 0x31, 0x32, 0x53) { Press $k }
Start-Sleep 1; Picture "60-timer-typed"; Press 0x0D; Start-Sleep 2; Picture "61-timer-pill"
$x = 0..120 | ForEach-Object { 560 + 2 * $_ } # the pill is found by eye in the picture
Start-Sleep 11; Picture "62-timer-rings"

# Alt+Tab: programs, as on macOS. A quick one changes at once, a slow one shows them.
function Down($k) { [U]::keybd_event($k, 0, 0, [UIntPtr]::Zero) }
function Up($k) { [U]::keybd_event($k, 0, 2, [UIntPtr]::Zero) }
$was = [U]::GetForegroundWindow()
Down 0x12; Press 0x09; Start-Sleep -Milliseconds 30; Up 0x12; Start-Sleep 2
$now = [U]::GetForegroundWindow(); Check "Alt+Tab goes to another program" ($now -ne $was -and $now -ne 0)
Down 0x12; Press 0x09; Start-Sleep 1; Picture "80-switcher"; Press 0x09; Start-Sleep -Milliseconds 400; Picture "81-switcher-next"
Press 0x1B; Start-Sleep -Milliseconds 300; Up 0x12; Start-Sleep 1
Check "Escape leaves everything as it was" ([U]::GetForegroundWindow() -eq $now)
Down 0x12; Press 0x09; Start-Sleep 1; Up 0x12; Start-Sleep 2
Check "and back again" ([U]::GetForegroundWindow() -eq $was); Picture "82-switched"

# Two users of Chrome, one of them with two windows.
$chrome = "C:\Program Files\Google\Chrome\Application\chrome.exe"
$opts = "--no-first-run --no-default-browser-check --user-data-dir=C:\two-users --window-size=700,450"
Start-Process $chrome "$opts --profile-directory=Default --new-window https://example.com/one"; Start-Sleep 9
Start-Process $chrome "$opts --profile-directory=`"Profile 1`" --new-window https://example.com/two"; Start-Sleep 7
Start-Process $chrome "$opts --profile-directory=`"Profile 1`" --new-window https://example.com/three"; Start-Sleep 6
$third = [U]::GetForegroundWindow()
Down 0x12; Press 0x09; Start-Sleep 1; Picture "83-two-users"; Up 0x12; Start-Sleep 2
$first = [U]::GetForegroundWindow(); Check "Alt+Tab goes to the other user of Chrome" ($first -ne $third -and $first -ne 0)
Down 0x12; Press 0x09; Start-Sleep -Milliseconds 30; Up 0x12; Start-Sleep 2
Check "and back" ([U]::GetForegroundWindow() -eq $third)
Down 0x12; Press 0x09; Press 0x25; Start-Sleep -Milliseconds 400; Press 0x28; Start-Sleep 1; Picture "84-windows"; Up 0x12; Start-Sleep 2
$second = [U]::GetForegroundWindow(); Check "the arrow down goes to its other window" ($second -ne $third -and $second -ne $first)
Get-Process chrome | Stop-Process -Force; Start-Sleep 2

Start-Process $Exe -ArgumentList "--quit"; Start-Sleep 3
Check "it ended" ((Ours "Windows Flow Dock") -eq 0)
Check "Windows has its animation back" ((Animation) -eq 1)
Check "the taskbar is there" ([U]::IsWindowVisible($bar))

# Killed at a bad moment, with the taskbar hidden: everything must come back.
Add-Content "$data\config.txt" "`nkeep_taskbar = false"
Start-Process $Exe; Start-Sleep 6; Picture "50-without-taskbar"
Check "the taskbar is hidden" (-not [U]::IsWindowVisible($bar))
Check "the animation is off again" ((Animation) -eq 0)
$all = Get-CimInstance Win32_Process -Filter "Name = '$(Split-Path $Exe -Leaf)'"
$all | Where-Object CommandLine -notmatch "--guard" | ForEach-Object { Stop-Process -Id $_.ProcessId -Force }
Start-Sleep 3
Check "after a kill the taskbar is there" ([U]::IsWindowVisible($bar))
Check "after a kill Windows has its animation" ((Animation) -eq 1)

# Every movement once, first as Windows wants it (no animations), then on all the same.
[U]::Pv(0x1043, 0, [IntPtr]0, 3) | Out-Null
Add-Content "$data\config.txt" "`nkeep_taskbar = true`nmotion = on"
Start-Process $Exe -ArgumentList "--speed"; Start-Sleep 24
Say ((Get-Content "$data\speed.txt" -ErrorAction SilentlyContinue) -join "`n")
Check "the speed test wrote its report" (Test-Path "$data\speed.txt")
Check "with animations on, although Windows has them off" ((Get-Content "$data\speed.txt" -Raw) -match "animations on")

# Out of the box the taskbar of Windows must never be seen, also where it was set to hide by
# itself, with nothing maximised, and with the pointer at the foot of the screen.
Start-Sleep 2
[U]::Taskbar($bar, 1); Start-Sleep 2
Set-Content "$data\config.txt" "keep_taskbar = false"
$n = Start-Process notepad -PassThru; $h = Main-Window $n; [U]::MoveWindow($h, 80, 70, 700, 420, $true) | Out-Null
Start-Process $Exe; Start-Sleep 6
$seen = 0
foreach ($way in 1..4) {
  [U]::SetCursorPos(200, 500) | Out-Null; Start-Sleep -Milliseconds 300
  foreach ($k in 0..40) {
    [U]::SetCursorPos(200 + 3 * $k, [Math]::Min(767, 700 + 4 * $k)) | Out-Null; [U]::mouse_event(1, 0, 2, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 25
    if ([U]::Shows($bar)) { $seen++ }
  }
  if ($way -eq 2) { Picture "70-foot"; [U]::ShowWindowAsync($h, 3) | Out-Null; Start-Sleep 2 }
  if ($way -eq 3) { Picture "71-foot-maximised"; [U]::ShowWindowAsync($h, 9) | Out-Null; Start-Sleep 2 }
}
Check "the taskbar never shows at the foot of the screen" ($seen -eq 0)
Start-Process $Exe -ArgumentList "--quit"; Start-Sleep 4
Check "afterwards it hides by itself again, as before" ([U]::Taskbar($bar, -1) -eq 1)
[U]::Taskbar($bar, 2) | Out-Null

# Several windows at once: Win+D, and three fingers, for which Windows has its own movement.
Add-Type @"
using System; using System.Runtime.InteropServices; using System.Threading;
public static class T {
  [StructLayout(LayoutKind.Sequential)] public struct P { public int X, Y; }
  [StructLayout(LayoutKind.Sequential)] public struct RC { public int L, T, R, B; }
  [StructLayout(LayoutKind.Sequential)] public struct PI { public int type; public uint id, frame, flags; public IntPtr dev, target; public P px, hm, pxr, hmr; public uint time, hist; public int data; public uint keys; public ulong perf; public int change; }
  [StructLayout(LayoutKind.Sequential)] public struct TI { public PI p; public uint flags, mask; public RC c, r; public uint o, pr; }
  [DllImport("user32.dll", SetLastError=true)] public static extern bool InitializeTouchInjection(uint n, uint m);
  [DllImport("user32.dll", SetLastError=true)] public static extern bool InjectTouchInput(uint n, [In] TI[] t);
  static TI One(uint id, int x, int y, uint f) { var t = new TI(); t.p.type = 2; t.p.id = id; t.p.flags = f; t.p.px.X = x; t.p.px.Y = y; t.mask = 7; t.o = 90; t.pr = 32000; t.c.L = x - 4; t.c.R = x + 4; t.c.T = y - 4; t.c.B = y + 4; return t; }
  static bool All(int y, uint f) { return InjectTouchInput(3, new[]{ One(0, 400, y, f), One(1, 500, y, f), One(2, 600, y, f) }); }
  public static string said = "";
  public static void Swipe(int from, int to, int steps, int ms) {
    new Thread(() => {
      if (!InitializeTouchInjection(3, 3)) said += " init " + Marshal.GetLastWin32Error();
      if (!All(from, 0x10004 | 2)) said += " down " + Marshal.GetLastWin32Error();
      for (int i = 1; i <= steps; i++) { Thread.Sleep(ms); if (!All(from + (to - from) * i / steps, 0x20000 | 6)) { said += " move " + Marshal.GetLastWin32Error(); break; } }
      if (!All(to, 0x40000)) said += " up " + Marshal.GetLastWin32Error();
    }).Start();
  }
}
"@
Set-ItemProperty "HKCU:\Control Panel\Desktop" TouchGestureSetting 1 -Type DWord
$r = [IntPtr]::Zero; [U]::SendMessageTimeout([IntPtr]0xffff, 0x1A, [IntPtr]::Zero, "TouchGestureSetting", 2, 2000, [ref]$r) | Out-Null
Get-Process notepad, charmap -ErrorAction SilentlyContinue | Stop-Process; Start-Sleep 1
Remove-Item "$data\animations.txt" -ErrorAction SilentlyContinue
Set-Content "$data\config.txt" "keep_taskbar = false`nmotion = on"
Start-Process $Exe; Start-Sleep 6
$n = Start-Process notepad -PassThru; $h = Main-Window $n; [U]::MoveWindow($h, 60, 70, 500, 380, $true) | Out-Null
$n = Start-Process charmap -PassThru; $c = Main-Window $n; [U]::MoveWindow($c, 400, 60, 500, 420, $true) | Out-Null
$n = Start-Process mspaint -PassThru; Start-Sleep 3
function Lines($way) { @(Get-Content "$data\animations.txt" -ErrorAction SilentlyContinue | Where-Object { $_ -like "$way*" }).Count }
Film "85-win-d" { Press 0x5B, 0x44 }; Start-Sleep 1
Check "Win+D: they go together" ([U]::IsIconic($h) -and (Lines "together in") -eq 1 -and (Lines "into") -eq 0)
Film "86-win-d-back" { Press 0x5B, 0x44 }; Start-Sleep 1
Check "and come together" (-not [U]::IsIconic($h) -and (Lines "together back") -eq 1 -and (Lines "back") -eq 0)
[U]::ShowWindowAsync($c, 3) | Out-Null; Start-Sleep 2
Film "87-fingers-down" { [T]::Swipe(250, 650, 25, 14) } 24; Start-Sleep 2
Check "three fingers down: Windows moves them, and we do not do it again" ([U]::IsIconic($h) -and (Lines "together in") -eq 1 -and (Lines "into") -eq 0)
Film "88-fingers-up" { [T]::Swipe(650, 250, 25, 14) } 16; Start-Sleep 2
Check "three fingers up: they come together" (-not [U]::IsIconic($h) -and (Lines "together back") -eq 2 -and (Lines "back") -eq 0)
[U]::ShowWindowAsync($c, 9) | Out-Null; Start-Sleep 2
Film "89-hasty" { Press 0x5B, 0x44; Press 0x5B, 0x44 }; Start-Sleep 1
Check "there and back in haste" (-not [U]::IsIconic($h) -and -not [U]::IsIconic($c))
Press 0x5B, 0x44; Start-Sleep 2; [U]::ShowWindowAsync($h, 9) | Out-Null; Start-Sleep 2
Check "one of several comes alone, in its funnel" (-not [U]::IsIconic($h) -and [U]::IsIconic($c) -and (Lines "back") -eq 1)
# Two windows side by side have the whole screen, as in Split View.
[U]::ShowWindowAsync($h, 9) | Out-Null; [U]::ShowWindowAsync($c, 9) | Out-Null; Start-Sleep 1
Get-Process mspaint -ErrorAction SilentlyContinue | Stop-Process
(New-Object -ComObject Shell.Application).Windows() | ForEach-Object { $_.Quit() }; Start-Sleep 1
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class F { [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, R2, B; }
  [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int a, out R r, int n);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out R r);
  public static string At(IntPtr h) { R r; DwmGetWindowAttribute(h, 9, out r, 16); return r.L + " " + r.T + " " + r.R2 + " " + r.B; }
  [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int w, int t, uint f);
  public static void Put(IntPtr h, int l, int t, int r, int b) { R o, i; GetWindowRect(h, out o); DwmGetWindowAttribute(h, 9, out i, 16); SetWindowPos(h, IntPtr.Zero, l - (i.L - o.L), t - (i.T - o.T), (r - l) + (i.L - o.L) + (o.R2 - i.R2), (b - t) + (i.T - o.T) + (o.B - i.B), 4); } }
"@
$n = Start-Process notepad -PassThru; $g = Main-Window $n; Start-Sleep 1
$area = [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea; Say "free: $area"
[F]::Put($h, 0, $area.Top, 400, $area.Bottom); [F]::Put($g, 400, $area.Top, 1024, $area.Bottom); Start-Sleep 3
Picture "90-side-by-side"; Say "$([F]::At($h)) | $([F]::At($g))"
Check "two windows side by side get the whole screen" (([F]::At($h)) -eq "0 0 400 768" -and ([F]::At($g)) -eq "400 0 1024 768")
[U]::ShowWindowAsync($g, 6) | Out-Null; Start-Sleep 3; Picture "91-one-left"; Say "$([F]::At($h))"
Check "the one that is left makes room for the bar again" (([F]::At($h)) -match "^0 [1-9]")
Check "it starts with Windows" ((Get-ItemProperty "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run")."Windows Flow" -match "windows-flow")
Check "no stage is left over after all that" ((Ours "Windows Flow Window") -eq 0)
Say (Get-Content "$data\animations.txt" -Raw); if ([T]::said) { Say "touch: $([T]::said)" }
Start-Process $Exe -ArgumentList "--quit"; Start-Sleep 4

Say "mesh: $(Get-Content "$data\mesh.txt" -ErrorAction SilentlyContinue)"
