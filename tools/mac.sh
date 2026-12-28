#!/bin/bash
# Films how a real Mac moves. Usage: mac.sh out
mkdir -p "$1"; cd "$1"; exec > log.txt 2>&1
sw_vers; system_profiler SPDisplaysDataType | grep -i resol; id -un
cat > /tmp/in.swift <<'S'
import Cocoa
let src = CGEventSource(stateID: .hidSystemState)
func mouse(_ t: CGEventType, _ x: Double, _ y: Double, _ b: CGMouseButton = .left, _ n: Int64 = 1) {
  let e = CGEvent(mouseEventSource: src, mouseType: t, mouseCursorPosition: CGPoint(x: x, y: y), mouseButton: b)!
  e.setIntegerValueField(.mouseEventClickState, value: n); e.post(tap: .cghidEventTap) }
func key(_ k: UInt16, _ down: Bool, _ f: CGEventFlags) { let e = CGEvent(keyboardEventSource: src, virtualKey: k, keyDown: down)!; e.flags = f; e.post(tap: .cghidEventTap) }
func flags(_ s: String) -> CGEventFlags { var f = CGEventFlags(); if s.contains("c") { f.insert(.maskCommand) }; if s.contains("t") { f.insert(.maskControl) }; if s.contains("o") { f.insert(.maskAlternate) }; if s.contains("s") { f.insert(.maskShift) }; if s.contains("f") { f.insert(.maskSecondaryFn) }; return f }
var a = Array(CommandLine.arguments.dropFirst())
func next() -> String { a.removeFirst() }
func num() -> Double { Double(next())! }
while !a.isEmpty {
  switch next() {
  case "move": mouse(.mouseMoved, num(), num())
  case "glide": let (x0, y0, x1, y1, n) = (num(), num(), num(), num(), num()); for i in 0...Int(n) { let t = Double(i) / n; mouse(.mouseMoved, x0 + (x1 - x0) * t, y0 + (y1 - y0) * t); usleep(16000) }
  case "click": let (x, y) = (num(), num()); mouse(.leftMouseDown, x, y); usleep(40000); mouse(.leftMouseUp, x, y)
  case "double": let (x, y) = (num(), num()); for n in 1...2 { mouse(.leftMouseDown, x, y, .left, Int64(n)); usleep(20000); mouse(.leftMouseUp, x, y, .left, Int64(n)); usleep(40000) }
  case "right": let (x, y) = (num(), num()); mouse(.rightMouseDown, x, y, .right); usleep(40000); mouse(.rightMouseUp, x, y, .right)
  case "drag": let (x0, y0, x1, y1) = (num(), num(), num(), num()); mouse(.leftMouseDown, x0, y0); for i in 1...30 { let t = Double(i) / 30; mouse(.leftMouseDragged, x0 + (x1 - x0) * t, y0 + (y1 - y0) * t); usleep(16000) }; usleep(400000); mouse(.leftMouseUp, x1, y1)
  case "key": let (k, f) = (UInt16(num()), flags(next())); key(k, true, f); usleep(30000); key(k, false, f)
  case "down": let (k, f) = (UInt16(num()), flags(next())); key(k, true, f)
  case "up": key(UInt16(num()), false, flags(next()))
  case "wait": usleep(UInt32(num() * 1000))
  case "windows":
    for w in CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as! [[String: Any]] { let b = w["kCGWindowBounds"] as! [String: Any]
      print(w["kCGWindowLayer"]!, w["kCGWindowOwnerName"] ?? "", w["kCGWindowName"] ?? "", b["X"]!, b["Y"]!, b["Width"]!, b["Height"]!) }
  case "trusted": print("trusted", AXIsProcessTrusted(), "capture", CGPreflightScreenCaptureAccess(), NSScreen.main!.frame, NSScreen.main!.backingScaleFactor, NSScreen.main!.visibleFrame, NSScreen.main!.maximumFramesPerSecond)
  default: break } }
S
swiftc -O /tmp/in.swift -o /tmp/in || exit 1
act() { /tmp/in "$@"; }
act trusted
which ffmpeg || brew install -q ffmpeg > /dev/null 2>&1
# film NAME SECONDS actions...: half a second passes before the action begins
film() { n=$1; s=$2; shift 2; screencapture -x -v -V "$s" "$n.mov" & p=$!; sleep 1.2; date +%s >> times.txt; act "$@"; wait $p; ls -la "$n.mov"; }
shot() { screencapture -x "$1.png"; }
defaults write com.apple.dock autohide -bool false; defaults write com.apple.dock tilesize -int 48
defaults write com.apple.dock magnification -bool true; defaults write com.apple.dock largesize -int 82
defaults write com.apple.dock mru-spaces -bool false; killall Dock; sleep 5
shot 00-desktop; act windows
printf 'Hello from a Mac.\n%.0s' {1..40} > /tmp/one.txt; cp /tmp/one.txt /tmp/two.txt
open -a TextEdit /tmp/one.txt; sleep 8; open -a TextEdit /tmp/two.txt; sleep 3; open -a Calculator; sleep 5; open -a Notes; sleep 8; act key 53 -
front() { open -a "$1"; sleep 2; }
front TextEdit; act windows
film 40-mission 6 wait 200 & sleep 2.2; open -a "Mission Control"; sleep 2; shot 41-mission; act key 53 -; wait; sleep 1; act windows | head -4
film 42-fullscreen 6 key 3 ctf wait 100 & sleep 3.5; shot 43-fullscreen; wait; act key 3 ct; sleep 1; film 44-fullscreen-back 5 key 3 ctf; sleep 1; front TextEdit; shot 45-now; act windows | head -12
film 46-green 6 move 100 100 & sleep 0.1; wait
act windows > w.txt; read _ _ _ x y w h < <(grep "^0 TextEdit" w.txt | head -1 | awk '{print $1,$2,$3,$4,$5,$6,$7}'); echo "front at $x $y $w $h"
film 47-double 6 double $((x+w/2+60)) $((y+12)) wait 2000 double 560 44; shot 48-now; front TextEdit
film 50-tile 6 key 123 ftc wait 1500 key 15 ftc; shot 51-tiled; act windows | grep "^0"
front TextEdit; film 52-green-hover 6 glide 300 300 $((x+48)) $((y+14)) 20 wait 3000; shot 53-green
film 60-close-two 4 key 13 c; film 61-hide 4 key 4 c
film 62-launch 7 wait 100 & sleep 2; open -a "Freeform"; wait; shot 63-launched
film 64-launch 7 wait 100 & sleep 2; open -a Chess; wait; shot 65-launched; front Chess; film 66-quit 4 key 12 c
front Calculator; film 67-switch-away 4 key 48 c
film 68-spotlight 5 key 49 c wait 1500 key 53 -
film 70-control 5 click 852 14 wait 2000 key 53 -; ( sleep 1.6; screencapture -x 71-control.png ) & act click 852 14 wait 2500 key 53 -; wait
film 72-notification 5 click 960 14 wait 2000 click 960 14; ( sleep 1.8; screencapture -x 73-notification.png ) & act click 960 14 wait 2800 click 960 14; wait
film 74-dock-hide 6 key 2 co wait 1500 glide 512 500 512 767 20 wait 800 glide 512 767 512 400 20; act key 2 co; sleep 1
film 76-trash 4 click 1000 742; shot 77-trash
front TextEdit; film 78-alert 5 key 0 c key 51 - wait 300 key 13 c wait 1500 key 53 -; shot 79-alert
for f in *.mov; do n=${f%.mov}; ffprobe -v error -select_streams v -show_entries frame=pts_time -of csv=p=0 $f | tr -d , | tr '\n' ' ' > $n.times; done
ls -la
