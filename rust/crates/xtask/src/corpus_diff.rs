//! `cargo xtask corpus-diff`: what a change does to the real scripts.
//! Converts every one with two builds of the CLI, an old and a new, and
//! compares the parser's element lists (each element's role and text).
//!
//! The frozen TypeScript answers say whether the parser changed on the
//! committed fixtures; the layout fuzzer says whether it got better on
//! invented ones. Neither says what a change does to a real script, and
//! that is the question every parser change has to answer: on a plain
//! script, every changed paragraph is either a fix someone looked at or a
//! regression. Local only, like audit-corpus: it reads the gitignored
//! scripts in root fixtures/ (and any --dir), and prints scripts by number,
//! never a title, unless --names is given.
//!
//! The two lists are aligned by text (Myers, as the fuzzer aligns words),
//! so a paragraph that only changed role pairs with itself and shows as a
//! role change; text that was joined, split or lost shows as removed on
//! the old side and added on the new.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

use crate::layout_fuzz::score::matched_pairs;
use crate::paths;

pub const USAGE: &str = "\
usage: cargo xtask corpus-diff (--old <bin> | --old-ref <ref>) [options]

Converts every real script with two builds of the CLI and compares the
parser's element lists, role and text. Prints, per script, how many
paragraphs changed, by role; --show prints each change with the elements
around it. Scripts are numbered, not named, unless --names.

  --old <bin>         the old CLI binary
  --old-ref <ref>     build the old CLI from this git ref instead (exported
                      with git archive, built in its own folder beside this
                      checkout's build folder)
  --new <bin>         the new CLI binary (default: build this checkout)
  --dir <folder>      also every PDF under <folder> (repeatable)
  --names             print each script's file name (local use only: real
                      titles must never reach a commit or a doc)
  --show              print each change, with its page and its neighbours

Scripts: the PDFs in root fixtures/, plus every PDF under each --dir.

Exit: 0 no script changed, 1 something changed, 2 could not run.";

/// One element as the diff sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct El {
    pub kind: String,
    pub text: String,
    pub page: u64,
}

impl El {
    pub fn of(v: &Value) -> El {
        El {
            kind: v["type"].as_str().unwrap_or("").to_string(),
            text: v["text"].as_str().unwrap_or("").trim().to_string(),
            page: v["pageNum"].as_u64().unwrap_or(0),
        }
    }
}

/// One step of the walk from the old list to the new.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Same text, same role: (old index, new index).
    Same(usize, usize),
    /// Same text, another role.
    Role(usize, usize),
    /// Only in the old list.
    Removed(usize),
    /// Only in the new list.
    Added(usize),
}

impl Step {
    pub fn changed(self) -> bool {
        !matches!(self, Step::Same(..))
    }
}

/// The most edits an alignment may need; past it, every element counts as
/// changed (a script that different needs reading, not counting).
const MAX_EDITS: usize = 20_000;

/// The walk from `old` to `new`, aligned by text.
pub fn steps(old: &[El], new: &[El]) -> Vec<Step> {
    let mut ids: std::collections::HashMap<&str, u32> = std::collections::HashMap::new();
    let mut a: Vec<u32> = Vec::with_capacity(old.len());
    let mut b: Vec<u32> = Vec::with_capacity(new.len());
    for (list, out) in [(old, &mut a), (new, &mut b)] {
        for e in list {
            let next = ids.len() as u32;
            out.push(*ids.entry(e.text.as_str()).or_insert(next));
        }
    }
    let pairs = matched_pairs(&a, &b, MAX_EDITS).unwrap_or_default();
    let mut out = Vec::new();
    let (mut i, mut j) = (0, 0);
    for (pi, pj) in pairs.into_iter().chain([(old.len(), new.len())]) {
        out.extend((i..pi).map(Step::Removed));
        out.extend((j..pj).map(Step::Added));
        if pi < old.len() && pj < new.len() {
            out.push(if old[pi].kind == new[pj].kind {
                Step::Same(pi, pj)
            } else {
                Step::Role(pi, pj)
            });
        }
        (i, j) = (pi + 1, pj + 1);
    }
    out
}

/// What changed, counted: "old>new n" for role changes, "-role n" for
/// removed text and "+role n" for added, most frequent first.
pub fn counts(old: &[El], new: &[El], steps: &[Step]) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = Vec::new();
    for s in steps {
        let key = match *s {
            Step::Same(..) => continue,
            Step::Role(i, j) => format!("{}>{}", old[i].kind, new[j].kind),
            Step::Removed(i) => format!("-{}", old[i].kind),
            Step::Added(j) => format!("+{}", new[j].kind),
        };
        match out.iter_mut().find(|(k, _)| *k == key) {
            Some(slot) => slot.1 += 1,
            None => out.push((key, 1)),
        }
    }
    out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    out
}

/// Each run of changes with one unchanged element either side, as text.
pub fn show(old: &[El], new: &[El], steps: &[Step]) -> String {
    let line = |mark: &str, kind: &str, e: &El| {
        let text: String = e.text.chars().take(72).collect();
        format!("          {mark} {kind:<22} {text}\n")
    };
    let render = |s: &Step| match *s {
        Step::Same(i, _) => line("=", &old[i].kind, &old[i]),
        Step::Role(i, j) => line("~", &format!("{}>{}", old[i].kind, new[j].kind), &new[j]),
        Step::Removed(i) => line("-", &old[i].kind, &old[i]),
        Step::Added(j) => line("+", &new[j].kind, &new[j]),
    };
    let page = |s: &Step| match *s {
        Step::Same(_, j) | Step::Role(_, j) | Step::Added(j) => new[j].page,
        Step::Removed(i) => old[i].page,
    };
    let mut out = String::new();
    let mut k = 0;
    while k < steps.len() {
        if !steps[k].changed() {
            k += 1;
            continue;
        }
        let start = k;
        while k < steps.len() && steps[k].changed() {
            k += 1;
        }
        out.push_str(&format!("        p{}:\n", page(&steps[start])));
        if start > 0 {
            out.push_str(&render(&steps[start - 1]));
        }
        for s in &steps[start..k] {
            out.push_str(&render(s));
        }
        if k < steps.len() {
            out.push_str(&render(&steps[k]));
        }
    }
    out
}

/// Every PDF under `dir`, at any depth.
fn pdfs_under(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in read.filter_map(Result::ok) {
        let p = entry.path();
        if p.is_dir() {
            pdfs_under(&p, out);
        } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("pdf")) {
            out.push(p);
        }
    }
}

/// Build the CLI from `git_ref`: the ref's rust/ exported with git archive
/// to one fixed folder (so its build folder can be reused from run to run,
/// as one checkout's is), and built there into its own build folder.
fn build_ref(git_ref: &str) -> Result<PathBuf, String> {
    let ours = paths::target_dir();
    let base = ours
        .parent()
        .ok_or("this checkout's build folder has no parent")?;
    let src = base.join("corpus-diff-src");
    let target = base.join("corpus-diff-old");
    let _ = std::fs::remove_dir_all(&src);
    std::fs::create_dir_all(&src).map_err(|e| format!("cannot make {}: {e}", src.display()))?;
    let archive = Command::new("git")
        .args(["archive", "--format=tar", git_ref, "rust"])
        .current_dir(paths::repo_root())
        .output()
        .map_err(|e| format!("could not run git archive: {e}"))?;
    if !archive.status.success() {
        return Err(format!(
            "git archive {git_ref} failed: {}",
            String::from_utf8_lossy(&archive.stderr).trim()
        ));
    }
    let mut tar = Command::new("tar")
        .args(["-x", "-C"])
        .arg(&src)
        .stdin(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("could not run tar: {e}"))?;
    {
        use std::io::Write;
        let mut stdin = tar.stdin.take().ok_or("tar has no stdin")?;
        stdin
            .write_all(&archive.stdout)
            .map_err(|e| format!("could not feed tar: {e}"))?;
    }
    if !tar.wait().map_err(|e| e.to_string())?.success() {
        return Err("tar could not unpack the old tree".into());
    }
    let ws = src.join("rust");
    eprintln!("corpus-diff: building the CLI at {git_ref}");
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let status = Command::new(cargo)
        .args([
            "build",
            "--quiet",
            "--release",
            "--locked",
            "--package",
            "sp-cli",
            "--bin",
            sp_release::names::CLI_EXE,
        ])
        .env("CARGO_TARGET_DIR", &target)
        .current_dir(&ws)
        .status()
        .map_err(|e| format!("could not build the old CLI: {e}"))?;
    if !status.success() {
        return Err(format!("the CLI at {git_ref} did not build"));
    }
    let exe = format!(
        "{}{}",
        sp_release::names::CLI_EXE,
        std::env::consts::EXE_SUFFIX
    );
    Ok(target.join("release").join(exe))
}

pub fn main(args: &[String]) -> u8 {
    let mut dirs: Vec<PathBuf> = Vec::new();
    let mut names = false;
    let mut show_each = false;
    let mut old: Option<PathBuf> = None;
    let mut old_ref: Option<String> = None;
    let mut new: Option<PathBuf> = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || {
            let v = it.next().cloned();
            if v.is_none() {
                eprintln!("xtask corpus-diff: {a} needs a value");
            }
            v
        };
        match a.as_str() {
            "--dir" => match value() {
                Some(d) => dirs.push(PathBuf::from(d)),
                None => return 2,
            },
            "--old" => match value() {
                Some(p) => old = Some(PathBuf::from(p)),
                None => return 2,
            },
            "--old-ref" => match value() {
                Some(r) => old_ref = Some(r),
                None => return 2,
            },
            "--new" => match value() {
                Some(p) => new = Some(PathBuf::from(p)),
                None => return 2,
            },
            "--names" => names = true,
            "--show" => show_each = true,
            "--help" | "-h" => {
                println!("{USAGE}");
                return 0;
            }
            other => {
                eprintln!("xtask corpus-diff: no option \"{other}\" (see --help)");
                return 2;
            }
        }
    }
    if old.is_some() == old_ref.is_some() {
        eprintln!("xtask corpus-diff: give one of --old <bin> or --old-ref <ref> (see --help)");
        return 2;
    }

    let mut scripts: Vec<PathBuf> = paths::real_fixtures()
        .into_iter()
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("pdf")))
        .collect();
    for d in &dirs {
        pdfs_under(d, &mut scripts);
    }
    let mut seen = Vec::new();
    scripts.retain(|p| {
        let key = p.canonicalize().unwrap_or_else(|_| p.clone());
        let fresh = !seen.contains(&key);
        seen.push(key);
        fresh
    });
    if scripts.is_empty() {
        eprintln!("xtask corpus-diff: no real scripts (root fixtures/ is empty; try --dir)");
        return 2;
    }

    let old = match (old, old_ref) {
        (Some(p), _) => p,
        (None, Some(r)) => match build_ref(&r) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("xtask corpus-diff: {e}");
                return 2;
            }
        },
        (None, None) => unreachable!("checked above"),
    };
    let new = match new {
        Some(p) => p,
        None => match crate::parity::rust_cli(None) {
            Ok(Some(p)) => p,
            Ok(None) => {
                eprintln!("xtask corpus-diff: there is no sp-cli crate to build");
                return 2;
            }
            Err(e) => {
                eprintln!("xtask corpus-diff: {e}");
                return 2;
            }
        },
    };
    for (side, bin) in [("old", &old), ("new", &new)] {
        if !bin.is_file() {
            eprintln!(
                "xtask corpus-diff: the {side} CLI is not there: {}",
                bin.display()
            );
            return 2;
        }
    }

    let work =
        std::env::temp_dir().join(format!("method-reader-corpus-diff-{}", std::process::id()));
    let mut changed_scripts = 0;
    let mut changed_total = 0;
    let mut failed = 0;
    for (n, pdf) in scripts.iter().enumerate() {
        let n = n + 1;
        let label = if names {
            format!(
                "{n:>3} {}",
                pdf.file_stem().unwrap_or_default().to_string_lossy()
            )
        } else {
            format!("{n:>3}")
        };
        let a = crate::audit::elements_of(&old, pdf, &work.join("old"));
        let b = crate::audit::elements_of(&new, pdf, &work.join("new"));
        let (a, b) = match (a, b) {
            (Ok(a), Ok(b)) => (a, b),
            (Err(_), Err(_)) => {
                failed += 1;
                println!("{label}  not converted by either build");
                continue;
            }
            (Err(e), Ok(_)) => {
                changed_scripts += 1;
                println!("{label}  CHANGED  the old build did not convert it: {e}");
                continue;
            }
            (Ok(_), Err(e)) => {
                changed_scripts += 1;
                println!("{label}  CHANGED  the new build did not convert it: {e}");
                continue;
            }
        };
        let a: Vec<El> = a.iter().map(El::of).collect();
        let b: Vec<El> = b.iter().map(El::of).collect();
        let st = steps(&a, &b);
        let c = counts(&a, &b, &st);
        let total: usize = c.iter().map(|(_, n)| n).sum();
        if total == 0 {
            println!("{label}  same     {} elements", a.len());
            continue;
        }
        changed_scripts += 1;
        changed_total += total;
        let summary: Vec<String> = c.iter().map(|(k, n)| format!("{k} {n}")).collect();
        println!("{label}  CHANGED  {total}: {}", summary.join(", "));
        if show_each {
            print!("{}", show(&a, &b, &st));
        }
    }
    let _ = std::fs::remove_dir_all(&work);
    println!(
        "corpus-diff: {} scripts, {changed_scripts} changed, {changed_total} changes, {failed} not converted",
        scripts.len()
    );
    u8::from(changed_scripts > 0)
}
