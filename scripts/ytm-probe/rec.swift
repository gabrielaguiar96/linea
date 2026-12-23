// Records only the probe's own window (macOS), as many frames as the screen gives: rec <pid> <dir>
// <seconds>, one PNG a frame, named by its time in ms. `rec check` only says whether screen recording is
// allowed to this terminal; it opens nothing and records nothing.
import CoreMedia
import CoreImage
import Foundation
import ImageIO
import ScreenCaptureKit
import UniformTypeIdentifiers

final class Frames: NSObject, SCStreamOutput {
  let dir: URL
  let context = CIContext()
  let writing = DispatchQueue(label: "png", attributes: .concurrent)
  let group = DispatchGroup()
  init(_ dir: URL) { self.dir = dir }
  func stream(_ stream: SCStream, didOutputSampleBuffer sample: CMSampleBuffer, of type: SCStreamOutputType) {
    guard type == .screen, let buffer = sample.imageBuffer else { return }
    let ms = Int(Date().timeIntervalSince1970 * 1000)
    let image = CIImage(cvImageBuffer: buffer)
    guard let made = context.createCGImage(image, from: image.extent) else { return }
    writing.async(group: group) {
      let url = self.dir.appendingPathComponent("\(ms).png") as CFURL
      guard let file = CGImageDestinationCreateWithURL(url, UTType.png.identifier as CFString, 1, nil) else { return }
      CGImageDestinationAddImage(file, made, nil)
      CGImageDestinationFinalize(file)
    }
  }
}

let arguments = CommandLine.arguments
if arguments.count == 2, arguments[1] == "check" {
  let allowed = CGPreflightScreenCaptureAccess()
  print(allowed ? "screen recording: allowed" : "screen recording: NOT allowed to this terminal")
  exit(allowed ? 0 : 1)
}
guard arguments.count == 4, let pid = Int32(arguments[1]), let seconds = Double(arguments[3]) else { exit(2) }
let dir = URL(fileURLWithPath: arguments[2])
try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
// The probe has one window, or two while another covers it: then the region of the screen is what counts.
var content = try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: true)
func ofProbe() -> [SCWindow] { content.windows.filter { $0.owningApplication?.processID == Int32(CommandLine.arguments[1]) && $0.frame.width > 100 } }
var own = ofProbe()
// The system takes a moment to tell of a window that has just come or changed.
for _ in 0..<30 where own.isEmpty {
  try await Task.sleep(nanoseconds: 100_000_000)
  content = try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: true)
  own = ofProbe()
}
guard let main = own.first(where: { $0.title == "Linea" }) ?? own.first, let display = content.displays.first(where: { $0.frame.intersects(main.frame) }) else {
  FileHandle.standardError.write(Data("no window of \(pid)\n".utf8))
  exit(3)
}
let configuration = SCStreamConfiguration()
configuration.showsCursor = false
configuration.minimumFrameInterval = CMTime(value: 1, timescale: 60)
configuration.queueDepth = 8
configuration.pixelFormat = kCVPixelFormatType_32BGRA
// Only the probe's windows, over nothing: whatever else is on the screen is never recorded.
let filter = SCContentFilter(display: display, including: own)
let scale = CGFloat(filter.pointPixelScale)
let region = CGRect(x: main.frame.minX - display.frame.minX - 20, y: main.frame.minY - display.frame.minY - 20, width: main.frame.width + 40, height: main.frame.height + 40)
configuration.sourceRect = region
configuration.width = Int(region.width * scale)
configuration.height = Int(region.height * scale)
let frames = Frames(dir)
let stream = SCStream(filter: filter, configuration: configuration, delegate: nil)
try stream.addStreamOutput(frames, type: .screen, sampleHandlerQueue: DispatchQueue(label: "frames"))
try await stream.startCapture()
try await Task.sleep(nanoseconds: UInt64(seconds * 1e9))
try await stream.stopCapture()
frames.group.wait()
