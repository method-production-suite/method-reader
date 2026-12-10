//! Measured alignment (registry #21): which lines were centered on the
//! page. Every script here is invented; the edges are the ones a Letter
//! page set in Courier 12 gives (action margin 17.5%, right margin 86%).

use sp_model::{Align, ElementType, Fmt, RawLine, ScreenplayElement, SizeStep};
use sp_parser::parse_lines;

/// One line at its edges (percent of page width), the indent read off the
/// left edge as extraction does.
fn line(text: &str, left: f64, right: f64, y: f64) -> RawLine {
    RawLine {
        text: text.to_owned(),
        indent: left.round(),
        y,
        page_num: 1,
        styled: None,
        dual_right: None,
        fonts: None,
        fmt: None,
        placed: false,
        edges: Some((left, right)),
    }
}

/// A scene with enough action at the margin, and enough speech at its
/// column, for the pass to learn the page from; `body` goes after it.
fn script(body: Vec<RawLine>) -> Vec<RawLine> {
    let mut lines = vec![line("INT. TIDE STATION - NIGHT", 17.5, 41.0, 740.0)];
    let mut y = 716.0;
    for _ in 0..12 {
        lines.push(line(
            "Rain needles the windows of the old tide",
            17.5,
            86.0,
            y,
        ));
        lines.push(line("station while the gauges tick.", 17.5, 60.0, y - 12.0));
        y -= 36.0;
        lines.push(line("MARA", 41.0, 45.7, y));
        lines.push(line(
            "The water keeps its own clock out",
            29.5,
            70.0,
            y - 12.0,
        ));
        lines.push(line("here.", 29.5, 33.0, y - 24.0));
        y -= 48.0;
    }
    // The body sits on the next page so the y order stays simple.
    lines.extend(body.into_iter().map(|mut l| {
        l.page_num = 2;
        l
    }));
    lines
}

fn elements(body: Vec<RawLine>) -> Vec<ScreenplayElement> {
    parse_lines(&script(body), &[])
        .elements
        .into_iter()
        .filter(|e| e.page_num == 2)
        .collect()
}

fn find<'a>(els: &'a [ScreenplayElement], text: &str) -> &'a ScreenplayElement {
    els.iter()
        .find(|e| e.text == text)
        .unwrap_or_else(|| panic!("no element {text:?} in {els:#?}"))
}

#[test]
fn a_short_centered_card_is_centered_even_where_cues_start() {
    let els = elements(vec![
        line("A counter appears over her head:", 17.5, 56.0, 700.0),
        // Starts within a point of the cue column, which is exactly where a
        // centered card of this length lands on a Letter page.
        line("SUBSCRIBERS: 40K", 41.2, 62.6, 676.0),
        line("She does not look up.", 17.5, 50.0, 652.0),
    ]);
    let card = find(&els, "SUBSCRIBERS: 40K");
    assert_eq!(card.kind, ElementType::Action);
    assert_eq!(card.align, Some(Align::Center));
    assert_eq!(find(&els, "She does not look up.").align, None);
}

#[test]
fn a_mixed_case_centered_message_is_centered() {
    let els = elements(vec![line("See you at the pier", 37.0, 66.6, 700.0)]);
    assert_eq!(find(&els, "See you at the pier").align, Some(Align::Center));
}

#[test]
fn a_wide_centered_headline_may_run_past_the_learned_right_margin() {
    let els = elements(vec![line(
        "Harbor Board Votes to Close the Old Tide Station by Spring",
        19.6,
        86.3,
        700.0,
    )]);
    assert_eq!(
        find(
            &els,
            "Harbor Board Votes to Close the Old Tide Station by Spring"
        )
        .align,
        Some(Align::Center)
    );
}

#[test]
fn full_width_action_is_not_centered() {
    let els = elements(vec![line(
        "Rain needles the windows of the old tide",
        17.5,
        86.0,
        700.0,
    )]);
    assert_eq!(
        find(&els, "Rain needles the windows of the old tide").align,
        None
    );
}

#[test]
fn a_line_at_the_speech_column_is_not_centered() {
    // Its middle is close to the page's, but it starts where every speech
    // does: a speech line misread as action, not a centered one.
    let els = elements(vec![
        line("She turns away.", 17.5, 38.0, 712.0),
        line("The water keeps its own clock out", 29.5, 72.0, 688.0),
    ]);
    let e = find(&els, "The water keeps its own clock out");
    assert_eq!(e.align, None);
}

#[test]
fn lines_sharing_a_left_edge_are_a_column_not_centered_text() {
    let els = elements(vec![
        line("one: the gauge", 30.5, 73.0, 700.0),
        line("two: the bell", 30.5, 73.0, 688.0),
    ]);
    assert!(els.iter().all(|e| e.align.is_none()), "{els:#?}");
}

#[test]
fn a_cue_with_a_speech_under_it_is_never_centered() {
    let els = elements(vec![
        line("JUNE", 47.0, 56.5, 700.0),
        line("Who wound the clock?", 29.5, 52.0, 688.0),
    ]);
    let cue = find(&els, "JUNE");
    assert_eq!(cue.kind, ElementType::Character);
    assert_eq!(cue.align, None);
}

#[test]
fn a_capitalized_sign_with_nothing_said_under_it_is_centered() {
    let els = elements(vec![
        line("Above the door, a neon sign:", 17.5, 52.0, 700.0),
        line("OPEN LATE", 46.0, 57.8, 676.0),
        line("It buzzes.", 17.5, 30.0, 652.0),
    ]);
    assert_eq!(find(&els, "OPEN LATE").align, Some(Align::Center));
}

#[test]
fn a_centered_card_in_another_size_ends_the_speech_above_it() {
    let mut card = line("STEP 1: LISTEN", 41.0, 62.8, 676.0);
    card.fmt = Some(Fmt {
        family: None,
        size: Some(SizeStep::MuchLarger),
    });
    let els = elements(vec![
        line("MARA (V.O.)", 41.0, 52.8, 712.0),
        line("First, the sounds.", 29.5, 50.0, 700.0),
        card,
    ]);
    let card = find(&els, "STEP 1: LISTEN");
    assert_eq!(card.kind, ElementType::Action);
    assert_eq!(card.character, None);
    assert_eq!(card.align, Some(Align::Center));
}

#[test]
fn text_fountain_cannot_center_is_left_alone() {
    let els = elements(vec![line("<3 from the pier", 38.0, 67.6, 700.0)]);
    assert_eq!(find(&els, "<3 from the pier").align, None);
}

#[test]
fn a_script_too_short_to_learn_from_marks_nothing() {
    let lines = vec![
        line("INT. TIDE STATION - NIGHT", 17.5, 41.0, 740.0),
        line("See you at the pier", 37.0, 66.6, 700.0),
    ];
    assert!(
        parse_lines(&lines, &[])
            .elements
            .iter()
            .all(|e| e.align.is_none())
    );
}
