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
function Note($n) { Say "$n $((Get-Content "$data\genie.txt" -ErrorAction SilentlyContinue) -join ' / ')" }
# Middle of the dock icon with this number; Apps is 0.
function Icon($i) { 337 + [int](55.7 * $i) + $(if ($i -gt 4) { 15 } else { 0 }) }

$n = Start-Process notepad -PassThru; $h = Main-Window $n
[U]::MoveWindow($h, 80, 70, 700, 420, $true) | Out-Null
[U]::SetForegroundWindow($h) | Out-Null; Start-Sleep 2
Picture "02-desktop"
Film "03-minimise" { [U]::ShowWindowAsync($h, 6) | Out-Null }
Start-Sleep 1; Note in
Check "minimised" ([U]::IsIconic($h))
Film "04-dock-click" { Click (Icon 4) 680 }
Start-Sleep 1; Note out
Check "open again" (-not [U]::IsIconic($h))
[U]::SetCursorPos(500, 300) | Out-Null
[U]::ShowWindowAsync($h, 6) | Out-Null; Start-Sleep 2
Film "05-restore-by-windows" { [U]::ShowWindowAsync($h, 9) | Out-Null }
Start-Sleep 1; Note back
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

Say "mesh: $(Get-Content "$data\mesh.txt" -ErrorAction SilentlyContinue)"
