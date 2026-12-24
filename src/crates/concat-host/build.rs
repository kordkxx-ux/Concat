// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah and Concat contributors

//! Lists the text presets that ship, for `src/text_presets.rs`.

fn main() {
    // The text presets that ship: a folder each under text-presets/, the
    // same preset.toml a user or a community preset is. Listed here into a
    // table of include_str!s, so adding a built-in preset is adding a
    // folder and nothing in Rust names it.
    let root = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("manifest dir"))
        .join("text-presets");
    println!("cargo:rerun-if-changed={}", root.display());
    let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(&root)
        .expect("text-presets/ exists")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path().join("preset.toml"))
        .filter(|file| file.is_file())
        .collect();
    files.sort();
    let mut table = String::from("pub static BUILTIN: &[&str] = &[\n");
    for file in &files {
        println!("cargo:rerun-if-changed={}", file.display());
        table.push_str(&format!(
            "    include_str!({:?}),\n",
            file.display().to_string()
        ));
    }
    table.push_str("];\n");
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("out dir"))
        .join("text_presets.rs");
    std::fs::write(out, table).expect("write text_presets.rs");
}
