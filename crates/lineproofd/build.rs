use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let ui_dist = manifest_dir.join("../../ui/dist");
    println!("cargo:rerun-if-changed={}", ui_dist.display());

    if ui_dist.join("index.html").is_file() {
        emit_rerun_recursive(&ui_dist);
        let resolved = ui_dist.canonicalize().unwrap_or(ui_dist);
        println!("cargo:rustc-env=LINEPROOF_UI_DIST_DIR={}", resolved.display());
    } else {
        let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR must be set"));
        let empty_dir = out_dir.join("empty-ui-dist");
        fs::create_dir_all(&empty_dir).expect("create fallback empty ui dist directory");
        println!(
            "cargo:rustc-env=LINEPROOF_UI_DIST_DIR={}",
            empty_dir.display()
        );
    }
}

fn emit_rerun_recursive(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        println!("cargo:rerun-if-changed={}", path.display());
        if path.is_dir() {
            emit_rerun_recursive(&path);
        }
    }
}
