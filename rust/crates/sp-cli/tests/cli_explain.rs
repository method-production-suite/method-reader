//! `--explain`: the style sheet and page frame the parser learns from a
//! PDF's own page, printed and nothing written (increment 1 of
//! docs/superpowers/specs/2026-12-10-learned-style-sheet-design.md). The
//! learning itself is tested in sp-parser/tests/style_sheet.rs.

mod common;

use common::{Sandbox, fixture, list_dir};

#[test]
fn explain_prints_the_frame_and_the_sheet_and_writes_nothing() {
    let sb = Sandbox::new();
    let pdf = sb.copy_fixture("field-station.pdf", "in/field-station.pdf");
    let ran = sb.run(&[&pdf.to_string_lossy(), "--explain"]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    assert!(ran.stdout.starts_with("Page frame\n"), "{}", ran.stdout);
    assert!(
        ran.stdout
            .contains("line pitch 12.0pt; a blank line 24.0pt")
    );
    assert!(ran.stdout.contains("Style sheet: 346 paragraphs"));
    assert!(ran.stdout.contains("read as cue 103"));
    assert_eq!(list_dir(&sb.path("in")), vec!["field-station.pdf"]);
}

#[test]
fn explain_json_is_one_object() {
    let sb = Sandbox::new();
    let pdf = fixture("field-station.pdf");
    let ran = sb.run(&[&pdf.to_string_lossy(), "--explain", "--json"]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    let v = ran.json();
    assert_eq!(v["ok"], true);
    assert_eq!(v["paragraphs"], 346);
    assert_eq!(v["frame"]["blankLine"], 24.0);
    assert_eq!(v["frame"]["zones"][0]["shape"], "#.");
    let cue = v["styles"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["look"]["anchor"] == serde_json::json!({"at": "left", "x": 43.5}))
        .expect("the cue column");
    assert_eq!(cue["roles"], serde_json::json!([["character", 103]]));
}

#[test]
fn explain_reads_a_pdf_the_conversion_would_refuse() {
    let sb = Sandbox::new();
    let ran = sb.run(&[&fixture("prose.pdf").to_string_lossy(), "--explain"]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    assert!(ran.stdout.contains("Style sheet:"));
}

#[test]
fn explain_takes_only_json_and_only_a_pdf() {
    let sb = Sandbox::new();
    let pdf = fixture("field-station.pdf");
    let pdf = pdf.to_string_lossy();
    let out = sb.p("x.epub");
    for args in [
        vec![&*pdf, "--explain", "-o", &out],
        vec![&*pdf, "--explain", "--library"],
        vec![&*pdf, "--explain", "--debug"],
    ] {
        let ran = sb.run(&args);
        assert_eq!(ran.code, 1, "{args:?}");
        assert!(
            ran.stderr.contains("--explain writes nothing"),
            "{}",
            ran.stderr
        );
    }
    let f = sb.write("x.fountain", "INT. HUT - NIGHT\n\nRain.\n");
    let ran = sb.run(&[&f.to_string_lossy(), "--explain"]);
    assert_eq!(ran.code, 1);
    assert!(
        ran.stderr.contains("--explain reads a PDF"),
        "{}",
        ran.stderr
    );
    assert!(!std::path::Path::new(&out).exists());
}
