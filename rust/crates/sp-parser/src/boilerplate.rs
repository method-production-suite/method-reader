//! Port of `src/parser/boilerplate.ts`.
//!
//! Production-draft page furniture — watermarks, revision slugs, draft
//! stamps, page marks — routed into the "page-number" element type, which
//! every consumer (playback batching, RSVP, emotion inference, reader
//! display) already skips. Elements are re-typed, never removed, so
//! indices/resume positions/audio hashes are untouched. Spec: 2026-07-21
//! design doc.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;
use sp_model::{ElementType, ScreenplayElement};

use crate::js;

const COLOR: &str = r"(?:\d+(?:st|nd|rd|th)\s+)?(?:white|blue|pink|yellow|green|goldenrod|buff|salmon|cherry|tan|gray|grey)";
const DATE: &str = r"\(?\s*(?:\d{1,2}[\/.-]\d{1,2}[\/.-]\d{2,4}|mm\/dd\/yy)\s*\)?";
const PAGE_MARK: &str = r"[A-Z]?\d{1,3}\.(?:\d{1,3})?";
const DRAFT_STAMP: &str = r"(?:(?:first|second|third|fourth|fifth|final|revised|production|network|studio)\s+draft|shooting\s+script|production\s+draft)";

// A color word alone is never a slug (color-named character cues like
// "CHERRY" must survive) — it needs a Rev./Revision suffix or a date.
fn rev_slug() -> String {
    format!(r"{COLOR}\s*(?:rev(?:ision)?\.?\s*(?:{DATE})?|{DATE})")
}

// A line is boilerplate only when slugs/stamps/dates/page-marks consume the
// WHOLE line (any repetition, any order) — a sentence containing these
// words never matches.
static BOILERPLATE_LINE: LazyLock<Regex> = LazyLock::new(|| {
    js::re_i(&format!(
        r"^(?:\s*(?:{}|{DRAFT_STAMP}|{DATE}|{PAGE_MARK})[\s—–-]*)+$",
        rev_slug()
    ))
});

/// Pattern layer: revision slugs, draft stamps, header dates, page marks.
pub fn is_boilerplate_line(text: &str) -> bool {
    let t = js::trim(text);
    if t.is_empty() || js::len(t) > 120 {
        return false;
    }
    BOILERPLATE_LINE.is_match(&js::ci(t))
}

/// Candidates for recurrence suppression: short standalone non-dialogue
/// lines.
const RECUR_MAX_LEN: usize = 60;
const RECUR_MIN_PAGES: f64 = 3.0;
const RECUR_PAGE_FRACTION: f64 = 0.4;

fn is_candidate(e: &ScreenplayElement) -> bool {
    let n = js::len(js::trim(&e.text));
    matches!(
        e.kind,
        ElementType::Action | ElementType::PageNumber | ElementType::MiniSlug
    ) && n > 0
        && n <= RECUR_MAX_LEN
}

fn norm(s: &str) -> String {
    js::collapse_ws(js::trim(s)).to_lowercase()
}

/// How far apart (points) two lines may sit and still be printed in the
/// same place on their pages: half a line at 12pt.
const SAME_HEIGHT: f64 = 6.0;

/// The text with every run of digits as one `#`: page 9's header and page
/// 10's are the same line.
fn digits_as_one(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if !c.is_ascii_digit() {
            out.push(c);
        } else if !out.ends_with('#') {
            out.push('#');
        }
    }
    out
}

/// Recurrence layer (the watermark killer): any candidate whose text
/// appears on >= max(3, 40% of pages) distinct pages is re-typed to
/// "page-number". Pure and idempotent; never mutates its input.
///
/// Where the parser knows where each line sat (every candidate carries its
/// `y`), the recurrence must be IN ONE PLACE: the same text within
/// `SAME_HEIGHT` of the same height on that many pages. Furniture is printed
/// where the page puts it; a character's name recurs wherever the story
/// does, and counting it anywhere on the page hid every short name a script
/// sets where the cue bands do not reach (the layout fuzzer's centered cues
/// lost 30 of 140 that way). Held in place, the text is also read with its
/// digits as one mark, so a header that carries the page number ("BLUE
/// REVISION 12.") is one recurring line, not a new line on every page.
/// Without positions (hand-built elements) the rule is the old one: the
/// exact text, anywhere.
///
/// Mini-slugs go through the SAME rule as action, and must. Classification
/// runs first, so a left-flush all-caps watermark ("CONFIDENTIAL")
/// classifies as a mini-slug at priority 9 — outside this layer it would
/// render as a bold micro-heading on every page. Counting them keeps the
/// pool exactly what it was before classify.ts learned to mint mini-slugs,
/// and hiding them on the same terms keeps ONE watermark verdict per
/// document: a mark that happens to type action on one page and mini-slug
/// on the next must not come out hidden in one place and visible in the
/// other. Verbatim recurrence on 40%+ of pages is watermark-shaped, not
/// slug-shaped — real slug families vary by location — so the threshold is
/// doing the job it was built for. #5b.
pub fn suppress_boilerplate(
    elements: &[ScreenplayElement],
    page_count: u32,
) -> Vec<ScreenplayElement> {
    let threshold = RECUR_MIN_PAGES.max((f64::from(page_count) * RECUR_PAGE_FRACTION).ceil());
    let placed = elements
        .iter()
        .filter(|e| is_candidate(e))
        .all(|e| e.y.is_some());
    let key = |e: &ScreenplayElement| {
        if placed {
            digits_as_one(&norm(&e.text))
        } else {
            norm(&e.text)
        }
    };
    // Every candidate's page and height, by its text.
    let mut seen: HashMap<String, Vec<(u32, f64)>> = HashMap::new();
    for e in elements {
        if !is_candidate(e) {
            continue;
        }
        seen.entry(key(e))
            .or_default()
            .push((e.page_num, e.y.unwrap_or(0.0)));
    }
    #[allow(clippy::cast_precision_loss)]
    let recurs = |e: &ScreenplayElement| {
        let Some(at) = seen.get(&key(e)) else {
            return false;
        };
        let here = e.y.unwrap_or(0.0);
        let pages: HashSet<u32> = at
            .iter()
            .filter(|(_, y)| !placed || (y - here).abs() <= SAME_HEIGHT)
            .map(|(p, _)| *p)
            .collect();
        pages.len() as f64 >= threshold
    };

    elements
        .iter()
        .map(|e| {
            if e.kind != ElementType::Action && e.kind != ElementType::MiniSlug {
                return e.clone();
            }
            let furniture = ScreenplayElement {
                kind: ElementType::PageNumber,
                ..e.clone()
            };
            // Pattern layer: slugs embedding per-page-varying page marks never
            // recur verbatim, so the recurrence count alone misses them —
            // catch directly.
            if is_boilerplate_line(&e.text) {
                return furniture;
            }
            if !is_candidate(e) {
                return e.clone();
            }
            if recurs(e) { furniture } else { e.clone() }
        })
        .collect()
}
