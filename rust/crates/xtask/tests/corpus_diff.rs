//! `cargo xtask corpus-diff`'s judgement: how two parses of one script are
//! aligned and what counts as a change. Invented text only.

use xtask::corpus_diff::{El, Step, counts, show, steps};

fn el(kind: &str, text: &str) -> El {
    El {
        kind: kind.into(),
        text: text.into(),
        page: 2,
    }
}

fn speech() -> Vec<El> {
    vec![
        el("action", "The radio crackles."),
        el("character", "NOOR (V.O.)"),
        el("parenthetical", "(whispering)"),
        el("dialogue", "Come back."),
    ]
}

#[test]
fn the_same_parse_has_no_changes() {
    let a = speech();
    let st = steps(&a, &a);
    assert!(st.iter().all(|s| !s.changed()));
    assert!(counts(&a, &a, &st).is_empty());
    assert_eq!(show(&a, &a, &st), "");
}

#[test]
fn a_role_change_pairs_the_paragraph_with_itself() {
    let a = speech();
    let mut b = speech();
    b[2].kind = "action".into();
    let st = steps(&a, &b);
    assert_eq!(st[2], Step::Role(2, 2));
    assert_eq!(
        counts(&a, &b, &st),
        vec![("parenthetical>action".to_string(), 1)]
    );
    let shown = show(&a, &b, &st);
    assert!(shown.contains("p2:"), "{shown}");
    // The change, with one neighbour either side.
    assert!(shown.contains("= character"), "{shown}");
    assert!(shown.contains("~ parenthetical>action"), "{shown}");
    assert!(shown.contains("= dialogue"), "{shown}");
    assert!(!shown.contains("The radio"), "{shown}");
}

#[test]
fn joined_text_is_removed_on_one_side_and_added_on_the_other() {
    let a = speech();
    let b = vec![
        el("action", "The radio crackles."),
        el("action", "NOOR (V.O.) (whispering)"),
        el("dialogue", "Come back."),
    ];
    let st = steps(&a, &b);
    let c = counts(&a, &b, &st);
    assert_eq!(
        c,
        vec![
            ("+action".to_string(), 1),
            ("-character".to_string(), 1),
            ("-parenthetical".to_string(), 1),
        ]
    );
}
