//! Port of tests/cue-text.test.ts.
//!
//! The TS file builds one `accepts`/`rejects` test per row in a loop; here a
//! macro writes the same tests out, one `#[test]` per row, so a failing row
//! still names itself.

use sp_model::indent_ranges;
use sp_parser::classify::is_likely_character_name;
use sp_parser::cue::is_cue_text;

// ── ONE definition of what a character cue looks like ────────────────
//
// There used to be three, and they disagreed. `isLikelyCharacterName` in
// classify.ts carried forty lines of accumulated rules; `isCueShaped` in
// extract.ts, used only by dual-dialogue detection, carried three; and
// rescueCues reasons from the roster instead. The first two disagreeing is
// not hypothetical — it shipped. A script whose lead has a one-letter name
// rendered every ordinary cue of theirs correctly, because the classifier accepts a
// one-letter name, while the dual detector rejected it and collapsed a
// whole scene into interleaved action.
//
// This is the same doctrine CLAUDE.md already applies to slug.ts and
// notes.ts: one copy of a discriminator both callers import, because two
// copies drift. The drift here cost a scene.
//
// What legitimately differs between callers is GEOMETRY, not shape. The
// classifier checks the indent band itself; the dual detector has already
// had its geometry settled upstream by clusterSplit, which demands a left
// cluster inside 42% of the page and a right one past 48%. So the shared
// function answers about TEXT only and each caller keeps its own position
// test.
mod is_cue_text_the_single_definition {
    use super::{indent_ranges, is_cue_text, is_likely_character_name};

    const IN_BAND: f64 = indent_ranges::CHARACTER_MIN + 1.0;

    const CUES: &[&str] = &[
        "JACK",
        "Z", // the one that cost us a scene
        "MR. HALLORAN",
        "DECKHAND #3",
        "JACK (CONT'D)",
        "WREN",
        "J.J.",
        "ANNA B.",
        "JUNE EX WIFE",
    ];

    const NOT_CUES: &[&str] = &[
        "STOP.", // a shout in the dialogue band, registry 9e
        "Where did it wash up?",
        "She folds the chart, weighs it down with a mug.",
        "ACME PRODUCTIONS LLC",
        "Hey!",
        "",
    ];

    macro_rules! cue_case {
        ($name:ident, $text:expr, $want:expr) => {
            #[test]
            fn $name() {
                assert_eq!(is_cue_text($text), $want, "{:?}", $text);
            }
        };
    }

    cue_case!(accepts_jack, "JACK", true);
    cue_case!(accepts_one_letter, "Z", true);
    cue_case!(accepts_mr_halloran, "MR. HALLORAN", true);
    cue_case!(accepts_deckhand_3, "DECKHAND #3", true);
    cue_case!(accepts_jack_cont_d, "JACK (CONT'D)", true);
    cue_case!(accepts_wren, "WREN", true);
    cue_case!(accepts_j_j, "J.J.", true);
    cue_case!(accepts_anna_b, "ANNA B.", true);
    cue_case!(accepts_june_ex_wife, "JUNE EX WIFE", true);

    cue_case!(rejects_stop, "STOP.", false);
    cue_case!(rejects_where_did_it_wash_up, "Where did it wash up?", false);
    cue_case!(
        rejects_she_folds_the_chart_weighs_it_down_with_a_mug,
        "She folds the chart, weighs it down with a mug.",
        false
    );
    cue_case!(rejects_acme_productions_llc, "ACME PRODUCTIONS LLC", false);
    cue_case!(rejects_hey, "Hey!", false);
    cue_case!(rejects_empty, "", false);

    // The invariant that matters more than any single row above: the
    // classifier must not grow a private opinion again. Given an indent
    // inside the cue band, it has to answer exactly what the shared function
    // answers, for every string either of them will ever see.
    #[test]
    fn the_classifier_agrees_with_the_shared_definition_in_band() {
        for t in CUES.iter().chain(NOT_CUES) {
            assert_eq!(
                is_likely_character_name(t, IN_BAND),
                is_cue_text(t),
                "{t:?}"
            );
        }
    }

    #[test]
    fn geometry_stays_with_the_caller_out_of_band_is_never_a_cue() {
        // isCueText says nothing about position, on purpose. The classifier is
        // what refuses a perfectly cue-shaped name sitting in the action margin.
        assert!(is_cue_text("JACK"));
        assert!(!is_likely_character_name(
            "JACK",
            indent_ranges::CHARACTER_MIN - 5.0
        ));
    }
}

// A character billed by a quoted nickname and a noun ("SALT" FISHERMAN).
// The quote mark alone used to refuse the cue, so the name and the speech
// under it both fell to action. A line that is ALL quotation is a sign, a
// title or a shout, and stays refused.
mod a_cue_that_opens_with_a_quoted_nickname {
    use sp_model::{ElementType, RawLine};
    use sp_parser::cue::is_cue_text;

    const CUES: &[&str] = &[
        "\"SALT\" FISHERMAN",
        "“SALT” FISHERMAN",
        "'SALT' FISHERMAN",
        "‘SALT’ FISHERMAN",
        "”SALT” FISHERMAN", // a word processor's wrong-way opening quote
        "“OLD SALT” FISHERMAN #2",
        "“J.J.” MARSH",
        "“SALT” FISHERMAN (V.O.)",
        "“SALT” FISHERMAN (CONT’D)",
    ];

    const NOT_CUES: &[&str] = &[
        "“CLOSED UNTIL SPRING”",
        "\"CLOSED UNTIL SPRING\"",
        "‘CLOSED’",
        "“CLOSED UNTIL SPRING",
        "“Salt” says the fisherman",
        "“SALT” is painted on the hull",
        "“SALT!” FISHERMAN",
        "“SALT” FISHERMAN TURNS.",
        "“SALT” -- FISHERMAN",
        "“” FISHERMAN",
        "TIDE TABLE - “HOW TO READ THE SEA”",
    ];

    #[test]
    fn reads_as_a_cue_with_straight_and_curly_quotes() {
        for t in CUES {
            assert!(is_cue_text(t), "{t:?}");
        }
    }

    #[test]
    fn quoted_lines_that_name_nobody_are_still_refused() {
        for t in NOT_CUES {
            assert!(!is_cue_text(t), "{t:?}");
        }
    }

    fn line(text: &str, indent: f64, y: f64) -> RawLine {
        RawLine {
            text: text.to_owned(),
            indent,
            y,
            page_num: 1,
            styled: None,
            dual_right: None,
            fonts: None,
            fmt: None,
            placed: false,
            edges: None,
        }
    }

    #[test]
    fn its_speech_follows_and_quoted_action_and_dialogue_stay_put() {
        let lines = [
            line("INT. BOATHOUSE - DAY", 17.0, 700.0),
            line("“SALT” is painted on the hull.", 17.0, 676.0),
            line("“SALT” FISHERMAN", 41.0, 652.0),
            line("I had only just mended that net.", 29.0, 640.0),
            line("“CLOSED UNTIL SPRING”", 17.0, 616.0),
            line("WREN", 41.0, 592.0),
            line("“CLOSED UNTIL SPRING”", 29.0, 580.0),
            line("“CLOSED UNTIL SPRING”", 41.0, 556.0),
        ];
        let got: Vec<(ElementType, String)> = sp_parser::parse_lines(&lines, &[])
            .elements
            .into_iter()
            .map(|e| (e.kind, e.text))
            .collect();
        let kinds: Vec<ElementType> = got.iter().map(|g| g.0).collect();
        assert_eq!(
            kinds,
            [
                ElementType::Scene,
                ElementType::Action,
                ElementType::Character,
                ElementType::Dialogue,
                ElementType::Action,
                ElementType::Character,
                ElementType::Dialogue,
                ElementType::Action,
            ],
            "{got:?}"
        );
    }
}
