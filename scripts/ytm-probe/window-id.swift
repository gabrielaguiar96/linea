// The window number of process <pid>'s largest window: a screenshot takes that window and nothing else.
import CoreGraphics
let pid = Int(CommandLine.arguments.last ?? "") ?? 0
let list = CGWindowListCopyWindowInfo([.optionAll], kCGNullWindowID) as? [[String: Any]] ?? []
func area(_ w: [String: Any]) -> Double {
  let b = w[kCGWindowBounds as String] as? [String: Double] ?? [:]
  return (b["Width"] ?? 0) * (b["Height"] ?? 0)
}
let own = list.filter { ($0[kCGWindowOwnerPID as String] as? Int) == pid }
if let window = own.max(by: { area($0) < area($1) }), let id = window[kCGWindowNumber as String] as? Int { print(id) }
