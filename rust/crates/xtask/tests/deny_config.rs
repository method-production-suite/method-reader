//! rust/deny.toml and the CI job that runs it. Each advisory deny.toml lets
//! through carries its reason, and CI runs `cargo deny check` on every push.

mod repo_common;

use repo_common::*;

#[test]
fn every_ignored_advisory_says_why() {
    let deny = read("rust/deny.toml");
    let ids: Vec<&str> = deny
        .lines()
        .filter(|l| l.trim_start().starts_with("{ id = \"RUSTSEC-"))
        .collect();
    // Named, not counted: a new exception is a decision, made here too.
    // The first three were known at the cutover (2026-10-12); 0370 to 0372
    // are zbus 5's helper crates, folded into zbus 6 (2026-10-16); 0429 is
    // glib's unsound iterator, surfaced by `unsound = "all"` (2026-11-06);
    // 0543 is chrono, unmaintained, reached only through the Worker
    // (2026-11-17).
    let named: Vec<&str> = ids
        .iter()
        .filter_map(|l| l.split("id = \"").nth(1).and_then(|r| r.split('"').next()))
        .collect();
    assert_eq!(
        named,
        [
            "RUSTSEC-2024-0370",
            "RUSTSEC-2026-0192",
            "RUSTSEC-2024-0449",
            "RUSTSEC-2026-0370",
            "RUSTSEC-2026-0371",
            "RUSTSEC-2026-0372",
            "RUSTSEC-2024-0429",
            "RUSTSEC-2026-0543",
        ],
        "every ignored advisory, in order: {ids:?}"
    );
    for line in ids {
        let reason = line
            .split("reason = \"")
            .nth(1)
            .and_then(|r| r.split('"').next())
            .unwrap_or_default();
        assert!(reason.len() > 20, "{line}");
    }
}

#[test]
fn the_licenses_allowed_are_named_in_the_notices() {
    let deny = read("rust/deny.toml");
    let notices = read("THIRD-PARTY-NOTICES.md");
    let at = deny.find("allow = [").expect("the allow list");
    let list = &deny[at..deny[at..].find(']').map(|e| at + e).unwrap()];
    let mut n = 0;
    for l in list.lines().skip(1) {
        let Some(name) = l.trim().strip_prefix('"').and_then(|l| l.split('"').next()) else {
            continue;
        };
        n += 1;
        // The notices name a license by its SPDX id somewhere in their tables.
        let id = name.split(" WITH ").next().unwrap();
        assert!(
            notices.contains(id),
            "{name} is allowed but the notices never name it"
        );
    }
    assert!(n >= 10, "{n}");
}

#[test]
fn cargo_deny_runs_on_every_change_and_in_the_weekly_build() {
    for file in ["checks.yml", "full.yml"] {
        let wf = workflow(file);
        let deny = job(&wf, "deny");
        assert!(run_text(deny).contains("cargo deny check"), "{file}");
        assert!(
            run_text(deny).contains("cargo install cargo-deny --version"),
            "{file}"
        );
    }
}

#[test]
fn a_vendored_crate_s_advisories_are_watched_at_its_own_version() {
    // cargo deny says nothing of a copied crate, so vendor/advisories names the
    // published one, and CI checks that too.
    let vendor = root().join("rust/vendor");
    let read = |p: std::path::PathBuf| std::fs::read_to_string(&p).expect("reads");
    let watched = read(vendor.join("advisories/Cargo.lock"));
    let mut copies = 0;
    for entry in std::fs::read_dir(&vendor).unwrap() {
        let dir = entry.unwrap().path();
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        if name == "advisories" {
            continue;
        }
        let manifest = read(dir.join("Cargo.toml"));
        let version = manifest
            .lines()
            .find_map(|l| l.strip_prefix("version = "))
            .expect("a version");
        assert!(
            watched.contains(&format!("name = \"{name}\"\nversion = {version}\n")),
            "{name} {version} is not in vendor/advisories"
        );
        copies += 1;
    }
    assert_eq!(copies, 1);
    for file in ["checks.yml", "full.yml"] {
        let text = read(root().join(".github/workflows").join(file));
        assert!(
            text.contains(
                "--manifest-path vendor/advisories/Cargo.toml --config deny.toml check advisories"
            ),
            "{file}"
        );
    }
}
