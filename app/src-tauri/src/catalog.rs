use super::*;
use std::path::PathBuf;
use std::sync::OnceLock;
type Schema = (String, String, Vec<String>);

fn catalog() -> &'static [Schema] {
    static DATA: OnceLock<Vec<Schema>> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_slice(include_bytes!("../schemas/catalog.json"))
            .expect("built-in schema catalog")
    })
}

fn root(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("schemas"))
}
fn filename(url: &str) -> String {
    format!("{}.json", save::digest(url.as_bytes()))
}

type CatalogEntry = (usize, String, String, String, bool);
#[tauri::command]
pub async fn schema_catalog(app: tauri::AppHandle) -> Result<Vec<CatalogEntry>, String> {
    let dir = root(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        catalog()
            .iter()
            .enumerate()
            .map(|(i, (name, url, files))| {
                (
                    i,
                    name.clone(),
                    url.clone(),
                    files.join(" "),
                    dir.join(filename(url)).is_file(),
                )
            })
            .collect()
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn use_schema(
    app: tauri::AppHandle,
    index: usize,
    download: bool,
) -> Result<String, String> {
    let dir = root(&app)?;
    let (_, url, _) = catalog().get(index).ok_or("invalidUrl")?;
    let file = dir.join(filename(url));
    tauri::async_runtime::spawn_blocking(move || {
        if !file.is_file() {
            if !download || !url.starts_with("https://") {
                return Err("invalidUrl".to_owned());
            }
            let text = exchange::get(url, &[], true)?;
            let schema: serde_json::Value =
                serde_json::from_str(text.trim_start_matches('\u{feff}'))
                    .map_err(|e| e.to_string())?;
            jsonschema::validator_for(&schema).map_err(|e| e.to_string())?;
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            write_atomic(&file, text.as_bytes()).map_err(|e| e.to_string())?;
        }
        Ok(file.to_string_lossy().into_owned())
    })
    .await
    .map_err(|e| e.to_string())?
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn indexed_urls_are_https() {
        assert!(catalog().len() > 1500);
        assert!(catalog()
            .iter()
            .all(|(_, url, _)| url.starts_with("https://")));
        assert_ne!(filename("a"), filename("b"));
    }
}
