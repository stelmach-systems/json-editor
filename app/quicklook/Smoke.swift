import AppKit

@main
struct Smoke {
    @MainActor static func main() throws {
        _ = NSApplication.shared
        let controller = Preview()
        let url = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString + ".json")
        defer { try? FileManager.default.removeItem(at: url) }
        let outline = (controller.view as! NSScrollView).documentView as! NSOutlineView
        func load(_ source: String, valid: Bool = true) throws {
            try Data(source.utf8).write(to: url)
            var completed = false
            controller.preparePreviewOfFile(at: url) { error in
                precondition((error == nil) == valid)
                completed = true
            }
            precondition(completed)
        }
        func label(_ row: Int) -> String {
            let item = outline.item(atRow: row)!
            return (controller.outlineView(outline, viewFor: nil, item: item) as! NSTextField).stringValue
        }
        try load(#"{"z":12345678901234567890123,"a":2.370,"a":[true,"🍏"]}"#)
        precondition(outline.numberOfRows == 4)
        precondition(label(1) == "\"z\"   12345678901234567890123")
        precondition(label(2) == "\"a\"   2.370")
        outline.expandItem(outline.item(atRow: 3))
        precondition(label(5) == "[1]   \"🍏\"")
        try load("[" + (0...501).map(String.init).joined(separator: ",") + "]")
        precondition(outline.numberOfRows == 3)
        outline.expandItem(outline.item(atRow: 2))
        precondition(label(4) == "[501]   501")
        try load("[", valid: false)
        precondition(outline.numberOfRows == 0)
        print("Quick Look OK")
    }
}
