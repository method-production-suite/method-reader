//! `cargo xtask style-sheet` on the layout-fuzz sheets, where the true
//! roles are known. The learned sheet is a report today (increment 1), and
//! increment 3 will name roles from it, so this holds the premise that plan
//! rests on: on every sheet the fuzzer prints, the styles the page shows
//! separate the true roles almost perfectly, including the sheets today's
//! rules read worst.

use xtask::layout_fuzz::{self, content, render};
use xtask::style_sheet::{learn, true_roles, truth_by_style, truth_purity};

#[test]
fn the_learned_styles_separate_the_true_roles_on_every_sheet() {
    let script = content::script();
    let sheets = layout_fuzz::sheets(layout_fuzz::DEFAULT_SEED, layout_fuzz::DEFAULT_RANDOM);
    let mut worst = (1.0_f64, String::new());
    for s in &sheets {
        let (sheet, texts) =
            learn(render::pdf(s, &script)).unwrap_or_else(|| panic!("{}: not read", s.name));
        let purity = truth_purity(&truth_by_style(
            &sheet,
            &true_roles(&script, &sheet, &texts),
        ));
        // At most a dozen styles: an app's own sheet, not one per paragraph.
        assert!(
            sheet.styles.len() <= 12,
            "{}: {} styles",
            s.name,
            sheet.styles.len()
        );
        if purity < worst.0 {
            worst = (purity, s.name.clone());
        }
    }
    // What is left is capitals at the action column: a scene heading, a
    // shot or a line of action by its words, which geometry cannot settle.
    assert!(
        worst.0 >= 0.99,
        "{} separates only {:.1}%",
        worst.1,
        worst.0 * 100.0
    );
}

#[test]
fn centered_cues_are_one_style_where_today_s_rules_lose_them() {
    let script = content::script();
    let sheets = layout_fuzz::sheets(layout_fuzz::DEFAULT_SEED, 0);
    let s = sheets
        .iter()
        .find(|s| s.name == "cue-centered-wide")
        .expect("the sheet");
    let (sheet, texts) = learn(render::pdf(s, &script)).expect("read");
    let truth = truth_by_style(&sheet, &true_roles(&script, &sheet, &texts));
    let cue = truth
        .iter()
        .position(|t| {
            t.first()
                .is_some_and(|r| r.0 == sp_model::ElementType::Character)
        })
        .expect("a cue style");
    assert_eq!(truth[cue].len(), 1, "{:?}", truth[cue]);
    assert_eq!(truth[cue][0].1, 140);
    // Today the parser splits that one style between roles (cue and
    // action; before furniture had to recur in place, page furniture too).
    assert!(
        sheet.styles[cue].roles.len() >= 2,
        "{:?}",
        sheet.styles[cue].roles
    );
}
