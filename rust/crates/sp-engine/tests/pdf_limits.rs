//! A PDF past one of sp-pdf's limits still makes a book, and the book's
//! warnings say that some of it may be wrong.

use sp_engine::convert::{ConvertOptions, LIMIT_WARNING, convert_pdf};
use sp_pdf::cmap::CMAP_MAX_DESTINATION_BYTES;

/// A page of 40 lines in a font whose ToUnicode map sends one code to a
/// string of `bytes` bytes.
fn pdf(bytes: usize) -> Vec<u8> {
    let stream = |body: String| format!("<< /Length {} >>stream\n{body}\nendstream", body.len());
    let lines = "(A line of the script) Tj 0 -14 Td ".repeat(40);
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R \
         /Resources << /Font << /F1 5 0 R >> >> >>"
            .into(),
        stream(format!("BT /F1 12 Tf 108 720 Td {lines} ET")),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Courier /ToUnicode 6 0 R >>".into(),
        stream(format!(
            "begincmap 1 begincodespacerange <00> <FF> endcodespacerange \
             1 beginbfchar <7E> <{}> endbfchar endcmap",
            "00".repeat(bytes)
        )),
    ];
    let mut out = String::from("%PDF-1.4\n");
    let mut table = String::from("0000000000 65535 f \n");
    for (i, o) in objects.iter().enumerate() {
        table += &format!("{:010} 00000 n \n", out.len());
        out += &format!("{} 0 obj\n{o}\nendobj\n", i + 1);
    }
    let (n, at) = (objects.len() + 1, out.len());
    out += &format!(
        "xref\n0 {n}\n{table}trailer\n<< /Size {n} /Root 1 0 R >>\nstartxref\n{at}\n%%EOF\n"
    );
    out.into_bytes()
}

fn warnings(bytes: usize) -> Vec<String> {
    let opts = ConvertOptions {
        force: true,
        ..Default::default()
    };
    convert_pdf(pdf(bytes), opts).expect("converts").warnings
}

#[test]
fn a_book_says_when_its_pdf_went_past_a_limit() {
    let says = |bytes| warnings(bytes).iter().any(|w| w == LIMIT_WARNING);
    assert!(!says(CMAP_MAX_DESTINATION_BYTES));
    assert!(says(CMAP_MAX_DESTINATION_BYTES + 1));
}
