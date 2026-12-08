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

It needs a nightly compiler, and cargo-fuzz 0.13.2 installed with its own lock
(`cargo install cargo-fuzz --version 0.13.2 --locked`). Then, for seven minutes
of one target:

```bash
./run.sh document
```

It checks the age of every crate in this folder's lock first, and builds with
`--locked`: cargo-fuzz has no such option, so left alone it would replace a
stale lock with crates published today. If it says the lock is stale, run
`cargo update --workspace --offline` and check that only our own crates changed.

`document` catches a panic, as a conversion does, and still reports one in
sp-pdf's own code. A file that fails lands in `artifacts/`, which git ignores:
fix the cause, add a test, and keep the file private until the fix is released.
