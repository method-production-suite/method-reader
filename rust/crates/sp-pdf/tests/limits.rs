//! Limits on what one PDF can make the converter allocate or do. Every
//! limit sits far above anything a real script uses (the corpus and the
//! parity rows show that), so a PDF inside them reads exactly as pdf.js
//! reads it; past one, the part is refused as unusable, the way pdf.js
//! refuses a part it cannot read. Each input here is invented and built in
//! the test, just past its limit.

use sp_pdf::cmap::{
    CMAP_BUDGET, CMAP_CODE_COST, CMAP_MAX_CODESPACE_RANGES, CMAP_MAX_DESTINATION_BYTES, parse_cmap,
    parse_cmap_within,
};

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

/// A range of `n` codes from 0, each to `<00..41>`, `bytes` bytes long.
fn range(n: u64, bytes: usize) -> String {
    let dst = format!("{}41", "00".repeat(bytes - 1));
    format!(
        "1 beginbfrange {} {} <{dst}> endbfrange",
        hex(0),
        hex(n - 1)
    )
}

#[test]
fn a_cmap_spends_its_budget_by_the_code_and_by_the_destination() {
    for bytes in [2, 200] {
        let budget = 10 * CMAP_CODE_COST + 10 * 2 * bytes as u64;
        let (mut at, mut past) = (budget, budget);
        assert!(parse_cmap_within(&cmap(&range(10, bytes)), &mut at).is_ok());
        assert_eq!(at, 0);
        assert!(parse_cmap_within(&cmap(&range(11, bytes)), &mut past).is_err());
    }
}

#[test]
fn ranges_spend_one_budget_even_over_the_same_codes() {
    let twice = format!("{} {}", range(10, 2), range(10, 2));
    let cost = 20 * (CMAP_CODE_COST + 4);
    assert!(parse_cmap_within(&cmap(&twice), &mut { cost }).is_ok());
    assert!(parse_cmap_within(&cmap(&twice), &mut { cost - 1 }).is_err());
}

#[test]
fn many_codes_to_a_long_destination_make_the_cmap_unusable() {
    // A kilobyte of file, over a gigabyte of map.
    let body = range((1 << 20) - 1, CMAP_MAX_DESTINATION_BYTES);
    assert!(parse_cmap(&cmap(&body)).is_err());
}

#[test]
fn a_document_s_fonts_share_one_budget() {
    // Each font's map takes six tenths of the budget: the first is used, and
    // the second font is left without one.
    let each = CMAP_CODE_COST + 2 * CMAP_MAX_DESTINATION_BYTES as u64;
    let map = cmap(&range(
        CMAP_BUDGET * 6 / 10 / each,
        CMAP_MAX_DESTINATION_BYTES,
    ));
    let map = stream("", std::str::from_utf8(&map).unwrap());
    let font =
        |n: u32| format!("<< /Type /Font /Subtype /Type1 /BaseFont /Courier /ToUnicode {n} 0 R >>");
    let doc = sp_pdf::Document::load(pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R \
         /Resources << /Font << /F1 5 0 R /F2 6 0 R >> >> >>"
            .into(),
        stream(
            "",
            "BT /F1 12 Tf 72 700 Td (A) Tj /F2 12 Tf 0 -50 Td (A) Tj ET",
        ),
        font(7),
        font(8),
        map.clone(),
        map,
    ]))
    .expect("loads");
    let page = doc.reader().page(0);
    let text: Vec<&str> = page.items.iter().map(|i| i.str.as_str()).collect();
    assert!(text[0].len() > 1, "{:?}", text[0]);
    assert_eq!(
        text.iter().filter(|t| **t == "A").count(),
        1,
        "{}",
        text.len()
    );
}

#[test]
fn a_cmap_s_codespace_ranges_are_limited() {
    let ranges = |n: usize| "1 begincodespacerange <00> <FF> endcodespacerange ".repeat(n);
    // The helper writes one of its own.
    assert!(parse_cmap(&cmap(&ranges(CMAP_MAX_CODESPACE_RANGES - 1))).is_ok());
    assert!(parse_cmap(&cmap(&ranges(CMAP_MAX_CODESPACE_RANGES))).is_err());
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

// ---- nesting ------------------------------------------------------------------------

/// `n` opening brackets around a 0, then as many closing ones.
fn nested(open: &str, close: &str, n: usize) -> Vec<u8> {
    format!("{}0{} ", open.repeat(n), close.repeat(n)).into_bytes()
}

#[test]
fn operands_nested_past_the_limit_are_refused_and_inside_it_are_read() {
    use sp_pdf::lexer::{PARSER_MAX_DEPTH, Parser};
    for (open, close) in [("[", "]"), ("<</A ", ">>")] {
        let at = nested(open, close, PARSER_MAX_DEPTH);
        assert!(Parser::new(&at).unwrap().get_obj().is_ok(), "{open}");
        let past = nested(open, close, PARSER_MAX_DEPTH + 1);
        assert!(Parser::new(&past).unwrap().get_obj().is_err(), "{open}");
        // Enough to overflow the stack without a limit.
        let far = nested(open, close, 200_000);
        assert!(Parser::new(&far).unwrap().get_obj().is_err(), "{open}");
    }
}

#[test]
fn the_nesting_count_is_of_what_is_open_not_of_everything_read() {
    use sp_pdf::lexer::{PARSER_MAX_DEPTH, Parser};
    let many = "[ ] ".repeat(PARSER_MAX_DEPTH * 4).into_bytes();
    let mut parser = Parser::new(&many).unwrap();
    for _ in 0..PARSER_MAX_DEPTH * 4 {
        assert!(parser.get_obj().is_ok());
    }
}

#[test]
fn an_inline_image_inside_another_s_dictionary_counts_as_nesting() {
    use sp_pdf::lexer::Parser;
    let far = "BI /A ".repeat(200_000).into_bytes();
    assert!(Parser::new(&far).unwrap().get_obj().is_err());
}

#[test]
fn a_dictionary_in_a_content_stream_has_a_limit_on_its_keys() {
    use sp_pdf::lexer::{PARSER_MAX_KEYS, Parser};
    let dict = |n: usize| {
        let keys: String = (0..n).map(|i| format!("/K{i} 0 ")).collect();
        format!("<< {keys}>> ").into_bytes()
    };
    assert!(
        Parser::new(&dict(PARSER_MAX_KEYS))
            .unwrap()
            .get_obj()
            .is_ok()
    );
    assert!(
        Parser::new(&dict(PARSER_MAX_KEYS + 1))
            .unwrap()
            .get_obj()
            .is_err()
    );
}

// ---- JPEG components ----------------------------------------------------------------

/// An 8 x 8 baseline JPEG whose frame declares `n` components and whose one
/// scan carries the first.
fn jpeg_with_components(n: u8) -> Vec<u8> {
    let mut j = vec![0xff, 0xd8, 0xff, 0xdb, 0x00, 0x43, 0x00];
    j.extend([1u8; 64]);
    j.extend([0xff, 0xc0]);
    j.extend((8 + 3 * u16::from(n)).to_be_bytes());
    j.extend([0x08, 0x00, 0x08, 0x00, 0x08, n]);
    for id in 1..=n {
        j.extend([id, 0x11, 0x00]);
    }
    for class in [0x00, 0x10] {
        j.extend([0xff, 0xc4, 0x00, 0x14, class, 0x01]);
        j.extend([0u8; 15]);
        j.push(0x00);
    }
    j.extend([0xff, 0xda, 0x00, 0x08, 0x01, 0x01, 0x00, 0x00, 0x3f, 0x00]);
    j.extend([0x3f, 0xff, 0xd9]);
    j
}

#[test]
fn a_jpeg_frame_with_more_than_four_components_is_refused() {
    use sp_pdf::jpeg::JpegImage;
    assert!(JpegImage::parse(&jpeg_with_components(4), None).is_ok());
    assert!(JpegImage::parse(&jpeg_with_components(5), None).is_err());
}

// ---- tiling patterns ----------------------------------------------------------------

fn stream(dict: &str, body: &str) -> String {
    format!(
        "<< {dict} /Length {} >>stream\n{body}\nendstream",
        body.len()
    )
}

/// A one-page PDF of these objects, numbered from 1; 1 is the catalog.
fn pdf<T: AsRef<[u8]>>(objects: &[T]) -> Vec<u8> {
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n", i + 1).into_bytes());
        out.extend(o.as_ref());
        out.extend(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).into_bytes());
    for o in offsets {
        out.extend(format!("{o:010} 00000 n \n").into_bytes());
    }
    out.extend(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .into_bytes(),
    );
    out
}

#[test]
fn a_tiling_pattern_that_selects_itself_stops() {
    let select = "/Pattern cs /P scn 0 0 5 5 re f";
    let doc = sp_pdf::Document::load(pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R \
         /Resources << /Pattern << /P 5 0 R >> >> >>"
            .into(),
        stream("", &format!("{select} 1 0 0 1 7 7 cm")),
        stream(
            "/Type /Pattern /PatternType 1 /PaintType 1 /TilingType 1 /BBox [0 0 10 10] \
             /XStep 10 /YStep 10 /Resources << /Pattern << /P 5 0 R >> >>",
            select,
        ),
    ]))
    .expect("loads");
    let mut reader = doc.reader();
    let page = reader.page(0);
    // The page carries on past the pattern: the transform after it is read.
    assert!(
        page.ops
            .iter()
            .flatten()
            .any(|op| matches!(op, sp_pdf::PageOp::Transform { .. }))
    );
}

// ---- JPEG 2000 ----------------------------------------------------------------------

/// The committed fixture's codestream (64 x 48, three components, one tile),
/// its image and tile made `w x h`.
fn codestream(w: u32, h: u32) -> Vec<u8> {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/fixtures/jpx.pdf");
    let file = std::fs::read(path).expect("jpx.pdf");
    let start = file
        .windows(4)
        .position(|b| b == [0xff, 0x4f, 0xff, 0x51])
        .expect("a codestream");
    let mut c = file[start..start + 866].to_vec();
    for (at, n) in [(8, w), (12, h), (24, w), (28, h)] {
        c[at..at + 4].copy_from_slice(&n.to_be_bytes());
    }
    c
}

fn jp2_box(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let len = u32::try_from(data.len() + 8).unwrap();
    [&len.to_be_bytes()[..], kind, data].concat()
}

/// A JP2 file: `before`, then a header box holding `header` after its color
/// box, then the codestream.
fn jp2(before: &[u8], header: &[u8], codestream: &[u8]) -> Vec<u8> {
    let color = jp2_box(b"colr", &[1, 0, 0, 0, 0, 0, 16]);
    [
        jp2_box(b"jP  ", &[0x0d, 0x0a, 0x87, 0x0a]),
        jp2_box(b"ftyp", b"jp2 \0\0\0\0jp2 "),
        before.to_vec(),
        jp2_box(b"jp2h", &[color, header.to_vec()].concat()),
        jp2_box(b"jp2c", codestream),
    ]
    .concat()
}

/// Whether a page painting this JPEG 2000 file gives a picture.
fn jpx_decodes(file: &[u8]) -> bool {
    let picture = [
        format!(
            "<< /Type /XObject /Subtype /Image /Width 64 /Height 48 /Filter /JPXDecode \
             /Length {} >>stream\n",
            file.len()
        )
        .as_bytes(),
        file,
        b"\nendstream",
    ]
    .concat();
    let doc = sp_pdf::Document::load(pdf(&[
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R \
          /Resources << /XObject << /Im1 5 0 R >> >> >>"
            .to_vec(),
        stream("", "q 400 0 0 300 72 400 cm /Im1 Do Q").into_bytes(),
        picture,
    ]))
    .expect("loads");
    let mut reader = doc.reader();
    let page = reader.page(0);
    let id = page.ops.iter().flatten().find_map(|op| match op {
        sp_pdf::PageOp::PaintImage { obj_id, .. } => Some(obj_id.clone()),
        _ => None,
    });
    id.is_some_and(|id| sp_pdf::image_fact(&reader, &id).is_some())
}

/// The start of a codestream header saying 64 x 48, in a box nothing reads.
fn small_header_elsewhere() -> Vec<u8> {
    jp2_box(b"free", &codestream(64, 48)[2..60])
}

#[test]
fn an_ordinary_jpeg_2000_picture_decodes_bare_and_in_a_jp2() {
    let c = codestream(64, 48);
    assert!(jpx_decodes(&c));
    assert!(jpx_decodes(&jp2(&small_header_elsewhere(), &[], &c)));
}

#[test]
fn a_jpeg_2000_picture_is_measured_by_the_header_its_decoder_reads() {
    let big = jp2(&small_header_elsewhere(), &[], &codestream(9000, 9000));
    assert!(!jpx_decodes(&big));
}

#[test]
fn a_jpeg_2000_picture_that_cannot_be_decoded_smaller_is_refused_past_the_cap() {
    let mut c = codestream(9000, 9000);
    let cod = c.windows(2).position(|b| b == [0xff, 0x52]).unwrap();
    c[cod + 9] = 0; // no resolution levels to leave out
    assert!(!jpx_decodes(&c));
}

#[test]
fn a_jpeg_2000_picture_is_measured_with_every_channel_it_maps() {
    let palette = jp2_box(b"pclr", &[0, 1, 1, 7, 0]);
    let map = |n: usize| jp2_box(b"cmap", &[0u8, 0, 1, 0].repeat(n));
    let file = |n: usize| {
        jp2(
            &[],
            &[palette.clone(), map(n)].concat(),
            &codestream(1024, 1024),
        )
    };
    assert!(jpx_decodes(&file(3)));
    assert!(!jpx_decodes(&file(300)));
}

#[test]
fn a_jpeg_2000_palette_counts_however_its_box_gives_its_length() {
    let columns = |n: u8| {
        let mut data = vec![0, 1, n];
        data.extend(vec![7u8; n.into()]);
        data.extend(vec![0u8; n.into()]);
        data
    };
    let plain = |n: u8| jp2_box(b"pclr", &columns(n));
    let extended = |n: u8| {
        let data = columns(n);
        let len = data.len() as u64 + 16;
        [&[0, 0, 0, 1][..], b"pclr", &len.to_be_bytes(), &data].concat()
    };
    let picture = codestream(1300, 1300);
    assert!(jpx_decodes(&jp2(&[], &plain(3), &picture)));
    assert!(jpx_decodes(&jp2(&[], &extended(3), &picture)));
    assert!(!jpx_decodes(&jp2(&[], &plain(255), &picture)));
    assert!(!jpx_decodes(&jp2(&[], &extended(255), &picture)));
}

/// [`codestream`], cut into tiles `t` pixels square.
fn tiled(w: u32, h: u32, t: u32) -> Vec<u8> {
    let mut c = codestream(w, h);
    c[24..28].copy_from_slice(&t.to_be_bytes());
    c[28..32].copy_from_slice(&t.to_be_bytes());
    c
}

#[test]
fn a_jpeg_2000_picture_has_a_limit_on_its_tiles() {
    assert!(jpx_decodes(&tiled(1000, 1000, 64)));
    assert!(!jpx_decodes(&tiled(1000, 1000, 1)));
}

#[test]
fn only_a_picture_is_read_through_a_picture_filter() {
    // Any stream may name a picture filter (the page's content, a font), and
    // none of the limits on pictures would be asked.
    use sp_pdf::obj::{Obj, Ref, XRef};
    let picture = codestream(64, 48);
    let object = |filter: &str, body: &[u8]| {
        [
            format!("<< /Filter {filter} /Length {} >>stream\n", body.len()).as_bytes(),
            body,
            b"\nendstream",
        ]
        .concat()
    };
    let file = pdf(&[
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] >>".to_vec(),
        object("/ASCIIHexDecode", b"41>"),
        object("/JPXDecode", &picture),
    ]);
    let file = hayro_syntax::Pdf::new(file).expect("loads");
    let xref = XRef::new(&file);
    let bytes = |num| match xref.fetch(Ref { num, generation: 0 }) {
        Obj::Stream(s) => xref.stream_bytes(&s),
        _ => panic!("{num} is a stream"),
    };
    assert_eq!(bytes(4).as_deref(), Some(&b"A"[..]));
    assert_eq!(bytes(5), None);
}

// ---- the work a document's pages ask for --------------------------------------------

/// Whether reading one page of these objects (the page is 3) hits a limit.
fn page_hits_a_limit(objects: &[String]) -> bool {
    let doc = sp_pdf::Document::load(pdf(objects)).expect("loads");
    let mut reader = doc.reader();
    reader.page(0);
    reader.limit_hit()
}

/// A catalog, a page tree and a page with these entries.
fn one_page(entries: &str) -> Vec<String> {
    vec![
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] {entries} >>"),
    ]
}

/// A page, then `levels` streams, each running the next one twice.
fn fan_out(levels: usize, kind: &str, dict: &str, body: &str) -> Vec<String> {
    let next = |i: usize| format!("/Resources << /{kind} << /X {} 0 R >> >>", i + 5);
    let mut objects = one_page(&format!("/Contents 4 0 R {}", next(0)));
    objects.push(stream("", body));
    for i in 1..levels {
        objects.push(stream(&format!("{dict} {}", next(i)), body));
    }
    objects.push(stream(dict, "0 0 5 5 re f"));
    objects
}

#[test]
fn forms_that_run_forms_have_a_limit() {
    let form = "/Type /XObject /Subtype /Form /BBox [0 0 9 9]";
    let forms = |levels| fan_out(levels, "XObject", form, "/X Do /X Do");
    assert!(!page_hits_a_limit(&forms(8)));
    assert!(page_hits_a_limit(&forms(18)));
}

#[test]
fn patterns_that_run_patterns_have_a_limit() {
    let tile = "/Type /Pattern /PatternType 1 /PaintType 1 /TilingType 1 /BBox [0 0 9 9] \
                /XStep 9 /YStep 9";
    let tiles = |levels| fan_out(levels, "Pattern", tile, "/Pattern cs /X scn /X scn");
    assert!(!page_hits_a_limit(&tiles(8)));
    assert!(page_hits_a_limit(&tiles(18)));
}

#[test]
fn a_page_s_content_listed_over_and_over_has_a_limit() {
    let page = |times: usize| {
        let mut objects = one_page(&format!("/Contents [{}]", "4 0 R ".repeat(times)));
        objects.push(stream("", &"0 0 5 5 re f\n".repeat(8_000)));
        objects
    };
    assert!(!page_hits_a_limit(&page(2)));
    assert!(page_hits_a_limit(&page(6_000)));
}

#[test]
fn text_whose_every_letter_is_long_has_a_limit() {
    let page = |letters: usize| {
        let long = "0041".repeat(CMAP_MAX_DESTINATION_BYTES / 2);
        let map = cmap(&format!("1 beginbfchar <41> <{long}> endbfchar"));
        let mut objects = one_page("/Contents 4 0 R /Resources << /Font << /F 5 0 R >> >>");
        let text = format!("BT /F 12 Tf 72 700 Td ({}) Tj ET", "A".repeat(letters));
        objects.push(stream("", &text));
        objects
            .push("<< /Type /Font /Subtype /Type1 /BaseFont /Courier /ToUnicode 6 0 R >>".into());
        objects.push(stream("", std::str::from_utf8(&map).unwrap()));
        objects
    };
    assert!(!page_hits_a_limit(&page(100)));
    assert!(page_hits_a_limit(&page(2_500_000)));
}

#[test]
fn states_saved_and_never_restored_have_a_limit() {
    let page = |saves: usize| {
        let mut objects = one_page("/Contents 4 0 R");
        objects.push(stream("", &"q ".repeat(saves)));
        objects
    };
    assert!(!page_hits_a_limit(&page(100)));
    assert!(page_hits_a_limit(&page(20_000)));
}
