//! Generates benchmark documents.
//!
//! Usage: jsongen <pretty|minified|deep> <size-mb-or-depth> <out-file>

use std::fs::File;
use std::io::{BufWriter, Write};

/// Small deterministic generator so files are reproducible.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

const NAMES: [&str; 8] = ["Ala", "Ola", "Zażółć", "Łukasz", "Müller", "東京", "Jean-Luc", "O'Brien"];
const CITIES: [&str; 5] = ["Gdańsk", "Kraków", "Łódź", "Wrocław", "Poznań"];
const TAGS: [&str; 6] = ["alpha", "beta", "gamma", "delta", "prod", "test"];

fn record(w: &mut impl Write, r: &mut Rng, id: u64, pretty: bool) -> std::io::Result<()> {
    let (nl, i1, i2, sp) = if pretty { ("\n", "    ", "      ", " ") } else { ("", "", "", "") };
    let x = r.next();
    write!(w, "{i1}{{{nl}")?;
    write!(w, "{i2}\"id\":{sp}{},{nl}", 9_000_000_000_000_000_000u64 + id)?;
    write!(w, "{i2}\"name\":{sp}\"{} {}\",{nl}", NAMES[(x % 8) as usize], x % 1000)?;
    write!(w, "{i2}\"active\":{sp}{},{nl}", !x.is_multiple_of(3))?;
    write!(w, "{i2}\"score\":{sp}{}.{:02}0,{nl}", x % 100, (x >> 8) % 100)?;
    write!(w, "{i2}\"manager\":{sp}null,{nl}")?;
    write!(
        w,
        "{i2}\"address\":{sp}{{\"city\":{sp}\"{}\",{sp}\"zip\":{sp}\"{:02}-{:03}\",{sp}\"geo\":{sp}[{}.{},{sp}{}.{}]}},{nl}",
        CITIES[((x >> 16) % 5) as usize],
        (x >> 20) % 100,
        (x >> 28) % 1000,
        49 + (x >> 32) % 6,
        (x >> 36) % 100_000,
        14 + (x >> 40) % 10,
        (x >> 44) % 100_000
    )?;
    write!(
        w,
        "{i2}\"tags\":{sp}[\"{}\",{sp}\"{}\"],{nl}",
        TAGS[((x >> 48) % 6) as usize],
        TAGS[((x >> 52) % 6) as usize]
    )?;
    write!(w, "{i2}\"note\":{sp}\"line one\\nline \\\"two\\\" \\u00e9 {}\"{nl}", x % 100_000)?;
    write!(w, "{i1}}}")
}

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 4 {
        eprintln!("usage: jsongen <pretty|minified|deep> <size-mb-or-depth> <out-file>");
        std::process::exit(2);
    }
    let n: u64 = args[2].parse().expect("size must be a number");
    let mut w = BufWriter::with_capacity(1 << 20, File::create(&args[3])?);
    let mut r = Rng(0x9E37_79B9_7F4A_7C15);
    match args[1].as_str() {
        kind @ ("pretty" | "minified") => {
            let pretty = kind == "pretty";
            // Each record is roughly 300 bytes pretty, 230 minified.
            let per = if pretty { 300 } else { 230 };
            let count = n * 1_000_000 / per;
            if pretty {
                write!(w, "{{\n  \"generated\": \"jsongen\",\n  \"records\": [\n")?;
            } else {
                write!(w, "{{\"generated\":\"jsongen\",\"records\":[")?;
            }
            for id in 0..count {
                record(&mut w, &mut r, id, pretty)?;
                if id + 1 < count {
                    w.write_all(b",")?;
                }
                if pretty {
                    w.write_all(b"\n")?;
                }
            }
            if pretty {
                write!(w, "  ]\n}}\n")?;
            } else {
                write!(w, "]}}")?;
            }
        }
        "deep" => {
            for d in 0..n {
                if d % 2 == 0 {
                    w.write_all(b"{\"child\":")?;
                } else {
                    w.write_all(b"[1,")?;
                }
            }
            w.write_all(b"\"bottom\"")?;
            for d in (0..n).rev() {
                w.write_all(if d % 2 == 0 { b"}" } else { b"]" })?;
            }
        }
        other => {
            eprintln!("unknown kind: {other}");
            std::process::exit(2);
        }
    }
    w.flush()
}
