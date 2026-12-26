use sha2::{Digest, Sha256};

pub(super) fn digest(manifest: &str, entry: &str, module: &str) -> [u8; 32] {
    let parsed = toml::from_str::<toml::Table>(manifest).unwrap();
    let path = parsed["entry"].as_str().unwrap();
    let mut hash = Sha256::new();
    for (name, text) in [
        (path, entry),
        ("plugin.toml", manifest),
        ("theme.scm", module),
    ] {
        if name == "theme.scm" && path != "init.scm" {
            continue;
        }
        for field in [name, text] {
            hash.update(field.as_bytes());
            hash.update([0]);
        }
    }
    hash.finalize().into()
}
