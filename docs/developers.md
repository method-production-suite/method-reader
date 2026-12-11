# Method Reader for developers

Method Reader is a three-stage pipeline: PDF to Fountain to EPUB3 (and MOBI). The
`.fountain` in the middle is kept as a durable, editable file. Every
formatting behaviour is an option (`rust/crates/sp-model/src/options.rs`),
set in the window's Settings page and on the command line with
`--options file.json`. The registry of options, with the reason for each, is
[`formatting-options-log.md`](formatting-options-log.md).

Setting up, testing and sending a change: [CONTRIBUTING.md](../CONTRIBUTING.md).

## Install the command-line converter

The converter ships on its own for macOS, Linux and Windows. Download the
file for your machine from the
[latest release](https://github.com/method-production-suite/method-reader/releases/latest),
unpack it, and run it.

| Machine | File |
| --- | --- |
| Mac, Apple silicon or Intel | `method-reader-cli-macos.tar.gz` |
| Linux, Intel or AMD | `method-reader-cli-linux-x64.tar.gz` |
| Linux, ARM (Asahi, Raspberry Pi, ARM servers) | `method-reader-cli-linux-arm64.tar.gz` |
| Windows, 64-bit | `method-reader-cli-windows-x64.zip` |

```bash
tar -xzf method-reader-cli-linux-x64.tar.gz
./method-reader script.pdf
```

The Mac archive is one universal file, for Apple silicon and Intel, since
1.0.0; up to 0.13.0 it was `method-reader-cli-macos-arm64.tar.gz`, Apple
silicon only.

If you installed the converter with Homebrew: Method Reader is no longer
offered through Homebrew, and that copy will not be updated. Run
`brew uninstall method-reader` (or `brew uninstall screepub`) and use the
archives above; the app keeps updating itself.

The Mac archive is signed and notarized. `SHA256SUMS` on the release page
covers every archive, and every other download there. Not signed, and no
certificate is planned: Windows warns that the publisher is unknown before it
opens. On that screen choose **More info**, then **Run anyway**.

The window's own bundles (`.dmg`, `.exe`, `.deb`, `.rpm`) are listed in the
[README](../README.md#install). There is no Linux ARM package of the window;
`cargo xtask build-app-bundle --version <x.y.z> --out <dir> --arch arm64`,
run from `rust/` on an ARM machine, makes one by hand.

## The command line

```bash
method-reader <input.pdf | input.fountain> [options]
```

That is the installed converter. From a checkout, run the same thing from
`rust/` with `cargo run -p sp-cli --bin method-reader -- <input.pdf> [options]`;
every `method-reader` below works that way too.

`method-reader --help` is the full reference, and each verb has its own
`--help`. Some features are marked (beta): they work in our tests, but have
not been tried widely on real devices or apps yet, so tell us how they go.
They are the FDX, pictures in books, eject on Windows and Linux, and the
window's device requests and route reports. The options most people want:

| Option | Effect |
| --- | --- |
| `-o, --output <file>` | EPUB path (default `<input>.epub`; companions follow it) |
| `--library` | write into the library instead of beside the input (see below) |
| `--mobi` | also write a MOBI 6, for the oldest Kindles (text-only for now, see Pictures below) |
| `--azw3 <file>` | also write an AZW3 for Kindles over USB, made by Method Reader from the EPUB with nothing else installed |
| `--preview-html <file>` | also write the script as one self-contained HTML file |
| `--fdx <file>` | also write the script as a Final Draft file (beta; see [Final Draft (FDX)](#final-draft-fdx-beta)) |
| `--fountain <file>` / `--no-fountain` | where the intermediate `.fountain` goes, or skip it |
| `--options <file.json>` | formatting options (see the registry) |
| `--title` / `--author` | override detected metadata |
| `--force` | convert even if it doesn't look like a screenplay |
| `--json` | machine-readable result (the contract between the window and the engine) |
| `--progress` | NDJSON progress on **stderr** while converting: `{"progress":{"stage":...,"percent":N}}` ticks, plus one `{"progress":{"stage":"page","page":N,"paragraphs":[...]}}` line, sent once, for the first page that is not a title page, as plain paragraphs |
| `--debug` | dump classified elements as JSON |
| `--explain` | print the style sheet and page frame the parser learns from the PDF (or one JSON object with `--json`), and stop. Report only: it changes no conversion (docs/superpowers/specs/2026-12-10-learned-style-sheet-design.md, increment 1) |

### Pictures (beta)

A PDF's pictures (storyboard panels, photos, a designed title card) are kept
when they are art rather than page furniture, written as PNGs into a
`<stem>.images` folder beside the `.fountain`, and named there by
`[[img: ...]]` notes. The EPUB shows each one where it sat, and a title card
that opens the script becomes the book's cover; the `includeImages` and
`promoteCoverImage` options switch each off. AZW3 and KFX carry them, since
both are made from the EPUB. The engine's own `.mobi` does not yet:
it stays text-only until the pictures are tried on an older Kindle (registry
#19a). The `--json` answer gains `imagesPath` and `imageCount` when there are
pictures. The full rules are in the registry, entries #19, #19a and #19b.

A verb is only a verb when no file of that name exists, so a script saved as
`devices` still converts and `./devices` always means the file.

### Final Draft (FDX) (beta)

Method Reader can hand back the script itself, as a file to keep writing in,
not only a book to read. `--fdx <file>` on a conversion writes one beside
the other outputs, and `export` makes one from a book that is already
converted:

```bash
method-reader script.pdf --fdx script.fdx
method-reader export <file.epub> --for fdx --fountain <file.fountain> [--out <path>] [--json]
```

`export --for fdx` needs the script's `.fountain`, because that is what the
FDX is built from. Without `--out` it writes `<stem>.fdx` beside the book.
It is rebuilt on every call, and `--check` says whether the one beside the
book is newer than its `.fountain`.

The file opens in Final Draft, and Fade In, WriterDuet, Highland and Celtx
import it. It carries scene headings (with their scene numbers), action,
character cues with their extensions, parentheticals, dialogue, transitions,
lyrics, centered text, dual dialogue, forced page breaks, bold, italic and
underline, and a title page. Fountain notes (Method Reader's own formatting
and picture notes among them), sections, synopses and boneyard are left out,
so a picture carried out of the PDF never appears in the FDX. A
secondary heading such as LATER becomes a Shot, so it is not counted as a
scene. It names no fonts, margins or page layout, so the app that opens it
uses its own screenplay template.

It is a reconstruction from the PDF, so check it before you rely on it.
Revision colors and marks do not carry over, and neither do the exact page
breaks: the app lays the pages out again. The format version it declares is
one constant, `FDX_VERSION` in `rust/crates/sp-fdx/src/lib.rs`, in case an
older Final Draft refuses the file.

### OSF (beta)

The same script can also come out in the Open Screenplay Format, an open
XML format for screenplays:

```bash
method-reader export <file.epub> --for osf --fountain <file.fountain> [--out <path>] [--json]
```

It takes the FDX's route: built from the `.fountain` (so `--fountain` is
required), written as `<stem>.osf` beside the book without `--out`,
rebuilt on every call, and `--check` says whether it is current. It
carries the same elements as the FDX, a lyric as dialogue inside a speech
and as action outside one, and leaves out the same things. A paragraph
typed with hard returns stays one paragraph with its line breaks, the way
OSF keeps one. It names no fonts, margins or page layout either.

What it writes and why, from the format's published examples alone, and
the questions still open (among them the version it declares, one
constant, `OSF_VERSION` in `rust/crates/sp-osf/src/lib.rs`), are in
[the OSF design](superpowers/specs/2026-10-20-osf-out-design.md).

### Fountain input

A `.fountain` converts like a PDF, in the window (drop it, or Choose a
script) and on the command line (`method-reader script.fountain`, the same
flags and the same `--json` answer, less the counts only a PDF's pages give:
`pages`, `scenes`, `characters`). It skips the first half of the pipeline
and goes through the same second half a PDF does: a PDF converted to its
`.fountain`, and that `.fountain` converted again, gives the same EPUB bytes
(`sp-engine/tests/fountain_in.rs`).

A `.fountain` you choose has to be UTF-8 text with something in it, and one
with no scene heading and no dialogue is refused as not a screenplay, the PDF
refusal, which `--force` overrules. A `.fountain` in a library folder (one the
library made) is not checked again. Under `--library` the script's folder
keeps a copy of the `.fountain` and the pictures its notes name, the way it
keeps a PDF's, and the answer's `fountainPath` names that copy.

18 of the 20 formatting options apply, and one piece of syntax renders
differently than another tool would render it. See
[Fountain input](fountain-input.md).

## The library

Without `--library` the CLI writes beside its input. With it (the window
always passes it), the book, its `.fountain` and its settings file go
together in one folder per script:

| Platform | Library |
| --- | --- |
| macOS | `~/Documents/Method Reader` |
| Windows | `%USERPROFILE%\Documents\Method Reader` |
| Linux / other | `<Documents>/Method Reader`, where `<Documents>` is `XDG_DOCUMENTS_DIR` (from the environment, else from `~/.config/user-dirs.dirs`), and `~/Documents` when neither says otherwise |

Each script gets `<library>/<stem>/<stem>.epub`. Two different PDFs with the
same name do not share a folder: the second gets `<stem>-<hash>`, keyed on its
own path. The `source.json` in each folder records which PDF it came from. A
`<stem>.method-reader.json` sitting beside the PDF from an earlier conversion is
copied in the first time that script reaches the library.

Books made by the older Mac app sit flat in the same default folder
(`<folder>/<stem>.epub`). The window leaves those books alone.

`method-reader app-settings --set '{"libraryPath": "/some/folder"}'` chooses a
different folder (a full path), and `'{"libraryPath": null}'` goes back to the
default. The window's Convert page offers the same choice: **Change…** beside
the library line, and **Reset**. Precedence is `METHOD_READER_LIBRARY`, then the
chosen folder, then the platform default. Choosing a new folder moves
nothing: books already converted stay where they are.

### Settings and defaults

A conversion starts from, in order of precedence: flags on the command line,
the script's own saved settings (`method-reader settings`), the app defaults, and
Method Reader's own defaults. `method-reader app-settings` reads or writes the app
defaults as `formatDefaults`; the window's Settings page has **Use these for
new scripts**, which makes that script's settings the app defaults.

The first `--library` conversion of a PDF with no settings of its own saves
the settings it started from as that script's own, so a later change to the
app defaults reaches only scripts converted afterwards. That is the default,
**Keep its settings**; **Follow the defaults** (or
`app-settings --set '{"keepScriptSettings": false}'`) saves nothing, so a new
script follows the app defaults until it is tuned.

`app-settings --set` also takes three keys the window remembers:
`readerDevice` (the reader the person said is theirs; default `null`, none),
`animatePage` (whether the first page types in; default `true`) and
`typewriterSounds` (whether the typewriter sounds play; default `false`).

`method-reader reveal <file>` shows a converted file in the system's file manager.

`method-reader shape <file.fountain> [--json]` counts a script's shape for a
problem report, reading the `.fountain` the way every book is made from it:

```json
{"ok":true,"pages":18,"sceneHeadings":11,"cues":103,"dialogueBlocks":103,"dualExchanges":0,"pictures":0,"transitions":3}
```

The answer is integers only: no name, no word and no file name from the
script, and a refusal names neither. `pages` is one more than the script's
`= pg N` page markers, and is left out when it has none (a one-page script,
`showPageMarkers` off, or a `.fountain` written by hand). `pictures` counts
the `[[img: ...]]` notes that name a picture. The window's report sheet adds
these counts to an email only when the person ticks the box.

The app settings live in one small file outside the library, in the app's
data folder, which is named after the bundle identifier
(`com.methodreader.desktop`) and also holds the window's own storage:
`~/Library/Application Support/com.methodreader.desktop/settings.json` on
macOS, `%APPDATA%\com.methodreader.desktop\settings.json` on Windows, and
`$XDG_DATA_HOME/com.methodreader.desktop/settings.json` on Linux
(`~/.local/share/com.methodreader.desktop/settings.json` when
`XDG_DATA_HOME` is unset or not an absolute path). `METHOD_READER_CONFIG_DIR`
overrides that folder everywhere.

On Linux, 0.13 kept that folder in `$XDG_CONFIG_HOME` (`~/.config`). The
window moves it once, on first launch, to the place above, and carries the
0.12 folders (`~/.config/screepub`, `~/.config/com.darkwell.screepub`) straight
there too. A folder moves only when the new one is not there yet; nothing is
overwritten or deleted, and when a move cannot happen (another disk, a
locked folder) the old folder stays in use where it is. After a failed move
the move is not tried again: the first file the app writes in the new layout
creates the new folder, and from then on it reads each file from whichever
folder holds it. Nothing is lost, and the failure is logged on stderr.
Nothing moves when `METHOD_READER_CONFIG_DIR` or `SCREEPUB_CONFIG_DIR` is set.

The same data folder holds `recent.json`, the scripts you opened, newest
first, for the Method suite's launcher:

```json
[{"path": "/Users/you/Scripts/Field Notes.pdf", "opened": "2026-10-18T09:34:05Z"}]
```

`path` is the file you chose or dropped (never the library's copy), and
`opened` is an RFC 3339 time in UTC. A `--library` conversion records an
entry, which is every Convert in the window; a conversion with `-o` or
beside its input does not, and neither does anything inside the data
folder itself, so the built-in sample is never listed. The list keeps at
most 20 entries, one per file: a script opened again moves to the top, and
on Windows the same file spelled with different capitals is one entry. An
entry stays when its file is gone (the launcher shows it greyed), and keys
another program added to an entry are kept. A missing `recent.json` starts
a new list. A damaged one (not JSON, or not a list) is first kept as
`recent.json.damaged` beside it, replacing any older damaged copy, and the
conversion says so once on stderr. Each write holds a lock on
`recent.json.lock` beside the file, so the window and the command line
converting at the same moment both get their entry, and goes through a temp
file and a rename. A write that fails never fails the conversion: it is
noted on stderr and the book is made as usual.

## Devices and routes

```bash
method-reader devices [--quick] [--json]                # list connected e-readers
method-reader send <file> [--device <id>] [--json]      # send an existing file to one
method-reader export <file.epub> [--for epub|kindle|kfx|azw3|mobi|fountain|fdx]  # the file you would put on a reader
method-reader routes <file.epub> [--quick] [--json]     # every way this book can leave, best first
method-reader route <key> <file.epub> [--out <path>]    # Apple Books, Amazon, Mail, or save a copy
method-reader eject <volume> [--json]                   # safely remove a reader before unplugging
method-reader device-books <volume> [--json]            # the books on a reader, and which are the library's
method-reader device-remove <volume> <book> [--json]    # take one book off a reader (docs/device-library.md)
method-reader kfx-status [--json]                       # can this computer make KFX for a Kindle?
method-reader kfx-install [--json]                      # install the KFX plugin into Calibre (online)
```

`devices` lists USB-mounted Kindle, Kobo and tolino volumes, plus a
reMarkable if its USB web interface answers. `devices --quick` skips the
reMarkable probe, as `routes --quick` does. `send` delivers an existing file
and does not convert. For a mounted volume it copies the file where that
vendor indexes it; for a reMarkable it uploads over HTTP to the docked
tablet, which accepts only PDF and EPUB. With several readers connected,
`--device` is required.

`export --for` takes seven values:

- `epub`: the EPUB itself (the default).
- `kindle`: the Kindle file this computer makes: KFX where its tools are installed, and otherwise the AZW3 Method Reader writes itself.
- `kfx`: a KFX file, and only that.
- `azw3`: Method Reader's own AZW3, made from the EPUB with nothing else installed.
- `mobi`: the engine's own MOBI, for the oldest Kindles, and only that; the EPUB is left as it is. It needs `--fountain`.
- `fountain`: the script, for a screenwriting app. It needs `--fountain`, and that file must end in `.fountain`. With `--out`, the copy written there leaves out Method Reader's own `[[fmt: ...]]` and `[[img: ...]]` notes and keeps every other line as it is; the `.fountain` beside the book keeps them, because rebuilds read them, and an `--out` naming that file is refused while it carries one. Without `--out`, the answer names the `.fountain` beside the book, notes and all.
- `fdx` (beta): a Final Draft file rebuilt from the `.fountain` (see above).

`kfx` refuses, with an error, when this computer lacks the tools to make it;
`mobi` and `fountain` refuse without `--fountain`. The `--json` answer says
`"beta": true` for a file Method Reader still calls beta (the FDX and the OSF).
`export` never sends. It makes or reuses the file, and `send` moves it.

`eject <volume>` (beta on Windows and Linux) takes the full path of a reader that `devices` lists right
now, such as `/Volumes/Kindle` or `E:\`, and refuses any other disk. It runs
`diskutil eject` on macOS, `udisksctl unmount` then `power-off` on Linux (only
for a volume that is itself a mount point), and the shell's own Eject on
Windows (only for a whole drive, such as `E:\`, and then it waits up to five
seconds for the drive to go, because that verb reports success even when it
stays). A reader that will not eject (a file is open, say) fails with the code
`eject-failed`.

`routes` lists every other way out too (Apple Books, Amazon's Send to Kindle,
email, and saving a copy) with the one you chose last time marked. `route
<key>` performs one: `apple-books`, `send-to-kindle`, `email-to-kindle`,
`save-epub` or `save-kindle`. `route kindle-email-setup` opens Amazon's
Personal Document Settings page. The saves need an absolute `--out` path;
Apple Books and email are Mac only, and email needs Apple Mail as the default
mail app. Email refuses a book over 50 MB, Amazon's limit for email (it drops
a larger one without a word), and points to Send to Kindle, which takes up to
200 MB. `routes --quick` skips the second and a half spent looking for a
docked reMarkable.

A Kindle gets its best rendering from KFX, which needs Calibre, Amazon's
Kindle Previewer and the KFX Output plugin inside Calibre. `kfx-status` says
which are installed; `kfx-install` installs the plugin from Calibre's own
plugin index. Amazon makes no Kindle Previewer for Linux. Without all three,
a Kindle gets the AZW3 Method Reader writes itself, which needs nothing
installed. KFX is optional; email and Send to Kindle need no tools at all and
get Amazon's own conversion.

Only the Kindle has been run on a real device, and only from a Mac. Kobo,
tolino and reMarkable are tested against injected mounts and a stub tablet;
no reader has been connected on Linux or Windows. See
[the verification ledger](verification-ledger.md).

## Starting the window

The window's own program, `method-reader-app`, takes two flags for the
suite's launcher. The window opens as usual and then does what the Help item
of the same name does:

- `--open-sample` opens Field Station, the invented sample, as Help > Open
  Sample does: on any launch, whatever the "Open the sample the first time"
  switch says. The sample keeps to its own folder, `Sample`, in the app-data
  folder beside the window's storage, never in the library.
- `--check-for-updates` checks for updates, as Help > Check for Updates…
  does.

Any other argument is ignored, as before. `--version` and `--smoke` still
run without a window.

## Architecture

One Cargo workspace, `rust/`, with a crate per stage:

```
rust/crates/
  sp-model            the shared data: parser elements, FormatOptions (the
                      single knob surface) and presets, fountain-js tokens
  sp-pdf              reads a PDF in pure Rust: text items, font facts, the
                      drawing operators and picture pixels the parser needs
  sp-parser           PDF facts to classified elements (geometry-driven:
                      elements are classified by where they sit on the page)
  sp-fountain         elements to Fountain (title block, CONT'D, dual
                      dialogue, styled text), the notes and slug rules every
                      renderer shares, and a fountain-js compatible tokenizer
  sp-epub             tokens to EPUB3 (options-driven CSS) and the preview
  sp-mobi             tokens to MOBI 6, and the PalmDB container
  sp-azw3             the EPUB to AZW3 (KF8), ported from Calibre's KF8
                      writer
  sp-fdx              tokens to Final Draft (.fdx) (beta)
  sp-osf              tokens to the Open Screenplay Format (.osf) (beta)
  sp-fsutil           write-then-rename, the flushed replace, path rules
  sp-device           USB volumes, eject, reveal, the reMarkable web
                      interface, and MTP Kindles (beta, on where the
                      helper ships)
  sp-mtp              method-reader-mtp, the MTP helper (beta; the Mac app
                      carries it beside the window)
  sp-engine           conversion and its scanned and not-a-screenplay guards,
                      settings, the library, the Kindle ladder, Calibre for
                      KFX, the send routes and update decisions
  sp-cli              the method-reader command, and its --json contract
  sp-app              the window (egui, with AccessKit for screen readers)
  sp-update-config    what the window hands the suite's updater (method-update,
                      from method-libs: latest.json, the minisign check,
                      the bundle swap and the restart): endpoint, key, names
  sp-release          the release tools: bundle layouts, update archive and
                      signature, latest.json, Linux packages, the Windows
                      installer script
  sp-device-requests  the device-request service (a Cloudflare Worker)
  xtask               developer tools: `cargo xtask --help` lists them
site/                 methodreader.com, one static page with no build step
```

The window holds no logic of its own, and it has no engine process to run:
the engine is linked in. `sp-app` reaches it through one `Engine` trait
(`rust/crates/sp-app/src/engine.rs`) whose requests each stand for a
`method-reader ... --json` command line, and the answers keep the CLI's `--json`
shape, so the window and the command line answer every request with the
same code. See [the window's design](superpowers/specs/2026-10-11-sp-app-design.md);
[ADR 2026-09-12](adr/2026-09-12-cross-platform-tauri.md) is the history of
the Tauri window that came before it. Before changing
layout code, read
[screenplay-format-reference.md](screenplay-format-reference.md): it records
print geometry and what each e-reader's renderer honours.

## Environment variables for tests

These exist so a test can stand something in for the real thing: a folder
for the Trash, fake readers, a helper that is not there. They work in a
release build too, so a test can run the shipped command line, but nobody
should set them in normal use.

- `METHOD_READER_TRASH`: a folder, already there, that `library-remove`
  moves a script's folder into instead of the system Trash.
- `METHOD_READER_VOLUME_ROOTS`: the folders device detection looks in for
  mounted readers instead of the system's own (`:` between them, `;` on
  Windows).
- `METHOD_READER_REMARKABLE_ENDPOINT`: the address the reMarkable's USB web
  interface is looked for at, so a test can serve a fake one.
- `METHOD_READER_MTP_HELPER`: the MTP helper to run for new Kindles. Every
  test sandbox sets it to a path nothing can make, so a Kindle left plugged
  in never reaches a test.
- `METHOD_READER_LAUNCHCTL` and `METHOD_READER_PKILL`: the two Mac tools a
  copy to a new Kindle runs to pause the system's camera import, which
  would otherwise hold the Kindle, so a test can point them where nothing
  real runs.
- `METHOD_READER_FRAME_LOG`: a file the window writes one line to per frame
  it draws, for measuring how smoothly it moves.
- `METHOD_READER_BUNDLED_UI_FONT`: when set, the window draws its controls in
  the bundled Inter instead of the system's own face.
- `METHOD_READER_TEST_FAIL_PIN`: makes saving a conversion's settings fail,
  for the test of what a conversion says then. Debug builds only: a release
  build ignores it.

`METHOD_READER_LIBRARY` and `METHOD_READER_CONFIG_DIR` are not among them:
they are real settings, described above.

## Continuous integration

GitHub builds and tests nothing on a pull request. Each pull request and
each push to main runs only the quick dependency checks
(`.github/workflows/checks.yml`): cargo deny, and the 48-hour crate-age
check (only what changed on a pull request, the whole lock on main). So
test on your own machine.

1. Open the pull request as a draft (`gh pr create --draft`). A draft runs
   nothing.
2. When the work is finished, run the full local check from `rust/`:

   ```bash
   cargo fmt --all --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked --no-fail-fast && cargo xtask parity --committed-only && cargo deny check
   ```

3. Paste that command and its result under "Tested locally" in the pull
   request's description, naming the commit it ran on. Then run
   `gh pr ready`.

The weekly full build (`.github/workflows/full.yml`) runs every Monday
against main: every test on macOS, Windows and Linux, parity on macOS, the
release command line with epubcheck, the device-request Worker, and every
installer built and opened on its own system. It skips itself when main
hasn't changed since its last green run, and it is the only workflow that
saves build caches. Before tagging a release, run it by hand on the release
commit (Actions, full, Run workflow) and wait for green. release.yml then
builds and tests every system again on the tag.
