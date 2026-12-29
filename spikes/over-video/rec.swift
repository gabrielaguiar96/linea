// Records only the probe's own window (macOS), at one pixel a point, from its top left corner: rec <pid> <file.raw> <seconds>.
// Each frame is its time in ms (8 bytes), a length (8 bytes) and that much of deflate: its pixels (BGRA, premultiplied: nothing
// there is 0). Raw, seven seconds were 1.3 GB of the person's disk. <file.raw>.json has the size.
// `rec check` only says whether this terminal may record the screen.
import CoreMedia
import Foundation
import ScreenCaptureKit

let (width, height) = (1040, 780)
final class Frames: NSObject, SCStreamOutput {
  let file: FileHandle
  init(_ file: FileHandle) { self.file = file }
  func stream(_ stream: SCStream, didOutputSampleBuffer sample: CMSampleBuffer, of type: SCStreamOutputType) {
    guard type == .screen, let buffer = sample.imageBuffer else { return }
    var ms = Int64(Date().timeIntervalSince1970 * 1000)
    CVPixelBufferLockBaseAddress(buffer, .readOnly)
    defer { CVPixelBufferUnlockBaseAddress(buffer, .readOnly) }
    guard let base = CVPixelBufferGetBaseAddress(buffer) else { return }
    let row = CVPixelBufferGetBytesPerRow(buffer)
    var pixels = Data(capacity: width * height * 4)
    for y in 0..<height { pixels.append(Data(bytes: base + y * row, count: width * 4)) }
    guard let small = try? (pixels as NSData).compressed(using: .zlib) else { return }
    var length = Int64(small.length)
    file.write(Data(bytes: &ms, count: 8) + Data(bytes: &length, count: 8) + (small as Data))
  }
}
let arguments = CommandLine.arguments
if arguments.count == 2, arguments[1] == "check" { exit(CGPreflightScreenCaptureAccess() ? 0 : 1) }
guard arguments.count == 4, let pid = Int32(arguments[1]), let seconds = Double(arguments[3]) else { exit(2) }
let content = try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: true)
let own = content.windows.filter { $0.owningApplication?.processID == pid && $0.frame.width > 100 }
guard let main = own.first, let display = content.displays.first(where: { $0.frame.intersects(main.frame) }) else { print("rec: no window"); exit(3) }
let configuration = SCStreamConfiguration()
configuration.showsCursor = false
configuration.minimumFrameInterval = CMTime(value: 1, timescale: 60)
configuration.queueDepth = 8
configuration.pixelFormat = kCVPixelFormatType_32BGRA
configuration.sourceRect = CGRect(x: main.frame.minX - display.frame.minX, y: main.frame.minY - display.frame.minY, width: CGFloat(width), height: CGFloat(height))
(configuration.width, configuration.height) = (width, height)
FileManager.default.createFile(atPath: arguments[2], contents: nil)
let frames = Frames(FileHandle(forWritingAtPath: arguments[2])!)
try "{\"width\":\(width),\"height\":\(height)}".write(toFile: arguments[2] + ".json", atomically: true, encoding: .utf8)
let stream = SCStream(filter: SCContentFilter(display: display, including: own), configuration: configuration, delegate: nil)
let queue = DispatchQueue(label: "frames")
try stream.addStreamOutput(frames, type: .screen, sampleHandlerQueue: queue)
try await stream.startCapture()
try await Task.sleep(nanoseconds: UInt64(seconds * 1e9))
try await stream.stopCapture()
queue.sync {}
