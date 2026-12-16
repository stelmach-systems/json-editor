//! Measures the operations the editor needs to stay responsive.
//!
//! Usage: jsonbench <file>...

use jsoncore::{Document, Kind, LineIndex};
use std::time::{Duration, Instant};

fn timed<T>(f: impl FnOnce() -> T) -> (T, Duration) {
    let t = Instant::now();
    let v = f();
    (v, t.elapsed())
}

fn ms(d: Duration) -> String {
    format!("{:.2} ms", d.as_secs_f64() * 1000.0)
}

/// Peak resident memory of this process in MiB (Linux only).
fn peak_rss_mib() -> Option<f64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|l| l.starts_with("VmHWM:"))?;
    let kb: f64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb / 1024.0)
}

fn main() {
    let files: Vec<String> = std::env::args().skip(1).collect();
    if files.is_empty() {
        eprintln!("usage: jsonbench <file>...");
        std::process::exit(2);
    }
    for path in files {
        let (bytes, t_read) = timed(|| std::fs::read(&path).expect("cannot read file"));
        let mib = bytes.len() as f64 / (1024.0 * 1024.0);
        println!("\n== {path} ({mib:.1} MiB)");
        println!("read file            {}", ms(t_read));

        let (doc, t_parse) = timed(|| Document::parse(bytes));
        let src = doc.src();
        println!(
            "parse + index        {}  ({:.0} MiB/s, {} nodes, {} diagnostics)",
            ms(t_parse),
            mib / t_parse.as_secs_f64(),
            doc.nodes.len(),
            doc.diagnostics.len()
        );
        println!(
            "index memory         {:.1} MiB ({:.2}x file size)",
            doc.index_bytes() as f64 / (1024.0 * 1024.0),
            doc.index_bytes() as f64 / src.len() as f64
        );

        let (lines, t_lines) = timed(|| LineIndex::new(src));
        println!("line index           {}  ({} lines)", ms(t_lines), lines.line_count());

        // Largest container: the worst case for listing rows in the tree.
        let (big, t_big) = timed(|| {
            (0..doc.nodes.len() as u32)
                .filter(|&i| matches!(doc.node(i).kind, Kind::Object | Kind::Array))
                .max_by_key(|&i| doc.node(i).next - i)
                .map(|i| {
                    // Descend to the widest direct child list near the top.
                    let mut best = (i, doc.children(i).count());
                    for c in doc.children(i) {
                        let n = doc.children(c).count();
                        if n > best.1 {
                            best = (c, n);
                        }
                    }
                    best
                })
        });
        if let Some((id, count)) = big {
            println!("widest container     {count} children (found in {})", ms(t_big));
            let (_, t_first) = timed(|| doc.children(id).take(50).count());
            println!("tree rows 0..50      {}", ms(t_first));
            let (_, t_mid) = timed(|| doc.children(id).skip(count / 2).take(50).count());
            println!("tree rows at middle  {}", ms(t_mid));
            let (_, t_last) = timed(|| doc.children(id).skip(count.saturating_sub(50)).count());
            println!("tree rows at end     {}", ms(t_last));
        }

        // Cursor in the middle of the file -> node and breadcrumb.
        let mid = (src.len() / 2) as u32;
        let ((node, depth), t_at) = timed(|| {
            let n = doc.node_at(mid);
            (n, n.map_or(0, |n| doc.path(n).len()))
        });
        println!("cursor -> node+path  {}  (node {:?}, depth {depth})", ms(t_at), node);

        // Text viewport: 60 lines from the middle of the file.
        let (bytes, t_view) = timed(|| {
            let r = lines.range(lines.line_count() / 2, 60);
            src[r].len()
        });
        println!("text viewport 60 ln  {}  ({bytes} bytes)", ms(t_view));

        // Whole-file substring search.
        let needle = b"Wroc\xC5\x82aw 99";
        let (hits, t_find) = timed(|| memchr::memmem::find_iter(src, b"Krak\xC3\xB3w").count());
        println!("search, many hits    {}  ({hits} hits)", ms(t_find));
        let (_, t_miss) = timed(|| memchr::memmem::find(src, needle));
        println!("search, no hit       {}", ms(t_miss));

        if let Some(rss) = peak_rss_mib() {
            println!("peak process memory  {rss:.0} MiB (cumulative across files)");
        }
    }
}
