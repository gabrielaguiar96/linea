// TEMPORARY diagnostic (reverted before merge): the Premium echo in a bare WKWebView on the CI's macOS.
// Mac cookie measurement, no window, non-persistent store: tauri://localhost → http://localhost:P/frame.html
// → http://127.0.0.1:P/echo, after a top-level first-party visit to 127.0.0.1:P/first. --itp on|off.
import AppKit
import WebKit

let a = CommandLine.arguments
let port = a[a.firstIndex(of: "--port")! + 1]
let itp = a[a.firstIndex(of: "--itp")! + 1]

func spiSetBool(_ obj: AnyObject, _ name: String, _ value: Bool) -> Bool {
    let sel = NSSelectorFromString(name)
    guard obj.responds(to: sel) else { return false }
    typealias F = @convention(c) (AnyObject, Selector, Bool) -> Void
    unsafeBitCast(obj.method(for: sel), to: F.self)(obj, sel, value)
    return true
}
func spiGetBool(_ obj: AnyObject, _ name: String) -> Bool {
    let sel = NSSelectorFromString(name)
    typealias F = @convention(c) (AnyObject, Selector) -> Bool
    return unsafeBitCast(obj.method(for: sel), to: F.self)(obj, sel)
}

final class Scheme: NSObject, WKURLSchemeHandler {
    func webView(_ webView: WKWebView, start task: WKURLSchemeTask) {
        let body = Data("<!doctype html><iframe src=\"http://localhost:\(port)/frame.html\" referrerpolicy=\"no-referrer\" sandbox=\"allow-scripts allow-same-origin allow-popups allow-presentation\"></iframe>".utf8)
        task.didReceive(HTTPURLResponse(url: task.request.url!, statusCode: 200, httpVersion: "HTTP/1.1", headerFields: ["Content-Type": "text/html"])!)
        task.didReceive(body)
        task.didFinish()
    }
    func webView(_ webView: WKWebView, stop task: WKURLSchemeTask) {}
}

let app = NSApplication.shared
app.setActivationPolicy(.prohibited)
let scheme = Scheme()
var keep: [AnyObject] = []

DispatchQueue.main.async {
    let config = WKWebViewConfiguration()
    let store = itp.hasPrefix("d") ? WKWebsiteDataStore.default() : WKWebsiteDataStore.nonPersistent()
    config.websiteDataStore = store
    config.setURLSchemeHandler(scheme, forURLScheme: "tauri")
    if itp.hasSuffix("off") || itp.hasSuffix("off3p") { _ = spiSetBool(store, "_setResourceLoadStatisticsEnabled:", false) }
    if itp.hasSuffix("off3p") {
        let sel = NSSelectorFromString("_setThirdPartyCookieBlockingMode:onlyOnSitesWithoutUserInteraction:completionHandler:")
        if store.responds(to: sel) {
            typealias F = @convention(c) (AnyObject, Selector, Bool, Bool, @escaping @convention(block) () -> Void) -> Void
            unsafeBitCast(store.method(for: sel), to: F.self)(store, sel, false, false, { print("{\"3pcb\":\"off\"}") })
        } else { print("{\"3pcb\":\"absent\"}") }
    }
    print("{\"itp\":\"\(itp)\",\"rls\":\(spiGetBool(store, "_resourceLoadStatisticsEnabled")),\"os\":\"\(ProcessInfo.processInfo.operatingSystemVersionString)\"}")
    let first = WKWebView(frame: NSRect(x: 0, y: 0, width: 400, height: 300), configuration: config)
    let chain = WKWebView(frame: NSRect(x: 0, y: 0, width: 400, height: 300), configuration: config)
    keep += [first, chain]
    first.load(URLRequest(url: URL(string: "http://127.0.0.1:\(port)/first")!))
    DispatchQueue.main.asyncAfter(deadline: .now() + 3) { chain.load(URLRequest(url: URL(string: "tauri://localhost/index.html")!)) }
    DispatchQueue.main.asyncAfter(deadline: .now() + 7) { chain.reload() }
    DispatchQueue.main.asyncAfter(deadline: .now() + 11) {
        store.httpCookieStore.getAllCookies { all in
            print("{\"store\":\"" + all.map { "\($0.domain)|\($0.name)" }.sorted().joined(separator: " ") + "\"}")
            exit(0)
        }
    }
}
app.run()
