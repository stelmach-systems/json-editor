//! C boundary for the bundled Quick Look extension. See Index.h and Preview.swift.
use jsoncore::Document;

#[repr(C)]
pub struct PreviewRange {
    next: u32,
    start: u32,
    end: u32,
    key_start: u32,
    key_end: u32,
}

// SAFETY: Swift provides a nonempty Data buffer for this call and keeps the original
// bytes for labels. The index takes an independent copy and exposes only offsets.
#[no_mangle]
unsafe extern "C" fn preview_open(bytes: *const u8, count: usize) -> *mut Document {
    if bytes.is_null() || count == 0 || count > 10 * 1024 * 1024 {
        return std::ptr::null_mut();
    }
    let doc = Document::parse(unsafe { std::slice::from_raw_parts(bytes, count) });
    if doc.is_valid() && doc.root().is_some() {
        Box::into_raw(Box::new(doc))
    } else {
        std::ptr::null_mut()
    }
}

// SAFETY: The Swift Index instance owns this handle. Every id is either the
// root, the first child of a nonempty container, or its sibling before parent.next.
#[no_mangle]
unsafe extern "C" fn preview_range(document: &Document, id: u32) -> PreviewRange {
    let n = document.node(id);
    PreviewRange {
        next: n.next,
        start: n.start,
        end: n.end,
        key_start: n.key_start,
        key_end: document
            .key(id)
            .map_or(n.key_start, |k| n.key_start + k.len() as u32),
    }
}

// SAFETY: Called once from deinit with the exact handle returned by preview_open.
#[no_mangle]
unsafe extern "C" fn preview_close(document: *mut Document) {
    drop(unsafe { Box::from_raw(document) });
}
