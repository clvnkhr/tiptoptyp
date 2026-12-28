// Opt-in foreground integration test for a disposable TTT window. Query
// WindowServer metadata only. Never read desktop pixels or the pasteboard.
import AppKit

func fail(_ reason: String) -> Never {
    FileHandle.standardError.write(Data((reason + "\n").utf8))
    exit(2)
}
let args = CommandLine.arguments
guard args.count == 6, let pid = Int32(args[1]), let x = Double(args[2]), let y = Double(args[3]),
      let endX = Double(args[4]), let endY = Double(args[5]), CGPreflightPostEventAccess(),
      let source = CGEventSource(stateID: .hidSystemState),
      let original = CGEvent(source: nil)?.location else { fail("need input permission, pid and four coordinates") }
func focused() -> Bool {
    NSWorkspace.shared.frontmostApplication?.processIdentifier == pid
}
func bounds(requireFront: Bool = false) -> CGRect? {
    guard let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] else { return nil }
    var ahead = [CGRect]()
    for row in list where (row[kCGWindowLayer as String] as? Int) == 0 {
        guard let f = row[kCGWindowBounds as String] as? NSDictionary,
              let frame = CGRect(dictionaryRepresentation: f) else { continue }
        if (row[kCGWindowOwnerPID as String] as? NSNumber)?.int32Value != pid {
            ahead.append(frame)
        } else if frame.width >= 640 && frame.height >= 400 {
            let press = CGPoint(x:frame.minX + x, y:frame.minY + y)
            if requireFront && ahead.contains(where: { $0.contains(press) }) { return nil }
            return frame
        }
    }
    return nil
}
func post(_ kind: CGEventType, _ pos: CGPoint) {
    guard let event = CGEvent(mouseEventSource: source, mouseType: kind, mouseCursorPosition: pos, mouseButton: .left) else { fail("no mouse event") }
    event.flags = []
    event.setIntegerValueField(.mouseEventClickState, value: 1)
    event.post(tap: .cghidEventTap)
}
guard focused() else { fail("test window lost focus") }
guard !CGEventSource.buttonState(.combinedSessionState, button: .left) else { fail("mouse button busy") }
guard let start = bounds(requireFront:true),
      start.width >= max(x, endX), min(x,endX) > 85, min(y,endY) > 0 else { fail("refusing mouse input outside the foreground test window") }
var point = CGPoint(x: start.minX+x, y: start.minY+y)
post(.mouseMoved,point)
usleep(90000)
guard focused() && bounds(requireFront:true) == start else { fail("lost test window") }
post(.leftMouseDown,point)
usleep(90000)
var frames = [start]
for i in 1...12 {
    guard focused() else { post(.leftMouseUp,point);fail("focus changed") }
    point = CGPoint(x: start.minX+x+(endX-x)*Double(i)/12, y: start.minY+y+(endY-y)*Double(i)/12)
    post(.leftMouseDragged,point)
    usleep(34000)
    if let frame = bounds() { frames.append(frame) }
}
post(.leftMouseUp,point)
usleep(150000)
guard focused() else { fail("focus changed after release") }
guard let end = bounds() else { fail("no window on release") }
frames.append(end)
if let actual = CGEvent(source:nil)?.location, hypot(actual.x-point.x,actual.y-point.y) < 3 { post(.mouseMoved,original) }
let results = frames.map { [$0.minX,$0.minY,$0.width,$0.height] }
print(String(data:try! JSONSerialization.data(withJSONObject:results),encoding:.utf8)!)
