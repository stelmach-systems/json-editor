use super::*;

#[derive(Clone, Copy, PartialEq, Default)]
enum Break {
    #[default]
    Lf,
    CrLf,
    Cr,
}

impl Break {
    fn bytes(self) -> &'static [u8] {
        match self {
            Self::Lf => b"\n",
            Self::CrLf => b"\r\n",
            Self::Cr => b"\r",
        }
    }
}

#[derive(Default, Clone)]
pub(super) struct Endings {
    pub(super) bom: bool,
    default: Break,
    mixed: Option<Arc<(String, Vec<Break>)>>,
}

impl Endings {
    // CodeMirror represents every line break as one LF. Retain a line map only
    // when a single preferred separator is insufficient.
    pub fn decode(&mut self, bytes: Vec<u8>) -> Vec<u8> {
        let mut text = String::from_utf8(bytes).expect("editable documents are UTF-8");
        self.bom = text.starts_with('\u{feff}');
        if self.bom {
            text.drain(..3);
        }
        self.mixed = None;
        self.default = Break::Lf;
        if !text.contains('\r') {
            return text.into_bytes();
        }
        let mut breaks = vec![];
        let mut chars = text.bytes().peekable();
        while let Some(c) = chars.next() {
            match c {
                b'\r' if chars.next_if_eq(&b'\n').is_some() => breaks.push(Break::CrLf),
                b'\r' => breaks.push(Break::Cr),
                b'\n' => breaks.push(Break::Lf),
                _ => {}
            }
        }
        let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
        self.default = breaks[0];
        if breaks.iter().any(|b| *b != self.default) {
            self.mixed = Some(Arc::new((normalized.clone(), breaks)));
        }
        normalized.into_bytes()
    }

    pub fn encode(&self, text: &str) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(text.len() + 3);
        if self.bom {
            bytes.extend_from_slice(b"\xef\xbb\xbf");
        }
        if self.default == Break::Lf && self.mixed.is_none() {
            bytes.extend_from_slice(text.as_bytes());
            return bytes;
        }
        let mut aligned = Vec::new();
        let endings = self.mixed.as_deref().map(|(old, breaks)| {
            let count = text.bytes().filter(|&b| b == b'\n').count();
            if count == breaks.len() {
                return breaks;
            }
            // Keep the separators of surviving lines and pair up edited lines.
            // New lines inherit the separator at the insertion site.
            aligned.resize(count, self.default);
            let diff = similar::TextDiff::configure()
                .timeout(std::time::Duration::from_millis(100))
                .diff_lines(old.as_str(), text);
            for op in diff.ops() {
                let previous = op.old_range();
                for (i, dst) in op.new_range().enumerate().take_while(|(_, n)| *n < count) {
                    let source = previous.start + i.min(previous.len().saturating_sub(1));
                    aligned[dst] = breaks[source.min(breaks.len() - 1)];
                }
            }
            &aligned
        });
        for (i, line) in text.split_inclusive('\n').enumerate() {
            if let Some(content) = line.strip_suffix('\n') {
                bytes.extend_from_slice(content.as_bytes());
                bytes.extend_from_slice(endings.map_or(self.default, |v| v[i]).bytes());
            } else {
                bytes.extend_from_slice(line.as_bytes());
            }
        }
        bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unchanged_and_edited_mixed_lines() {
        let mut e = Endings::default();
        for src in [
            "\u{feff}[\r\n1,\n2\r]\r\n",
            "[]\r",
            "\u{feff}[]",
            "[\n]\n",
            "[\r\n]",
        ] {
            let text = String::from_utf8(e.decode(src.as_bytes().to_vec())).unwrap();
            assert!(!text.contains('\r'));
            assert_eq!(e.encode(&text), src.as_bytes());
            assert_eq!(
                e.encode(&text.replace('1', "42")),
                src.replace('1', "42").as_bytes()
            );
        }
    }
    #[test]
    fn line_insert_and_delete_keep_suffix() {
        let mut e = Endings::default();
        e.decode(b"[\r\n1,\n2\r\n]\n".to_vec());
        assert_eq!(e.encode("[\n1,\n3,\n2\n]\n"), b"[\r\n1,\n3,\r\n2\r\n]\n");
        assert_eq!(e.encode("[\n2\n]\n"), b"[\r\n2\r\n]\n");
    }
}
