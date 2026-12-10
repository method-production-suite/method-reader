//! A script set by a sheet: the PDF a writer's app would print.
//!
//! The same conventions as the fixture generator (base-14 faces, one text
//! operator per line, wrapping by Python's textwrap), with the geometry
//! taken from the sheet instead of fixed. A cue and what it introduces are
//! kept on one page, and a heading stays with what follows it, as apps do;
//! the speech-split (MORE)/(CONT'D) is not drawn.

use sp_model::ElementType;

use super::content::Para;
use super::sheet::{Face, INCH, Sheet};
use crate::fixture::{esc, textwrap};

/// The PDF's font resources.
const FONTS: &[(&str, &str)] = &[
    ("F1", "Courier"),
    ("F2", "Courier-Bold"),
    ("F3", "Helvetica"),
    ("F4", "Times-Roman"),
];

const TITLE: &[(f64, &str)] = &[
    (4.0, "NINE SHEETS OF PAPER"),
    (4.5, "Written by"),
    (5.0, "the Method Reader project"),
];

const HEADER: &str = "NINE SHEETS - BLUE REVISION";

/// One drawn line of a paragraph.
#[derive(Debug, Clone)]
struct Line {
    x: f64,
    text: String,
    font: &'static str,
    underline: bool,
    /// The paragraph this line belongs to, for margin marks.
    para: usize,
    /// The first line of a scene heading carries its number.
    scene_no: Option<usize>,
    role: ElementType,
}

/// A page: rows, `None` for a blank line.
type Page = Vec<Option<Line>>;

fn joined_to_cue(role: ElementType) -> bool {
    matches!(role, ElementType::Parenthetical | ElementType::Dialogue)
}

fn font_for(sheet: &Sheet, role: ElementType) -> &'static str {
    if let Some((r, face)) = sheet.second_face
        && r == role
    {
        return match face {
            Face::Courier => "F1",
            Face::Helvetica => "F3",
            Face::Times => "F4",
        };
    }
    if role == ElementType::Scene && sheet.heading_bold {
        "F2"
    } else {
        "F1"
    }
}

/// The lines one paragraph sets as.
fn set(sheet: &Sheet, para: &Para, index: usize, scene_no: Option<usize>) -> Vec<Line> {
    // A cue never wraps.
    let chars = match para.role {
        ElementType::Dialogue => sheet.chars_in(sheet.dialogue_w),
        ElementType::Parenthetical => sheet.chars_in(sheet.paren_w),
        ElementType::Character => 200,
        _ => sheet.chars_in(sheet.action_w),
    };
    let mut chunks = textwrap::wrap(&para.text, chars);
    if chunks.is_empty() {
        chunks.push(String::new());
    }
    let cw = sheet.char_w();
    chunks
        .into_iter()
        .enumerate()
        .map(|(i, text)| {
            let w = text.chars().count() as f64 * cw;
            let x = match para.role {
                ElementType::Dialogue => sheet.dialogue_x,
                ElementType::Parenthetical => sheet.paren_x,
                ElementType::Character if sheet.cue_centered => {
                    sheet.dialogue_x + sheet.dialogue_w / 2.0 - w / 2.0
                }
                ElementType::Character => sheet.cue_x,
                ElementType::Transition => sheet.right_edge - w,
                _ => sheet.action_x,
            };
            Line {
                x,
                text,
                font: font_for(sheet, para.role),
                underline: para.role == ElementType::Scene && sheet.heading_underline,
                para: index,
                scene_no: if i == 0 { scene_no } else { None },
                role: para.role,
            }
        })
        .collect()
}

/// Paragraph indices grouped into what must not be split across pages: a
/// cue with its speech, and a heading or shot with what follows it.
fn blocks(script: &[Para]) -> Vec<Vec<usize>> {
    let mut out: Vec<Vec<usize>> = Vec::new();
    for (i, p) in script.iter().enumerate() {
        let continues = joined_to_cue(p.role)
            && i > 0
            && matches!(
                script[i - 1].role,
                ElementType::Character | ElementType::Parenthetical | ElementType::Dialogue
            );
        match out.last_mut() {
            Some(block) if continues => block.push(i),
            _ => out.push(vec![i]),
        }
    }
    // A heading or a shot stays with the block after it.
    let mut merged: Vec<Vec<usize>> = Vec::new();
    let mut carry: Vec<usize> = Vec::new();
    for block in out {
        let lone_heading = block.len() == 1
            && matches!(
                script[block[0]].role,
                ElementType::Scene | ElementType::MiniSlug
            );
        carry.extend(block);
        if !lone_heading {
            merged.push(std::mem::take(&mut carry));
        }
    }
    if !carry.is_empty() {
        merged.push(carry);
    }
    merged
}

/// Where a speech that does not fit may break: the most rows that fit in
/// `room` with a (MORE) under them, ending inside a paragraph of dialogue
/// (one line of it on each side), after the cue.
fn split_point(rows: &[Option<Line>], room: usize) -> Option<usize> {
    let dialogue = |r: &Option<Line>| {
        r.as_ref()
            .filter(|l| l.role == ElementType::Dialogue)
            .map(|l| l.para)
    };
    let cue_at = rows
        .iter()
        .position(|r| r.as_ref().is_some_and(|l| l.role == ElementType::Character))?;
    (cue_at + 2..rows.len())
        .rev()
        .filter(|&at| at < room)
        .find(|&at| {
            let (before, after) = (dialogue(&rows[at - 1]), dialogue(&rows[at]));
            before.is_some() && before == after
        })
}

/// The (MORE) that ends a page inside a speech, and the cue that opens the
/// next one, as apps print them.
fn more_and_contd(sheet: &Sheet, rows: &[Option<Line>], at: usize) -> (Line, Line) {
    let cue = rows
        .iter()
        .flatten()
        .find(|l| l.role == ElementType::Character)
        .expect("a split speech has a cue");
    let name = cue.text.split(" (").next().unwrap_or(&cue.text);
    let contd = format!("{name} (CONT'D)");
    let para = rows[at - 1].as_ref().map_or(cue.para, |l| l.para);
    let place = |text: &str| {
        let w = text.chars().count() as f64 * sheet.char_w();
        let x = if sheet.cue_centered {
            sheet.dialogue_x + sheet.dialogue_w / 2.0 - w / 2.0
        } else {
            sheet.cue_x
        };
        Line {
            x,
            text: text.into(),
            font: "F1",
            underline: false,
            para,
            scene_no: None,
            role: ElementType::Character,
        }
    };
    (place("(MORE)"), place(&contd))
}

/// The script's pages, laid out by the sheet.
fn paginate(sheet: &Sheet, script: &[Para]) -> Vec<Page> {
    let per_page = ((sheet.page_h - sheet.top - sheet.bottom) / sheet.pitch).floor() as usize;
    let mut scene_no = 0;
    let mut pages: Vec<Page> = Vec::new();
    let mut cur: Page = Vec::new();
    for block in blocks(script) {
        // The rows this block takes, blank lines above each paragraph
        // included (dropped at the top of a page).
        let mut rows: Vec<Option<Line>> = Vec::new();
        for &i in &block {
            let p = &script[i];
            let gap = if p.role == ElementType::Scene {
                sheet.scene_gap
            } else if joined_to_cue(p.role)
                && i > 0
                && matches!(
                    script[i - 1].role,
                    ElementType::Character | ElementType::Parenthetical | ElementType::Dialogue
                )
            {
                0
            } else {
                1
            };
            rows.extend(std::iter::repeat_n(None, gap));
            let no = if p.role == ElementType::Scene {
                scene_no += 1;
                Some(scene_no)
            } else {
                None
            };
            rows.extend(set(sheet, p, i, no).into_iter().map(Some));
        }
        if !cur.is_empty() && cur.len() + rows.len() > per_page {
            if sheet.split_speeches
                && let Some(at) = split_point(&rows, per_page - cur.len())
            {
                let (more, contd) = more_and_contd(sheet, &rows, at);
                cur.extend(rows[..at].iter().cloned());
                cur.push(Some(more));
                pages.push(std::mem::take(&mut cur));
                cur.push(Some(contd));
                cur.extend(rows[at..].iter().cloned());
                continue;
            }
            pages.push(std::mem::take(&mut cur));
        }
        if cur.is_empty() {
            rows = rows.into_iter().skip_while(Option::is_none).collect();
        }
        cur.extend(rows);
    }
    if !cur.is_empty() {
        pages.push(cur);
    }
    pages
}

fn f2(v: f64) -> String {
    format!("{v:.2}")
}

fn text_op(font: &str, size: f64, x: f64, y: f64, text: &str) -> [String; 3] {
    [
        format!("/{font} {} Tf", f2(size)),
        format!("1 0 0 1 {} {} Tm", f2(x), f2(y)),
        format!("({}) Tj", esc(text)),
    ]
}

fn title_stream(sheet: &Sheet) -> String {
    let mut ops = vec!["BT".to_string()];
    for (down, text) in TITLE {
        let w = text.chars().count() as f64 * sheet.char_w();
        let x = (sheet.page_w - w) / 2.0;
        ops.extend(text_op(
            "F1",
            sheet.size,
            x,
            sheet.page_h - down * INCH,
            text,
        ));
    }
    ops.push("ET".into());
    ops.join("\n")
}

fn page_stream(sheet: &Sheet, page: &Page, page_no: usize) -> String {
    let mut text = vec!["BT".to_string()];
    let mut rules = Vec::new();
    let furniture_y = sheet.page_h - 0.5 * INCH;
    if page_no > 1 {
        let label = format!("{page_no}.");
        text.extend(text_op(
            "F1",
            sheet.size,
            sheet.page_w - 1.1 * INCH,
            furniture_y,
            &label,
        ));
    }
    if sheet.header {
        text.extend(text_op(
            "F1",
            sheet.size,
            sheet.action_x,
            furniture_y,
            HEADER,
        ));
    }
    let cw = sheet.char_w();
    let mut y = sheet.page_h - sheet.top;
    for row in page {
        if let Some(line) = row {
            text.extend(text_op(line.font, sheet.size, line.x, y, &line.text));
            if line.underline {
                let w = line.text.chars().count() as f64 * cw;
                rules.push(format!(
                    "0 g {} {} {} {} re f",
                    f2(line.x),
                    f2(y - 0.15 * sheet.size),
                    f2(w),
                    f2(0.05 * sheet.size)
                ));
            }
            if sheet.scene_numbers
                && let Some(no) = line.scene_no
            {
                let label = no.to_string();
                let left = (sheet.action_x - 0.75 * INCH).max(0.25 * INCH);
                let right = (sheet.right_edge + 0.15 * INCH).min(sheet.page_w - 0.45 * INCH);
                text.extend(text_op("F1", sheet.size, left, y, &label));
                text.extend(text_op("F1", sheet.size, right, y, &label));
            }
            if sheet.revision_marks && line.para % 9 == 4 {
                text.extend(text_op(
                    "F1",
                    sheet.size,
                    sheet.page_w - 0.35 * INCH,
                    y,
                    "*",
                ));
            }
        }
        y -= sheet.pitch;
    }
    text.push("ET".into());
    rules.extend(text);
    rules.join("\n")
}

/// A minimal PDF: catalog, pages, the four fonts, then page/content pairs.
fn build(sheet: &Sheet, streams: &[String]) -> Vec<u8> {
    let first_page = 3 + FONTS.len();
    let kids: Vec<String> = (0..streams.len())
        .map(|i| format!("{} 0 R", first_page + 2 * i))
        .collect();
    let mut objs = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids.join(" "),
            streams.len()
        ),
    ];
    for (_, base) in FONTS {
        objs.push(format!(
            "<< /Type /Font /Subtype /Type1 /BaseFont /{base} >>"
        ));
    }
    let res: Vec<String> = FONTS
        .iter()
        .enumerate()
        .map(|(i, (key, _))| format!("/{key} {} 0 R", 3 + i))
        .collect();
    for s in streams {
        let contents = objs.len() + 2;
        objs.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] \
             /Resources << /Font << {} >> >> /Contents {contents} 0 R >>",
            f2(sheet.page_w),
            f2(sheet.page_h),
            res.join(" ")
        ));
        objs.push(format!(
            "<< /Length {} >>\nstream\n{s}\nendstream",
            s.chars().count()
        ));
    }
    // Every byte is latin-1 text (esc keeps the script to it), one byte per
    // character, so offsets are character counts.
    let latin1 = |s: &str| -> Vec<u8> {
        s.chars()
            .map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?'))
            .collect()
    };
    let mut buf = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objs.iter().enumerate() {
        offsets.push(buf.len());
        buf.extend(format!("{} 0 obj\n", i + 1).as_bytes());
        buf.extend(latin1(body));
        buf.extend(b"\nendobj\n");
    }
    let xref = buf.len();
    buf.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for off in offsets {
        buf.extend(format!("{off:010} 00000 n \n").as_bytes());
    }
    buf.extend(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objs.len() + 1
        )
        .as_bytes(),
    );
    buf
}

/// The script as this sheet prints it: a title page, then the pages.
pub fn pdf(sheet: &Sheet, script: &[Para]) -> Vec<u8> {
    let mut streams = vec![title_stream(sheet)];
    for (i, page) in paginate(sheet, script).iter().enumerate() {
        streams.push(page_stream(sheet, page, i + 1));
    }
    build(sheet, &streams)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_fuzz::content::role_of;

    fn para(kind: &str, text: &str) -> Para {
        Para {
            role: role_of(kind),
            text: text.into(),
        }
    }

    #[test]
    fn a_speech_is_one_block_and_a_heading_joins_it() {
        let s = vec![
            para("scene", "INT. HUT - DAY"),
            para("character", "IVY"),
            para("paren", "(quietly)"),
            para("dialogue", "Hello."),
            para("action", "She waits."),
        ];
        assert_eq!(blocks(&s), vec![vec![0, 1, 2, 3], vec![4]]);
    }

    #[test]
    fn no_page_starts_with_a_blank_line_or_overflows() {
        let script = crate::layout_fuzz::content::script();
        for sheet in crate::layout_fuzz::sheet::named() {
            let per_page =
                ((sheet.page_h - sheet.top - sheet.bottom) / sheet.pitch).floor() as usize;
            for page in paginate(&sheet, &script) {
                assert!(page[0].is_some(), "{}: a page opens blank", sheet.name);
                assert!(page.len() <= per_page, "{}: a page overflows", sheet.name);
            }
        }
    }

    #[test]
    fn a_long_speech_splits_with_more_and_contd() {
        let mut sheet = Sheet::app();
        sheet.split_speeches = true;
        let long = "Word after word after word. ".repeat(12);
        let mut s = vec![para("action", "Filler.")];
        s.extend(std::iter::repeat_n(para("action", "Filler."), 24));
        s.push(para("character", "IVY (V.O.)"));
        s.push(para("dialogue", long.trim()));
        let pages = paginate(&sheet, &s);
        assert_eq!(pages.len(), 2);
        let text =
            |p: &Page| -> Vec<String> { p.iter().flatten().map(|l| l.text.clone()).collect() };
        assert_eq!(text(&pages[0]).last().unwrap(), "(MORE)");
        assert_eq!(text(&pages[1])[0], "IVY (CONT'D)");
    }

    #[test]
    fn transitions_end_at_the_right_edge() {
        let sheet = Sheet::app();
        let lines = set(&sheet, &para("trans", "CUT TO:"), 0, None);
        let end = lines[0].x + 7.0 * sheet.char_w();
        assert!((end - sheet.right_edge).abs() < 1e-9);
    }
}
