use std::{env, fs, io, path::PathBuf};

fn main() -> io::Result<()> {
    println!("cargo::rerun-if-changed=src/devices");
    let dir = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("src/devices");
    let mut models = Vec::new();
    for entry in fs::read_dir(&dir)? {
        let path = entry?.path();
        let Some(file) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        let Some(name) = file.strip_suffix(".rs").filter(|s| s.starts_with("model_")) else {
            continue;
        };
        if !path.is_file() {
            continue;
        }
        assert!(
            name.len() > "model_".len()
                && name
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'),
            "Expected a snake_case device filename, got {file}"
        );
        models.push(name.to_owned());
    }
    models.sort();

    let mut code = String::new();
    for name in &models {
        let path = dir.join(format!("{name}.rs"));
        code.push_str(&format!("#[path = {path:?}] mod {name};\n"));
    }
    code.push_str("pub static PROFILES: &[crate::profiles::Profile] = &[\n");
    for name in &models {
        code.push_str(&format!("    {name}::PROFILE,\n"));
    }
    code.push_str("];\n");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("devices.rs"), code)
}
