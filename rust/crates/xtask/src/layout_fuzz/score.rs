//! Scoring a parse against the script it was printed from.
//!
//! Paragraph counts can differ (the parser may join two paragraphs or split
//! one), so the two are aligned by their WORDS: every word of the script
//! carries its paragraph, every word of the parse carries the role its
//! element was given, and a shortest edit script (Myers) pairs them up. A
//! paragraph's role in the parse is the role most of its paired words got.
//! A paragraph none of whose words came through is "missing"; words the
//! parse has that the script does not (a scene number, a header left in
//! the text) are counted as extra.

use std::collections::HashMap;

use sp_model::{ElementType, ScreenplayElement};

use super::content::{Para, ROLES};

/// One paragraph the parse gave the wrong role, or lost.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Miss {
    /// The paragraph's place in the script.
    pub para: usize,
    pub truth: ElementType,
    /// `None`: none of its words are in the parse.
    pub got: Option<ElementType>,
    pub text: String,
}

/// How one sheet scored.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Score {
    /// Per role in [`ROLES`] order: (right, total).
    pub roles: [(usize, usize); ROLES.len()],
    pub misses: Vec<Miss>,
    /// Words in the parse that the script does not have.
    pub extra_words: usize,
    /// The first few of them, for `--show`.
    pub extra_sample: Vec<String>,
}

impl Score {
    pub fn right(&self) -> usize {
        self.roles.iter().map(|r| r.0).sum()
    }

    pub fn total(&self) -> usize {
        self.roles.iter().map(|r| r.1).sum()
    }
}

/// Lower case, letters and digits only: punctuation and quotes are the
/// PDF's business, not the parser's. A hyphen separates words too, since a
/// line wrapped after one comes back joined with a space.
pub fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| c.is_whitespace() || c == '-')
        .filter_map(|w| {
            let w: String = w
                .chars()
                .filter(|c| c.is_alphanumeric())
                .flat_map(char::to_lowercase)
                .collect();
            (!w.is_empty()).then_some(w)
        })
}

/// The elements a score reads: the script's body, without the title page,
/// page numbers or pictures.
pub fn scored(e: &ScreenplayElement) -> bool {
    !e.is_title_page && !matches!(e.kind, ElementType::PageNumber | ElementType::Image)
}

/// The longest edit script's matched pairs (index in `a`, index in `b`), in
/// order, or `None` when the two differ by more than `max_d` edits.
pub fn matched_pairs(a: &[u32], b: &[u32], max_d: usize) -> Option<Vec<(usize, usize)>> {
    // The common ends cost nothing and are most of a good parse.
    let mut pre = 0;
    while pre < a.len() && pre < b.len() && a[pre] == b[pre] {
        pre += 1;
    }
    let mut suf = 0;
    while suf < a.len() - pre && suf < b.len() - pre && a[a.len() - 1 - suf] == b[b.len() - 1 - suf]
    {
        suf += 1;
    }
    let (am, bm) = (&a[pre..a.len() - suf], &b[pre..b.len() - suf]);
    let mid = myers(am, bm, max_d)?;
    let mut out: Vec<(usize, usize)> = (0..pre).map(|i| (i, i)).collect();
    out.extend(mid.into_iter().map(|(x, y)| (x + pre, y + pre)));
    out.extend((0..suf).map(|i| (a.len() - suf + i, b.len() - suf + i)));
    Some(out)
}

/// Myers' O(ND) diff, keeping each step's frontier for the walk back.
fn myers(a: &[u32], b: &[u32], max_d: usize) -> Option<Vec<(usize, usize)>> {
    let (n, m) = (a.len() as i64, b.len() as i64);
    if n == 0 || m == 0 {
        return Some(Vec::new());
    }
    let max = (n + m) as usize;
    let off = max as i64 + 1;
    let mut v = vec![0i32; 2 * max + 3];
    let at = |k: i64| (k + off) as usize;
    // trace[d] is the frontier before step d, for k in -d-1..=d+1.
    let mut trace: Vec<Vec<i32>> = Vec::new();
    let mut end_d = None;
    'steps: for d in 0..=(max.min(max_d) as i64) {
        trace.push(v[at(-d - 1)..=at(d + 1)].to_vec());
        let mut k = -d;
        while k <= d {
            let mut x = if k == -d || (k != d && v[at(k - 1)] < v[at(k + 1)]) {
                i64::from(v[at(k + 1)])
            } else {
                i64::from(v[at(k - 1)]) + 1
            };
            let mut y = x - k;
            while x < n && y < m && a[x as usize] == b[y as usize] {
                x += 1;
                y += 1;
            }
            v[at(k)] = x as i32;
            if x >= n && y >= m {
                end_d = Some(d);
                break 'steps;
            }
            k += 2;
        }
    }
    let end_d = end_d?;
    let mut pairs = Vec::new();
    let (mut x, mut y) = (n, m);
    for d in (0..=end_d).rev() {
        let vs = &trace[d as usize];
        let get = |k: i64| i64::from(vs[(k + d + 1) as usize]);
        let k = x - y;
        let prev_k = if k == -d || (k != d && get(k - 1) < get(k + 1)) {
            k + 1
        } else {
            k - 1
        };
        let prev_x = get(prev_k);
        let prev_y = prev_x - prev_k;
        while x > prev_x && y > prev_y {
            x -= 1;
            y -= 1;
            pairs.push((x as usize, y as usize));
        }
        x = prev_x;
        y = prev_y;
    }
    pairs.reverse();
    Some(pairs)
}

/// The most edits an alignment may need before the sheet counts as
/// unreadable: far past any parse that kept the words, and small enough
/// that the walk back stays a few megabytes.
pub const MAX_EDITS: usize = 3000;

/// Score a parse's elements (role and text, the [`scored`] ones only)
/// against the script.
pub fn score(script: &[Para], got: &[(ElementType, String)]) -> Score {
    let mut ids: HashMap<String, u32> = HashMap::new();
    let mut id = |w: String| {
        let next = ids.len() as u32;
        *ids.entry(w).or_insert(next)
    };
    let mut truth_words = Vec::new();
    let mut truth_para = Vec::new();
    for (i, p) in script.iter().enumerate() {
        for w in words(&p.text) {
            truth_words.push(id(w));
            truth_para.push(i);
        }
    }
    let mut got_words = Vec::new();
    let mut got_text = Vec::new();
    let mut got_role = Vec::new();
    for (kind, text) in got {
        for w in words(text) {
            got_words.push(id(w.clone()));
            got_text.push(w);
            got_role.push(*kind);
        }
    }
    let pairs = matched_pairs(&truth_words, &got_words, MAX_EDITS).unwrap_or_default();

    // For each paragraph, how many of its words landed in each role, and
    // the role of the first that landed (the tie-break).
    let mut votes: Vec<Vec<(ElementType, usize)>> = vec![Vec::new(); script.len()];
    for &(t, g) in &pairs {
        let tally = &mut votes[truth_para[t]];
        match tally.iter_mut().find(|(r, _)| *r == got_role[g]) {
            Some(slot) => slot.1 += 1,
            None => tally.push((got_role[g], 1)),
        }
    }
    let mut paired = vec![false; got_words.len()];
    for &(_, g) in &pairs {
        paired[g] = true;
    }
    let mut out = Score {
        extra_words: got_words.len() - pairs.len(),
        extra_sample: got_text
            .iter()
            .zip(&paired)
            .filter(|(_, p)| !**p)
            .map(|(w, _)| w.clone())
            .take(12)
            .collect(),
        ..Score::default()
    };
    for (i, p) in script.iter().enumerate() {
        let got = votes[i]
            .iter()
            .fold(None::<(ElementType, usize)>, |best, &(r, c)| match best {
                Some((_, bc)) if bc >= c => best,
                _ => Some((r, c)),
            })
            .map(|(r, _)| r);
        let slot = ROLES
            .iter()
            .position(|r| *r == p.role)
            .expect("every script role has a column");
        out.roles[slot].1 += 1;
        if got == Some(p.role) {
            out.roles[slot].0 += 1;
        } else {
            out.misses.push(Miss {
                para: i,
                truth: p.role,
                got,
                text: p.text.clone(),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_fuzz::content::role_of;

    fn para(kind: &str, text: &str) -> Para {
        Para {
            role: role_of(kind),
            text: text.into(),
        }
    }

    fn el(kind: ElementType, text: &str) -> (ElementType, String) {
        (kind, text.into())
    }

    fn script() -> Vec<Para> {
        vec![
            para("scene", "INT. HUT - DAY"),
            para("action", "She waits by the door."),
            para("character", "IVY"),
            para("dialogue", "Hello there."),
        ]
    }

    #[test]
    fn a_faithful_parse_scores_every_paragraph() {
        let got = vec![
            el(ElementType::Scene, "INT. HUT - DAY"),
            el(ElementType::Action, "She waits by the door."),
            el(ElementType::Character, "IVY"),
            el(ElementType::Dialogue, "Hello there."),
        ];
        let s = score(&script(), &got);
        assert_eq!((s.right(), s.total(), s.extra_words), (4, 4, 0));
        assert!(s.misses.is_empty());
    }

    #[test]
    fn a_joined_paragraph_costs_the_one_that_lost_its_role() {
        // The cue read as part of the action: action is still right, the
        // cue is a miss, and the speech is right.
        let got = vec![
            el(ElementType::Scene, "INT. HUT - DAY"),
            el(ElementType::Action, "She waits by the door. IVY"),
            el(ElementType::Dialogue, "Hello there."),
        ];
        let s = score(&script(), &got);
        assert_eq!(s.right(), 3);
        assert_eq!(s.misses.len(), 1);
        assert_eq!(s.misses[0].truth, ElementType::Character);
        assert_eq!(s.misses[0].got, Some(ElementType::Action));
    }

    #[test]
    fn a_split_paragraph_takes_its_majority_and_extra_words_are_counted() {
        let got = vec![
            el(ElementType::Scene, "12 INT. HUT - DAY 12"),
            el(ElementType::Action, "She waits"),
            el(ElementType::Dialogue, "by the door."),
            el(ElementType::Character, "IVY"),
            el(ElementType::Dialogue, "Hello there."),
        ];
        let s = score(&script(), &got);
        assert_eq!(s.extra_words, 2);
        // "by the door" outvotes "She waits".
        assert_eq!(s.misses.len(), 1);
        assert_eq!(s.misses[0].got, Some(ElementType::Dialogue));
    }

    #[test]
    fn a_lost_paragraph_is_missing() {
        let got = vec![
            el(ElementType::Scene, "INT. HUT - DAY"),
            el(ElementType::Character, "IVY"),
            el(ElementType::Dialogue, "Hello there."),
        ];
        let s = score(&script(), &got);
        assert_eq!(s.misses.len(), 1);
        assert_eq!(s.misses[0].got, None);
    }

    #[test]
    fn myers_finds_the_longest_common_subsequence() {
        let a = [1, 2, 3, 4, 5, 6, 7];
        let b = [9, 2, 3, 8, 5, 7];
        let pairs = matched_pairs(&a, &b, 100).unwrap();
        assert_eq!(pairs, vec![(1, 1), (2, 2), (4, 4), (6, 5)]);
        assert_eq!(matched_pairs(&a, &[], 100), Some(vec![]));
        assert_eq!(matched_pairs(&[1, 2, 3], &[4, 5, 6], 2), None);
    }
}
