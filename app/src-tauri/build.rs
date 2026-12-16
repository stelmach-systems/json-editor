fn main() {
    for name in [
        "JSON_EDITOR_UPDATE_PUBKEY",
        "JSON_EDITOR_RELEASE_REPO",
        "JSON_EDITOR_PREVIEW",
    ] {
        println!("cargo:rerun-if-env-changed={name}");
    }
    // Never compile a private PEM (even one pasted into the public-key variable).
    if let Ok(pem) = std::env::var("JSON_EDITOR_UPDATE_PUBKEY") {
        let body = pem
            .trim()
            .strip_prefix("-----BEGIN PUBLIC KEY-----")
            .and_then(|s| s.strip_suffix("-----END PUBLIC KEY-----"));
        assert!(
            body.is_some_and(|s| !s.trim().is_empty()
                && s.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"+/=\r\n".contains(&c))),
            "JSON_EDITOR_UPDATE_PUBKEY must contain a single public PEM key"
        );
    }
    tauri_build::build()
}
