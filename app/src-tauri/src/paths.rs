//! Renders the location of a node in the notations people paste elsewhere.

use serde::Serialize;

pub enum Segment {
    Key(String),
    Index(usize),
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PathFormats {
    pub json_path: String,
    pub jq: String,
    pub pointer: String,
    pub js: String,
}

fn is_identifier(key: &str) -> bool {
    let mut chars = key.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_' || c == '$')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
}

fn json_string(key: &str) -> String {
    serde_json::to_string(key).unwrap_or_else(|_| format!("\"{key}\""))
}

pub fn formats(segments: &[Segment]) -> PathFormats {
    let mut json_path = String::from("$");
    let mut jq = String::new();
    let mut pointer = String::new();
    let mut js = String::from("data");
    for segment in segments {
        match segment {
            Segment::Key(key) => {
                if is_identifier(key) {
                    json_path.push_str(&format!(".{key}"));
                    jq.push_str(&format!(".{key}"));
                    js.push_str(&format!(".{key}"));
                } else {
                    let single = key.replace('\\', "\\\\").replace('\'', "\\'");
                    json_path.push_str(&format!("['{single}']"));
                    // jq needs a leading dot only at the start: `.["a b"]`, then `["c d"]`.
                    if jq.is_empty() {
                        jq.push('.');
                    }
                    jq.push_str(&format!("[{}]", json_string(key)));
                    js.push_str(&format!("[{}]", json_string(key)));
                }
                pointer.push('/');
                pointer.push_str(&key.replace('~', "~0").replace('/', "~1"));
            }
            Segment::Index(i) => {
                json_path.push_str(&format!("[{i}]"));
                if jq.is_empty() {
                    jq.push('.');
                }
                jq.push_str(&format!("[{i}]"));
                js.push_str(&format!("[{i}]"));
                pointer.push_str(&format!("/{i}"));
            }
        }
    }
    if jq.is_empty() {
        jq.push('.');
    }
    PathFormats { json_path, jq, pointer, js }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_notations() {
        let p = formats(&[
            Segment::Key("users".into()),
            Segment::Index(12),
            Segment::Key("first name".into()),
            Segment::Key("a/b~c".into()),
            Segment::Key("it's".into()),
        ]);
        assert_eq!(p.json_path, "$.users[12]['first name']['a/b~c']['it\\'s']");
        assert_eq!(p.jq, ".users[12][\"first name\"][\"a/b~c\"][\"it's\"]");
        assert_eq!(p.pointer, "/users/12/first name/a~1b~0c/it's");
        assert_eq!(p.js, "data.users[12][\"first name\"][\"a/b~c\"][\"it's\"]");
    }

    #[test]
    fn root_and_leading_index() {
        let root = formats(&[]);
        assert_eq!((root.json_path.as_str(), root.jq.as_str(), root.pointer.as_str(), root.js.as_str()), ("$", ".", "", "data"));
        let first = formats(&[Segment::Index(0), Segment::Key("id".into())]);
        assert_eq!(first.jq, ".[0].id");
        assert_eq!(formats(&[Segment::Key("a b".into())]).jq, ".[\"a b\"]");
    }
}
