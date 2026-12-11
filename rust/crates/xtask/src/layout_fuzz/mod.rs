//! `cargo xtask layout-fuzz`: how well the parser reads one invented script
//! printed under many style sheets, scored against the role every paragraph
//! was written as.
//!
//! The frozen TypeScript answers can say whether the parser changed, never
//! whether it got better: they hold its mistakes too. This can, because the
//! truth is known. Each sheet prints the same script (content.rs) with
//! different paper, margins, indents, sizes, faces, heading styles and
//! margin furniture (sheet.rs, render.rs); each PDF goes through the real
//! sp-pdf and sp-parser; and each paragraph's role is compared with the
//! one it was written as (score.rs).
//!
//! The run's numbers are kept in tools/layout-fuzz-baseline.tsv, and a run
//! that differs from it fails, both ways: a change that makes a sheet worse
//! must be seen, and one that makes it better must be recorded
//! (`--accept`), so the file always says what the parser does today.
//! Nothing is written to disk unless `--keep` asks for the PDFs.

pub mod content;
pub mod render;
pub mod score;
pub mod sheet;

use std::path::{Path, PathBuf};

use sp_model::ElementType;

use content::{Para, ROLES, role_name};
use score::Score;
use sheet::Sheet;

pub const USAGE: &str = "\
usage: cargo xtask layout-fuzz [options]

Prints one invented script under many style sheets (paper, margins,
indents, cue position, dialogue width, sizes 10 to 14pt, a second face,
bold or underlined headings, centered cues, scene numbers, revision marks,
page headers), reads each PDF with the real parser, and scores every
paragraph's role against the role it was written as. Prints accuracy per
role per sheet, and which roles were mistaken for which.

Compares the run with tools/layout-fuzz-baseline.tsv and fails on any
difference, better or worse, so the file always holds today's numbers.

  --show            print every miss, with its text
  --sheet <name>    only this sheet (repeatable); compares only those rows
  --seed <n>        the seed for the random sheets (default 1)
  --random <n>      how many random sheets (default 12); a run with a
                    different seed or count is not compared
  --keep <folder>   also write each sheet's PDF there, to look at
  --accept          write this run's numbers as the new baseline

Exit: 0 same as the baseline, 1 different, 2 could not run.";

pub const DEFAULT_SEED: u64 = 1;
pub const DEFAULT_RANDOM: usize = 12;

/// The baseline, from the repository root.
pub const BASELINE: &str = "tools/layout-fuzz-baseline.tsv";

/// Every sheet a run with these settings prints.
pub fn sheets(seed: u64, random: usize) -> Vec<Sheet> {
    let mut out = sheet::named();
    out.extend(sheet::random(seed, random));
    out
}

/// The parser's elements for one PDF, as (role, text), title page, page
/// numbers and pictures left out. `None` when the PDF could not be read
/// or the parser panicked.
pub fn parse(pdf: Vec<u8>) -> Option<Vec<(ElementType, String)>> {
    std::panic::catch_unwind(move || {
        let facts = sp_pdf::read(pdf).ok()?;
        let lines = sp_parser::extract::extract_text(&facts, None, None)
            .text
            .lines;
        let parsed = sp_parser::parse_lines(&lines, &[]);
        Some(
            parsed
                .elements
                .into_iter()
                .filter(score::scored)
                .map(|e| (e.kind, e.text))
                .collect(),
        )
    })
    .ok()
    .flatten()
}

/// Print, parse and score every sheet, on as many threads as there are
/// cores. Results come back in sheet order.
pub fn run(sheets: &[Sheet], script: &[Para], keep: Option<&Path>) -> Vec<Score> {
    let threads = std::thread::available_parallelism()
        .map_or(4, std::num::NonZero::get)
        .min(sheets.len().max(1));
    let chunk = sheets.len().div_ceil(threads.max(1)).max(1);
    std::thread::scope(|scope| {
        let handles: Vec<_> = sheets
            .chunks(chunk)
            .map(|part| {
                scope.spawn(move || {
                    part.iter()
                        .map(|s| {
                            let pdf = render::pdf(s, script);
                            if let Some(dir) = keep {
                                let _ = std::fs::write(dir.join(format!("{}.pdf", s.name)), &pdf);
                            }
                            match parse(pdf) {
                                Some(got) => score::score(script, &got),
                                None => score::score(script, &[]),
                            }
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().expect("a fuzz thread panicked"))
            .collect()
    })
}

fn cell((right, total): (usize, usize)) -> String {
    if total == 0 {
        "-".into()
    } else {
        format!("{right}/{total}")
    }
}

fn pct(right: usize, total: usize) -> String {
    if total == 0 {
        "-".into()
    } else {
        format!("{:.1}%", right as f64 * 100.0 / total as f64)
    }
}

/// The baseline file's header.
fn baseline_header() -> String {
    let roles: Vec<&str> = ROLES.iter().map(|r| role_name(*r)).collect();
    format!(
        "# cargo xtask layout-fuzz: the parser's score on every sheet, right/total \
         paragraphs per role,\n\
         # and words the parse has that the script does not (extra). Written by --accept; \
         a run that\n\
         # differs fails, so this always says what the parser does today.\n\
         sheet\t{}\textra",
        roles.join("\t")
    )
}

/// One sheet's baseline row.
fn baseline_row(name: &str, s: &Score) -> String {
    let cells: Vec<String> = s.roles.iter().map(|r| cell(*r)).collect();
    format!("{name}\t{}\t{}", cells.join("\t"), s.extra_words)
}

/// The whole baseline file for a run.
pub fn baseline_text(sheets: &[Sheet], scores: &[Score]) -> String {
    let mut out = baseline_header();
    out.push('\n');
    for (s, sc) in sheets.iter().zip(scores) {
        out.push_str(&baseline_row(&s.name, sc));
        out.push('\n');
    }
    out
}

/// The committed baseline's rows, by sheet name.
pub fn read_baseline(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.starts_with("sheet\t") && !l.trim().is_empty())
        .map(|l| {
            (
                l.split('\t').next().unwrap_or("").to_string(),
                l.to_string(),
            )
        })
        .collect()
}

/// The differences between a run and the baseline, one line each.
pub fn compare(sheets: &[Sheet], scores: &[Score], baseline: &str) -> Vec<String> {
    let old = read_baseline(baseline);
    let mut out = Vec::new();
    for (s, sc) in sheets.iter().zip(scores) {
        let row = baseline_row(&s.name, sc);
        match old.iter().find(|(n, _)| *n == s.name) {
            None => out.push(format!("{}: not in the baseline", s.name)),
            Some((_, was)) if *was == row => {}
            Some((_, was)) => {
                let was: Vec<&str> = was.split('\t').collect();
                let now: Vec<&str> = row.split('\t').collect();
                let names: Vec<&str> = ROLES
                    .iter()
                    .map(|r| role_name(*r))
                    .chain(["extra"])
                    .collect();
                let changes: Vec<String> = names
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| was.get(i + 1) != now.get(i + 1))
                    .map(|(i, n)| {
                        format!(
                            "{n} {} -> {}",
                            was.get(i + 1).unwrap_or(&"?"),
                            now.get(i + 1).unwrap_or(&"?")
                        )
                    })
                    .collect();
                out.push(format!("{}: {}", s.name, changes.join(", ")));
            }
        }
    }
    out
}

/// The report: a table, then for each sheet with misses what was mistaken
/// for what (and with `show`, every missed paragraph).
pub fn report(sheets: &[Sheet], scores: &[Score], show: bool) -> String {
    let mut out = String::new();
    let width = sheets
        .iter()
        .map(|s| s.name.len())
        .max()
        .unwrap_or(5)
        .max(8);
    let roles: Vec<String> = ROLES
        .iter()
        .map(|r| format!("{:>9}", role_name(*r)))
        .collect();
    out.push_str(&format!(
        "{:<width$}  {}  {:>7}  {:>5}\n",
        "sheet",
        roles.join(" "),
        "all",
        "extra"
    ));
    let mut sums = [(0usize, 0usize); ROLES.len()];
    for (s, sc) in sheets.iter().zip(scores) {
        let cells: Vec<String> = sc
            .roles
            .iter()
            .map(|r| format!("{:>9}", cell(*r)))
            .collect();
        for (sum, r) in sums.iter_mut().zip(sc.roles) {
            sum.0 += r.0;
            sum.1 += r.1;
        }
        out.push_str(&format!(
            "{:<width$}  {}  {:>7}  {:>5}\n",
            s.name,
            cells.join(" "),
            pct(sc.right(), sc.total()),
            sc.extra_words
        ));
    }
    let cells: Vec<String> = sums
        .iter()
        .map(|(r, t)| format!("{:>9}", pct(*r, *t)))
        .collect();
    let (r, t) = sums.iter().fold((0, 0), |(a, b), (r, t)| (a + r, b + t));
    out.push_str(&format!(
        "{:<width$}  {}  {:>7}\n",
        "every sheet",
        cells.join(" "),
        pct(r, t)
    ));

    for (s, sc) in sheets.iter().zip(scores) {
        if sc.misses.is_empty() && (!show || sc.extra_words == 0) {
            continue;
        }
        out.push_str(&format!("\n{} ({})\n", s.name, sheet::describe(s)));
        // truth -> got, counted.
        let mut kinds: Vec<((ElementType, Option<ElementType>), usize)> = Vec::new();
        for m in &sc.misses {
            match kinds.iter_mut().find(|(k, _)| *k == (m.truth, m.got)) {
                Some(slot) => slot.1 += 1,
                None => kinds.push(((m.truth, m.got), 1)),
            }
        }
        kinds.sort_by_key(|k| std::cmp::Reverse(k.1));
        let got = |g: Option<ElementType>| g.map_or("missing", role_name);
        let line: Vec<String> = kinds
            .iter()
            .map(|((t, g), n)| format!("{} as {} {n}", role_name(*t), got(*g)))
            .collect();
        if !line.is_empty() {
            out.push_str(&format!("  {}\n", line.join(", ")));
        }
        if show {
            if sc.extra_words > 0 {
                out.push_str(&format!(
                    "    extra words, the first few: {}\n",
                    sc.extra_sample.join(" ")
                ));
            }
            for m in &sc.misses {
                let text: String = m.text.chars().take(64).collect();
                out.push_str(&format!(
                    "    #{:<4} {:>8} as {:<8} {text}\n",
                    m.para,
                    role_name(m.truth),
                    got(m.got)
                ));
            }
        }
    }
    out
}

pub fn main(args: &[String]) -> u8 {
    let mut show = false;
    let mut accept = false;
    let mut only: Vec<String> = Vec::new();
    let mut seed = DEFAULT_SEED;
    let mut random = DEFAULT_RANDOM;
    let mut keep: Option<PathBuf> = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = |what: &str| {
            it.next().cloned().ok_or_else(|| {
                eprintln!("xtask layout-fuzz: {a} needs {what}");
            })
        };
        match a.as_str() {
            "--show" => show = true,
            "--accept" => accept = true,
            "--sheet" => match value("a sheet name") {
                Ok(v) => only.push(v),
                Err(()) => return 2,
            },
            "--keep" => match value("a folder") {
                Ok(v) => keep = Some(PathBuf::from(v)),
                Err(()) => return 2,
            },
            "--seed" | "--random" => {
                let Ok(v) = value("a number") else { return 2 };
                let Ok(n) = v.parse::<u64>() else {
                    eprintln!("xtask layout-fuzz: {a} needs a number, not \"{v}\"");
                    return 2;
                };
                if a == "--seed" {
                    seed = n;
                } else {
                    random = n as usize;
                }
            }
            "--help" | "-h" => {
                println!("{USAGE}");
                return 0;
            }
            other => {
                eprintln!("xtask layout-fuzz: no option \"{other}\" (see --help)");
                return 2;
            }
        }
    }
    let defaults = seed == DEFAULT_SEED && random == DEFAULT_RANDOM;
    if accept && (!defaults || !only.is_empty()) {
        eprintln!(
            "xtask layout-fuzz: --accept writes the default run only (no --sheet, --seed or --random)"
        );
        return 2;
    }
    let mut sheets = sheets(seed, random);
    if !only.is_empty() {
        if let Some(missing) = only.iter().find(|n| !sheets.iter().any(|s| s.name == **n)) {
            eprintln!("xtask layout-fuzz: no sheet \"{missing}\"");
            return 2;
        }
        sheets.retain(|s| only.contains(&s.name));
    }
    if let Some(dir) = &keep
        && let Err(e) = std::fs::create_dir_all(dir)
    {
        eprintln!("xtask layout-fuzz: cannot make {}: {e}", dir.display());
        return 2;
    }

    let script = content::script();
    let started = std::time::Instant::now();
    let scores = run(&sheets, &script, keep.as_deref());
    print!("{}", report(&sheets, &scores, show));
    println!(
        "\nlayout-fuzz: {} sheets, {} paragraphs each, seed {seed}, {:.1}s",
        sheets.len(),
        script.len(),
        started.elapsed().as_secs_f64()
    );

    let path = crate::paths::repo_root().join(BASELINE);
    if accept {
        if let Err(e) = std::fs::write(&path, baseline_text(&sheets, &scores)) {
            eprintln!("xtask layout-fuzz: cannot write {BASELINE}: {e}");
            return 2;
        }
        println!("layout-fuzz: wrote {BASELINE}");
        return 0;
    }
    if !defaults {
        println!("layout-fuzz: not the default seed and count, so not compared with {BASELINE}");
        return 0;
    }
    let baseline = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("xtask layout-fuzz: cannot read {BASELINE}: {e}");
            return 2;
        }
    };
    let diffs = compare(&sheets, &scores, &baseline);
    if diffs.is_empty() {
        println!("layout-fuzz: same as {BASELINE}");
        0
    } else {
        println!("layout-fuzz: differs from {BASELINE}:");
        for d in diffs {
            println!("  {d}");
        }
        println!("If every change is a fix, record it: cargo xtask layout-fuzz --accept");
        1
    }
}
