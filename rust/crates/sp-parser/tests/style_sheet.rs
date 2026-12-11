//! The learned style sheet and page frame (increment 1 of
//! docs/superpowers/specs/2026-12-10-learned-style-sheet-design.md): report
//! only. Two promises:
//!   - asking for it changes nothing: `parse_with_paragraphs` hands back
//!     exactly what `parse_lines` does;
//!   - it reads the page the way an app laid it out: a column by its left
//!     edge, a centered name by its middle, a transition by its right edge,
//!     and the page's furniture by where it recurs.

mod common;

use sp_model::{ElementType, RawLine, TextBlock};
use sp_parser::Paragraphs;
use sp_parser::style_sheet::{Anchor, StyleSheet, learn};

#[test]
fn asking_for_the_paragraphs_changes_no_parse() {
    for fixture in ["screenplay", "torture", "field-station", "images"] {
        let doc = common::extract(fixture);
        let plain = sp_parser::parse_lines(&doc.lines, &doc.images);
        let (with, paragraphs) = sp_parser::parse_with_paragraphs(&doc.lines, &doc.images);
        assert_eq!(
            serde_json::to_value(&plain).unwrap(),
            serde_json::to_value(&with).unwrap(),
            "{fixture}"
        );
        assert_eq!(paragraphs.blocks.len(), paragraphs.roles.len(), "{fixture}");
        assert_eq!(
            paragraphs.blocks.len(),
            paragraphs.title_page.len(),
            "{fixture}"
        );
    }
}

fn field_station() -> StyleSheet {
    let doc = common::extract("field-station");
    let (_, paragraphs) = sp_parser::parse_with_paragraphs(&doc.lines, &doc.images);
    learn(&paragraphs)
}

#[test]
fn field_station_s_three_columns_are_three_pure_styles() {
    let sheet = field_station();
    let find = |x: f64, caps: bool| {
        sheet
            .styles
            .iter()
            .find(|s| s.look.anchor == Anchor::Left(x) && s.look.caps == caps)
            .unwrap_or_else(|| panic!("no style at {x} (caps {caps}):\n{}", sheet.report()))
    };
    for (x, caps, role) in [
        (17.6, false, ElementType::Action),
        (29.4, false, ElementType::Dialogue),
        (43.5, true, ElementType::Character),
    ] {
        let s = find(x, caps);
        assert!(s.members > 100, "{x}: {}", s.members);
        assert_eq!(s.roles, vec![(role, s.members)], "{x}");
    }
    // A cue is followed by its speech, every time but one.
    let cue = sheet
        .styles
        .iter()
        .position(|s| s.look.anchor == Anchor::Left(43.5))
        .unwrap();
    let speech = sheet
        .styles
        .iter()
        .position(|s| s.look.anchor == Anchor::Left(29.4))
        .unwrap();
    assert_eq!(sheet.styles[cue].next.map(|n| n.0), Some(speech));
    assert!(sheet.agreement() > 0.99, "{}", sheet.agreement());
}

#[test]
fn field_station_s_frame_is_its_page_numbers_and_its_spacing() {
    let f = field_station().frame;
    assert_eq!((f.pitch, f.blank_line), (Some(12.0), Some(24.0)));
    assert_eq!((f.text_left, f.edge_spread), (17.6, 0.0));
    assert_eq!(f.zones.len(), 1, "{:?}", f.zones);
    let z = &f.zones[0];
    assert!(z.top);
    assert_eq!(z.shape, "#.");
    assert_eq!(z.pages, 17);
    assert_eq!(z.roles, vec![(ElementType::PageNumber, 17)]);
}

// ---- Hand-built pages ------------------------------------------------------

fn line(text: &str, left: f64, y: f64, page: u32) -> RawLine {
    // Courier 12 on Letter: 1.176% of the page per character.
    #[allow(clippy::cast_precision_loss)]
    let right = left + text.chars().count() as f64 * 1.176;
    RawLine {
        text: text.to_owned(),
        indent: left.round(),
        y,
        page_num: page,
        styled: None,
        dual_right: None,
        fonts: None,
        fmt: None,
        placed: false,
        edges: Some((left, right)),
    }
}

/// A line of `text` centered on `mid`.
fn centered(text: &str, mid: f64, y: f64, page: u32) -> RawLine {
    #[allow(clippy::cast_precision_loss)]
    let half = text.chars().count() as f64 * 1.176 / 2.0;
    line(text, mid - half, y, page)
}

/// A line of `text` ending at `right`.
fn set_right(text: &str, right: f64, y: f64, page: u32) -> RawLine {
    #[allow(clippy::cast_precision_loss)]
    let w = text.chars().count() as f64 * 1.176;
    line(text, right - w, y, page)
}

fn block(lines: Vec<RawLine>) -> TextBlock {
    TextBlock {
        text: lines
            .iter()
            .map(|l| l.text.as_str())
            .collect::<Vec<_>>()
            .join(" "),
        styled_text: None,
        fmt: None,
        dual_right: None,
        indent: lines[0].indent,
        min_indent: lines[0].indent,
        max_indent: lines[0].indent,
        page_num: lines[0].page_num,
        y_position: lines[0].y,
        lines,
    }
}

const ACTION: [&str; 4] = [
    "The kettle ticks as it cools on the stove.",
    "Rain on the roof.",
    "She counts the jars along the shelf, twice, and frowns at the gap.",
    "Nothing moves.",
];
const SPEECH: [&str; 3] = [
    "You said the boat would come back.",
    "It will.",
    "Then why is the light still out on the point?",
];
const NAMES: [&str; 5] = ["ODA", "TOMASZ", "WREN", "BELLAMY", "INGRID SAUL"];
const TRANSITIONS: [&str; 4] = ["CUT TO:", "FADE OUT.", "DISSOLVE TO:", "SMASH CUT TO:"];

/// Pages of action, a centered cue, a two-line speech, and now and then a
/// transition set right, each page under a page number set apart at the
/// top. Every role the parser gives is `Action`: the sheet is learned from
/// the page, never from the roles.
fn pages(n: u32) -> Paragraphs {
    let mut blocks = Vec::new();
    let mut k = 0usize;
    for page in 1..=n {
        blocks.push(block(vec![line(&format!("{page}."), 85.0, 760.0, page)]));
        let mut y = 720.0;
        for _ in 0..4 {
            blocks.push(block(vec![line(ACTION[k % 4], 17.6, y, page)]));
            y -= 24.0;
            blocks.push(block(vec![centered(NAMES[k % 5], 52.9, y, page)]));
            y -= 12.0;
            blocks.push(block(vec![
                line(SPEECH[k % 3], 29.4, y, page),
                line("and the tide is turning.", 29.4, y - 12.0, page),
            ]));
            y -= 36.0;
            if k % 3 == 2 {
                blocks.push(block(vec![set_right(TRANSITIONS[k % 4], 88.2, y, page)]));
                y -= 24.0;
            }
            k += 1;
        }
    }
    let n = blocks.len();
    Paragraphs {
        blocks,
        roles: vec![ElementType::Action; n],
        title_page: vec![false; n],
    }
}

fn style_of<'a>(
    sheet: &'a StyleSheet,
    p: &Paragraphs,
    text: &str,
) -> &'a sp_parser::style_sheet::Style {
    let i = p
        .blocks
        .iter()
        .position(|b| b.text == text)
        .unwrap_or_else(|| panic!("no paragraph {text:?}"));
    &sheet.styles[sheet.assignment[i].expect("a body paragraph has a style")]
}

#[test]
fn centered_names_of_every_length_are_one_style() {
    let p = pages(6);
    let sheet = learn(&p);
    let s = style_of(&sheet, &p, "ODA");
    assert!(matches!(s.look.anchor, Anchor::Centered(_)), "{:?}", s.look);
    for name in NAMES {
        assert!(
            std::ptr::eq(style_of(&sheet, &p, name), s),
            "{name}:\n{}",
            sheet.report()
        );
    }
    assert_eq!(s.members, 24);
}

#[test]
fn a_column_is_read_by_its_left_edge_whatever_its_lines_line_up_with() {
    let p = pages(6);
    let sheet = learn(&p);
    for text in ACTION {
        assert_eq!(
            style_of(&sheet, &p, text).look.anchor,
            Anchor::Left(17.6),
            "{text}"
        );
    }
    for text in SPEECH {
        let text = format!("{text} and the tide is turning.");
        assert_eq!(
            style_of(&sheet, &p, &text).look.anchor,
            Anchor::Left(29.4),
            "{text}"
        );
    }
}

#[test]
fn transitions_set_right_share_their_right_edge() {
    let p = pages(6);
    let sheet = learn(&p);
    let s = style_of(&sheet, &p, "CUT TO:");
    assert!(matches!(s.look.anchor, Anchor::Right(_)), "{:?}", s.look);
    for t in TRANSITIONS {
        assert!(std::ptr::eq(style_of(&sheet, &p, t), s), "{t}");
    }
    assert!(s.to_share > 0.7);
}

#[test]
fn a_page_number_set_apart_is_frame_and_a_cue_opening_the_page_is_not() {
    let mut p = pages(6);
    // The same name opening every page, on the text's first line.
    for page in 1..=6u32 {
        let at = p
            .blocks
            .iter()
            .position(|b| b.page_num == page && b.lines[0].y == 720.0)
            .unwrap();
        p.blocks[at] = block(vec![centered("WREN", 52.9, 720.0, page)]);
    }
    let sheet = learn(&p);
    let zones: Vec<&str> = sheet.frame.zones.iter().map(|z| z.shape.as_str()).collect();
    assert_eq!(zones, vec!["#."]);
    assert_eq!(sheet.frame.zones[0].pages, 6);
    assert_eq!(
        (sheet.frame.pitch, sheet.frame.blank_line),
        (Some(12.0), Some(24.0))
    );
}

#[test]
fn the_title_page_is_left_out() {
    let mut p = pages(3);
    p.blocks.insert(
        0,
        block(vec![centered("THE LIGHT ON THE POINT", 50.0, 500.0, 1)]),
    );
    p.roles.insert(0, ElementType::Action);
    p.title_page.insert(0, true);
    let sheet = learn(&p);
    assert_eq!(sheet.assignment[0], None);
    assert_eq!(sheet.paragraphs, p.blocks.len() - 1);
}

#[test]
fn the_roles_are_tallied_per_style_not_used_to_build_it() {
    let mut p = pages(6);
    for (i, b) in p.blocks.iter().enumerate() {
        if NAMES.contains(&b.text.as_str()) {
            p.roles[i] = if b.text == "ODA" {
                ElementType::PageNumber
            } else {
                ElementType::Character
            };
        }
    }
    let sheet = learn(&p);
    let s = style_of(&sheet, &p, "ODA");
    assert_eq!(
        s.roles,
        vec![(ElementType::Character, 19), (ElementType::PageNumber, 5)]
    );
    assert!(s.mixed());
    assert!(sheet.report().contains("MIXED"));
}
