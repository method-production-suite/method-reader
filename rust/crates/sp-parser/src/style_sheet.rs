//! The script's own style sheet and page frame, learned from the page and
//! REPORTED, never acted on (increment 1 of
//! docs/superpowers/specs/2026-12-10-learned-style-sheet-design.md).
//!
//! Nobody types a screenplay position by position: an app applies a small
//! set of paragraph styles thousands of times. This module recovers that set
//! from what the page shows, with no reference to the roles the parser gave,
//! and then tallies those roles inside each style. A style whose members the
//! parser reads as one role is a style the parser already understands; a
//! style split between roles is where a learned sheet and today's rules
//! disagree, which is what `method-reader --explain` and `cargo xtask
//! style-sheet` are for.
//!
//! What a paragraph's LOOK is made of:
//!   - its anchor: the left column it starts at, or centered, or the right
//!     edge it ends at. Each line votes with its left edge, its middle and
//!     its right edge, and a paragraph takes whichever of its own three is
//!     shared by the most lines in the script. A column of dialogue shares
//!     left edges; centered cues share middles whatever their length;
//!     transitions share right edges;
//!   - capitals or not, an opening bracket or not;
//!   - its size step and face against the document's own (registry #18's
//!     `fmt`).
//!
//! Nothing here feeds back into the parse: `parse_lines` returns the same
//! answer whether or not anyone asks for the sheet.

use serde::Serialize;
use sp_model::{ElementType, FamilyBucket, RawLine, SizeStep, TextBlock};

use crate::Paragraphs;
use crate::classify::SCENE_HEADING;
use crate::cue::is_cue_text;

/// Two edges this close (percent of page width) are the same place. Half a
/// Courier character at 12pt on Letter; the spread actually measured in the
/// script is reported beside it.
const SAME_PLACE: f64 = 0.6;
/// A recurring line at the page's edge is furniture when it recurs on at
/// least this many pages...
const MIN_FRAME_PAGES: usize = 3;
/// ...and on at least this share of the body pages.
const MIN_FRAME_SHARE: f64 = 0.1;
/// How many lines from the top and from the bottom of a page are candidates
/// for the frame...
const FRAME_DEPTH: usize = 2;
/// ...and only those set apart from the text by more than this many line
/// pitches: a page number sits in the margin, a cue that happens to open
/// the page sits on the text's first line.
const FRAME_GAP: f64 = 2.5;
/// A left edge is a column when the lines starting there end in at least
/// this many different places.
const COLUMN_WIDTHS: usize = 3;
/// A middle or a right edge is an axis only when the lines sharing it start
/// in at least this many different places.
const MIN_AXIS_STARTS: usize = 4;
/// A style whose commonest role covers less than this share is MIXED.
const MIXED_BELOW: f64 = 0.9;

/// Where a paragraph sits.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(tag = "at", content = "x", rename_all = "kebab-case")]
pub enum Anchor {
    /// Starts at this left edge (percent of page width).
    Left(f64),
    /// Its middle sits where other lines' middles do, whatever its length.
    Centered(f64),
    /// Ends at this right edge.
    Right(f64),
}

/// How a paragraph is set.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Look {
    pub anchor: Anchor,
    pub caps: bool,
    pub bracket: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<SizeStep>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub face: Option<FamilyBucket>,
}

/// One learned style and what its members are today.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Style {
    pub look: Look,
    pub members: usize,
    /// How many members the parser reads as each role, commonest first.
    pub roles: Vec<(ElementType, usize)>,
    /// Share of members that open like a scene heading, look like a cue
    /// (text only) and end on TO:.
    pub slug_share: f64,
    pub cue_share: f64,
    pub to_share: f64,
    /// The style that most often comes next (an index into `styles`), and
    /// how often.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<(usize, usize)>,
    /// The commonest space above a member, in line pitches; `None` when no
    /// member has a paragraph above it on its page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub space_above: Option<f64>,
}

impl Style {
    /// The commonest role's share of the members.
    pub fn purity(&self) -> f64 {
        share(self.roles.first().map_or(0, |r| r.1), self.members)
    }

    pub fn mixed(&self) -> bool {
        self.purity() < MIXED_BELOW
    }
}

/// Something that recurs at the same place at the top or bottom of the
/// page: a page number, a header, a draft stamp, MORE and CONT'D.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Zone {
    pub top: bool,
    /// Right edge, percent of page width, to the whole percent.
    pub right: f64,
    /// The text with every run of digits as one `#`.
    pub shape: String,
    pub pages: usize,
    /// How the parser reads the members today.
    pub roles: Vec<(ElementType, usize)>,
}

/// The page frame: the text area and what the script repeats around it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Frame {
    /// The main left column and the edge long lines there reach, percent
    /// of page width.
    pub text_left: f64,
    pub text_right: f64,
    /// The spread of left edges in the main column, percent: how far two
    /// edges of one style differ in this script.
    pub edge_spread: f64,
    /// The commonest distance between lines of one paragraph, and between
    /// paragraphs with a blank line between them, in points.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pitch: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blank_line: Option<f64>,
    pub zones: Vec<Zone>,
}

/// Everything learned, plus which style each paragraph was given.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StyleSheet {
    pub frame: Frame,
    /// Commonest first.
    pub styles: Vec<Style>,
    /// Paragraphs read (the title page left out).
    pub paragraphs: usize,
    /// Per paragraph of [`Paragraphs`], its style (an index into `styles`),
    /// `None` on the title page.
    #[serde(skip)]
    pub assignment: Vec<Option<usize>>,
}

impl StyleSheet {
    /// The share of paragraphs whose role today is their style's commonest:
    /// how far today's rules already agree with the sheet.
    pub fn agreement(&self) -> f64 {
        let agree: usize = self
            .styles
            .iter()
            .map(|s| s.roles.first().map_or(0, |r| r.1))
            .sum();
        share(agree, self.paragraphs)
    }

    /// How many styles, commonest first, it takes to cover 95% of the
    /// paragraphs.
    pub fn covering_95(&self) -> usize {
        let mut seen = 0;
        for (i, s) in self.styles.iter().enumerate() {
            seen += s.members;
            if share(seen, self.paragraphs) >= 0.95 {
                return i + 1;
            }
        }
        self.styles.len()
    }
}

#[allow(clippy::cast_precision_loss)]
fn share(part: usize, whole: usize) -> f64 {
    if whole == 0 {
        0.0
    } else {
        part as f64 / whole as f64
    }
}

/// A line's left and right ink, percent of page width. A line placed by
/// extraction (a dual column) has no edges of its own; its indent stands in
/// and its right edge is unknown.
fn edges(line: &RawLine) -> (f64, Option<f64>) {
    match line.edges {
        Some((l, r)) => (l, Some(r)),
        None => (line.indent, None),
    }
}

/// Every line's value (a left edge, a middle or a right edge) beside one
/// other edge of the same line, sorted by value, so "how many lines sit
/// within `SAME_PLACE` of x, and at how many different other edges" is two
/// binary searches and a short walk. The other edge is NaN where the line
/// has none.
struct Votes(Vec<(f64, f64)>);

impl Votes {
    fn new(mut v: Vec<(f64, f64)>) -> Self {
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        Self(v)
    }

    fn window(&self, x: f64) -> &[(f64, f64)] {
        let lo = self.0.partition_point(|v| v.0 < x - SAME_PLACE);
        let hi = self.0.partition_point(|v| v.0 <= x + SAME_PLACE);
        &self.0[lo..hi]
    }

    fn near(&self, x: f64) -> usize {
        self.window(x).len()
    }

    /// How many different other edges (to a Courier character) the lines
    /// near x have.
    fn others_near(&self, x: f64) -> usize {
        let mut seen: Vec<i64> = Vec::new();
        for &(_, other) in self.window(x) {
            if other.is_nan() {
                continue;
            }
            #[allow(clippy::cast_possible_truncation)]
            let k = (other / (2.0 * SAME_PLACE)).round() as i64;
            if !seen.contains(&k) {
                seen.push(k);
            }
        }
        seen.len()
    }
}

/// Values into places: sorted, a new place wherever the gap to the last
/// value exceeds `SAME_PLACE`; each place is named by its median.
fn places(values: &[f64]) -> Vec<(f64, f64, Vec<f64>)> {
    let mut v = values.to_vec();
    v.sort_by(f64::total_cmp);
    let mut out: Vec<Vec<f64>> = Vec::new();
    for x in v {
        match out.last_mut() {
            Some(run) if x - run[run.len() - 1] <= SAME_PLACE => run.push(x),
            _ => out.push(vec![x]),
        }
    }
    out.into_iter()
        .map(|run| (run[0], run[run.len() - 1], run))
        .collect()
}

fn median(v: &[f64]) -> f64 {
    v[v.len() / 2]
}

/// Rounded for keys and display: to the tenth of a percent.
fn tenth(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

fn is_caps(text: &str) -> bool {
    text.chars().any(char::is_alphabetic) && !text.chars().any(char::is_lowercase)
}

/// The commonest value to the tenth, ties to the smaller.
fn mode_tenth(values: impl Iterator<Item = f64>) -> Option<f64> {
    let mut counts: Vec<(f64, usize)> = Vec::new();
    for v in values {
        let k = tenth(v);
        match counts.iter_mut().find(|(x, _)| *x == k) {
            Some((_, n)) => *n += 1,
            None => counts.push((k, 1)),
        }
    }
    counts
        .into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then(b.0.total_cmp(&a.0)))
        .map(|(k, _)| k)
}

/// Where a paragraph sits, before its anchor is snapped to a learned place.
#[derive(Clone, Copy)]
enum Raw {
    Left(f64),
    Centered(f64),
    Right(f64),
}

fn raw_anchor(block: &TextBlock, left: &Votes, mid: &Votes, right: &Votes) -> Raw {
    let lines: Vec<(f64, Option<f64>)> = block.lines.iter().map(edges).collect();
    let first = lines[0].0;
    let all_right: Option<Vec<f64>> = lines.iter().map(|l| l.1).collect();
    let Some(rights) = all_right else {
        return Raw::Left(first);
    };
    let mids: Vec<f64> = lines
        .iter()
        .zip(&rights)
        .map(|(l, r)| f64::midpoint(l.0, *r))
        .collect();
    if lines.len() > 1 {
        // Several lines decide among themselves: lines that share a left
        // edge are a column, lines that share only a middle are centered.
        let lefts_agree = lines.iter().all(|l| (l.0 - first).abs() <= SAME_PLACE);
        let mids_agree = mids.iter().all(|m| (m - mids[0]).abs() <= SAME_PLACE);
        return if !lefts_agree && mids_agree {
            Raw::Centered(mids[0])
        } else {
            Raw::Left(lines.iter().map(|l| l.0).fold(f64::INFINITY, f64::min))
        };
    }
    // One line. A left edge where lines of many lengths start is a column,
    // whatever else this line lines up with. Only a line whose start is
    // shared by nothing but lines of its own length (the same name
    // centered page after page, the same CUT TO: set right) may belong to
    // an axis instead: a middle, or a right edge, that lines starting in
    // many places share.
    let (l, m, r) = (first, mids[0], rights[0]);
    if left.others_near(l) >= COLUMN_WIDTHS {
        return Raw::Left(l);
    }
    let axis = |v: &Votes, x: f64| {
        if v.others_near(x) >= MIN_AXIS_STARTS {
            v.near(x)
        } else {
            0
        }
    };
    let (nm, nr) = (axis(mid, m), axis(right, r));
    if nm == 0 && nr == 0 {
        Raw::Left(l)
    } else if nm >= nr {
        Raw::Centered(m)
    } else {
        Raw::Right(r)
    }
}

/// Learn the sheet from the paragraphs `parse_with_paragraphs` read.
#[must_use]
pub fn learn(p: &Paragraphs) -> StyleSheet {
    let body: Vec<usize> = (0..p.blocks.len()).filter(|&i| !p.title_page[i]).collect();
    let lines: Vec<&RawLine> = body.iter().flat_map(|&i| &p.blocks[i].lines).collect();

    let left = Votes::new(
        lines
            .iter()
            .map(|l| {
                let (a, b) = edges(l);
                (a, b.unwrap_or(f64::NAN))
            })
            .collect(),
    );
    let mid = Votes::new(
        lines
            .iter()
            .filter_map(|l| {
                let (a, b) = edges(l);
                b.map(|b| (f64::midpoint(a, b), a))
            })
            .collect(),
    );
    let right = Votes::new(
        lines
            .iter()
            .filter_map(|l| {
                let (a, b) = edges(l);
                b.map(|b| (b, a))
            })
            .collect(),
    );

    let raw: Vec<Raw> = body
        .iter()
        .map(|&i| raw_anchor(&p.blocks[i], &left, &mid, &right))
        .collect();

    // Snap each kind of anchor to its learned places.
    let snap = |pick: fn(Raw) -> Option<f64>| -> Vec<(f64, f64, f64)> {
        let vals: Vec<f64> = raw.iter().filter_map(|&r| pick(r)).collect();
        places(&vals)
            .into_iter()
            .map(|(lo, hi, run)| (lo, hi, median(&run)))
            .collect()
    };
    let lefts = snap(|r| if let Raw::Left(x) = r { Some(x) } else { None });
    let centers = snap(|r| {
        if let Raw::Centered(x) = r {
            Some(x)
        } else {
            None
        }
    });
    let rights = snap(|r| if let Raw::Right(x) = r { Some(x) } else { None });
    let place_of = |table: &[(f64, f64, f64)], x: f64| {
        tenth(
            table
                .iter()
                .find(|(lo, hi, _)| x >= *lo && x <= *hi)
                .map_or(x, |t| t.2),
        )
    };

    let looks: Vec<Look> = body
        .iter()
        .zip(&raw)
        .map(|(&i, r)| {
            let b = &p.blocks[i];
            Look {
                anchor: match *r {
                    Raw::Left(x) => Anchor::Left(place_of(&lefts, x)),
                    Raw::Centered(x) => Anchor::Centered(place_of(&centers, x)),
                    Raw::Right(x) => Anchor::Right(place_of(&rights, x)),
                },
                caps: is_caps(&b.text),
                bracket: b.text.trim_start().starts_with('('),
                size: b.fmt.and_then(|f| f.size),
                face: b.fmt.and_then(|f| f.family),
            }
        })
        .collect();

    // Styles, commonest first; a tie keeps the order first seen.
    let mut keys: Vec<Look> = Vec::new();
    let mut of_body: Vec<usize> = Vec::with_capacity(looks.len());
    for look in &looks {
        match keys.iter().position(|k| k == look) {
            Some(k) => of_body.push(k),
            None => {
                keys.push(*look);
                of_body.push(keys.len() - 1);
            }
        }
    }
    let mut counts = vec![0usize; keys.len()];
    for &k in &of_body {
        counts[k] += 1;
    }
    let mut order: Vec<usize> = (0..keys.len()).collect();
    order.sort_by_key(|&k| std::cmp::Reverse(counts[k]));
    let mut rank = vec![0usize; keys.len()];
    for (r, &k) in order.iter().enumerate() {
        rank[k] = r;
    }
    let of_body: Vec<usize> = of_body.into_iter().map(|k| rank[k]).collect();

    let frame = frame(p, &body);
    let pitch = frame.pitch;

    let mut styles: Vec<Style> = order
        .iter()
        .map(|&k| Style {
            look: keys[k],
            members: counts[k],
            roles: Vec::new(),
            slug_share: 0.0,
            cue_share: 0.0,
            to_share: 0.0,
            next: None,
            space_above: None,
        })
        .collect();
    let mut tallies: Vec<Vec<(ElementType, usize)>> = vec![Vec::new(); styles.len()];
    let mut shapes = vec![(0usize, 0usize, 0usize); styles.len()];
    let mut nexts: Vec<Vec<(usize, usize)>> = vec![Vec::new(); styles.len()];
    let mut spaces: Vec<Vec<f64>> = vec![Vec::new(); styles.len()];
    for (n, (&i, &s)) in body.iter().zip(&of_body).enumerate() {
        bump(&mut tallies[s], p.roles[i]);
        let text = p.blocks[i].text.trim();
        shapes[s].0 += usize::from(SCENE_HEADING.is_match(text));
        shapes[s].1 += usize::from(is_cue_text(text));
        shapes[s].2 += usize::from(text.ends_with("TO:"));
        if let Some(&s2) = of_body.get(n + 1) {
            bump(&mut nexts[s], s2);
        }
        if n > 0 {
            let above = &p.blocks[body[n - 1]];
            let here = &p.blocks[i];
            if let (Some(pitch), Some(last)) = (pitch, above.lines.last())
                && last.page_num == here.page_num
                && pitch > 0.0
            {
                spaces[s].push((last.y - here.lines[0].y).abs() / pitch - 1.0);
            }
        }
    }
    for (s, style) in styles.iter_mut().enumerate() {
        let mut t = std::mem::take(&mut tallies[s]);
        t.sort_by_key(|r| std::cmp::Reverse(r.1));
        style.roles = t;
        style.slug_share = share(shapes[s].0, style.members);
        style.cue_share = share(shapes[s].1, style.members);
        style.to_share = share(shapes[s].2, style.members);
        style.next = nexts[s].iter().copied().max_by_key(|n| n.1);
        style.space_above = mode_tenth(spaces[s].iter().map(|x| x.round().max(0.0)));
    }

    let mut assignment = vec![None; p.blocks.len()];
    for (&i, &s) in body.iter().zip(&of_body) {
        assignment[i] = Some(s);
    }
    StyleSheet {
        frame,
        styles,
        paragraphs: body.len(),
        assignment,
    }
}

fn bump<K: PartialEq>(tally: &mut Vec<(K, usize)>, k: K) {
    match tally.iter_mut().find(|(x, _)| *x == k) {
        Some((_, n)) => *n += 1,
        None => tally.push((k, 1)),
    }
}

fn frame(p: &Paragraphs, body: &[usize]) -> Frame {
    let lines: Vec<&RawLine> = body.iter().flat_map(|&i| &p.blocks[i].lines).collect();

    // The main column: the leftmost place a tenth of the lines start at.
    let starts: Vec<f64> = lines.iter().map(|l| edges(l).0).collect();
    let mut cols = places(&starts);
    cols.retain(|c| share(c.2.len(), lines.len()) >= 0.1);
    let (text_left, edge_spread, text_right) = match cols.first() {
        Some((_, _, run)) => {
            let at = median(run);
            let lo = run[run.len() / 20];
            let hi = run[run.len() - 1 - run.len() / 20];
            let mut reach: Vec<f64> = lines
                .iter()
                .filter(|l| (edges(l).0 - at).abs() <= SAME_PLACE)
                .filter_map(|l| edges(l).1)
                .collect();
            reach.sort_by(f64::total_cmp);
            let right = reach
                .get((reach.len() * 9 / 10).min(reach.len().saturating_sub(1)))
                .copied()
                .unwrap_or(at);
            (at, hi - lo, right)
        }
        None => (0.0, 0.0, 0.0),
    };

    // Line pitch inside paragraphs; the blank line between them.
    let mut inside = Vec::new();
    let mut between = Vec::new();
    for (n, &i) in body.iter().enumerate() {
        let b = &p.blocks[i];
        for w in b.lines.windows(2) {
            if w[0].page_num == w[1].page_num {
                inside.push((w[0].y - w[1].y).abs());
            }
        }
        if n > 0
            && let Some(last) = p.blocks[body[n - 1]].lines.last()
            && last.page_num == b.page_num
        {
            between.push((last.y - b.lines[0].y).abs());
        }
    }
    let pitch = mode_tenth(inside.iter().copied());
    let blank_line = pitch.and_then(|pt| {
        mode_tenth(
            between
                .iter()
                .copied()
                .filter(|&g| g > pt * 1.5 && g < pt * 2.5),
        )
    });

    Frame {
        text_left: tenth(text_left),
        text_right: tenth(text_right),
        edge_spread: tenth(edge_spread),
        pitch,
        blank_line,
        zones: zones(p, body, pitch),
    }
}

/// The text with every run of digits as one `#` (page 9 and page 10 are
/// the same furniture) and its spaces collapsed.
fn shape(text: &str) -> String {
    let mut t = String::new();
    for c in text.chars() {
        if !c.is_ascii_digit() {
            t.push(c);
        } else if !t.ends_with('#') {
            t.push('#');
        }
    }
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn zones(p: &Paragraphs, body: &[usize], pitch: Option<f64>) -> Vec<Zone> {
    // Every body line with the role of the paragraph it sits in, by page.
    let mut pages: Vec<(u32, Vec<(&RawLine, ElementType)>)> = Vec::new();
    for &i in body {
        for line in &p.blocks[i].lines {
            match pages.last_mut() {
                Some((n, v)) if *n == line.page_num => v.push((line, p.roles[i])),
                _ => pages.push((line.page_num, vec![(line, p.roles[i])])),
            }
        }
    }
    struct Seen {
        top: bool,
        left: f64,
        right: f64,
        shape: String,
        pages: Vec<u32>,
        roles: Vec<(ElementType, usize)>,
    }
    let mut seen: Vec<Seen> = Vec::new();
    for (page, lines) in &pages {
        let n = lines.len();
        let apart = |a: usize, b: usize| {
            pitch.is_none_or(|pt| (lines[a].0.y - lines[b].0.y).abs() > FRAME_GAP * pt)
        };
        // The top's candidates: the first lines down to the last one set
        // apart from the line under it. The bottom's: up from the end the
        // same way. Never the same line twice on a short page.
        let tops = (0..n.min(FRAME_DEPTH).min(n.saturating_sub(1)))
            .rev()
            .find(|&k| apart(k, k + 1))
            .map_or(0, |k| k + 1);
        let first_bottom = (n.saturating_sub(FRAME_DEPTH).max(tops).max(1)..n)
            .find(|&k| apart(k - 1, k))
            .unwrap_or(n);
        let picks = (0..tops)
            .map(|k| (true, k))
            .chain((first_bottom..n).map(|k| (false, k)));
        for (top, k) in picks {
            let (line, role) = lines[k];
            let (l, Some(r)) = edges(line) else { continue };
            let (left, right) = (l.round(), r.round());
            let sh = shape(&line.text);
            if sh.is_empty() {
                continue;
            }
            // The same text at the same place: by its left edge or its
            // right, so page 9 and page 10 are one zone whichever way the
            // number was set.
            match seen.iter_mut().find(|s| {
                s.top == top
                    && s.shape == sh
                    && ((s.left - left).abs() <= 1.0 || (s.right - right).abs() <= 1.0)
            }) {
                Some(s) => {
                    if s.pages.last() != Some(page) {
                        s.pages.push(*page);
                    }
                    bump(&mut s.roles, role);
                }
                None => seen.push(Seen {
                    top,
                    left,
                    right,
                    shape: sh,
                    pages: vec![*page],
                    roles: vec![(role, 1)],
                }),
            }
        }
    }
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    let need = MIN_FRAME_PAGES.max((MIN_FRAME_SHARE * pages.len() as f64).ceil() as usize);
    let mut out: Vec<Zone> = seen
        .into_iter()
        .filter(|s| s.pages.len() >= need)
        .map(|mut s| {
            s.roles.sort_by_key(|r| std::cmp::Reverse(r.1));
            Zone {
                top: s.top,
                right: s.right,
                shape: s.shape,
                pages: s.pages.len(),
                roles: s.roles,
            }
        })
        .collect();
    out.sort_by_key(|z| std::cmp::Reverse(z.pages));
    out
}

/// The role's short name, as the reports print it.
pub fn role_name(kind: ElementType) -> &'static str {
    match kind {
        ElementType::Scene => "scene",
        ElementType::Character => "cue",
        ElementType::Dialogue => "dialogue",
        ElementType::Action => "action",
        ElementType::Parenthetical => "paren",
        ElementType::Transition => "trans",
        ElementType::PageNumber => "furniture",
        ElementType::MiniSlug => "shot",
        ElementType::Image => "picture",
    }
}

fn roles_text(roles: &[(ElementType, usize)]) -> String {
    roles
        .iter()
        .map(|(k, n)| format!("{} {n}", role_name(*k)))
        .collect::<Vec<_>>()
        .join(", ")
}

impl Anchor {
    fn text(self) -> String {
        match self {
            Anchor::Left(x) => format!("left {x:.1}%"),
            Anchor::Centered(x) => format!("centered {x:.1}%"),
            Anchor::Right(x) => format!("right {x:.1}%"),
        }
    }
}

impl StyleSheet {
    /// The report `--explain` prints. Zone shapes are the script's own text
    /// (digits hidden), so this is for the person converting it.
    #[must_use]
    pub fn report(&self) -> String {
        use std::fmt::Write;
        let f = &self.frame;
        let mut o = String::new();
        let _ = writeln!(o, "Page frame");
        let _ = writeln!(
            o,
            "  text area: {:.1}% to {:.1}% of the page width; left edges there spread {:.1}%",
            f.text_left, f.text_right, f.edge_spread
        );
        match (f.pitch, f.blank_line) {
            (Some(p), Some(b)) => {
                let note = if b <= 20.0 {
                    "; the parser splits paragraphs only past 20pt, so it misses these"
                } else {
                    ""
                };
                let _ = writeln!(o, "  line pitch {p:.1}pt; a blank line {b:.1}pt{note}");
            }
            (Some(p), None) => {
                let _ = writeln!(o, "  line pitch {p:.1}pt; no blank line measured");
            }
            _ => {
                let _ = writeln!(o, "  line pitch not measured");
            }
        }
        if f.zones.is_empty() {
            let _ = writeln!(o, "  nothing recurs at the top or bottom of the page");
        } else {
            let _ = writeln!(o, "  recurring at the top or bottom of the page:");
            for z in &f.zones {
                let _ = writeln!(
                    o,
                    "    {:<6} ends {:>3.0}%  {:<28} {:>4} pages  read as {}",
                    if z.top { "top" } else { "bottom" },
                    z.right,
                    format!("\"{}\"", clip(&z.shape, 24)),
                    z.pages,
                    roles_text(&z.roles)
                );
            }
        }
        let _ = writeln!(o);
        let mixed = self.styles.iter().filter(|s| s.mixed()).count();
        let _ = writeln!(
            o,
            "Style sheet: {} paragraphs, {} styles, {} cover 95%; {:.1}% read as their style's commonest role; {} mixed",
            self.paragraphs,
            self.styles.len(),
            self.covering_95(),
            self.agreement() * 100.0,
            mixed
        );
        let _ = writeln!(
            o,
            "  {:>3}  {:<16} {:<5} {:<1} {:<4} {:<7} {:>5}  {:<5} {:<22} next",
            "#", "at", "case", "(", "size", "face", "n", "above", "slug/cue/TO: %"
        );
        for (n, s) in self.styles.iter().enumerate() {
            let l = &s.look;
            let size = match l.size {
                None => "",
                Some(SizeStep::Smaller) => "-1",
                Some(SizeStep::Larger) => "+1",
                Some(SizeStep::MuchLarger) => "+2",
            };
            let face = match l.face {
                None => "",
                Some(FamilyBucket::Mono) => "mono",
                Some(FamilyBucket::Serif) => "serif",
                Some(FamilyBucket::Sans) => "sans",
                Some(FamilyBucket::Cursive) => "cursive",
            };
            let _ = writeln!(
                o,
                "  {:>3}  {:<16} {:<5} {:<1} {:<4} {:<7} {:>5}  {:<5} {:<22} {}",
                n + 1,
                l.anchor.text(),
                if l.caps { "CAPS" } else { "mixed" },
                if l.bracket { "(" } else { "" },
                size,
                face,
                s.members,
                s.space_above.map_or(String::new(), |x| format!("{x:.0}")),
                format!(
                    "{:.0}/{:.0}/{:.0}",
                    s.slug_share * 100.0,
                    s.cue_share * 100.0,
                    s.to_share * 100.0
                ),
                s.next.map_or(String::new(), |(k, _)| format!("#{}", k + 1)),
            );
            let _ = writeln!(
                o,
                "        read as {}{}",
                roles_text(&s.roles),
                if s.mixed() { "  MIXED" } else { "" }
            );
        }
        o
    }
}

fn clip(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_owned()
    } else {
        let mut t: String = s.chars().take(n - 1).collect();
        t.push('~');
        t
    }
}
