# Reading a script by its own style sheet

Status: proposed, 2026-12-10. Increments 0 and 1 are built; 2 is next.

## The problem

The parser decides what each paragraph is with rules written for the
common layout: fixed bands of page width (action under 20%, dialogue 25 to
35%, cues 35 to 50%, transitions past 55%), a 20pt gap for a blank line, a
2pt indent tolerance for "same paragraph", and lists of words that sound
like description. Every script that departs from that layout gets a
patch, and the patches pile up after the fact:

| Patch | What it repairs |
|---|---|
| `layout::calibrate` | a script whose columns sit outside the bands |
| `rescue_cues` | a cue the text rules turned down |
| page-split rejoin | a speech the page break cut in two |
| `align.rs`, `is_card_in_speech` | a centered line, which no band can see |
| dual-dialogue detector | two columns read as one |
| furniture passes | page numbers, stamps and marks in the text |

Each one is right, and each one is a sign of the same thing: the parser
judges one paragraph at a time against a layout the script never
promised to use. Screenplay format is a convention, not a law. Writers
center supers, set titles large, use a second font for texts on a
phone, move their margins, put emoji in a line. The parser should follow
what the page does, not squash it into the nearest standard element.

## What a script actually is

Nobody types a screenplay position by position. They type it in an app
with a small set of paragraph styles (scene heading, action, character,
parenthetical, dialogue, transition, shot, plus any the writer adds),
and every paragraph of a style is set the same way: same left edge, same
width, same alignment, same case, same face and size, same space above.
The PDF is that style sheet applied a few thousand times.

So a script carries its own answer key. A style used 600 times is not
ambiguous, even when one of its paragraphs is.

## Evidence (probe, 2026-12-10)

A throwaway probe grouped every paragraph of the six real scripts in the
private corpus by its look alone (left edge to the point, case, an opening
bracket, the middle of a short line, size and face) and asked how often a
paragraph's role, as the parser gives it today, matches the most common
role of its look.

| Script | Paragraphs | Looks | Looks covering 95% | Paragraphs matching their look's role |
|---|---|---|---|---|
| plain 1 | 2304 | 29 | 14 | 99.9% |
| plain 2 | 2822 | 38 | 15 | 97.8% |
| plain 3 | 2433 | 40 | 17 | 99.9% |
| plain 4 | 2503 | 31 | 12 | 99.9% |
| plain 5 | 2819 | 39 | 16 | 99.6% |
| designed | 2719 | 100 | 31 | 98.5% |

What it shows:

- Every script uses four or five left edges, and the same ones hundreds of
  times. Cues sat at 40, 41, 42 and 44% in different scripts; dialogue at
  28, 29 and 30%; action at 15 to 18%. Consistent within a script,
  different between them. That is what the bands approximate, and what a
  learned style sheet gets exactly.
- The look predicts the role almost perfectly. Where it does not, the
  disagreement is concentrated in one place: capitals at the action
  column, which is a scene heading, a shot or a line of action depending
  on the words and what comes next. Geometry cannot settle those and
  should not try; text and sequence can.
- The designed script has two and a half times as many looks, and its long
  tail is exactly the creative formatting: display lines set much larger
  and centered, a sans face for on-screen text, capitals in the dialogue
  column. Today these fall into Action and lose their look. In a style
  sheet they are simply more styles.

## The design

### Two layers: role and look

Every paragraph gets two answers, kept apart:

- **Role**: what it is (scene heading, action, cue, parenthetical,
  dialogue, transition, shot, lyric, page furniture). Fountain, Final
  Draft, the table of contents and sides need this.
- **Look**: how it is set (alignment, size step, face, case, emphasis,
  space above). The book needs this.

Today the two are fused, so a centered line has to become an element type
to be centered, and a larger line in a speech has to stop being dialogue
to keep its size. With two layers a paragraph can be dialogue and centered
and larger, and every renderer takes what it understands. Fountain
already has the carriers (`> <`, `[[fmt: ...]]`); the look layer
generalises #18 and #21 instead of adding a #23.

### The pipeline

1. **Lines**, as now: sp-pdf's pdf.js items joined into lines. Later
   increments add what lines lose today: underline per stretch of a line
   rather than per text item, letterspaced display type read as one word,
   and the title page as a composition.
2. **Page frame**, learned: the text area (from the action column, as
   `align.rs` does now), and the margin zones where something recurs at
   the same place on many pages (page numbers, draft stamps, revision
   marks, scene numbers, MORE and CONT'D). Furniture is whatever the
   script repeats in its frame, not a list of patterns.
3. **Style sheet**, learned: paragraphs clustered by look. Tolerances come
   from the script too: the spread of its own action column's left edge
   says how much two edges may differ and still be one style, and its own
   line spacing says what a blank line is.
4. **Naming the styles**: each style gets a role by evidence summed over
   all its members, not decided per paragraph:
   - text shape: the share of members that open INT./EXT., look like a
     cue, open a bracket, end on TO:;
   - sequence: which styles come before and after it (a cue style is
     followed by the dialogue or parenthetical style almost every time);
   - position: the old bands, kept as a prior, so a short or odd script
     falls back to exactly today's behaviour;
   - size and face, for display styles.
   A style without a decisive majority stays unnamed: read as action, with
   its look kept. Nothing is forced into a standard element it does not
   resemble.
5. **Reading in order**: each paragraph starts from its style's role, and
   a small grammar decoder over the whole sequence (a cue is followed by a
   parenthetical or dialogue; dialogue does not follow action without a
   cue) settles the paragraphs whose style is mixed or whose text pulls
   against it. The per-line regexes in `classify.rs` become weighted
   evidence in this step instead of verdicts.
6. **Confidence**: every decision keeps its margin. The narrow ones are
   listed by `--explain` and counted by the audit, so the parser says where
   it is unsure instead of guessing quietly.

### What it replaces

| Today | Becomes |
|---|---|
| fixed indent bands | a prior in step 4 |
| `layout::calibrate` | the learned columns, read directly |
| 20pt blank-line gap, 2pt indent tolerance in `group.rs` | the script's own spacing and edge spread |
| `align.rs` | alignment as a style property |
| `rescue_cues` | sequence and roster evidence in step 5 |
| page-split rejoin | the page frame (furniture is transparent) plus step 5 |
| `is_card_in_speech` | a display style is not the dialogue style |
| `ACTION_VERBS`, `ACTION_PRONOUNS` | weak evidence (English-only lists should never decide) |
| recurring-boilerplate pass | the page frame |

The cue shape in `cue.rs`, the slug literals shared with sp-fountain, and
the invariant that classification reads plain text all stay.

## Measuring better

"Better" needs a number, and the oracle cannot give one: it is the
TypeScript's answers, frozen, including its mistakes. Three measures, all
built before the parser changes:

- **Layout fuzzer** (committed, runs in CI). Labeled invented content
  (Field Station, the torture sheets, more scenes written for it) rendered
  by the fixture generator under many style sheets: app margins, a word
  processor's one-inch margins, A4, cues anywhere from 35 to 50%, narrow
  and wide dialogue, bold or underlined headings, centered cues, sizes 10
  to 14pt, a second face, scene numbers, revision marks, headers. The
  truth is known, so it reports role accuracy per element type per sheet.
  This is what turns "flexible" into something measured.
- **Corpus diff** (`cargo xtask corpus-diff`, local only). Old build
  against new on every real script: changed paragraphs counted by role,
  and with `--show` each one beside its neighbours, for review by eye.
  Every change on a plain script is either a fix someone looked at or a
  regression.
- **Audit**, as now, plus shapes the new design makes cheap to count: a
  cue with nothing under it, dialogue with no cue, a style split between
  roles.

Each increment ships only if the fuzzer is equal or better on every sheet,
the audit is no worse, and every corpus diff on a plain script has been
looked at and judged a fix.

## Increments

Each one lands alone, in its own pull request, measured.

0. **Scoreboard**: the fuzzer and the corpus diff. No parser change. The
   fuzzer's first run is today's baseline. Built: `cargo xtask
   layout-fuzz` (baseline in `tools/layout-fuzz-baseline.tsv`) and `cargo
   xtask corpus-diff`.
1. **Learn, report only**: page frame and style sheet computed and shown
   by `method-reader --explain` and an xtask report, with each style's
   members' current roles. No output change; this is where a style sheet
   that misreads a script shows up first.
   Built: `sp-parser/src/style_sheet.rs`, `method-reader <pdf>
   --explain` and `cargo xtask style-sheet`. On every layout-fuzz sheet
   the learned styles separate the true roles 99.1% or better (the rest is
   capitals at the action column: a heading, a shot or action by its
   words), including the sheets today's rules read worst: the centered
   cues there are one style, which today's parser splits between cue,
   action and page furniture. On the real scripts, the plain ones use 8 to
   12 styles and 97.4 to 99.8% of paragraphs take their style's commonest
   role today; the designed one uses 37. Its mixed styles are where the
   probe said they would be: capitals at the action column, and right-set
   transitions read as action.
2. **Look layer**: every element carries its style's look; `align.rs` and
   the font-shift notes come from the style sheet. Plain scripts should
   not change; designed scripts keep their presentation.
3. **Roles from styles**: classify, group and rescue read the learned
   roles; the bands become the prior. The big step, proven on the fuzzer.
4. **Sequence decoder**: replaces rescue, rejoin and the card patch.
5. **The page itself**: title page as a composition (the title is the most
   prominent text, not the first line), letterspaced type, underline by
   stretch, display lines.

## Open questions for the owner

- **The oracle for classification.** Once roles come from style sheets on
  purpose, the frozen TypeScript answers stop being right for parser
  output. Recommendation: keep the oracle for sp-pdf and the renderers,
  where it is still the truth, and accept classification rows one by one
  with the reason, as `parity --accept` already requires. Built on that
  recommendation unless the owner says otherwise.
- **More real scripts.** Six is enough to start and too few to trust. The
  corpus most needs scripts in A4, from a word processor, in a second
  language, shooting scripts with revisions, and more designed ones.
