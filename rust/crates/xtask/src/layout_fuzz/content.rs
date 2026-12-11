//! The fuzzer's script: invented screenplay text with every paragraph's
//! role written down, so a parse can be scored against it.
//!
//! Field Station (the invented feature the README pictures show) and the
//! screenplay fixture's short story make up most of it, as written in the
//! fixture generator, and the scenes below add what those two lack: shots,
//! voice-over and off-screen cues, a cue that continues, a parenthetical in
//! the middle of a speech and one that wraps, short lines of action in
//! capitals, and the commoner transitions. Every word is invented.

use sp_model::ElementType;

use crate::fixture::{self, field_station_content};

/// One paragraph as the writer meant it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Para {
    pub role: ElementType,
    /// As drawn: straightened to the fixture generator's latin-1.
    pub text: String,
}

/// The fixture generator's kind names, as roles.
pub fn role_of(kind: &str) -> ElementType {
    match kind {
        "scene" => ElementType::Scene,
        "action" => ElementType::Action,
        "character" => ElementType::Character,
        "paren" => ElementType::Parenthetical,
        "dialogue" => ElementType::Dialogue,
        "trans" => ElementType::Transition,
        "mini" => ElementType::MiniSlug,
        other => panic!("the fuzzer has no role for kind {other:?}"),
    }
}

/// The short name a report gives a role.
pub fn role_name(role: ElementType) -> &'static str {
    match role {
        ElementType::Scene => "scene",
        ElementType::Action => "action",
        ElementType::Character => "cue",
        ElementType::Parenthetical => "paren",
        ElementType::Dialogue => "dialogue",
        ElementType::Transition => "trans",
        ElementType::MiniSlug => "shot",
        ElementType::PageNumber => "page-number",
        ElementType::Image => "image",
    }
}

/// The roles a report has a column for, in screenplay order.
pub const ROLES: [ElementType; 7] = [
    ElementType::Scene,
    ElementType::Action,
    ElementType::Character,
    ElementType::Parenthetical,
    ElementType::Dialogue,
    ElementType::Transition,
    ElementType::MiniSlug,
];

/// Scenes written for the fuzzer: the shapes the other two scripts lack.
const EXTRA: &[(&str, &str)] = &[
    ("scene", "INT. SIGNAL HUT - NIGHT"),
    (
        "action",
        "A room the size of a lift, lined with radios that were obsolete when they were bought. One of them is on.",
    ),
    ("mini", "THE DIAL"),
    ("action", "Its needle drifts, settles, drifts."),
    ("character", "TOMAS (V.O.)"),
    (
        "dialogue",
        "Station four to anyone. Station four to anyone at all. The weather is coming in from the west again.",
    ),
    ("action", "SILENCE."),
    ("character", "IVY"),
    ("paren", "(into the handset, quietly)"),
    ("dialogue", "This is the hut. We hear you."),
    ("character", "TOMAS (V.O.)"),
    ("dialogue", "Say again?"),
    ("character", "IVY"),
    ("dialogue", "We hear you. Where are you?"),
    (
        "paren",
        "(she checks the frequency card pinned above the set, then checks it again)",
    ),
    ("dialogue", "Tomas. Where are you?"),
    ("action", "The needle drops to nothing."),
    ("trans", "CUT TO:"),
    ("scene", "EXT. SIGNAL HUT - CONTINUOUS"),
    (
        "action",
        "Ivy shoulders the door open. Snow comes sideways across the yard and the light from the hut goes about four feet before it gives up.",
    ),
    ("character", "IVY"),
    ("paren", "(shouting)"),
    ("dialogue", "Tomas!"),
    ("character", "TOMAS (O.S.)"),
    ("dialogue", "Over here. Mind the step."),
    ("mini", "ANGLE ON THE FENCE LINE"),
    (
        "action",
        "A torch beam swings once, twice, and finds her face.",
    ),
    ("character", "IVY (CONT'D)"),
    ("dialogue", "There is no step."),
    ("character", "TOMAS"),
    (
        "dialogue",
        "There is now. The drift built one while you were inside being clever with the radio.",
    ),
    ("trans", "DISSOLVE TO:"),
    ("scene", "INT. SIGNAL HUT - LATER"),
    (
        "action",
        "Two mugs on the bench. Tomas, 60s, beard full of melting snow, holds his with both hands.",
    ),
    ("character", "TOMAS"),
    ("dialogue", "You answered."),
    ("character", "IVY"),
    ("dialogue", "You called."),
    ("character", "TOMAS"),
    ("paren", "(a long look at the set)"),
    (
        "dialogue",
        "Nobody has answered that set in eleven years. I only call to hear it hum.",
    ),
    ("character", "TOMAS"),
    (
        "dialogue",
        "The first winter I was up here the set never stopped. Ships, mostly, a long way out, and men on the lighthouses reading the weather to each other like it was scripture. Then the lighthouses went automatic, and the ships got their weather from somewhere I could not hear, and one by one the voices stopped. I kept the set on anyway. You get used to a sound. You get so used to it that the day it stops you think you have gone deaf, and you go out into the snow and shout just to check.",
    ),
    ("character", "IVY"),
    ("dialogue", "And had you?"),
    ("character", "TOMAS"),
    (
        "dialogue",
        "No. The world had. Gone quiet, I mean. I was the only one still listening, and listening is not much use on its own. So I started calling. Every night, the same words, the same frequency, at the same time. Eleven years. I have a notebook of every night I called, and every page of it says the same thing. Nothing heard. Nothing heard. Nothing heard.",
    ),
    ("mini", "LATER"),
    (
        "action",
        "The mugs are empty. The radio hums. Neither of them moves to turn it off.",
    ),
    ("trans", "FADE OUT."),
];

/// The whole script, in reading order.
pub fn script() -> Vec<Para> {
    let mut out = Vec::new();
    let mut push = |kind: &str, text: &str| {
        out.push(Para {
            role: role_of(kind),
            text: fixture::ascii(text),
        });
    };
    for page in field_station_content::pages() {
        for (kind, text) in page {
            push(kind, text);
        }
    }
    for (kind, text) in fixture::S {
        push(kind, text);
    }
    for (kind, text) in EXTRA {
        push(kind, text);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_role_has_paragraphs() {
        let s = script();
        for role in ROLES {
            assert!(
                s.iter().filter(|p| p.role == role).count() >= 3,
                "{} has fewer than three paragraphs",
                role_name(role)
            );
        }
    }

    #[test]
    fn the_text_is_drawable() {
        // latin-1, which is what the PDF strings carry.
        for p in script() {
            assert!(
                p.text.chars().all(|c| u32::from(c) < 256),
                "{:?} has a character the PDF cannot carry",
                p.text
            );
        }
    }
}
