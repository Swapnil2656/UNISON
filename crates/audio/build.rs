use std::path::{Path, PathBuf};

fn find_opus_lib_dir() -> Option<PathBuf> {
    println!("cargo::rustc-check-cfg=cfg(has_opus)");
    println!("cargo::rerun-if-env-changed=OPUS_DIR");

    if let Ok(dir) = std::env::var("OPUS_DIR") {
        let lib = PathBuf::from(&dir).join("lib");
        if has_opus_lib(&lib) {
            return Some(lib);
        }
        let direct = PathBuf::from(&dir);
        if has_opus_lib(&direct) {
            return Some(direct);
        }
    }

    for candidate in ["/opt/homebrew/opt/opus/lib", "/usr/local/opt/opus/lib"] {
        let p = PathBuf::from(candidate);
        if has_opus_lib(&p) {
            return Some(p);
        }
    }

    None
}

fn has_opus_lib(dir: &Path) -> bool {
    dir.join("libopus.a").exists()
        || dir.join("libopus.dylib").exists()
        || dir.join("libopus.so").exists()
}

fn main() {
    if let Some(lib_dir) = find_opus_lib_dir() {
        println!("cargo::rustc-link-search=native={}", lib_dir.display());
        if lib_dir.join("libopus.a").exists() {
            println!("cargo::rustc-link-lib=static=opus");
        } else {
            println!("cargo::rustc-link-lib=dylib=opus");
        }
        println!("cargo::rustc-cfg=has_opus");
    }
}
