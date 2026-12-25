//! The page's own scripts, as far as they do without a browser.

use std::path::Path;
use std::process::Command;

#[test]
fn the_scripts_do_what_they_should() {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/page.mjs");
    let Ok(out) = Command::new("node").arg("--test").arg(tests).output() else {
        eprintln!("not tried, as there is no node here");
        return;
    };
    let said = String::from_utf8_lossy(&out.stdout) + String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{said}");
}
