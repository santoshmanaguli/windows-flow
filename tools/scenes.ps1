# What try.ps1 does and checks, in order.
Picture "00-before"
Start-Process $Exe; Start-Sleep 5
Check "the dock is there" ((Ours "Windows Flow Dock") -ne 0)
Picture "01-started"

$n = Start-Process notepad -PassThru; $h = Main-Window $n
[U]::MoveWindow($h, 80, 70, 700, 420, $true) | Out-Null
[U]::SetForegroundWindow($h) | Out-Null; Start-Sleep 2
Picture "02-notepad"
Film "03-minimise" { [U]::ShowWindowAsync($h, 6) | Out-Null }
Start-Sleep 1; Copy-Item "$data\genie.txt" "$Out\genie-in.txt" -ErrorAction SilentlyContinue
Check "minimised" ([U]::IsIconic($h))
Film "04-restore-by-windows" { [U]::ShowWindowAsync($h, 9) | Out-Null }
Start-Sleep 1; [U]::ShowWindowAsync($h, 6) | Out-Null; Start-Sleep 2
# Its icon is the last one before the line and the two at the end.
$d = Rect (Ours "Windows Flow Dock"); Say "dock at $($d.L) $($d.T) $($d.Rt) $($d.B)"
Picture "05-minimised"
