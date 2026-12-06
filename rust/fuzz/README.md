# Fuzzing

Feeds sp-pdf files it has never seen, looking for a crash, a hang or a run on
memory. Run it on your own machine before a release, and after a change to
sp-pdf or the copy of hayro-syntax. Not in CI: the logs are public, and they
print the file that caused a crash.

| Target | Reads |
|---|---|
| `document` | a whole PDF: its pages and their pictures |
| `content` | a page's content stream |
| `cmap` | a font's character map |
| `jpeg` | a JPEG |

It needs a nightly compiler and cargo-fuzz 0.13.2, installed with its own lock:
`cargo install cargo-fuzz --version 0.13.2 --locked`. From this folder, with
`CARGO_TARGET_DIR` set to `$HOME/.cache/method-target/screepub/fuzz`:

```bash
cargo metadata --locked --format-version 1 > /dev/null
mkdir -p corpus/document
cargo +nightly fuzz run -s none --fuzz-dir . document corpus/document ../../tests/fixtures -- \
  -dict=pdf.dict -max_len=200000 -rss_limit_mb=2048 -timeout=40 -max_total_time=420
```

The first line matters. cargo-fuzz has no `--locked`, so if the lock is out of
date it picks new crates by itself, some perhaps under 14 days old. If that line
fails, run `cargo update --workspace --offline`, check that only our own crates
changed, and check the lock's ages: `python3 -I scripts/check-crate-ages.py
--lock rust/fuzz/Cargo.lock`, from the top of the repository.

`document` catches a panic, as a conversion does, and still reports one in
sp-pdf's own code. A file that fails lands in `artifacts/`, which git ignores:
fix the cause, add a test, and keep the file private until the fix is released.
