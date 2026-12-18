//! The crates that read a PDF also run in the browser
//! (`wasm32-unknown-unknown`), which has no clock: `Instant::now` and
//! `SystemTime::now` panic there the first time they run. So those crates
//! read the time in two places only, each of which leaves the clock alone on
//! that target: `sp_parser::clock` and the vendored crate's `limits.rs`.

use std::path::{Path, PathBuf};

/// Every `.rs` file under `dir`.
fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("a source folder") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn only_the_two_clocks_read_the_time() {
    let rust = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for src in [
        "crates/sp-pdf/src",
        "crates/sp-parser/src",
        "crates/sp-model/src",
        "crates/sp-fountain/src",
        "vendor/hayro-syntax/src",
    ] {
        sources(&rust.join(src), &mut files);
    }
    assert!(files.len() > 50, "found only {} files", files.len());
    let clocks = ["sp-parser/src/clock.rs", "hayro-syntax/src/limits.rs"];
    let offenders: Vec<_> = files
        .iter()
        .filter(|f| !clocks.iter().any(|c| f.ends_with(c)))
        .filter(|f| {
            let text = std::fs::read_to_string(f).expect("a source file");
            text.contains("Instant") || text.contains("SystemTime")
        })
        .collect();
    assert!(
        offenders.is_empty(),
        "these read the clock themselves, which panics in the browser: {offenders:?}"
    );
}
