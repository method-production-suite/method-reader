//! Limits on what one PDF can make the converter allocate or do. Every
//! limit sits far above anything a real script uses (the corpus and the
//! parity rows show that), so a PDF inside them reads exactly as pdf.js
//! reads it; past one, the part is refused as unusable, the way pdf.js
//! refuses a part it cannot read. Each input here is invented and built in
//! the test, just past its limit.

use sp_pdf::cmap::{CMAP_MAX_DESTINATION_BYTES, CMAP_MAX_ENTRIES, parse_cmap};

/// A ToUnicode CMap holding `body` between begincmap and endcmap.
fn cmap(body: &str) -> Vec<u8> {
    format!(
        "/CIDInit /ProcSet findresource begin 12 dict begin begincmap\n\
         /CMapName /Invented def\n\
         1 begincodespacerange <000000> <FFFFFF> endcodespacerange\n\
         {body}\n\
         endcmap CMapName currentdict /CMap defineresource pop end end"
    )
    .into_bytes()
}

fn hex(n: u64) -> String {
    format!("<{n:06X}>")
}

#[test]
fn a_cmap_inside_the_limits_reads_as_always() {
    let c = parse_cmap(&cmap(
        "2 beginbfrange <000001> <000003> <0041> <000010> <000010> <00660069> endbfrange",
    ))
    .unwrap();
    use sp_pdf::cmap::CVal;
    assert_eq!(c.lookup(2), Some(CVal::Str(vec![0x00, 0x42])));
    assert_eq!(
        c.lookup(0x10),
        Some(CVal::Str(vec![0x00, 0x66, 0x00, 0x69]))
    );
}

#[test]
fn one_range_past_the_entry_limit_makes_the_cmap_unusable() {
    let high = CMAP_MAX_ENTRIES; // low 0, so high + 1 entries
    let body = format!("1 beginbfrange {} {} <0041> endbfrange", hex(0), hex(high));
    assert!(parse_cmap(&cmap(&body)).is_err());
}

#[test]
fn ranges_that_add_up_past_the_entry_limit_make_the_cmap_unusable() {
    // Each range alone is under the limit; together they are over it. The
    // count is of work done, so ranges over the same codes count again.
    let half = CMAP_MAX_ENTRIES / 2 + 1;
    let body = format!(
        "2 beginbfrange {a} {b} <0041> {a} {b} <0042> endbfrange",
        a = hex(0),
        b = hex(half - 1)
    );
    assert!(parse_cmap(&cmap(&body)).is_err());
}

#[test]
fn a_destination_past_its_length_limit_makes_the_cmap_unusable() {
    let long = "41".repeat(CMAP_MAX_DESTINATION_BYTES + 1);
    for body in [
        format!("1 beginbfchar <000001> <{long}> endbfchar"),
        format!("1 beginbfrange <000001> <000002> <{long}> endbfrange"),
    ] {
        assert!(parse_cmap(&cmap(&body)).is_err(), "{}", &body[..20]);
    }
}
