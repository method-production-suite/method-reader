//! `cargo xtask layout-fuzz` in CI: the parser's score on every sheet must
//! be the one tools/layout-fuzz-baseline.tsv records. A parser change that
//! moves any sheet, either way, fails here until the run is looked at and
//! recorded with `cargo xtask layout-fuzz --accept`.

use xtask::layout_fuzz::{
    self, BASELINE, DEFAULT_RANDOM, DEFAULT_SEED, baseline_text, compare, content, render, sheet,
};

#[test]
fn the_parser_scores_what_the_baseline_records() {
    let sheets = layout_fuzz::sheets(DEFAULT_SEED, DEFAULT_RANDOM);
    let script = content::script();
    let scores = layout_fuzz::run(&sheets, &script, None);
    let path = xtask::paths::repo_root().join(BASELINE);
    let baseline = std::fs::read_to_string(&path).expect("the committed baseline");
    let diffs = compare(&sheets, &scores, &baseline);
    assert!(
        diffs.is_empty(),
        "layout-fuzz differs from {BASELINE}:\n  {}\n\
         Look at the run (cargo xtask layout-fuzz --show) and, if every change is a fix, \
         record it with cargo xtask layout-fuzz --accept",
        diffs.join("\n  ")
    );
    // And the file holds nothing but this run: no sheet left behind.
    assert_eq!(
        baseline,
        baseline_text(&sheets, &scores),
        "{BASELINE} is not exactly this run; rewrite it with --accept"
    );
}

#[test]
fn a_sheet_prints_the_same_pdf_every_time() {
    let script = content::script();
    for s in sheet::random(DEFAULT_SEED, 3) {
        assert_eq!(render::pdf(&s, &script), render::pdf(&s, &script));
    }
}

#[test]
fn every_sheet_prints_a_pdf_the_reader_opens() {
    let script = content::script();
    for s in layout_fuzz::sheets(DEFAULT_SEED, DEFAULT_RANDOM) {
        let got = layout_fuzz::parse(render::pdf(&s, &script));
        assert!(
            got.is_some_and(|els| !els.is_empty()),
            "{}: the PDF did not read",
            s.name
        );
    }
}

#[test]
fn the_cue_lands_where_the_sheet_puts_it() {
    // Read the printed PDF back and find the first cue's x: the sheet's
    // geometry is what the fuzz claims to vary, so it must be what is drawn.
    let script = content::script();
    for name in ["cue-35", "cue-50", "a4"] {
        let s = sheet::named().into_iter().find(|s| s.name == name).unwrap();
        let facts = sp_pdf::read(render::pdf(&s, &script)).expect("a PDF");
        let page = &facts.pages[1];
        assert!((page.width - s.page_w).abs() < 0.01, "{name}: page width");
        let first_cue = script
            .iter()
            .find(|p| p.role == sp_model::ElementType::Character)
            .unwrap();
        let item = page
            .items
            .iter()
            .find(|i| i.str == first_cue.text)
            .unwrap_or_else(|| panic!("{name}: the first cue is not on page 1"));
        assert!(
            (item.transform[4] - s.cue_x).abs() < 0.01,
            "{name}: cue at {} not {}",
            item.transform[4],
            s.cue_x
        );
    }
}
