import AppKit
import QuickLookUI

private final class Index {
    let source: Data
    let handle: OpaquePointer
    init(_ data: Data) throws {
        guard let ptr = data.withUnsafeBytes({ preview_open($0.bindMemory(to: UInt8.self).baseAddress, $0.count) })
            else { throw CocoaError(.fileReadCorruptFile) }
        handle = ptr
        source = data
    }
    deinit { preview_close(handle) }

    func text(_ start: UInt32, _ end: UInt32) -> String {
        let limit = min(Int(end), Int(start) + 600)
        var stop = limit
        while stop < end && source[stop] & 0xC0 == 0x80 { stop -= 1 }
        return String(decoding: source[Int(start)..<stop], as: UTF8.self) + (stop < end ? "…" : "")
    }
}

// Limit the number of AppKit rows created when expanding a wide array or object.
private final class Item: NSObject {
    private static let page = 500
    private let index: Index
    private let ids: ArraySlice<UInt32>
    private var children = [Int: Item]()
    let label: String
    var count: Int { ids.count > Self.page ? (ids.count + Self.page - 1) / Self.page : ids.count }

    init(_ index: Index, _ id: UInt32, _ fallback: String) {
        self.index = index
        let span = preview_range(index.handle, id)
        let key = span.key_start == span.key_end ? fallback : index.text(span.key_start, span.key_end)
        var children = [UInt32]()
        var cursor = id + 1
        while cursor < span.next {
            children.append(cursor)
            cursor = preview_range(index.handle, cursor).next
        }
        ids = children[...]
        let summary: String
        switch index.source[Int(span.start)] {
        case 91: summary = "[ \(children.count) ]"
        case 123: summary = "{ \(children.count) }"
        default: summary = index.text(span.start, span.end)
        }
        label = key + "   " + summary
    }

    private init(_ index: Index, group: ArraySlice<UInt32>) {
        self.index = index
        ids = group
        label = "[\(group.startIndex)…\(group.endIndex - 1)]"
    }

    func child(_ i: Int) -> Item {
        if let cached = children[i] { return cached }
        let item: Item
        if ids.count > Self.page {
            let from = ids.startIndex + i * Self.page
            item = Item(index, group: ids[from..<min(from + Self.page, ids.endIndex)])
        } else {
            let offset = ids.startIndex + i
            item = Item(index, ids[offset], "[\(offset)]")
        }
        children[i] = item
        return item
    }
}

@objc(JSONPreviewController)
final class Preview: NSViewController, QLPreviewingController, NSOutlineViewDataSource, NSOutlineViewDelegate {
    private let outline = NSOutlineView()
    private var root: Item?

    override func loadView() {
        let scroll = NSScrollView(frame: NSRect(x: 0, y: 0, width: 800, height: 600))
        let column = NSTableColumn(identifier: NSUserInterfaceItemIdentifier("json"))
        outline.addTableColumn(column)
        outline.outlineTableColumn = column
        outline.headerView = nil
        outline.rowHeight = 23
        outline.usesAlternatingRowBackgroundColors = true
        outline.dataSource = self
        outline.delegate = self
        scroll.hasVerticalScroller = true
        scroll.documentView = outline
        view = scroll
        preferredContentSize = scroll.frame.size
    }

    func preparePreviewOfFile(at url: URL, completionHandler handler: @escaping (Error?) -> Void) {
        do {
            let file = try FileHandle(forReadingFrom: url)
            defer { try? file.close() }
            let limit = 10 * 1024 * 1024
            guard let data = try file.read(upToCount: limit + 1), data.count <= limit else {
                throw CocoaError(.fileReadTooLarge)
            }
            let json = try Index(data)
            _ = view
            root = Item(json, 0, "$")
            outline.reloadData()
            outline.expandItem(root)
            handler(nil)
        } catch {
            root = nil
            outline.reloadData()
            handler(error)
        }
    }

    func outlineView(_ view: NSOutlineView, numberOfChildrenOfItem item: Any?) -> Int {
        (item as? Item)?.count ?? (root == nil ? 0 : 1)
    }
    func outlineView(_ view: NSOutlineView, child index: Int, ofItem item: Any?) -> Any {
        if let parent = item as? Item { return parent.child(index) }
        return root!
    }
    func outlineView(_ view: NSOutlineView, isItemExpandable item: Any) -> Bool {
        ((item as? Item)?.count ?? 0) > 0
    }
    func outlineView(_ view: NSOutlineView, viewFor column: NSTableColumn?, item: Any) -> NSView? {
        guard let node = item as? Item else { return nil }
        let label = NSTextField(labelWithString: node.label)
        label.font = .monospacedSystemFont(ofSize: 13, weight: .regular)
        label.lineBreakMode = .byTruncatingTail
        label.toolTip = label.stringValue
        return label
    }
}
