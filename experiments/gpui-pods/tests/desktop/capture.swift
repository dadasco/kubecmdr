import Foundation
import CoreGraphics

let args = CommandLine.arguments
let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as! [[String: Any]]
let matches = list.filter {
    ($0[kCGWindowOwnerPID as String] as? Int) == Int(args[1]) &&
    ($0[kCGWindowLayer as String] as? Int) == 0 &&
    ($0[kCGWindowName as String] as? String) == args[2]
}
guard matches.count == 1, let id = matches.first?[kCGWindowNumber as String] as? Int else {
    print("Could not identify the fixture window for this process")
    exit(1)
}
let capture = Process()
capture.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
capture.arguments = ["-x", "-o", "-l", String(id), args[3]]
try capture.run()
capture.waitUntilExit()
exit(capture.terminationStatus)
