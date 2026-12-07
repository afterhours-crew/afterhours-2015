// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Render the packaged frontend in an ephemeral, offscreen WebKit window.
import AppKit
import Foundation
import WebKit

final class Receipt: NSObject, WKScriptMessageHandler {
    var result: String?
    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        result = message.body as? String
    }
}

let args = CommandLine.arguments
let input = String(decoding: FileHandle.standardInput.readDataToEndOfFile(), as: UTF8.self)
let probe = try String(contentsOfFile: args[2], encoding: .utf8)
let app = NSApplication.shared
app.setActivationPolicy(.prohibited)
let config = WKWebViewConfiguration()
config.websiteDataStore = .nonPersistent()
let receipt = Receipt()
config.userContentController.add(receipt, name: "result")
config.userContentController.addUserScript(WKUserScript(
    source: "const specCase = " + input + ";\n" + probe, injectionTime: .atDocumentStart, forMainFrameOnly: true))
let view = WKWebView(frame: NSRect(x: 0, y: 0, width: 1200, height: 820), configuration: config)
view.customUserAgent = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/605.1.15"
let window = NSWindow(contentRect: view.frame, styleMask: [.borderless], backing: .buffered, defer: false)
window.contentView = view
view.load(URLRequest(url: URL(string: args[1])!))
let deadline = Date().addingTimeInterval(22)
while receipt.result == nil && Date() < deadline {
    RunLoop.current.run(until: Date().addingTimeInterval(0.03))
}
let result = receipt.result ?? "WebKit did not report a result"
print(result)
exit(result == "PASS" ? 0 : 1)
