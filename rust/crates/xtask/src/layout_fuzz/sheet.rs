//! Style sheets: the ways a screenplay's paragraphs are set on a page.
//!
//! One sheet is one writer's setup: paper, margins, where each paragraph
//! style starts, how wide it runs, how big and in what face, and what the
//! app adds to the page around the text. The named sheets each move one
//! thing away from an app's defaults; the random ones move several at once,
//! drawn from a seed so a run can be repeated exactly.

use sp_model::ElementType;

pub const INCH: f64 = 72.0;
pub const LETTER: (f64, f64) = (8.5 * INCH, 11.0 * INCH);
pub const A4: (f64, f64) = (595.28, 841.89);

/// A base-14 face, so nothing is embedded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Face {
    Courier,
    Helvetica,
    Times,
}

impl Face {
    pub fn name(self) -> &'static str {
        match self {
            Face::Courier => "courier",
            Face::Helvetica => "helvetica",
            Face::Times => "times",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sheet {
    pub name: String,
    /// Paper, in points.
    pub page_w: f64,
    pub page_h: f64,
    /// Point size of every paragraph.
    pub size: f64,
    /// Line pitch, in points: 12 is six lines to the inch.
    pub pitch: f64,
    pub top: f64,
    pub bottom: f64,
    /// Where each style starts, in points from the page's left edge.
    pub action_x: f64,
    pub dialogue_x: f64,
    pub paren_x: f64,
    pub cue_x: f64,
    /// How wide each style may run, in points.
    pub action_w: f64,
    pub dialogue_w: f64,
    pub paren_w: f64,
    /// Transitions are set flush right against this edge.
    pub right_edge: f64,
    /// Cues centered on the dialogue column instead of starting at `cue_x`.
    pub cue_centered: bool,
    pub heading_bold: bool,
    pub heading_underline: bool,
    /// Blank lines above a scene heading.
    pub scene_gap: usize,
    /// One style set in another face.
    pub second_face: Option<(ElementType, Face)>,
    /// Scene numbers in both margins, beside each heading.
    pub scene_numbers: bool,
    /// An asterisk in the right margin beside some paragraphs.
    pub revision_marks: bool,
    /// A running header at the top of every page.
    pub header: bool,
    /// A speech may break across a page, with (MORE) under its last line
    /// and the cue again, with (CONT'D), at the top of the next page.
    pub split_speeches: bool,
}

impl Sheet {
    /// A screenwriting app's defaults: US Letter, 12pt Courier, the
    /// industry indents, transitions flush right at 7.5 inches.
    pub fn app() -> Sheet {
        Sheet {
            name: "app".into(),
            page_w: LETTER.0,
            page_h: LETTER.1,
            size: 12.0,
            pitch: 12.0,
            top: INCH,
            bottom: INCH,
            action_x: 1.5 * INCH,
            dialogue_x: 2.5 * INCH,
            paren_x: 3.1 * INCH,
            cue_x: 3.7 * INCH,
            action_w: 6.0 * INCH,
            dialogue_w: 3.5 * INCH,
            paren_w: 2.4 * INCH,
            right_edge: 7.5 * INCH,
            cue_centered: false,
            heading_bold: false,
            heading_underline: false,
            scene_gap: 1,
            second_face: None,
            scene_numbers: false,
            revision_marks: false,
            header: false,
            split_speeches: false,
        }
    }

    /// Courier's advance at this sheet's size.
    pub fn char_w(&self) -> f64 {
        0.6 * self.size
    }

    /// Characters a style of this width holds, at least one.
    pub fn chars_in(&self, width: f64) -> usize {
        ((width / self.char_w()).floor() as usize).max(1)
    }

    fn named(name: &str, edit: impl FnOnce(&mut Sheet)) -> Sheet {
        let mut s = Sheet::app();
        s.name = name.into();
        edit(&mut s);
        s
    }
}

/// The named sheets: each moves one thing away from an app's defaults.
pub fn named() -> Vec<Sheet> {
    let mut out = vec![Sheet::app()];
    // A word processor's one-inch margins, with indents a writer sets by tab.
    out.push(Sheet::named("word-1in", |s| {
        s.action_x = 1.0 * INCH;
        s.action_w = 6.5 * INCH;
        s.dialogue_x = 2.0 * INCH;
        s.paren_x = 2.6 * INCH;
        s.cue_x = 3.2 * INCH;
        s.right_edge = 7.5 * INCH;
    }));
    out.push(Sheet::named("a4", |s| {
        (s.page_w, s.page_h) = A4;
        s.right_edge = A4.0 - 0.75 * INCH;
    }));
    for pct in [35, 38, 41, 44, 47, 50] {
        out.push(Sheet::named(&format!("cue-{pct}"), |s| {
            s.cue_x = s.page_w * f64::from(pct) / 100.0;
        }));
    }
    out.push(Sheet::named("dialogue-narrow", |s| {
        s.dialogue_x = 2.9 * INCH;
        s.dialogue_w = 2.8 * INCH;
        s.paren_x = 3.4 * INCH;
        s.paren_w = 2.0 * INCH;
        s.cue_x = 4.0 * INCH;
    }));
    out.push(Sheet::named("dialogue-wide", |s| {
        s.dialogue_x = 2.0 * INCH;
        s.dialogue_w = 4.4 * INCH;
        s.paren_x = 2.7 * INCH;
        s.paren_w = 3.0 * INCH;
    }));
    out.push(Sheet::named("heading-bold", |s| s.heading_bold = true));
    out.push(Sheet::named("heading-underline", |s| {
        s.heading_underline = true
    }));
    out.push(Sheet::named("heading-bold-underline", |s| {
        s.heading_bold = true;
        s.heading_underline = true;
    }));
    out.push(Sheet::named("heading-double-space", |s| s.scene_gap = 2));
    out.push(Sheet::named("cue-centered", |s| s.cue_centered = true));
    // Centered on a wider dialogue column, so a short name sits well left
    // of where a long one does.
    out.push(Sheet::named("cue-centered-wide", |s| {
        s.cue_centered = true;
        s.dialogue_w = 4.2 * INCH;
    }));
    // Centered, with the dialogue column close to the action column.
    out.push(Sheet::named("cue-centered-near-action", |s| {
        s.cue_centered = true;
        s.action_x = 1.1 * INCH;
        s.dialogue_x = 1.85 * INCH;
        s.paren_x = 2.3 * INCH;
    }));
    // Single-spaced at each size, as a word processor sets it.
    for size in [10.0, 11.0, 13.0, 14.0] {
        out.push(Sheet::named(&format!("size-{size}"), |s| {
            s.size = size;
            s.pitch = size;
        }));
    }
    // A smaller face kept at six lines to the inch.
    out.push(Sheet::named("size-10-6lpi", |s| s.size = 10.0));
    out.push(Sheet::named("more-contd", |s| s.split_speeches = true));
    out.push(Sheet::named("action-sans", |s| {
        s.second_face = Some((ElementType::Action, Face::Helvetica));
    }));
    out.push(Sheet::named("dialogue-serif", |s| {
        s.second_face = Some((ElementType::Dialogue, Face::Times));
    }));
    out.push(Sheet::named("scene-numbers", |s| s.scene_numbers = true));
    out.push(Sheet::named("revision-marks", |s| s.revision_marks = true));
    out.push(Sheet::named("page-header", |s| s.header = true));
    out
}

/// splitmix64: small, and the same everywhere.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Uniform in [lo, hi), rounded to a hundredth so a sheet's
    /// description says exactly what it is.
    pub fn range(&mut self, lo: f64, hi: f64) -> f64 {
        let unit = (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64;
        ((lo + unit * (hi - lo)) * 100.0).round() / 100.0
    }

    pub fn chance(&mut self, percent: u64) -> bool {
        self.next_u64() % 100 < percent
    }

    pub fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[(self.next_u64() % from.len() as u64) as usize]
    }
}

/// `count` sheets that move several things at once, from `seed`.
pub fn random(seed: u64, count: usize) -> Vec<Sheet> {
    let mut rng = Rng::new(seed);
    (0..count)
        .map(|i| {
            let mut s = Sheet::app();
            s.name = format!("random-{seed}-{}", i + 1);
            (s.page_w, s.page_h) = if rng.chance(30) { A4 } else { LETTER };
            s.size = rng.pick(&[10.0, 11.0, 12.0, 12.0, 12.0, 13.0, 14.0]);
            s.pitch = if rng.chance(50) { s.size } else { 12.0 };
            s.action_x = rng.range(1.0, 1.75) * INCH;
            s.right_edge = s.page_w - rng.range(0.5, 1.0) * INCH;
            s.action_w = s.right_edge - s.action_x;
            s.dialogue_x = s.action_x + rng.range(0.7, 1.3) * INCH;
            s.dialogue_w = rng.range(2.6, 4.2) * INCH;
            s.paren_x = s.dialogue_x + rng.range(0.4, 0.8) * INCH;
            s.paren_w = (s.dialogue_x + s.dialogue_w - s.paren_x).max(1.5 * INCH);
            // Anywhere from 35 to 50% of the page, but right of the
            // parentheticals, as every app sets it (the named cue-35 sheet
            // is the one that tries otherwise).
            s.cue_x = (s.page_w * rng.range(35.0, 50.0) / 100.0).max(s.paren_x + 0.2 * INCH);
            s.cue_centered = rng.chance(15);
            s.heading_bold = rng.chance(35);
            s.heading_underline = rng.chance(20);
            s.scene_gap = if rng.chance(30) { 2 } else { 1 };
            s.second_face = if rng.chance(20) {
                Some((
                    rng.pick(&[ElementType::Action, ElementType::Dialogue]),
                    rng.pick(&[Face::Helvetica, Face::Times]),
                ))
            } else {
                None
            };
            s.scene_numbers = rng.chance(30);
            s.revision_marks = rng.chance(25);
            s.header = rng.chance(25);
            s.split_speeches = rng.chance(40);
            s
        })
        .collect()
}

/// One line describing a sheet, for a report.
pub fn describe(s: &Sheet) -> String {
    let paper = if (s.page_w - A4.0).abs() < 1.0 {
        "A4"
    } else {
        "Letter"
    };
    let pct = |x: f64| format!("{:.0}%", x / s.page_w * 100.0);
    let mut parts = vec![
        if (s.pitch - s.size).abs() < 1e-9 {
            format!("{paper} {}pt", s.size)
        } else {
            format!("{paper} {}pt on {}pt", s.size, s.pitch)
        },
        format!(
            "action {} dialogue {} paren {} cue {}",
            pct(s.action_x),
            pct(s.dialogue_x),
            pct(s.paren_x),
            pct(s.cue_x)
        ),
        format!("dialogue {:.1}in wide", s.dialogue_w / INCH),
    ];
    if s.cue_centered {
        parts.push("cues centered".into());
    }
    if s.heading_bold || s.heading_underline {
        let mut h = vec![];
        if s.heading_bold {
            h.push("bold");
        }
        if s.heading_underline {
            h.push("underlined");
        }
        parts.push(format!("headings {}", h.join(" ")));
    }
    if s.scene_gap > 1 {
        parts.push("headings double-spaced".into());
    }
    if let Some((role, face)) = s.second_face {
        parts.push(format!(
            "{} in {}",
            super::content::role_name(role),
            face.name()
        ));
    }
    if s.scene_numbers {
        parts.push("scene numbers".into());
    }
    if s.revision_marks {
        parts.push("revision marks".into());
    }
    if s.header {
        parts.push("page header".into());
    }
    if s.split_speeches {
        parts.push("speeches split with MORE".into());
    }
    parts.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn random_sheets_repeat_from_their_seed() {
        assert_eq!(random(7, 5), random(7, 5));
        assert_ne!(random(7, 5), random(8, 5));
    }

    #[test]
    fn named_sheets_have_unique_names() {
        let mut names: Vec<String> = named().into_iter().map(|s| s.name).collect();
        let n = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), n);
    }

    #[test]
    fn cue_sheets_span_35_to_50_percent() {
        let sheets = named();
        let cue = |n: &str| {
            let s = sheets.iter().find(|s| s.name == n).unwrap();
            s.cue_x / s.page_w
        };
        assert!((cue("cue-35") - 0.35).abs() < 1e-9);
        assert!((cue("cue-50") - 0.50).abs() < 1e-9);
    }
}
