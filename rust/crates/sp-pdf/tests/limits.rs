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

// ---- picture filters ---------------------------------------------------------------

#[test]
fn only_a_picture_is_read_through_a_picture_filter() {
    // Any stream may name a picture filter (the page's content, a font), and
    // none of the limits on pictures would be asked.
    use sp_pdf::obj::{Obj, Ref, XRef};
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
        object("/JPXDecode", b"anything"),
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

// ---- fonts --------------------------------------------------------------------------

/// A page with one line in a composite font with these entries, in the
/// encoding Identity-H or -V.
fn composite(encoding: &str, outer: &str, inner: &str) -> Vec<String> {
    let mut objects = one_page("/Contents 4 0 R /Resources << /Font << /F 5 0 R >> >>");
    objects.push(stream("", "BT /F 12 Tf 72 700 Td <00410042> Tj ET"));
    objects.push(format!(
        "<< /Type /Font /Subtype /Type0 /BaseFont /Invented /Encoding /{encoding} {outer} \
         /DescendantFonts [<< /Type /Font /Subtype /CIDFontType2 /BaseFont /Invented \
         /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> \
         /FontDescriptor << /Type /FontDescriptor /FontName /Invented /Flags 4 >> {inner} >>] >>"
    ));
    objects
}

#[test]
fn a_font_s_code_ranges_end_where_codes_do() {
    // Finishing is the test: two thousand million codes from each.
    for (encoding, outer, inner) in [
        ("Identity-H", "", "/W [0 2000000000 500]"),
        ("Identity-H", "", "/W [-2000000000 5 500]"),
        ("Identity-V", "", "/W2 [0 2000000000 -900 450 880]"),
        ("Identity-H", "/LastChar 2000000000", ""),
        ("Identity-H", "/FirstChar -2000000000", ""),
    ] {
        assert!(
            !page_hits_a_limit(&composite(encoding, outer, inner)),
            "{inner}{outer}"
        );
    }
}

#[test]
fn a_font_s_code_ranges_given_over_and_over_have_a_limit() {
    let wide = |times| format!("/W [{}]", "0 65535 500 ".repeat(times));
    let tall = |times| format!("/W2 [{}]", "0 65535 -900 450 880 ".repeat(times));
    assert!(!page_hits_a_limit(&composite("Identity-H", "", &wide(5))));
    assert!(page_hits_a_limit(&composite(
        "Identity-H",
        "",
        &wide(1_000)
    )));
    assert!(!page_hits_a_limit(&composite("Identity-V", "", &tall(5))));
    assert!(page_hits_a_limit(&composite(
        "Identity-V",
        "",
        &tall(1_000)
    )));
}

#[test]
fn one_operand_has_a_limit_on_the_objects_in_it() {
    use sp_pdf::lexer::{PARSER_MAX_OBJECTS, Parser};
    let reads = |body: String| Parser::new(body.as_bytes()).unwrap().get_obj().is_ok();
    assert!(reads(format!("[{}] ", "0 ".repeat(PARSER_MAX_OBJECTS - 1))));
    assert!(!reads(format!("[{}] ", "0 ".repeat(PARSER_MAX_OBJECTS))));
    assert!(!reads(format!("[{}] ", "[]".repeat(PARSER_MAX_OBJECTS))));
    // Each operand has its own.
    let two = format!("[{0}] [{0}] ", "0 ".repeat(PARSER_MAX_OBJECTS - 1)).into_bytes();
    let mut parser = Parser::new(&two).unwrap();
    assert!(parser.get_obj().is_ok() && parser.get_obj().is_ok());
}

#[test]
fn a_large_dictionary_keeps_its_order_and_its_values() {
    use sp_pdf::obj::{Dict, Obj};
    let mut dict = Dict::default();
    let key = |i: usize| format!("K{i}");
    for i in 0..200 {
        dict.set(&key(i), Obj::Num(i as f64));
        assert_eq!(dict.get_raw(&key(i)).and_then(Obj::num), Some(i as f64));
        assert!(!dict.has(&key(i + 1)));
    }
    dict.set(&key(7), Obj::Num(-7.0));
    assert_eq!(dict.get_raw(&key(7)).and_then(Obj::num), Some(-7.0));
    let order: Vec<&str> = dict.entries.iter().map(|(k, _)| &**k).collect();
    assert_eq!(order, (0..200).map(key).collect::<Vec<_>>());
}

struct NoState;

impl sp_pdf::ops::StateHooks for NoState {
    fn save(&mut self) {}
    fn restore(&mut self) {}
    fn transform(&mut self, _: &[sp_pdf::obj::Obj]) {}
}

#[test]
fn one_operator_s_operands_together_have_a_limit() {
    use sp_pdf::lexer::PARSER_MAX_OBJECTS;
    use sp_pdf::ops::Preprocessor;
    let reads = |arrays: usize| {
        let content = format!("[{}] ", "0 ".repeat(PARSER_MAX_OBJECTS / 4)).repeat(arrays) + "TJ";
        Preprocessor::new(content.as_bytes())
            .unwrap()
            .read(&mut NoState)
            .is_ok()
    };
    assert!(reads(1));
    assert!(reads(3));
    assert!(!reads(5));
}

#[test]
fn operands_no_operator_took_are_not_kept_without_end() {
    use sp_pdf::lexer::PARSER_MAX_OBJECTS;
    use sp_pdf::ops::Preprocessor;
    // `n` takes none, so each array is left over.
    let left = |n: usize| {
        let content = format!("[{}] n ", "0 ".repeat(PARSER_MAX_OBJECTS / 8)).repeat(n);
        let mut p = Preprocessor::new(content.as_bytes()).unwrap();
        while p.read(&mut NoState).unwrap().is_some() {}
        p.left_over()
    };
    assert_eq!(left(5), 5);
    assert!(left(100) < 8);
}

/// A document of `pages` pages with the entries `page`, at the end of
/// `levels` page-tree nodes with the entries `node`; `more` start at object 5.
fn deep(pages: usize, levels: usize, node: &str, page: &str, more: &[String]) -> Vec<u8> {
    let first = 5 + more.len();
    let kids: String = (0..pages)
        .map(|i| format!("{} 0 R ", first + levels + i))
        .collect();
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        format!("<< /Type /Pages /Kids [{kids}] /Count {pages} >>"),
        "null".into(),
        "null".into(),
    ];
    objects.extend_from_slice(more);
    for i in 1..=levels {
        let up = if i == levels {
            String::new()
        } else {
            format!("/Parent {} 0 R", first + i)
        };
        objects.push(format!("<< /Type /Pages {up} {node} >>"));
    }
    for _ in 0..pages {
        objects.push(format!("<< /Type /Page /Parent {first} 0 R {page} >>"));
    }
    pdf(&objects)
}

fn read_all(file: Vec<u8>) -> (Vec<sp_pdf::PageData>, bool) {
    let doc = sp_pdf::Document::load(file).expect("loads");
    let mut reader = doc.reader();
    let pages = (0..doc.num_pages()).map(|i| reader.page(i)).collect();
    (pages, reader.limit_hit())
}

#[test]
fn a_page_takes_its_box_from_the_nearest_node_that_has_one() {
    let view = |page, node| read_all(deep(1, 3, node, page, &[])).0[0].view;
    let outer = "/MediaBox [0 0 300 400]";
    assert_eq!(view("", outer), [0.0, 0.0, 300.0, 400.0]);
    assert_eq!(
        view("/MediaBox [0 0 100 200]", outer),
        [0.0, 0.0, 100.0, 200.0]
    );
    // One that is no box is still the nearest: the page is Letter.
    assert_eq!(view("/MediaBox [1 2]", outer), [0.0, 0.0, 612.0, 792.0]);
}

#[test]
fn a_box_at_every_level_of_a_long_tree_is_read_once() {
    // Finishing is the test: a 50,000-entry "box" at each of 998 levels.
    let long = format!("[{}]", "0 ".repeat(50_000));
    let file = deep(100, 998, "/MediaBox 5 0 R /CropBox 5 0 R", "", &[long]);
    let (pages, hit) = read_all(file);
    assert_eq!(pages.len(), 100);
    assert!(!hit);
}

#[test]
fn resources_merged_down_a_long_tree_have_a_limit() {
    let keys: String = (0..1_000).map(|i| format!("/K{i} 0 ")).collect();
    let file = |pages| {
        deep(
            pages,
            900,
            "/Resources 5 0 R",
            "",
            &[format!("<< {keys} >>")],
        )
    };
    assert!(!read_all(file(1)).1);
    assert!(read_all(file(100)).1);
}

#[test]
fn annotations_shared_by_many_pages_have_a_limit() {
    let file = |pages, n| {
        let notes = format!("[{}]", "6 0 R ".repeat(n));
        let note = "<< /Type /Annot /Subtype /Text >>".to_string();
        deep(pages, 1, "", "/Annots 5 0 R", &[notes, note])
    };
    assert!(!read_all(file(10, 100)).1);
    assert!(read_all(file(300, 20_000)).1);
}

#[test]
fn inline_images_have_a_limit() {
    let page = |n: usize| {
        let mut objects = one_page("/Contents 4 0 R");
        let images: String = (0..n)
            .map(|i| format!("BI /W 2 /H 2 /BPC 8 /CS /G ID {i:08} EI\n"))
            .collect();
        objects.push(stream("", &images));
        objects
    };
    assert!(!page_hits_a_limit(&page(1_000)));
    assert!(page_hits_a_limit(&page(400_000)));
}

#[test]
fn inline_images_are_charged_for_what_their_dictionaries_hold() {
    let page = |entries: &str, n: usize| {
        let mut objects = one_page("/Contents 4 0 R");
        let images: String = (0..n)
            .map(|i| format!("BI /W 2 /H 2 /BPC 8 /CS /G {entries} ID {i:08} EI\n"))
            .collect();
        objects.push(stream("", &images));
        objects
    };
    let keys: String = (0..1_000).map(|i| format!("/K{i} 0 ")).collect();
    let list = format!("/K [{}]", "0 ".repeat(1_000));
    for entries in [keys, list] {
        assert!(!page_hits_a_limit(&page(&entries, 10)));
        assert!(page_hits_a_limit(&page(&entries, 2_000)));
    }
}

#[test]
fn reading_stops_when_its_time_is_up() {
    let mut objects = one_page(
        "/Contents 4 0 R /Resources << /Font << /F << /Type /Font /Subtype /Type1 \
         /BaseFont /Courier >> >> >>",
    );
    objects.push(stream("", "BT /F 12 Tf 72 700 Td (A) Tj ET"));
    let read = |limit| {
        let doc = sp_pdf::Document::load(pdf(&objects)).expect("loads");
        let mut reader = doc.reader_within(limit);
        (reader.page(0).items.len(), reader.limit_hit())
    };
    assert_eq!(read(sp_pdf::obj::READ_TIME), (1, false));
    assert_eq!(read(std::time::Duration::ZERO), (0, true));
}

// ---- what streams decode to ---------------------------------------------------------

/// `data` then `pad` spaces, run-length encoded: a byte of it for 64 of pad.
fn run_length(data: &[u8], pad: usize) -> Vec<u8> {
    let mut out = Vec::new();
    for chunk in data.chunks(128) {
        out.push(u8::try_from(chunk.len() - 1).unwrap());
        out.extend(chunk);
    }
    out.extend([129, b' '].repeat(pad.div_ceil(128)));
    out.push(128);
    out
}

fn flate(data: &[u8], pad: usize) -> Vec<u8> {
    let data = [data, &b" ".repeat(pad)].concat();
    miniz_oxide::deflate::compress_to_vec_zlib(&data, 1)
}

/// LZW: every code a byte, then spaces as ever longer runs of them.
fn lzw(data: &[u8], pad: usize) -> Vec<u8> {
    let (mut out, mut held, mut bits) = (Vec::new(), 0u32, 0);
    let mut size = 258;
    let mut emit = |code: u32, size: usize| {
        let width = match size + 1 {
            2048.. => 12,
            1024.. => 11,
            512.. => 10,
            _ => 9,
        };
        held = (held << width) | code;
        bits += width;
        while bits >= 8 {
            bits -= 8;
            out.push((held >> bits) as u8);
            held &= (1 << bits) - 1;
        }
    };
    emit(256, size);
    for (i, &b) in data.iter().enumerate() {
        emit(u32::from(b), size);
        size += usize::from(i > 0);
    }
    let mut left = pad;
    while left > 0 {
        emit(256, size);
        size = 258;
        emit(u32::from(b' '), size);
        let mut run = 1;
        left = left.saturating_sub(1);
        while left > 0 && size < 4000 {
            emit(size as u32, size);
            size += 1;
            run += 1;
            left = left.saturating_sub(run);
        }
    }
    emit(257, size);
    emit(0, 4000);
    out
}

/// ASCII85: four bytes as five letters, then zeros as a `z` for four.
fn ascii85(data: &[u8], pad: usize) -> Vec<u8> {
    let mut out = Vec::new();
    for chunk in data.chunks(4) {
        let mut four = [b' '; 4];
        four[..chunk.len()].copy_from_slice(chunk);
        let n = u32::from_be_bytes(four);
        out.extend((0..5).rev().map(|i| b'!' + (n / 85u32.pow(i) % 85) as u8));
    }
    out.extend(b"z".repeat(pad.div_ceil(4)));
    out.extend(b"~>");
    out
}

type Encode = fn(&[u8], usize) -> Vec<u8>;
const ENCODED: [(&str, Encode); 4] = [
    ("RunLengthDecode", run_length),
    ("FlateDecode", flate),
    ("LZWDecode", lzw),
    ("ASCII85Decode", ascii85),
];

fn bytes_stream(dict: &str, body: &[u8]) -> Vec<u8> {
    [
        format!("<< {dict} /Length {} >>stream\n", body.len()).as_bytes(),
        body,
        b"\nendstream",
    ]
    .concat()
}

/// A one-page PDF whose content stream (object 6) is in an object stream's
/// company: the page (3), its font (5) and its tree (2) are inside object
/// stream 4, padded to `pad`; the cross-reference stream (7) is padded to
/// `xref_pad` and lists `extra` objects more.
fn object_stream_pdf(
    (filter, encode): (&str, Encode),
    pad: usize,
    xref_pad: usize,
    extra: usize,
) -> Vec<u8> {
    let inside = [
        (2, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string()),
        (
            3,
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 6 0 R \
             /Resources << /Font << /F 5 0 R >> >> >>"
                .into(),
        ),
        (
            5,
            "<< /Type /Font /Subtype /Type1 /BaseFont /Courier >>".into(),
        ),
    ];
    let (mut head, mut body) = (String::new(), String::new());
    for (n, o) in &inside {
        head += &format!("{n} {} ", body.len());
        body += &format!("{o} ");
    }
    let dict = format!("/Type /ObjStm /N 3 /First {} /Filter /{filter}", head.len());
    let objects = [
        (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
        (
            4,
            bytes_stream(&dict, &encode(format!("{head}{body}").as_bytes(), pad)),
        ),
        (
            6,
            stream("", "BT /F 12 Tf 72 700 Td (Hello) Tj ET").into_bytes(),
        ),
    ];
    let mut out = b"%PDF-1.5\n".to_vec();
    let mut rows = [[0u8; 7]; 8];
    for (n, o) in &objects {
        rows[*n][0] = 1;
        rows[*n][1..5].copy_from_slice(&u32::try_from(out.len()).unwrap().to_be_bytes());
        out.extend(format!("{n} 0 obj\n").into_bytes());
        out.extend(o);
        out.extend(b"\nendobj\n");
    }
    for (i, (n, _)) in inside.iter().enumerate() {
        rows[*n] = [2, 0, 0, 0, 4, 0, u8::try_from(i).unwrap()];
    }
    let at = out.len();
    let mut table = rows.concat();
    for _ in 0..extra {
        table.extend([1, 0, 0, 0, 9, 0, 0]);
    }
    let dict = format!(
        "/Type /XRef /Size {} /W [1 4 2] /Root 1 0 R /Filter /{filter}",
        8 + extra
    );
    out.extend(b"7 0 obj\n");
    out.extend(bytes_stream(&dict, &encode(&table, xref_pad)));
    out.extend(format!("\nendobj\nstartxref\n{at}\n%%EOF\n").into_bytes());
    out
}

/// The words a document's first page reads, and whether a limit was hit.
/// None if it does not open.
fn opens(file: Vec<u8>) -> Option<(String, bool)> {
    let doc = sp_pdf::Document::load(file).ok()?;
    let mut reader = doc.reader();
    let page = reader.page(0);
    let words = page.items.iter().map(|i| i.str.as_str()).collect();
    Some((words, reader.limit_hit()))
}

#[test]
fn an_object_stream_has_a_limit() {
    use hayro_syntax::limits::MAX_OWN_STREAM;
    for how in ENCODED {
        let hello = Some(("Hello".to_string(), false));
        assert_eq!(opens(object_stream_pdf(how, 0, 0, 0)), hello, "{}", how.0);
        assert_eq!(
            opens(object_stream_pdf(how, 1 << 20, 0, 0)),
            hello,
            "{}",
            how.0
        );
        // Its objects are the page tree, so without them there is no document.
        let past = object_stream_pdf(how, MAX_OWN_STREAM + 1, 0, 0);
        assert!(past.len() < MAX_OWN_STREAM / 3, "{}", past.len());
        assert_eq!(opens(past), None, "{}", how.0);
        assert!(hayro_syntax::limits::hit(), "{}", how.0);
    }
}

#[test]
fn a_cross_reference_stream_has_a_limit() {
    use hayro_syntax::limits::MAX_OWN_STREAM;
    for how in ENCODED {
        // Past it the file is searched for its objects, which finds them.
        let past = object_stream_pdf(how, 0, MAX_OWN_STREAM + 1, 0);
        assert_eq!(opens(past), Some(("Hello".into(), true)), "{}", how.0);
    }
}

#[test]
fn a_cross_reference_stream_lists_only_so_many_objects() {
    use hayro_syntax::limits::MAX_OBJECTS;
    let how = ENCODED[1];
    let hello = |hit| Some(("Hello".to_string(), hit));
    assert_eq!(opens(object_stream_pdf(how, 0, 0, 1000)), hello(false));
    assert_eq!(
        opens(object_stream_pdf(how, 0, 0, MAX_OBJECTS + 1)),
        hello(true)
    );
}

/// A one-page document with `n` of this object stream in it and no
/// cross-reference table, so the file is searched and every one is decoded.
fn searched(n: usize, object_stream: &[u8]) -> Vec<u8> {
    let mut out = b"%PDF-1.5\n".to_vec();
    for i in 0..n {
        out.extend(format!("{} 0 obj\n", 100 + i).into_bytes());
        out.extend(object_stream);
        out.extend(b"\nendobj\n");
    }
    out.extend(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
    out.extend(b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n");
    out.extend(b"3 0 obj\n<< /Type /Page /Parent 2 0 R >>\nendobj\n");
    out.extend(b"trailer\n<< /Root 1 0 R >>\n");
    out
}

#[test]
fn a_document_s_object_streams_have_a_limit_between_them() {
    use hayro_syntax::limits::MAX_OWN_STREAM;
    let hit = |n, dict: &str, body: &[u8]| {
        let dict = format!("/Type /ObjStm /N 0 /First 0 {dict}");
        opens(searched(n, &bytes_stream(&dict, body)))
            .expect("opens")
            .1
    };
    let nearly = MAX_OWN_STREAM - (1 << 20);
    let run = "/Filter /RunLengthDecode";
    assert!(!hit(1, run, &run_length(b"", nearly)));
    assert!(hit(6, run, &run_length(b"", nearly)));
    // With next to none of it left.
    let exactly = "/Filter /FlateDecode";
    assert!(hit(5, exactly, &flate(b"", MAX_OWN_STREAM - 1)));
    // What is thrown away at the end counts: a last filter that stops at
    // once, and rows longer than the data.
    let hex = "/Filter [/RunLengthDecode /ASCIIHexDecode]";
    assert!(!hit(1, hex, &run_length(b">", nearly)));
    assert!(hit(6, hex, &run_length(b">", nearly)));
    let rows = "/Filter /FlateDecode /DecodeParms << /Predictor 15 /Columns 2000000000 >>";
    assert!(hit(6, rows, &flate(b"", nearly)));
    // So does what was decoded before it failed.
    let bad = "/Filter [/RunLengthDecode /LZWDecode]";
    assert!(hit(6, bad, &run_length(&[0xff; 64], nearly)));
}

#[test]
fn an_object_stream_lists_only_so_many_objects() {
    let file = |n: usize| {
        let body = miniz_oxide::deflate::compress_to_vec_zlib(&b"0 0 ".repeat(n), 1);
        let dict = format!("/Type /ObjStm /N {n} /First 0 /Filter /FlateDecode");
        searched(1, &bytes_stream(&dict, &body))
    };
    assert!(!opens(file(10_000)).expect("opens").1);
    assert!(opens(file(12_000_000)).expect("opens").1);
}

#[test]
fn searching_a_file_for_its_objects_stops_when_its_time_is_up() {
    let file = || searched(1, &bytes_stream("/Type /ObjStm /N 0 /First 0", b""));
    assert!(!opens(file()).expect("opens").1);
    hayro_syntax::limits::set_search_time(std::time::Duration::ZERO);
    assert!(opens(file()).is_none());
    assert!(hayro_syntax::limits::hit());
}

#[test]
fn a_page_pays_for_what_its_streams_decode_to_on_the_way() {
    let page = |times: usize| {
        let mut objects: Vec<Vec<u8>> =
            one_page(&format!("/Contents [{}]", "4 0 R ".repeat(times)))
                .into_iter()
                .map(String::into_bytes)
                .collect();
        objects.push(bytes_stream(
            "/Filter [/RunLengthDecode /ASCIIHexDecode]",
            &run_length(b">", 32 << 20),
        ));
        pdf(&objects)
    };
    assert!(!opens(page(2)).expect("opens").1);
    assert!(opens(page(20)).expect("opens").1);
}

#[test]
fn one_stream_has_a_limit() {
    use hayro_syntax::limits::MAX_STREAM;
    let page = |pad: usize| {
        let mut objects: Vec<Vec<u8>> = one_page(
            "/Contents 4 0 R /Resources << /Font << /F << /Type /Font /Subtype /Type1 \
             /BaseFont /Courier >> >> >>",
        )
        .into_iter()
        .map(String::into_bytes)
        .collect();
        let text = run_length(b"BT /F 12 Tf 72 700 Td (Hello) Tj ET", pad);
        objects.push(bytes_stream("/Filter /RunLengthDecode", &text));
        pdf(&objects)
    };
    assert_eq!(opens(page(1 << 20)), Some(("Hello".into(), false)));
    assert_eq!(opens(page(MAX_STREAM + 1)), Some((String::new(), true)));
}

#[test]
fn a_predictor_s_row_is_no_longer_than_its_data() {
    // Finishing is the test: a row of two thousand million bytes, for five.
    let columns = "/DecodeParms << /Predictor 15 /Columns 2000000000 >>";
    let body = flate(b"\x00BT E", 0);
    let mut objects: Vec<Vec<u8>> = one_page("/Contents 4 0 R")
        .into_iter()
        .map(String::into_bytes)
        .collect();
    objects.push(bytes_stream(
        &format!("/Filter /FlateDecode {columns}"),
        &body,
    ));
    assert_eq!(opens(pdf(&objects)), Some((String::new(), false)));
}

#[test]
fn a_page_pays_for_a_stream_that_fails_to_decode() {
    let page = |filter: &str, body: &[u8], times: usize| {
        let entries = format!("/Contents [{}]", "4 0 R ".repeat(times));
        let mut objects: Vec<Vec<u8>> = one_page(&entries)
            .into_iter()
            .map(String::into_bytes)
            .collect();
        objects.push(bytes_stream(&format!("/Filter /{filter}"), body));
        opens(pdf(&objects)).expect("opens").1
    };
    // No end mark.
    let mut runs = run_length(b"", 32 << 20);
    runs.pop();
    // Then a code the table has not got to.
    let mut codes = lzw(b"", 32 << 20);
    codes.truncate(codes.len() - 4);
    codes.extend([0xff; 64]);
    for (filter, body) in [("RunLengthDecode", runs), ("LZWDecode", codes)] {
        assert!(!page(filter, &body, 2), "{filter}");
        assert!(page(filter, &body, 40), "{filter}");
    }
}
