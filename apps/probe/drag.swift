import CoreGraphics
import Foundation
let a = CommandLine.arguments.dropFirst().compactMap { Double($0) }
let mode = CommandLine.arguments.last ?? "drag"
func post(_ t: CGEventType, _ x: Double, _ y: Double, _ n: Int64 = 1) {
  let e = CGEvent(mouseEventSource: nil, mouseType: t, mouseCursorPosition: CGPoint(x: x, y: y), mouseButton: .left)
  e?.setIntegerValueField(.mouseEventClickState, value: n); e?.post(tap: .cghidEventTap)
}
post(.mouseMoved, a[0], a[1], 0); usleep(400_000)
if mode != "drag" {
  for n in 1...(mode == "dbl" ? 2 : 1) { post(.leftMouseDown, a[0], a[1], Int64(n)); usleep(40_000); post(.leftMouseUp, a[0], a[1], Int64(n)); usleep(80_000) }
  usleep(300_000); exit(0)
}
post(.leftMouseDown, a[0], a[1]); usleep(300_000)
for i in 1...25 { post(.leftMouseDragged, a[0] + (a[2] - a[0]) * Double(i) / 25, a[1] + (a[3] - a[1]) * Double(i) / 25); usleep(50_000) }
usleep(500_000); post(.leftMouseUp, a[2], a[3]); usleep(300_000)
