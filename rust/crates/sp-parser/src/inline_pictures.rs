//! Pictures set INSIDE a line of text (registry #22): an emoji, as a Mac
//! prints it.
//!
//! A color emoji is not text in a PDF printed on a Mac. Each one is a small
//! picture placed on the line where it sits, one picture object per distinct
//! emoji, reused wherever it repeats. The system also writes a hidden text
//! glyph for copy and paste, but that layer cannot be trusted for either
//! half of the job:
//!   - its position is off the page (its baseline sits on the page's top
//!     edge, at an x with no meaning), so left in, it forms a line of loose
//!     emoji above the first line of every page that has any;
//!   - it is incomplete: one real page placed ten emoji pictures and carried
//!     four glyphs, so the glyphs cannot even say which picture is which.
//!
//! So the PICTURES are what this module keeps. While the text is read, each
//! picture the size of a character that sits on a line of text, with words
//! close beside it, is put into that line as a placeholder character at its x, so grouping, joining,
//! spacing and classification all see it where the page shows it. The
//! placeholder is a Private Use character, `MARKER_BASE` plus the picture's
//! index in the document's table; the picture's pixels are encoded later,
//! with the rest of the pictures, and the engine turns each placeholder into
//! an inline picture note. The hidden glyphs are dropped.

use sp_model::{ElementType, ScreenplayElement};

use crate::extract::TextItem;
use crate::facts::Op;
use crate::images::{ImagePlacement, collect_image_placements};

/// The first placeholder character. Private Use Area: no generator writes
/// it as text in a screenplay, and nothing between here and the engine
/// treats it as a letter, a space or punctuation.
pub const MARKER_BASE: u32 = 0xE000;
/// The table's cap: the Private Use Area's size. A document with more inline
/// pictures than this keeps the first ones.
const MAX_PICTURES: usize = 6400;

/// A picture this size (points, both edges) and no bigger is a character.
/// Real emoji measured 15pt square at Courier 12; the range allows for
/// larger body text and a generator that pads its picture.
const MIN_EDGE: f64 = 6.0;
const MAX_EDGE: f64 = 30.0;
/// Width over height: an emoji is square, and a bullet rule or a thin logo
/// strip is not.
const MAX_RATIO: f64 = 1.4;
/// Where a line's baseline may sit relative to the picture's BOTTOM edge:
/// an emoji's box hangs a few points below the baseline (3pt measured) and
/// never above it.
const BASELINE_BELOW_TOP: f64 = 1.0;
const BASELINE_ABOVE_BOTTOM: f64 = 8.0;
/// The baseline a picture is measured against: this far above its bottom
/// edge, where an emoji's own baseline sits.
const BASELINE_LIFT: f64 = 3.0;
/// How far (in multiples of the picture's own width) the nearest text on its
/// line may be. An emoji sits among words; a small picture with no words
/// beside it is decoration, which the art rules refuse (registry #19's
/// rendered-size floor), and stays refused.
const NEAR_TEXT_WIDTHS: f64 = 3.0;

/// One inline picture: which page placed it, and the object to encode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlinePicture {
    /// Index into the document's pages (`facts.pages`), not the page number.
    pub page_index: usize,
    pub obj_id: String,
}

/// An inline picture's encoded PNG, once per distinct picture, under the
/// name its notes call it by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineImage {
    pub file: String,
    pub bytes: Vec<u8>,
}

/// The file name of the `n`th distinct inline picture (from 1):
/// `emoji-001.png`.
/// Its own shape, beside the page-numbered art's, so the folder's owner can
/// tell its own files ([`crate::images::is_generated_image_file`]).
pub fn inline_file_name(n: usize) -> String {
    format!("emoji-{n:03}.png")
}

/// The placeholder for the picture at `index` in the table.
pub fn marker(index: usize) -> Option<char> {
    if index >= MAX_PICTURES {
        return None;
    }
    char::from_u32(MARKER_BASE + u32::try_from(index).ok()?)
}

/// The table index a placeholder stands for, or `None` for any other
/// character.
pub fn marker_index(c: char) -> Option<usize> {
    let n = u32::from(c).checked_sub(MARKER_BASE)?;
    let n = usize::try_from(n).ok()?;
    (n < MAX_PICTURES).then_some(n)
}

/// Whether a placement is the size and shape of a character.
pub fn is_character_sized(p: &ImagePlacement) -> bool {
    let (w, h) = (p.x1 - p.x0, p.y1 - p.y0);
    (MIN_EDGE..=MAX_EDGE).contains(&w)
        && (MIN_EDGE..=MAX_EDGE).contains(&h)
        && w.max(h) / w.min(h) <= MAX_RATIO
}

/// True for the hidden copy-and-paste layer of a printed emoji: text whose
/// baseline sits on or above the page's top edge and which holds nothing but
/// emoji (and the joiners and selectors they are spelled with). Both halves
/// are required, so ordinary text a generator placed oddly is never touched.
pub fn is_hidden_emoji_text(item: &TextItem, page_height: f64) -> bool {
    item.t(5) >= page_height && item.str.chars().all(is_emoji_part)
}

/// Emoji and what spells them: the pictographic blocks, the dingbat and
/// symbol blocks most emoji live in, the zero-width joiner, variation
/// selectors, skin-tone modifiers, and the spaces between them.
fn is_emoji_part(c: char) -> bool {
    matches!(u32::from(c),
        0x20 | 0xA0
        | 0x200D
        | 0x2190..=0x21FF
        | 0x2300..=0x23FF
        | 0x2460..=0x24FF
        | 0x25A0..=0x27BF
        | 0x2900..=0x297F
        | 0x2B00..=0x2BFF
        | 0x3030 | 0x303D | 0x3297 | 0x3299
        | 0xFE00..=0xFE0F
        | 0x1F000..=0x1FAFF
        | 0xE0020..=0xE007F)
}

/// Put a placeholder into `items` for every character-sized picture that
/// sits on one of this page's lines, recording each in `table`. Run on a
/// page's items after its hidden emoji glyphs are gone and before its lines
/// are grouped.
pub fn place_inline_pictures(
    items: &mut Vec<TextItem>,
    ops: &[Op],
    page_index: usize,
    table: &mut Vec<InlinePicture>,
) {
    // (baseline, left, right) of every inked item on the page.
    let words: Vec<(f64, f64, f64)> = items
        .iter()
        .filter(|it| !it.str.trim().is_empty())
        .map(|it| {
            let x = it.t(4);
            let end = x + it.width.unwrap_or(0.0);
            (it.t(5), x, end)
        })
        .collect();
    // Each character-sized picture and the baseline it could sit on: the
    // nearest one among words in its vertical band, wherever they are on
    // that row. None: no text on its row at all.
    let target = |p: &ImagePlacement| p.y0 + BASELINE_LIFT;
    let candidates: Vec<(ImagePlacement, Option<f64>)> = collect_image_placements(ops)
        .into_iter()
        .filter(is_character_sized)
        .map(|p| {
            let baseline = words
                .iter()
                .map(|&(b, _, _)| b)
                .filter(|&b| b >= p.y0 - BASELINE_BELOW_TOP && b <= p.y0 + BASELINE_ABOVE_BOTTOM)
                .min_by(|a, b| (a - target(&p)).abs().total_cmp(&(b - target(&p)).abs()));
            (p, baseline)
        })
        .collect();
    // In a line means close beside a word on its baseline, or beside a
    // picture already in that line: a run of emoji after the last word is
    // accepted link by link.
    let near = |p: &ImagePlacement, x0: f64, x1: f64| {
        let reach = NEAR_TEXT_WIDTHS * (p.x1 - p.x0);
        x0 <= p.x1 + reach && x1 >= p.x0 - reach
    };
    let mut accepted = vec![false; candidates.len()];
    loop {
        let mut grew = false;
        for i in 0..candidates.len() {
            let (p, Some(b)) = (&candidates[i].0, candidates[i].1) else {
                continue;
            };
            if accepted[i] {
                continue;
            }
            let by_word = words.iter().any(|&(wb, x0, x1)| wb == b && near(p, x0, x1));
            let by_picture = (0..candidates.len()).any(|j| {
                accepted[j]
                    && candidates[j].1 == Some(b)
                    && near(p, candidates[j].0.x0, candidates[j].0.x1)
            });
            if by_word || by_picture {
                accepted[i] = true;
                grew = true;
            }
        }
        if !grew {
            break;
        }
    }
    for ((p, baseline), ok) in candidates.into_iter().zip(accepted) {
        let (true, Some(baseline)) = (ok, baseline) else {
            continue;
        };
        let Some(c) = marker(table.len()) else {
            return;
        };
        let size = p.y1 - p.y0;
        items.push(TextItem {
            str: c.to_string(),
            transform: vec![size, 0.0, 0.0, size, p.x0, baseline],
            width: Some(p.x1 - p.x0),
            ..TextItem::default()
        });
        table.push(InlinePicture {
            page_index,
            obj_id: p.obj_id,
        });
    }
}

/// The note an inline picture is written as: the picture note's own shape,
/// marked `inline`, so the filename allowlist, the picture folder and a later
/// conversion of the `.fountain` all treat it as the picture it is.
pub fn inline_note(file: &str) -> String {
    format!("[[img: {file} inline]]")
}

/// Turn every placeholder in the elements' text into its picture's note
/// (`names[i]` is placeholder `i`'s file). Only action and dialogue may carry
/// a note (classification and the cue, slug and parenthetical shapes read
/// plain text, and a note there would break them), so elsewhere, and where a
/// picture could not be encoded, the placeholder simply goes.
pub fn write_inline_notes(elements: &mut [ScreenplayElement], names: &[Option<String>]) {
    for el in elements {
        let keeps = matches!(el.kind, ElementType::Action | ElementType::Dialogue);
        let swap = |text: &str| -> Option<String> {
            if !text.chars().any(|c| marker_index(c).is_some()) {
                return None;
            }
            let mut out = String::with_capacity(text.len() + 24);
            for c in text.chars() {
                match marker_index(c) {
                    None => out.push(c),
                    Some(i) => {
                        if let (true, Some(Some(file))) = (keeps, names.get(i)) {
                            out.push_str(&inline_note(file));
                        }
                    }
                }
            }
            Some(out.split_whitespace().collect::<Vec<_>>().join(" "))
        };
        if let Some(t) = swap(&el.text) {
            el.text = t;
        }
        if let Some(styled) = el.styled_text.as_deref()
            && let Some(t) = swap(styled)
        {
            el.styled_text = Some(t);
        }
        if let Some(c) = el.character.as_deref()
            && let Some(t) = swap(c)
        {
            el.character = Some(t);
        }
    }
}

/// `text` with every placeholder taken out: for anything that shows a line's
/// words before the pictures are encoded.
pub fn without_markers(text: &str) -> String {
    if !text.chars().any(|c| marker_index(c).is_some()) {
        return text.to_owned();
    }
    let kept: String = text
        .chars()
        .filter(|&c| marker_index(c).is_none())
        .collect();
    kept.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placement(x0: f64, y0: f64, w: f64, h: f64) -> ImagePlacement {
        ImagePlacement {
            obj_id: "img".to_owned(),
            x0,
            y0,
            x1: x0 + w,
            y1: y0 + h,
            src_px_width: 160.0,
            src_px_height: 160.0,
        }
    }

    fn element(kind: ElementType, text: &str) -> ScreenplayElement {
        ScreenplayElement {
            kind,
            text: text.to_owned(),
            id: "t".to_owned(),
            page_num: 1,
            is_title_page: false,
            is_readable: true,
            character: None,
            base_character: None,
            age_modifier: None,
            age_value: None,
            scene_number: None,
            styled_text: None,
            dual_right: None,
            fmt: None,
            align: None,
            img: None,
            y: None,
        }
    }

    #[test]
    fn placeholders_become_notes_in_action_and_dialogue_only() {
        let names = vec![Some("emoji-001.png".to_owned()), None];
        let mut els = vec![
            element(
                ElementType::Action,
                "Ring, \u{E000} again. Ring, \u{E001} again.",
            ),
            element(ElementType::Character, "WREN \u{E000}"),
        ];
        els[0].styled_text = Some("*Ring,* \u{E000} *again.*".to_owned());
        write_inline_notes(&mut els, &names);
        assert_eq!(
            els[0].text,
            "Ring, [[img: emoji-001.png inline]] again. Ring, again."
        );
        assert_eq!(
            els[0].styled_text.as_deref(),
            Some("*Ring,* [[img: emoji-001.png inline]] *again.*")
        );
        assert_eq!(els[1].text, "WREN");
    }

    #[test]
    fn a_picture_on_a_line_goes_into_that_line_at_its_place() {
        let word = |s: &str, x: f64, y: f64| TextItem {
            str: s.to_owned(),
            transform: vec![12.0, 0.0, 0.0, 12.0, x, y],
            width: Some(7.2 * s.chars().count() as f64),
            ..TextItem::default()
        };
        let mut items = vec![word("the tide bell rings out:", 107.0, 601.0)];
        // Final Draft's shape: a y-flipped 15pt square whose foot hangs 3pt
        // under the baseline, then one in a margin with no text beside it.
        let ops = vec![
            Op::Save,
            Op::Transform {
                matrix: vec![15.0, 0.0, 0.0, 15.0, 255.0, 598.0],
            },
            Op::PaintImageXObject {
                obj_id: Some("img_heart".to_owned()),
                width: Some(160.0),
                height: Some(160.0),
            },
            Op::Restore,
            Op::Save,
            Op::Transform {
                matrix: vec![15.0, 0.0, 0.0, 15.0, 300.0, 300.0],
            },
            Op::PaintImageXObject {
                obj_id: Some("img_skull".to_owned()),
                width: Some(160.0),
                height: Some(160.0),
            },
            Op::Restore,
            // Art, not a character.
            Op::Save,
            Op::Transform {
                matrix: vec![300.0, 0.0, 0.0, 200.0, 100.0, 100.0],
            },
            Op::PaintImageXObject {
                obj_id: Some("img_plate".to_owned()),
                width: Some(1600.0),
                height: Some(1000.0),
            },
            Op::Restore,
        ];
        let mut table = Vec::new();
        place_inline_pictures(&mut items, &ops, 4, &mut table);
        // The heart sits among words; the square in the margin has none
        // beside it, so it is decoration and stays out; the plate is art.
        assert_eq!(table.len(), 1);
        assert_eq!(table[0].obj_id, "img_heart");
        assert_eq!(table[0].page_index, 4);
        assert_eq!(items.len(), 2);
        let heart = &items[1];
        assert_eq!(heart.str, "\u{E000}");
        assert_eq!((heart.t(4), heart.t(5)), (255.0, 601.0));
    }

    #[test]
    fn a_run_of_pictures_after_the_last_word_is_taken_link_by_link() {
        let mut items = vec![TextItem {
            str: "the pier:".to_owned(),
            transform: vec![12.0, 0.0, 0.0, 12.0, 100.0, 500.0],
            width: Some(57.6),
            ..TextItem::default()
        }];
        // Six pictures 16pt apart: the last is 80pt past the word, far beyond
        // three of its own widths (45pt), but beside the one before it.
        let mut ops = Vec::new();
        for k in 0..6 {
            ops.extend([
                Op::Save,
                Op::Transform {
                    matrix: vec![15.0, 0.0, 0.0, 15.0, 160.0 + 16.0 * f64::from(k), 497.0],
                },
                Op::PaintImageXObject {
                    obj_id: Some("img_gull".to_owned()),
                    width: Some(160.0),
                    height: Some(160.0),
                },
                Op::Restore,
            ]);
        }
        let mut table = Vec::new();
        place_inline_pictures(&mut items, &ops, 0, &mut table);
        assert_eq!(table.len(), 6);
        assert!(items[1..].iter().all(|it| it.t(5) == 500.0));
    }

    #[test]
    fn markers_round_trip_and_stop_at_the_cap() {
        assert_eq!(marker(0), Some('\u{E000}'));
        assert_eq!(marker_index('\u{E005}'), Some(5));
        assert_eq!(marker_index('a'), None);
        assert_eq!(marker(MAX_PICTURES), None);
    }

    #[test]
    fn only_a_square_the_size_of_a_character_is_one() {
        assert!(is_character_sized(&placement(0.0, 0.0, 15.0, 15.0)));
        assert!(!is_character_sized(&placement(0.0, 0.0, 15.0, 2.0)));
        assert!(!is_character_sized(&placement(0.0, 0.0, 120.0, 90.0)));
        assert!(!is_character_sized(&placement(0.0, 0.0, 4.0, 4.0)));
    }

    #[test]
    fn hidden_glyphs_are_emoji_on_the_top_edge_and_nothing_else() {
        let at = |s: &str, y: f64| TextItem {
            str: s.to_owned(),
            transform: vec![12.0, 0.0, 0.0, 12.0, 510.0, y],
            ..TextItem::default()
        };
        assert!(is_hidden_emoji_text(&at("\u{2764}", 792.0), 792.0));
        assert!(is_hidden_emoji_text(
            &at("\u{1F635}\u{200D}\u{1F4AB}", 792.0),
            792.0
        ));
        assert!(!is_hidden_emoji_text(&at("\u{2764}", 601.0), 792.0));
        assert!(!is_hidden_emoji_text(&at("Page 2", 792.0), 792.0));
    }
}
