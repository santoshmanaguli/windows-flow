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
which ffmpeg || brew install -q ffmpeg | tail -1
# film NAME SECONDS actions...: half a second passes before the action begins
film() { n=$1; s=$2; shift 2; screencapture -x -v -V "$s" "$n.mov" & p=$!; sleep 1.2; date +%s >> times.txt; act "$@"; wait $p; ls -la "$n.mov"; }
shot() { screencapture -x "$1.png"; }
defaults write com.apple.dock autohide -bool false; defaults write com.apple.dock tilesize -int 48
defaults write com.apple.dock magnification -bool true; defaults write com.apple.dock largesize -int 82
defaults write com.apple.dock mru-spaces -bool false; killall Dock; sleep 5
shot 00-desktop; act windows
printf 'Hello from a Mac.\n%.0s' {1..40} > /tmp/one.txt; cp /tmp/one.txt /tmp/two.txt
open -a TextEdit /tmp/one.txt; sleep 6; open -a TextEdit /tmp/two.txt; open -a Calculator; open -a Notes; open -a Safari; sleep 12
act key 53 -; shot 01-apps
osascript -e 'tell application "TextEdit" to activate' -e 'delay 1' -e 'tell application "TextEdit" to set bounds of window 1 to {200, 120, 900, 560}' -e 'tell application "TextEdit" to set bounds of window 2 to {320, 200, 1000, 620}'
sleep 2; shot 02-textedit; act windows
film 10-minimise 4 key 46 c
sleep 1; shot 11-minimised; act windows | grep -i dock
osascript -e 'tell application "TextEdit" to set miniaturized of window 1 to false' ; sleep 2; film 12-restore 4 key 46 c wait 1500 key 17 -
osascript -e 'tell application "TextEdit"' -e 'repeat with w in windows' -e 'set miniaturized of w to false' -e 'end repeat' -e 'activate' -e 'end tell'; sleep 2
W=$(osascript -e 'tell application "Finder" to get bounds of window of desktop'); echo "desktop $W"; R=$(echo $W | cut -d, -f3 | tr -d ' '); B=$(echo $W | cut -d, -f4 | tr -d ' '); Y=$((B-38))
film 20-dock-hover 5 glide $((R/2-300)) $Y $((R/2+300)) $Y 150
shot 21-dock-label; film 22-dock-leave 3 glide $((R/2)) $Y $((R/2)) $((Y-300)) 12
film 23-dock-menu 3 move $((R/2)) $Y wait 500 right $((R/2)) $Y; shot 24-dock-menu; act key 53 -; sleep 1
film 30-tab 5 down 55 c down 48 c up 48 c wait 900 down 48 c up 48 c wait 600 down 48 c up 48 c wait 600 up 55 -
film 31-tab-down 6 down 55 c down 48 c up 48 c wait 700 key 123 c wait 500 key 125 c wait 1500 up 55 -; shot 32-after; act key 53 -; sleep 1
( sleep 1.2; screencapture -x 33-tab.png ) & act down 55 c down 48 c up 48 c wait 2500 key 53 c up 55 -; wait
film 40-mission 5 key 126 t wait 1800 key 126 t; ( sleep 1.5; screencapture -x 41-mission.png ) & act key 126 t wait 2500 key 126 t; wait; sleep 1
film 42-expose 5 key 125 t wait 1800 key 125 t; sleep 1
film 43-desktop 5 key 103 f wait 1800 key 103 f; sleep 1
film 50-spotlight 5 key 49 c wait 900 key 0 - wait 200 key 1 - wait 900 key 53 - key 53 -; ( sleep 1.5; screencapture -x 51-spotlight.png ) & act key 49 c wait 300 key 1 - wait 2200 key 53 - key 53 -; wait
open -a Apps; sleep 3; shot 52-apps; act key 53 -; sleep 1
osascript -e 'tell application "TextEdit" to activate'; sleep 1
film 60-menu 4 click 130 12 wait 700 move 180 12 wait 500 move 180 60 wait 400 key 53 -; ( sleep 1; screencapture -x 61-menu.png ) & act click 130 12 wait 2000 key 53 -; wait
( sleep 1.5; screencapture -x 62-apple.png ) & act click 20 12 wait 2500 key 53 -; wait
film 63-date 4 click $((R-60)) 12 wait 1500 click $((R-60)) 12; ( sleep 1.8; screencapture -x 64-date.png ) & act click $((R-60)) 12 wait 2800 click $((R-60)) 12; wait
X=$(/tmp/in windows | awk '$1==25' ); echo "$X"
film 70-new-window 3 key 45 c; film 71-close-window 3 key 13 c
film 72-zoom 5 double 500 134 wait 1500 double 500 40; shot 73-zoomed
film 74-fullscreen 6 key 3 ct wait 2500 key 3 ct; sleep 2
film 75-tile 6 key 123 ftc wait 1500 key 124 ft; sleep 1; shot 76-tile
film 76-tile-left 4 key 123 ft; shot 77-tiled; act windows
film 78-drag-edge 5 drag 300 45 2 400; shot 79-dragged; act windows
osascript -e 'tell application "TextEdit" to set bounds of window 1 to {200, 120, 900, 560}'
film 80-resize 4 drag 899 559 1100 640
film 81-hide 5 key 4 c wait 1500 key 48 c
open -a "System Settings"; sleep 5; shot 82-settings
film 83-open-app 6 key 12 c
osascript -e 'tell application "TextEdit" to quit saving no'; film 84-launch 5 wait 10 & sleep 1.3; open -a Calculator; wait; shot 85-launched
for f in *.mov; do n=${f%.mov}; ffprobe -v error -select_streams v -show_entries frame=pts_time -of csv=p=0 $f | tr -d , | tr '\n' ' ' > $n.times; done
ls -la
