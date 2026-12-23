//! Tells the program by which code it was built, so that what it keeps is never taken for the work of another.
//! It is found out rather than counted, as nobody would remember to count: see `kept.rs`.

use std::path::{Path, PathBuf};
use std::{env, fs};

#[path = "../store/src/digest.rs"]
mod digest;

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

fn main() {
    let own = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let crates = own.parent().unwrap();
    // The versions of all libraries as well: a sine that is rounded otherwise makes another picture.
    let mut files = vec![crates.parent().unwrap().join("Cargo.lock")];
    for entry in fs::read_dir(crates).unwrap().flatten() {
        // All but the page, which only hands on what the others make. That is more than pictures come from, but a list
        // of what they do come from would one day lack something.
        if entry.file_name() != "web" {
            let src = entry.path().join("src");
            println!("cargo:rerun-if-changed={}", src.display());
            walk(&src, &mut files);
        }
    }
    println!("cargo:rerun-if-changed={}", files[0].display());
    println!("cargo:rerun-if-changed=build.rs");
    files.sort();
    let mut all = Vec::new();
    for f in files {
        let name = f.strip_prefix(crates).unwrap_or(Path::new("lock"));
        let name = name.to_string_lossy().replace('\\', "/");
        all.extend(digest::digest(name.as_bytes()).to_le_bytes());
        all.extend(digest::digest(&fs::read(&f).unwrap()).to_le_bytes());
    }
    println!("cargo:rustc-env=POOSHEEN_CODE={}", digest::digest(&all));
}
