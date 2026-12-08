//! Pictures stored as JPEG 2000, JBIG2 or CCITT are left out. A scan made of
//! them is still refused as a scan, and a JPEG masked by one is left out
//! whole, with the book's warning, rather than shown without its mask.

use sp_engine::convert::{ConvertError, ConvertOptions, ConvertResult, convert_pdf};

const LEFT_OUT: [&str; 3] = ["JPXDecode", "JBIG2Decode", "CCITTFaxDecode"];

fn object(dict: &str, body: &[u8]) -> Vec<u8> {
    [
        format!("<< {dict} /Length {} >>stream\n", body.len()).as_bytes(),
        body,
        b"\nendstream",
    ]
    .concat()
}

/// A document of `pages` pages, each with this content, /Im1 (object 5) and
/// /F1, and `more` objects from 5 on.
fn pdf(pages: usize, content: &str, more: &[Vec<u8>]) -> Vec<u8> {
    let page = "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R \
                /Resources << /XObject << /Im1 5 0 R >> /Font << /F1 << /Type /Font \
                /Subtype /Type1 /BaseFont /Courier >> >> >> >>";
    let mut objects = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        format!(
            "<< /Type /Pages /Kids [{}] /Count {pages} >>",
            "3 0 R ".repeat(pages)
        )
        .into_bytes(),
        page.into(),
        object("", content.as_bytes()),
    ];
    objects.extend_from_slice(more);
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut table = String::from("0000000000 65535 f \n");
    for (i, o) in objects.iter().enumerate() {
        table += &format!("{:010} 00000 n \n", out.len());
        out.extend(format!("{} 0 obj\n", i + 1).into_bytes());
        out.extend(o);
        out.extend(b"\nendobj\n");
    }
    let (n, at) = (objects.len() + 1, out.len());
    out.extend(
        format!(
            "xref\n0 {n}\n{table}trailer\n<< /Size {n} /Root 1 0 R >>\nstartxref\n{at}\n%%EOF\n"
        )
        .into_bytes(),
    );
    out
}

fn convert(pdf: Vec<u8>, force: bool) -> Result<ConvertResult, ConvertError> {
    let opts = ConvertOptions {
        force,
        ..Default::default()
    };
    convert_pdf(pdf, opts)
}

#[test]
fn a_scan_in_any_of_the_formats_is_refused_as_a_scan() {
    for filter in LEFT_OUT {
        let scan = object(
            &format!(
                "/Type /XObject /Subtype /Image /Width 1700 /Height 2200 /ColorSpace /DeviceGray \
                 /BitsPerComponent 1 /Filter /{filter}"
            ),
            b"a page of a scan",
        );
        for force in [false, true] {
            let file = pdf(
                3,
                "q 612 0 0 792 0 0 cm /Im1 Do Q",
                std::slice::from_ref(&scan),
            );
            match convert(file, force) {
                Err(e @ ConvertError::Scanned { lines: 0, .. }) => {
                    let said = e.to_string();
                    assert!(
                        said.contains("looks like a scanned/image-only PDF"),
                        "{said}"
                    );
                }
                Err(e) => panic!("{filter}: {e}"),
                Ok(_) => panic!("{filter}: made a book"),
            }
        }
    }
}

/// A gray JPEG, 8 x 8 and one shade: a quantization table, one-code Huffman
/// tables, and the two bits of scan data that say so.
fn jpeg() -> Vec<u8> {
    let mut j = vec![0xff, 0xd8, 0xff, 0xdb, 0x00, 0x43, 0x00];
    j.extend([1u8; 64]);
    j.extend([
        0xff, 0xc0, 0x00, 0x0b, 0x08, 0, 8, 0, 8, 0x01, 0x01, 0x11, 0x00,
    ]);
    for class in [0x00, 0x10] {
        j.extend([0xff, 0xc4, 0x00, 0x14, class, 0x01]);
        j.extend([0u8; 15]);
        j.push(0x00);
    }
    j.extend([
        0xff, 0xda, 0x00, 0x08, 0x01, 0x01, 0x00, 0x00, 0x3f, 0x00, 0x3f, 0xff, 0xd9,
    ]);
    j
}

/// The book of a page of text painting a JPEG with this /SMask or /Mask.
fn masked(entry: &str, mask: &[Vec<u8>]) -> ConvertResult {
    let picture = object(
        &format!(
            "/Type /XObject /Subtype /Image /Width 8 /Height 8 /ColorSpace /DeviceGray \
             /BitsPerComponent 8 /Filter /DCTDecode {entry}"
        ),
        &jpeg(),
    );
    let lines = "(A line of the script) Tj 0 -14 Td ".repeat(30);
    let content = format!("q 300 0 0 200 108 60 cm /Im1 Do Q BT /F1 12 Tf 108 720 Td {lines} ET");
    let more = [&[picture][..], mask].concat();
    convert(pdf(1, &content, &more), true).expect("makes a book")
}

fn says_one_was_left_out(book: &ConvertResult) -> bool {
    book.warnings
        .iter()
        .any(|w| w == "1 picture could not be read out of the PDF, so it was left out.")
}

#[test]
fn a_jpeg_masked_in_any_of_the_formats_is_left_out_and_the_book_says_so() {
    assert!(!says_one_was_left_out(&masked("", &[])));
    for filter in LEFT_OUT {
        for (entry, kind) in [
            (
                "/SMask 6 0 R",
                "/ColorSpace /DeviceGray /BitsPerComponent 8",
            ),
            ("/Mask 6 0 R", "/ImageMask true /BitsPerComponent 1"),
        ] {
            let mask = object(
                &format!(
                    "/Type /XObject /Subtype /Image /Width 8 /Height 8 {kind} /Filter /{filter}"
                ),
                b"a mask",
            );
            let book = masked(entry, &[mask]);
            assert!(book.images.is_empty(), "{filter} {entry}");
            assert!(
                says_one_was_left_out(&book),
                "{filter} {entry}: {:?}",
                book.warnings
            );
        }
    }
}
