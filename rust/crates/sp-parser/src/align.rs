//! Measured alignment (registry #21): which action blocks were CENTERED on
//! the page.
//!
//! Classification reads a line by where it starts (its indent band), which
//! cannot see centering: a centered card starts wherever its length puts it,
//! often inside the cue band. This pass reads both edges of every line and
//! learns the script's own text block from its action, so "centered" means
//! centered on THIS script's text block, not on a fixed fraction of the page.
//!
//! It only ever marks action (and a cue with nothing said under it, which
//! the serializer demotes to action). A cue, a speech or a parenthetical keeps its
//! type and gets no alignment: their place on the page is the format's, and
//! the renderers already know it.
//!
//! The rules, each with the misread it prevents:
//!   - the line's midpoint sits within `MID_TOLERANCE` of the text block's
//!     (the measure itself);
//!   - it starts right of the action margin (a full action line is
//!     "centered" trivially). Only the LEFT edge is held: a wide centered
//!     headline may run past the right margin the text block was learned
//!     with;
//!   - it does not start exactly at the column the script sets speech at (a
//!     wrapped speech line misread as action spans its column, whose middle
//!     is close to the page's). Only that column: a centered card that
//!     happens to start where cues do is common ("SUBSCRIBERS: 40K" on a
//!     Letter page starts within a point of the cue column);
//!   - a block of several lines is centered only when its lines start at
//!     DIFFERENT places (lines that share a left edge are a column, whatever
//!     their middles do);
//!   - the text holds no `<` or `>`, which Fountain's centered syntax would
//!     eat.

use sp_model::{Align, ElementType, RawLine, ScreenplayElement, TextBlock};

/// How far (percent of page width) a midpoint may sit from the text block's
/// and still be centered. Typed centering lands within a character's width
/// (1.2% at Courier 12 on Letter); this allows for a generator that centers
/// on the page rather than the text block, which is 2.9% away on Letter.
const MID_TOLERANCE: f64 = 3.5;
/// How far right of the action margin a centered line must start.
const MARGIN_CLEARANCE: f64 = 1.5;
/// Left edges this close (percent) are the same column when learning the
/// action margin.
const SAME_COLUMN: f64 = 1.5;
/// A line starting this close (percent) to the speech column starts AT it.
/// Generators set speech within a tenth of a point of its column; a
/// centered line is off by chance, and a Courier character is 1.2% wide.
const AT_SPEECH_COLUMN: f64 = 0.6;
/// Fewer action lines than this and the text block is not learned; nothing
/// is marked.
const MIN_ACTION_LINES: usize = 20;
/// A speech column is one at least this many speech lines start at.
const MIN_COLUMN_LINES: usize = 5;

/// The script's text block, learned from its action.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextArea {
    pub left: f64,
    pub right: f64,
}

impl TextArea {
    fn middle(&self) -> f64 {
        (self.left + self.right) / 2.0
    }
}

/// Mark the centered action blocks. `blocks[i]` must pair with
/// `elements[i]`, as it does until the first pass that changes the element
/// count (see `parse_lines`).
pub fn stamp_alignment(elements: &mut [ScreenplayElement], blocks: &[TextBlock]) {
    debug_assert_eq!(elements.len(), blocks.len());
    let pairs = || {
        elements
            .iter()
            .zip(blocks)
            .filter(|(el, _)| !el.is_title_page)
    };

    let action: Vec<(f64, f64)> = pairs()
        .filter(|(el, _)| el.kind == ElementType::Action)
        .flat_map(|(_, b)| b.lines.iter().filter_map(|l| l.edges))
        .collect();
    let Some(area) = learn_text_area(&action) else {
        return;
    };
    let speech: Vec<f64> = pairs()
        .filter(|(el, _)| el.kind == ElementType::Dialogue)
        .flat_map(|(_, b)| b.lines.iter().filter_map(|l| l.edges.map(|e| e.0)))
        .collect();
    let columns = speech_columns(&speech);

    let eligible: Vec<bool> = (0..elements.len())
        .map(|i| !elements[i].is_title_page && reads_as_action(elements, i))
        .collect();
    for ((el, block), eligible) in elements.iter_mut().zip(blocks).zip(eligible) {
        if eligible && is_centered(&block.lines, &el.text, area, &columns) {
            el.align = Some(Align::Center);
        } else if is_card_in_speech(el) && is_centered(&block.lines, &el.text, area, &columns) {
            // A title card set in another size or face, centered, right
            // after a speech: the classifier read it as the speech going on,
            // because it lands in the speech band. It ends the speech.
            el.kind = ElementType::Action;
            el.character = None;
            el.align = Some(Align::Center);
        }
    }
}

/// A "speech" line in another face or size: the only kind of dialogue this
/// pass will move out of a speech, and only if it is also centered. A
/// speech's own lines are set at its column, which `is_centered` refuses.
fn is_card_in_speech(el: &ScreenplayElement) -> bool {
    el.kind == ElementType::Dialogue && !el.is_title_page && el.fmt.is_some()
}

/// Action, or a cue nothing is said under: the serializer demotes that to
/// action, and it is exactly what a centered sign or logo set in capitals
/// at the cue's indent classifies as.
fn reads_as_action(elements: &[ScreenplayElement], i: usize) -> bool {
    match elements[i].kind {
        ElementType::Action => true,
        ElementType::Character => !elements[i + 1..]
            .iter()
            .find(|e| e.kind != ElementType::PageNumber)
            .is_some_and(|e| matches!(e.kind, ElementType::Dialogue | ElementType::Parenthetical)),
        _ => false,
    }
}

/// The action margin (the commonest left edge) and the right margin (the
/// edge long action lines reach: the 90th percentile of the right edges of
/// lines that start at the margin, so one overlong line cannot widen it).
pub fn learn_text_area(action: &[(f64, f64)]) -> Option<TextArea> {
    if action.len() < MIN_ACTION_LINES {
        return None;
    }
    let left = mode(action.iter().map(|e| e.0))?;
    let mut rights: Vec<f64> = action
        .iter()
        .filter(|e| (e.0 - left).abs() <= SAME_COLUMN)
        .map(|e| e.1)
        .collect();
    if rights.len() < MIN_ACTION_LINES {
        return None;
    }
    rights.sort_by(f64::total_cmp);
    let right = rights[(rights.len() * 9 / 10).min(rights.len() - 1)];
    (right > left).then_some(TextArea { left, right })
}

/// The left edges speech lines are set at, each shared by enough speech lines to
/// be the script's own column.
fn speech_columns(starts: &[f64]) -> Vec<f64> {
    let mut counts: Vec<(f64, usize)> = Vec::new();
    for &x in starts {
        let key = (x * 2.0).round() / 2.0;
        match counts
            .iter_mut()
            .find(|(k, _)| (*k - key).abs() <= SAME_COLUMN)
        {
            Some((_, n)) => *n += 1,
            None => counts.push((key, 1)),
        }
    }
    counts
        .into_iter()
        .filter(|&(_, n)| n >= MIN_COLUMN_LINES)
        .map(|(k, _)| k)
        .collect()
}

/// The commonest value, to the half percent.
fn mode(values: impl Iterator<Item = f64>) -> Option<f64> {
    let mut counts: Vec<(f64, usize)> = Vec::new();
    for v in values {
        let key = (v * 2.0).round() / 2.0;
        match counts.iter_mut().find(|(k, _)| *k == key) {
            Some((_, n)) => *n += 1,
            None => counts.push((key, 1)),
        }
    }
    counts
        .into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then(b.0.total_cmp(&a.0)))
        .map(|(k, _)| k)
}

/// Whether a block's lines were centered on `area`.
pub fn is_centered(lines: &[RawLine], text: &str, area: TextArea, columns: &[f64]) -> bool {
    if lines.is_empty() || text.contains(['<', '>']) {
        return false;
    }
    let mut edges = Vec::with_capacity(lines.len());
    for line in lines {
        let Some(e) = line.edges else {
            return false;
        };
        edges.push(e);
    }
    let middle = area.middle();
    let each_centered = edges.iter().all(|&(l, r)| {
        ((l + r) / 2.0 - middle).abs() <= MID_TOLERANCE
            && l >= area.left + MARGIN_CLEARANCE
            && !columns.iter().any(|c| (l - c).abs() <= AT_SPEECH_COLUMN)
    });
    if !each_centered {
        return false;
    }
    if edges.len() > 1 {
        let first = edges[0].0;
        if edges.iter().all(|e| (e.0 - first).abs() <= SAME_COLUMN) {
            return false;
        }
    }
    true
}
