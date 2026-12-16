//! Bundle a user-selected schema and relative JSON Pointer references for
//! both the offline validator and CodeMirror. Never interpret example data.
use serde_json::Value;
use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

const MAX_FILES: usize = 32;
const MAX_BYTES: usize = 8 * 1024 * 1024;
const INVALID: &str = "schemaReference";
const LIMIT: &str = "schemaBudget";

struct Bundle {
    dir: PathBuf,
    paths: Vec<PathBuf>,
    indices: HashMap<PathBuf, usize>,
    remaining: usize,
    slot: String,
    scoped: bool,
}

impl Bundle {
    fn index(&mut self, path: PathBuf) -> Result<usize, String> {
        if let Some(i) = self.indices.get(&path) {
            return Ok(*i);
        }
        if self.paths.len() == MAX_FILES {
            return Err(LIMIT.into());
        }
        let i = self.paths.len();
        self.paths.push(path.clone());
        self.indices.insert(path, i);
        Ok(i)
    }

    fn reference(&mut self, file: usize, value: &mut Value) -> Result<(), String> {
        let raw = value.as_str().ok_or(INVALID)?;
        let (name, pointer) = raw.split_once('#').unwrap_or((raw, ""));
        if !pointer.is_empty() && !pointer.starts_with('/') {
            if name.is_empty() && file == 0 {
                return Ok(());
            }
            return Err(INVALID.into());
        }
        let target = if name.is_empty() {
            if file == 0 {
                return Ok(());
            }
            file
        } else {
            if name.contains([':', '?', '%', '\\'])
                || Path::new(name).is_absolute()
                || !name.ends_with(".json")
            {
                return Err(INVALID.into());
            }
            let parent = self.paths[file].parent().ok_or(INVALID)?;
            let path = parent.join(name).canonicalize().map_err(|_| INVALID)?;
            if !path.starts_with(&self.dir) || path.extension().is_none_or(|x| x != "json") {
                return Err(INVALID.into());
            }
            self.index(path)?
        };
        let prefix = if target == 0 {
            String::new()
        } else {
            format!("/{}/{target}", self.slot)
        };
        *value = Value::String(format!("#{prefix}{pointer}"));
        Ok(())
    }

    fn walk(&mut self, file: usize, schema: &mut Value, top: bool) -> Result<(), String> {
        let Some(map) = schema.as_object_mut() else {
            return Ok(());
        };
        // Nested resource IDs change URI scope. Do not silently flatten them.
        if !top && (map.contains_key("$id") || map.contains_key("id")) {
            self.scoped = true;
        }
        for (k, v) in map {
            match k.as_str() {
                "$ref" => self.reference(file, v)?,
                "$dynamicRef" | "$recursiveRef" => self.scoped = true,
                "definitions" | "$defs" | "properties" | "patternProperties"
                | "dependentSchemas" | "dependencies" => {
                    if let Some(dict) = v.as_object_mut() {
                        for child in dict.values_mut() {
                            self.walk(file, child, false)?;
                        }
                    }
                }
                "items" | "prefixItems" | "anyOf" | "oneOf" | "allOf" => {
                    if let Some(list) = v.as_array_mut() {
                        for child in list {
                            self.walk(file, child, false)?;
                        }
                    } else {
                        self.walk(file, v, false)?;
                    }
                }
                "additionalProperties"
                | "unevaluatedProperties"
                | "additionalItems"
                | "unevaluatedItems"
                | "propertyNames"
                | "not"
                | "contains"
                | "if"
                | "then"
                | "else"
                | "contentSchema" => self.walk(file, v, false)?,
                _ => {}
            }
        }
        Ok(())
    }

    fn read(&mut self, i: usize) -> Result<Value, String> {
        let path = &self.paths[i];
        if !path.is_file() {
            return Err(INVALID.into());
        }
        let mut bytes = vec![];
        File::open(path)
            .map_err(|_| INVALID)?
            .take(self.remaining as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| INVALID)?;
        self.remaining = self.remaining.checked_sub(bytes.len()).ok_or(LIMIT)?;
        let mut data: Value =
            serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes))
                .map_err(|e| e.to_string())?;
        if i == 0 {
            while data.get(&self.slot).is_some() {
                self.slot.push('_');
            }
        } else if let Some(obj) = data.as_object_mut() {
            // In a local bundle paths are relative to the containing file.
            obj.remove("$id");
            obj.remove("id");
        }
        self.walk(i, &mut data, true)?;
        Ok(data)
    }
}

pub fn load(path: &Path) -> Result<Value, String> {
    let path = path.canonicalize().map_err(|_| INVALID)?;
    let mut bundle = Bundle {
        dir: path.parent().ok_or(INVALID)?.to_owned(),
        paths: Vec::new(),
        indices: HashMap::new(),
        remaining: MAX_BYTES,
        slot: "x-json-editor-files".into(),
        scoped: false,
    };
    bundle.index(path)?;
    let mut root = bundle.read(0)?;
    let mut i = 1;
    while i < bundle.paths.len() {
        let schema = bundle.read(i)?;
        if bundle.scoped
            || schema
                .get("$schema")
                .is_some_and(|draft| Some(draft) != root.get("$schema"))
        {
            return Err(INVALID.into());
        }
        root[&bundle.slot][i.to_string()] = schema;
        i += 1;
    }
    Ok(root)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;

    #[test]
    fn nested_and_recursive_files_are_bounded_and_offline() {
        let dir = std::env::temp_dir().join(format!(
            "schema-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        let base = dir.join("schemas");
        fs::create_dir_all(base.join("types")).unwrap();
        let root = base.join("root.json");
        fs::write(&root, r##"{"properties":{"$ref":{"$ref":"types/name.json#/$defs/name"}},"examples":[{"$ref":"https://ignored"}]}"##).unwrap();
        fs::write(
            base.join("types/name.json"),
            r##"{"$defs":{"name":{"$ref":"../strings.json"}}}"##,
        )
        .unwrap();
        fs::write(
            base.join("strings.json"),
            r##"{"$defs":{"value":{"type":"string"}},"$ref":"#/$defs/value"}"##,
        )
        .unwrap();
        let schema = load(&root).unwrap();
        let validator = jsonschema::validator_for(&schema).unwrap();
        assert!(validator.is_valid(&json!({"$ref":"Jo"})));
        assert!(!validator.is_valid(&json!({"$ref":12})));
        assert_eq!(schema["examples"][0]["$ref"], "https://ignored");
        fs::write(
            base.join("strings.json"),
            r#"{"type":"object","properties":{"next":{"$ref":"root.json"}}}"#,
        )
        .unwrap();
        let schema = load(&root).unwrap();
        assert_eq!(
            schema["x-json-editor-files"]["2"]["properties"]["next"]["$ref"],
            "#"
        );
        fs::write(dir.join("secret.json"), "{}").unwrap();
        std::os::unix::fs::symlink(dir.join("secret.json"), base.join("link.json")).unwrap();
        for path in [
            "../secret.json",
            "link.json",
            "https://example.org/a.json",
            "file:///tmp/x.json",
            "missing.json",
        ] {
            fs::write(&root, json!({"$ref":path}).to_string()).unwrap();
            assert_eq!(load(&root).unwrap_err(), INVALID);
        }
        fs::write(&root, r#"{"$ref":"strings.json"}"#).unwrap();
        File::create(base.join("strings.json"))
            .unwrap()
            .set_len(MAX_BYTES as u64)
            .unwrap();
        assert_eq!(load(&root).unwrap_err(), LIMIT);
        fs::remove_dir_all(dir).unwrap();
    }
}
