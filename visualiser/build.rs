//! Lists the presets in `presets/` so they are built into the app.

use std::path::Path;

fn main() {
    let dir = Path::new("presets");
    println!("cargo:rerun-if-changed=presets");
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "json"))
                .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    let mut code = String::from("/// The presets that come with the app: (name, JSON).\npub const BUILT_IN: &[(&str, &str)] = &[\n");
    for name in &names {
        println!("cargo:rerun-if-changed=presets/{name}.json");
        code += &format!("    ({name:?}, include_str!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/presets/\", {name:?}, \".json\"))),\n");
    }
    code += "];\n";
    let out = Path::new(&std::env::var("OUT_DIR").unwrap()).join("built_in_presets.rs");
    std::fs::write(out, code).unwrap();
}
