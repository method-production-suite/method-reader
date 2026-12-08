//! jpx.pdf's one picture is stored as JPEG 2000, which Method Reader leaves
//! out (the owner, 2026-12-06), as it does JBIG2 and CCITT. The rest of the
//! script is read as it always was (facts.rs), and the picture is counted as
//! one that could not be read, which is what the book's warning goes by.

use sp_parser::extract::extract_document;

#[test]
fn the_picture_is_left_out_and_counted_and_the_words_are_not() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/fixtures/jpx.pdf");
    let facts = sp_pdf::read(std::fs::read(path).expect("jpx.pdf")).expect("loads");
    let out = extract_document(&facts, None, None);
    assert!(out.images.is_empty());
    assert_eq!(out.image_stats.failed, 1);
    let golden = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../oracle/jpx");
    let lines: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(golden.join("lines.json")).unwrap()).unwrap();
    assert_eq!(serde_json::to_value(&out.lines).unwrap(), lines["lines"]);
}
