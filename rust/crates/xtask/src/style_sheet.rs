//! `cargo xtask style-sheet`: the style sheet the parser learns
//! (sp-parser's `style_sheet`), measured where the truth is known and
//! summarised where it is not.
//!
//! On every layout-fuzz sheet the script's true roles are known, so this
//! asks two things of each learned sheet:
//!   - TODAY: the share of paragraphs whose role, as the parser gives it
//!     today, is their style's commonest. How far today's rules already
//!     agree with the page's own styles.
//!   - TRUTH: the share whose TRUE role is their style's commonest true
//!     role. How well the learned styles separate the roles at all: the
//!     ceiling for naming roles from styles (increment 3). A sheet where
//!     TRUTH is high and today's score is low is one a style sheet can fix.
//!
//! With `--corpus` it reads every real script instead and prints the same
//! summary numbered, never named, unless `--names`; `--show` prints each
//! full report (local only: a real script's own text).

use std::collections::HashMap;
use std::path::PathBuf;

use sp_model::ElementType;
use sp_parser::style_sheet::{self, StyleSheet};

use crate::layout_fuzz::content::{Para, script};
use crate::layout_fuzz::score::{MAX_EDITS, matched_pairs, words};
use crate::layout_fuzz::{self, render};
use crate::paths;

pub const USAGE: &str = "\
usage: cargo xtask style-sheet [--sheet <name>]... [--show]
       cargo xtask style-sheet --corpus [--dir <folder>]... [--names] [--show]

The style sheet and page frame the parser learns from a script's own page
(method-reader --explain prints one script's). Nothing here changes a parse.

On the layout-fuzz sheets (the default), per sheet:
  today   paragraphs whose role today is their style's commonest
  truth   paragraphs whose TRUE role is their style's commonest true role:
          how well the styles separate the roles, the ceiling for reading
          roles from styles
  styles  how many, and how many cover 95% of the paragraphs
  frame   what recurs at the top or bottom of the page, and the measured
          line pitch and blank line

Options:
  --sheet <name>  only this sheet (repeatable)
  --corpus        the real scripts in fixtures/ instead (local only)
  --dir <folder>  with --corpus, the PDFs under this folder too
  --names         with --corpus, name each script instead of numbering it
  --show          print each sheet's full report (with the fuzzer, each
                  style's true roles beside today's)";

/// The style sheet of one PDF, and the paragraphs' text. `None` when the
/// PDF could not be read or the parser panicked.
pub fn learn(pdf: Vec<u8>) -> Option<(StyleSheet, Vec<String>)> {
    std::panic::catch_unwind(move || {
        let facts = sp_pdf::read(pdf).ok()?;
        let lines = sp_parser::extract::extract_text(&facts, None, None)
            .text
            .lines;
        let (_, paragraphs) = sp_parser::parse_with_paragraphs(&lines, &[]);
        let sheet = style_sheet::learn(&paragraphs);
        let texts = paragraphs.blocks.into_iter().map(|b| b.text).collect();
        Some((sheet, texts))
    })
    .ok()
    .flatten()
}

/// Each paragraph's true role: the commonest role among the script words
/// its words line up with. `None` for a paragraph with no word in the
/// script (furniture) or on the title page.
pub fn true_roles(
    script: &[Para],
    sheet: &StyleSheet,
    texts: &[String],
) -> Vec<Option<ElementType>> {
    let mut ids: HashMap<String, u32> = HashMap::new();
    let mut id = |w: String| {
        #[allow(clippy::cast_possible_truncation)]
        let next = ids.len() as u32;
        *ids.entry(w).or_insert(next)
    };
    let mut truth = Vec::new();
    let mut truth_role = Vec::new();
    for p in script {
        for w in words(&p.text) {
            truth.push(id(w));
            truth_role.push(p.role);
        }
    }
    let mut got = Vec::new();
    let mut got_para = Vec::new();
    for (i, t) in texts.iter().enumerate() {
        if sheet.assignment[i].is_none() {
            continue;
        }
        for w in words(t) {
            got.push(id(w));
            got_para.push(i);
        }
    }
    let pairs = matched_pairs(&truth, &got, MAX_EDITS).unwrap_or_default();
    let mut votes: Vec<Vec<(ElementType, usize)>> = vec![Vec::new(); texts.len()];
    for (t, g) in pairs {
        let v = &mut votes[got_para[g]];
        match v.iter_mut().find(|(r, _)| *r == truth_role[t]) {
            Some(slot) => slot.1 += 1,
            None => v.push((truth_role[t], 1)),
        }
    }
    votes
        .into_iter()
        .map(|v| {
            v.into_iter()
                .fold(None::<(ElementType, usize)>, |best, (r, c)| match best {
                    Some((_, bc)) if bc >= c => best,
                    _ => Some((r, c)),
                })
                .map(|(r, _)| r)
        })
        .collect()
}

/// Per style, how many members truly are each role, commonest first.
pub fn truth_by_style(
    sheet: &StyleSheet,
    roles: &[Option<ElementType>],
) -> Vec<Vec<(ElementType, usize)>> {
    let mut out: Vec<Vec<(ElementType, usize)>> = vec![Vec::new(); sheet.styles.len()];
    for (s, r) in sheet.assignment.iter().zip(roles) {
        if let (Some(s), Some(r)) = (s, r) {
            match out[*s].iter_mut().find(|(k, _)| k == r) {
                Some(slot) => slot.1 += 1,
                None => out[*s].push((*r, 1)),
            }
        }
    }
    for t in &mut out {
        t.sort_by_key(|r| std::cmp::Reverse(r.1));
    }
    out
}

/// The share of paragraphs with a true role whose true role is their
/// style's commonest.
pub fn truth_purity(by_style: &[Vec<(ElementType, usize)>]) -> f64 {
    let agree: usize = by_style.iter().map(|t| t.first().map_or(0, |r| r.1)).sum();
    let all: usize = by_style.iter().flatten().map(|r| r.1).sum();
    if all == 0 {
        0.0
    } else {
        #[allow(clippy::cast_precision_loss)]
        let s = agree as f64 / all as f64;
        s
    }
}

fn frame_cell(sheet: &StyleSheet) -> String {
    let f = &sheet.frame;
    let spacing = match (f.pitch, f.blank_line) {
        (Some(p), Some(b)) => format!("{p:.0}/{b:.0}pt"),
        (Some(p), None) => format!("{p:.0}/-pt"),
        _ => "-".into(),
    };
    format!("{} zones, {spacing}", f.zones.len())
}

fn summary(sheet: &StyleSheet) -> String {
    format!(
        "{:>5}  {:>3}/{:<3} {:>6.1}%",
        sheet.paragraphs,
        sheet.covering_95(),
        sheet.styles.len(),
        sheet.agreement() * 100.0
    )
}

fn fuzz(names: &[String], show: bool) -> u8 {
    let mut sheets = layout_fuzz::sheets(layout_fuzz::DEFAULT_SEED, layout_fuzz::DEFAULT_RANDOM);
    if !names.is_empty() {
        sheets.retain(|s| names.contains(&s.name));
        if sheets.len() != names.len() {
            eprintln!("xtask style-sheet: no such sheet (see cargo xtask layout-fuzz --show)");
            return 2;
        }
    }
    let script = script();
    println!(
        "{:<26} {:>5}  {:<7} {:>7} {:>7}  frame",
        "sheet", "paras", "styles", "today", "truth"
    );
    let mut reports = Vec::new();
    for s in &sheets {
        let Some((sheet, texts)) = learn(render::pdf(s, &script)) else {
            println!("{:<26} not read", s.name);
            continue;
        };
        let truth = true_roles(&script, &sheet, &texts);
        let by_style = truth_by_style(&sheet, &truth);
        println!(
            "{:<26} {} {:>6.1}%  {}",
            s.name,
            summary(&sheet),
            truth_purity(&by_style) * 100.0,
            frame_cell(&sheet)
        );
        if show {
            let mut r = format!("== {} ==\n{}", s.name, sheet.report());
            r.push_str("  true roles by style:\n");
            for (n, t) in by_style.iter().enumerate() {
                let roles: Vec<String> = t
                    .iter()
                    .map(|(k, c)| format!("{} {c}", style_sheet::role_name(*k)))
                    .collect();
                r.push_str(&format!("  {:>3}  {}\n", n + 1, roles.join(", ")));
            }
            reports.push(r);
        }
    }
    for r in reports {
        println!("\n{r}");
    }
    0
}

fn corpus(dirs: &[PathBuf], names: bool, show: bool) -> u8 {
    let mut scripts: Vec<PathBuf> = paths::real_fixtures()
        .into_iter()
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("pdf")))
        .collect();
    for d in dirs {
        crate::audit::pdfs_under(d, &mut scripts);
    }
    if scripts.is_empty() {
        eprintln!("xtask style-sheet: no real scripts (fixtures/ is empty; add --dir)");
        return 2;
    }
    println!(
        "{:<26} {:>5}  {:<7} {:>7}  {:>5}  frame",
        "script", "paras", "styles", "today", "mixed"
    );
    let mut reports = Vec::new();
    for (n, path) in scripts.iter().enumerate() {
        let label = if names {
            paths::stem(path)
        } else {
            format!("script {}", n + 1)
        };
        let learned = std::fs::read(path).ok().and_then(learn);
        let Some((sheet, _)) = learned.filter(|(s, _)| s.paragraphs > 0) else {
            println!("{label:<26} no text read");
            continue;
        };
        println!(
            "{:<26} {}  {:>5}  {}",
            label,
            summary(&sheet),
            sheet.styles.iter().filter(|s| s.mixed()).count(),
            frame_cell(&sheet)
        );
        if show {
            reports.push(format!("== {label} ==\n{}", sheet.report()));
        }
    }
    for r in reports {
        println!("\n{r}");
    }
    0
}

pub fn main(args: &[String]) -> u8 {
    let mut sheets = Vec::new();
    let mut dirs = Vec::new();
    let (mut use_corpus, mut names, mut show) = (false, false, false);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--sheet" => match it.next() {
                Some(s) => sheets.push(s.clone()),
                None => {
                    eprintln!("xtask style-sheet: --sheet needs a name");
                    return 2;
                }
            },
            "--dir" => match it.next() {
                Some(d) => dirs.push(PathBuf::from(d)),
                None => {
                    eprintln!("xtask style-sheet: --dir needs a folder");
                    return 2;
                }
            },
            "--corpus" => use_corpus = true,
            "--names" => names = true,
            "--show" => show = true,
            "--help" | "-h" => {
                println!("{USAGE}");
                return 0;
            }
            other => {
                eprintln!("xtask style-sheet: no option \"{other}\" (see --help)");
                return 2;
            }
        }
    }
    if use_corpus {
        if !sheets.is_empty() {
            eprintln!("xtask style-sheet: --sheet is for the fuzzer, not --corpus");
            return 2;
        }
        corpus(&dirs, names, show)
    } else {
        if !dirs.is_empty() || names {
            eprintln!("xtask style-sheet: --dir and --names go with --corpus");
            return 2;
        }
        fuzz(&sheets, show)
    }
}
