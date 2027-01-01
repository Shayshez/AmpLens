#!/bin/bash
# Records what macOS reports about the Fractal editor's windows, for 40 seconds,
# into tools/editor-windows.txt. Reads only: changes nothing.
cd "$(dirname "$0")"
OUT="$PWD/editor-windows.txt"
SRC="$(mktemp -t editorwin).swift"
cat > "$SRC" <<'SWIFT'
import AppKit
import CoreGraphics
let names = ["FM9-Edit", "FM3-Edit", "Axe-Edit III", "AM4-Edit"]
func isEditor(_ s: String) -> Bool { names.contains { s.lowercased().hasPrefix($0.lowercased()) } }
var last = ""
let start = Date()
print("Recording for 40 seconds. Minimize the editor with its yellow button, bring it back, then with Cmd+M, and bring it back.")
while Date().timeIntervalSince(start) < 40 {
    let all = (CGWindowListCopyWindowInfo([.optionAll], kCGNullWindowID) as? [[String: Any]]) ?? []
    let onList = (CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]]) ?? []
    let onNums = Set(onList.compactMap { $0[kCGWindowNumber as String] as? Int })
    var lines: [String] = []
    let front = NSWorkspace.shared.frontmostApplication?.localizedName ?? "?"
    lines.append("front app: \(front)")
    for w in all {
        let owner = w[kCGWindowOwnerName as String] as? String ?? ""
        if !isEditor(owner) { continue }
        let num = w[kCGWindowNumber as String] as? Int ?? -1
        let layer = w[kCGWindowLayer as String] as? Int ?? -99
        let alpha = w[kCGWindowAlpha as String] as? Double ?? -1
        let onscreenFlag = w[kCGWindowIsOnscreen as String] as? Bool ?? false
        let b = w[kCGWindowBounds as String] as? [String: Any] ?? [:]
        let x = b["X"] as? Double ?? 0, y = b["Y"] as? Double ?? 0, ww = b["Width"] as? Double ?? 0, h = b["Height"] as? Double ?? 0
        if ww < 50 || h < 50 { continue }
        let title = w[kCGWindowName as String] as? String ?? ""
        lines.append("  window \(num) layer \(layer) alpha \(alpha) isOnscreen \(onscreenFlag) inOnScreenList \(onNums.contains(num)) frame \(Int(x)),\(Int(y)) \(Int(ww))x\(Int(h)) \"\(title)\"")
    }
    let text = lines.joined(separator: "\n")
    if text != last {
        print(String(format: "--- %.1f s", Date().timeIntervalSince(start)))
        print(text)
        fflush(stdout)
        last = text
    }
    usleep(100_000)
}
print("Done.")
SWIFT
swift "$SRC" 2>&1 | tee "$OUT"
rm -f "$SRC"
echo
echo "Saved to $OUT"
