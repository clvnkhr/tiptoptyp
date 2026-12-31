// Post a single foreground drag and reversal inside the disposable window.
// Check window metadata only. No desktop pixels are captured.
import AppKit

func fail(_ reason: String) -> Never {
    FileHandle.standardError.write(Data((reason + "\n").utf8))
    exit(2)
}
let args = CommandLine.arguments
if args.count == 3, args[1] == "--problems", let pid = Int32(args[2]) {
    guard CGPreflightPostEventAccess(), let source = CGEventSource(stateID:.hidSystemState) else {
        fail("Need input permission")
    }
    func key(_ code: CGKeyCode, _ flags: CGEventFlags = [], _ text: String = "") {
        guard NSWorkspace.shared.frontmostApplication?.processIdentifier == pid else { fail("Test window lost focus") }
        for down in [true, false] {
            guard let event = CGEvent(keyboardEventSource:source, virtualKey:code, keyDown:down) else { fail("No key event") }
            event.flags = flags
            if !text.isEmpty {
                let units = Array(text.utf16)
                event.keyboardSetUnicodeString(stringLength:units.count, unicodeString:units)
            }
            event.post(tap:.cghidEventTap)
        }
        usleep(120000)
    }
    key(15, .maskCommand) // Save PDF in the disposable workspace.
    sleep(2)
    key(35, [.maskCommand, .maskShift])
    usleep(800000)
    key(0, [], "Show Problems")
    usleep(400000)
    key(36)
    exit(0)
}
guard args.count == 6, let pid = Int32(args[1]), let x = Double(args[2]),
      let y = Double(args[3]), let endX = Double(args[4]), let endY = Double(args[5]),
      CGPreflightPostEventAccess(), let source = CGEventSource(stateID:.hidSystemState),
      let original = CGEvent(source:nil)?.location else { fail("Need input permission and coordinates") }
func focused() -> Bool { NSWorkspace.shared.frontmostApplication?.processIdentifier == pid }
func bounds() -> CGRect? {
    guard let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] else { return nil }
    var ahead = [CGRect]()
    for row in list where (row[kCGWindowLayer as String] as? Int) == 0 {
        guard let raw = row[kCGWindowBounds as String] as? NSDictionary,
              let frame = CGRect(dictionaryRepresentation:raw) else { continue }
        if (row[kCGWindowOwnerPID as String] as? NSNumber)?.int32Value != pid { ahead.append(frame) }
        else if frame.width >= 640 && frame.height >= 400 {
            let point = CGPoint(x:frame.minX+x,y:frame.minY+y)
            if ahead.contains(where: { $0.contains(point) }) { return nil }
            return frame
        }
    }
    return nil
}
func post(_ kind: CGEventType, _ point: CGPoint) {
    guard let event = CGEvent(mouseEventSource:source,mouseType:kind,mouseCursorPosition:point,mouseButton:.left) else { fail("No mouse event") }
    event.flags = []
    event.setIntegerValueField(.mouseEventClickState,value:1)
    event.post(tap:.cghidEventTap)
}
guard focused(), !CGEventSource.buttonState(.combinedSessionState,button:.left), let frame = bounds(),
      min(x,endX)>85, max(x,endX)<frame.width, min(y,endY)>0, max(y,endY)<frame.height else {
    fail("Test window is not foreground or coordinates are outside it")
}
let start = CGPoint(x:frame.minX+x,y:frame.minY+y)
let end = CGPoint(x:frame.minX+endX,y:frame.minY+endY)
post(.mouseMoved,start)
usleep(90000)
guard focused(), bounds() == frame else { fail("Test window lost focus") }
post(.leftMouseDown,start)
usleep(90000)
for (from,to) in [(start,end),(end,start)] {
    for i in 1...12 {
        let t = Double(i)/12
        let point = CGPoint(x:from.x+(to.x-from.x)*t,y:from.y+(to.y-from.y)*t)
        guard focused() else { post(.leftMouseUp,point);fail("Focus changed during drag") }
        post(.leftMouseDragged,point)
        usleep(34000)
    }
}
post(.leftMouseUp,start)
usleep(150000)
if let actual = CGEvent(source:nil)?.location, hypot(actual.x-start.x,actual.y-start.y)<3 { post(.mouseMoved,original) }
