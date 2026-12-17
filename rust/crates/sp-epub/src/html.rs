//! Port of src/epub/html.ts: fountain-js tokens to XHTML body files. Scenes
//! flow continuously as anchored `<section>`s inside one file (a spine
//! boundary forces a page break in every reader), so files split only when a
//! size budget is exceeded.
//!
//! The TypeScript's comments carry the reasons for each shape (the cue chain
//! with no wrapper, #8b; the figure as a `<p>`, #19; the marker riding the
//! next block, #13a); they are summarized here where the code needs them.

use std::collections::HashSet;
use std::sync::LazyLock;

use sp_fountain::js::trim;
use sp_fountain::jsre::{self, Regex};
use sp_fountain::{
    fmt_classes, inline_images, is_inline_img_note, is_mini_slug, opening_page, page_marker_label,
    pick_cover, renders_image, strip_notes, take_inline_images, title_page_range,
};
use sp_model::{Dual, FormatOptions, ImageRef, Token, TokenType};

use crate::css::book_css;
use crate::js;

/// The TypeScript's regexes, compiled once by sp-fountain's JavaScript-
/// semantics engine so they match exactly as they match there.
struct Patterns {
    /// `/\*\*\*(?!\s)([^*]+?)(?<!\s)\*\*\*/g` and its three siblings, in
    /// the order inlineEmphasis applies them, with their replacements.
    emphasis: [(Regex, &'static str, &'static str); 4],
    opening_tag: Regex,
    tag: Regex,
    transition: Regex,
    page_marker: Regex,
    stylesheet_link: Regex,
}

static P: LazyLock<Patterns> = LazyLock::new(|| Patterns {
    emphasis: [
        (
            Regex::new(r"\*\*\*(?!\s)([^*]+?)(?<!\s)\*\*\*", "g"),
            "<strong><em>",
            "</em></strong>",
        ),
        (
            Regex::new(r"\*\*(?!\s)([^*]+?)(?<!\s)\*\*", "g"),
            "<strong>",
            "</strong>",
        ),
        (
            Regex::new(r"\*(?!\s)([^*]+?)(?<!\s)\*", "g"),
            "<em>",
            "</em>",
        ),
        (
            Regex::new(r"_(?!\s)([^_]+?)(?<!\s)_", "g"),
            "<span class=\"underline\">",
            "</span>",
        ),
    ],
    opening_tag: Regex::new(r"^<(p|h[1-6]|div)\b[^>]*>", ""),
    tag: Regex::new(r"<[^>]*>", "g"),
    transition: Regex::new(r"^>\s*", ""),
    page_marker: Regex::new(r"^pg\s+(\S+)$", ""),
    stylesheet_link: Regex::new(r#"<link rel="stylesheet"[^>]*\/>"#, ""),
});

/// One XHTML body file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BodyFile {
    /// Filename-safe id, e.g. `body001`.
    pub id: String,
    /// The complete XHTML document.
    pub xhtml: String,
}

/// One table-of-contents entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TocEntry {
    pub title: String,
    /// Relative to OEBPS/, e.g. `text/body001.xhtml#sc-001`.
    pub href: String,
}

/// One page marker, for the EPUB3 page-list nav.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageEntry {
    pub label: String,
    pub href: String,
}

/// `BookBody`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BookBody {
    pub files: Vec<BodyFile>,
    pub toc: Vec<TocEntry>,
    /// Page markers, in document order.
    pub page_list: Vec<PageEntry>,
    /// Picture filenames that reached a page, each once, in the order a page
    /// first drew it. The cover is not in here unless a page also draws it,
    /// so this is the answer to "does any page draw a figure", which decides
    /// the stylesheet's figure rules.
    pub used_images: Vec<String>,
    /// Whether any of those is shown inside a line (registry #22), which
    /// decides the stylesheet's inline picture rule.
    pub inline_images: bool,
    /// The picture `pick_cover` made the book's cover, on no page.
    pub cover_image: Option<String>,
    /// A designed title page rebuilt from its own lines (registry #23), as
    /// the paragraphs that replace the plain title page's; empty when the
    /// script has none.
    pub title_page: Vec<String>,
}

/// Keep each body file comfortably under Kindle's per-flow size warnings.
pub const DEFAULT_MAX_FILE_BYTES: usize = 250_000;

/// A dual exchange whose taller column exceeds this many estimated rendered
/// lines degrades to sequential speeches (about half a device page).
const DUAL_SEQUENTIAL_LINE_THRESHOLD: usize = 12;
const EST_CHARS_PER_DUAL_LINE: usize = 30;

/// XML 1.0's Char production, inverted: what may never appear in a
/// document, escaped or not. One such character anywhere stops the whole
/// book opening, and a title from `--title` or a title page, or text a PDF
/// painted, can hold one; sp-fdx and sp-osf drop the same set.
fn is_forbidden_xml(c: char) -> bool {
    matches!(
        c,
        '\u{0}'..='\u{8}' | '\u{B}' | '\u{C}' | '\u{E}'..='\u{1F}' | '\u{FFFE}' | '\u{FFFF}'
    )
}

/// `escapeXml(s)`, dropping what XML cannot carry (the TypeScript kept it,
/// and the book it made then failed to open).
pub fn escape_xml(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars().filter(|&c| !is_forbidden_xml(c)) {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

/// Fountain inline emphasis to XHTML, applied AFTER escaping.
fn inline_emphasis(escaped: &str) -> String {
    let mut s = escaped.to_owned();
    for (re, open, close) in &P.emphasis {
        s = re.replace_with(&s, true, |chars, caps| {
            format!(
                "{open}{}{close}",
                jsre::group(chars, caps, 1).unwrap_or_default()
            )
        });
    }
    s
}

fn xhtml_doc(title: &str, body: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<!DOCTYPE html>\n\
<html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\">\n\
<head>\n\
<title>{}</title>\n\
<link rel=\"stylesheet\" type=\"text/css\" href=\"../style.css\"/>\n\
</head>\n\
<body>\n\
{body}</body>\n\
</html>\n",
        escape_xml(title)
    )
}

/// The page numbers waiting for a description to ride inside, carried
/// ACROSS scene sections. More than one waits when a page holds no
/// description at all: they land together.
struct MarkerState {
    pending: Vec<String>,
    /// Labels that landed in the blocks of the current section.
    landed: Vec<String>,
}

/// The pictures a book may show, where their markup points, and the ones it
/// did show. `in_flow` is the one question asked of a note, by the renderer
/// and by the section opener alike.
struct Art<'a> {
    cover: Option<&'a Token>,
    include_images: bool,
    have: &'a HashSet<String>,
    src: &'a dyn Fn(&str) -> String,
    used: Vec<String>,
    /// Whether any picture shown was an inline one (registry #22), which
    /// needs its own stylesheet rule.
    inline_used: bool,
}

/// Where an inline picture waits in a line while it is escaped and given
/// its emphasis: the object replacement character, which neither touches.
const STAND_IN: char = '\u{FFFC}';

impl Art<'_> {
    /// `html` with each stand-in, in order from `*next` in `files`, as the
    /// picture it stands for, one line of text high (registry #22). The
    /// alt text is empty: the picture is decoration on the words around it,
    /// and what it showed is not known as text.
    fn fill(&mut self, html: &str, files: &[String], next: &mut usize) -> String {
        if !html.contains(STAND_IN) {
            return html.to_owned();
        }
        let mut out = String::with_capacity(html.len() + 64);
        for c in html.chars() {
            if c != STAND_IN {
                out.push(c);
                continue;
            }
            let Some(file) = files.get(*next) else {
                continue;
            };
            *next += 1;
            out.push_str(&format!(
                "<img class=\"inline\" src=\"{}\" alt=\"\"/>",
                escape_xml(&(self.src)(file))
            ));
            if !self.used.contains(file) {
                self.used.push(file.clone());
                self.inline_used = true;
            }
        }
        out
    }

    fn in_flow(&self, note: &Token) -> Option<ImageRef> {
        if self.cover.is_some_and(|c| std::ptr::eq(c, note)) {
            return None;
        }
        renders_image(note.text_or_empty(), self.include_images, self.have)
    }
}

/// Page labels as a person writes them: pages that follow on as a range, the
/// rest apart ("2–3, 47"). A book of one character's scenes skips pages.
fn page_runs(labels: &[String]) -> String {
    let follows = |a: &str, b: &str| matches!((a.parse::<u32>(), b.parse::<u32>()), (Ok(a), Ok(b)) if a.checked_add(1) == Some(b));
    labels
        .chunk_by(|a, b| follows(a, b))
        .map(|run| match run {
            [first, .., last] => format!("{first}\u{2013}{last}"),
            _ => run.concat(),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// The waiting page numbers as markup: one visible number, and one page
/// anchor for each page. Pages of speech alone have no description to carry
/// their own number, so theirs shows as part of the next one ("9–13.") and
/// their anchors, which hold no text, sit just before it.
fn page_markers(labels: &[String]) -> String {
    let Some((last, passed)) = labels.split_last() else {
        return String::new();
    };
    let anchor = |label: &str, rest: &str| {
        let esc = escape_xml(label);
        format!(
            "<span epub:type=\"pagebreak\" role=\"doc-pagebreak\" id=\"pg{esc}\" \
             title=\"{esc}\"{rest}</span>"
        )
    };
    let mut html: String = passed.iter().map(|l| anchor(l, ">")).collect();
    let shown = escape_xml(&page_runs(labels));
    html.push_str(&anchor(last, &format!(" class=\"page-marker\">{shown}.")));
    html
}

/// `/^<(p|h[1-6]|div)\b[^>]*>/`: the length of a block's opening tag, in
/// bytes.
fn opening_tag_len(s: &str) -> Option<usize> {
    let chars: Vec<char> = s.chars().collect();
    let caps = P.opening_tag.exec_at(&chars, 0)?;
    let (_, end) = caps[0]?;
    Some(chars[..end].iter().map(|c| c.len_utf8()).sum())
}

/// Where the blocks of one section go: the open speech, if any, else the
/// section itself.
struct Blocks<'m> {
    blocks: Vec<String>,
    speech: Option<Vec<String>>,
    markers: &'m mut MarkerState,
}

impl Blocks<'_> {
    /// A block into whichever stream is open, declining any pending marker
    /// (only the figure does).
    fn place(&mut self, s: String) {
        match &mut self.speech {
            Some(cells) => cells.push(s),
            None => self.blocks.push(s),
        }
    }

    /// A block, with the waiting page numbers slipped inside its opening tag
    /// when the block is description. Any other block leaves it waiting: on
    /// a Kindle's KFX book a number in or beside a speech let its cue strand
    /// at a page's foot, and one on a heading sits on a keep chain too
    /// (registry #13a, 2026-10-29). A page with no description waits with
    /// the next page's number, so none is lost.
    fn emit(&mut self, mut s: String) {
        if !s.starts_with("<p class=\"action") {
            self.place(s);
            return;
        }
        if !self.markers.pending.is_empty()
            && let Some(open) = opening_tag_len(&s)
        {
            s.insert_str(open, &page_markers(&self.markers.pending));
            self.markers.landed.append(&mut self.markers.pending);
        }
        self.place(s);
    }
}

fn speech_block(cells: &[String]) -> String {
    format!("<div class=\"dialogue-block\">\n{}</div>\n", cells.concat())
}

/// The rendered lines a dual column is estimated to take.
fn est_lines(col: &[String]) -> usize {
    col.iter()
        .map(|html| {
            let text = P.tag.replace_all(html, "");
            1.max(js::length(&text).div_ceil(EST_CHARS_PER_DUAL_LINE))
        })
        .sum()
}

/// Render body tokens (no title-page tokens) as discrete blocks: one string
/// per paragraph, a complete dialogue block as one string.
fn render_blocks(
    tokens: &[&Token],
    format: &FormatOptions,
    markers: &mut MarkerState,
    art: &mut Art<'_>,
    bold_speech: Option<&dyn Fn(&str) -> bool>,
) -> Vec<String> {
    // Whether the speech under way is one to set in bold.
    let mut speaking_bold = false;
    let mut out = Blocks {
        blocks: Vec::new(),
        speech: None,
        markers,
    };
    // Simultaneous speech: (left, right, writing to the right column).
    let mut dual: Option<(Vec<String>, Vec<String>, bool)> = None;

    for &t in tokens {
        let raw = t.text_or_empty();
        // The shift is read BEFORE stripping; every note is stripped from
        // every token type in this one place.
        let fmt = if format.preserve_font_shifts {
            fmt_classes(raw)
        } else {
            String::new()
        };
        let text = strip_notes(raw);
        // The same text with its inline pictures (registry #22) held as
        // stand-ins, for the token kinds that show them; `inline` is the
        // stand-ins' files, filled in order as the paragraphs are built.
        let (held, inline) = take_inline_images(raw, art.include_images, art.have, STAND_IN);
        let held = strip_notes(&held);
        let mut filled = 0usize;
        match t.kind {
            TokenType::SceneHeading => {
                let num = match t.scene_number.as_deref() {
                    Some(n) if format.show_scene_numbers && !n.is_empty() => {
                        format!("<span class=\"scene-number\">{}</span> ", escape_xml(n))
                    }
                    _ => String::new(),
                };
                out.emit(if is_mini_slug(t) {
                    format!("<p class=\"mini-slug\">{num}{}</p>\n", escape_xml(&text))
                } else {
                    format!(
                        "<h2 class=\"scene-heading\">{num}{}</h2>\n",
                        escape_xml(&text)
                    )
                });
            }
            TokenType::Action | TokenType::Lyrics => {
                let said = art.fill(&inline_emphasis(&escape_xml(&held)), &inline, &mut filled);
                // A sung line under the chosen cue is their speech too.
                out.emit(if speaking_bold && t.kind == TokenType::Lyrics {
                    format!("<p class=\"action{fmt}\"><strong>{said}</strong></p>\n")
                } else {
                    format!("<p class=\"action{fmt}\">{said}</p>\n")
                });
            }
            TokenType::DualDialogueBegin => dual = Some((Vec::new(), Vec::new(), false)),
            TokenType::DualDialogueEnd => {
                if let Some((left, right, _)) = dual.take() {
                    if est_lines(&left).max(est_lines(&right)) > DUAL_SEQUENTIAL_LINE_THRESHOLD {
                        if !left.is_empty() {
                            out.blocks.push(speech_block(&left));
                        }
                        if !right.is_empty() {
                            out.blocks.push(speech_block(&right));
                        }
                    } else {
                        out.blocks.push(format!(
                            "<table class=\"dual-dialogue\">\n<tr>\n<td>\n{}</td>\n<td>\n{}</td>\n</tr>\n</table>\n",
                            left.concat(),
                            right.concat()
                        ));
                    }
                }
            }
            TokenType::DialogueBegin => {
                if let Some(d) = &mut dual {
                    d.2 = t.dual == Some(Dual::Right);
                }
                out.speech = Some(Vec::new());
            }
            TokenType::DialogueEnd => {
                speaking_bold = false;
                match (&mut dual, out.speech.take()) {
                    (Some((left, right, on_right)), Some(cells)) => {
                        if *on_right {
                            right.extend(cells);
                        } else {
                            left.extend(cells);
                        }
                    }
                    (_, Some(cells)) => out.blocks.push(speech_block(&cells)),
                    (_, None) => {}
                }
            }
            TokenType::Character => {
                speaking_bold = bold_speech.is_some_and(|asks| asks(&text));
                out.emit(format!(
                    "<p class=\"character\">{}</p>\n",
                    escape_xml(&text)
                ));
            }
            TokenType::Parenthetical => {
                out.emit(format!(
                    "<p class=\"parenthetical\">{}</p>\n",
                    escape_xml(&text)
                ));
            }
            TokenType::Dialogue => {
                // Multi-line speech arrives as one token with embedded
                // newlines (lyrics, verse): each line its own paragraph.
                for line in held.split('\n') {
                    if !trim(line).is_empty() {
                        let said =
                            art.fill(&inline_emphasis(&escape_xml(line)), &inline, &mut filled);
                        out.emit(if speaking_bold {
                            format!("<p class=\"dialogue{fmt}\"><strong>{said}</strong></p>\n")
                        } else {
                            format!("<p class=\"dialogue{fmt}\">{said}</p>\n")
                        });
                    }
                }
            }
            TokenType::Transition => {
                // .replace(/^>\s*/, '')
                let bare = P
                    .transition
                    .replace_with(&text, false, |_, _| String::new());
                out.emit(format!(
                    "<p class=\"transition\">{}</p>\n",
                    escape_xml(&bare)
                ));
            }
            TokenType::Centered => {
                out.emit(format!(
                    "<p class=\"centered{fmt}\">{}</p>\n",
                    art.fill(&inline_emphasis(&escape_xml(&held)), &inline, &mut filled)
                ));
            }
            TokenType::Synopsis => {
                // "= pg N" lines are page markers; other synopses stay
                // invisible. /^pg\s+(\S+)$/ on the trimmed text.
                if let Some(label) = P
                    .page_marker
                    .captures(trim(&text))
                    .and_then(|m| m[1].clone())
                {
                    out.markers.pending.push(label);
                }
            }
            TokenType::Note => {
                // A line holding nothing but inline pictures (registry #22)
                // arrives as a note of its own: fountain-js reads the whole
                // paragraph as one, so it is read back as the text it was
                // and shown as a line of them, not as a figure.
                let wrapped = format!("[[{raw}]]");
                if inline_images(&wrapped)
                    .iter()
                    .any(|(r, _)| is_inline_img_note(&wrapped[r.start + 2..r.end - 2]))
                {
                    let (held, inline) =
                        take_inline_images(&wrapped, art.include_images, art.have, STAND_IN);
                    let held = strip_notes(&held);
                    if !inline.is_empty() {
                        let said = art.fill(&escape_xml(&held), &inline, &mut filled);
                        out.emit(format!("<p class=\"action\">{said}</p>\n"));
                    }
                    continue;
                }
                // A standalone `[[img: ...]]` is a picture (registry #19);
                // every other note renders nothing.
                let Some(img) = art.in_flow(t) else { continue };
                // The width as a class in steps of five; the clamp repeats
                // parseImgNote's on purpose.
                let step = 100f64.min(5f64.max(js::round(img.width_pct / 5.0) * 5.0));
                let full = if img.full_page { " figure-full" } else { "" };
                // `place`, not `emit`: a figure declines a pending marker.
                out.place(format!(
                    "<p class=\"figure w{}{full}\"><img src=\"{}\" alt=\"Illustration\"/></p>\n",
                    js::number(step),
                    escape_xml(&(art.src)(&img.file))
                ));
                if !art.used.contains(&img.file) {
                    art.used.push(img.file);
                }
            }
            // structural/no-render tokens: title page, page breaks, etc.
            _ => {}
        }
    }
    if let Some(cells) = out.speech.take() {
        out.blocks.push(speech_block(&cells));
    }
    out.blocks
}

/// Options for [`tokens_to_body`].
pub struct BodyOptions<'a> {
    pub max_file_bytes: usize,
    pub format: FormatOptions,
    /// Picture filenames the caller can ship. Empty renders no figures.
    pub images: HashSet<String>,
    /// Where a figure's `<img>` points; the book's own path by default.
    pub image_src: Option<&'a dyn Fn(&str) -> String>,
    /// Asked of each cue's text: whether that speech is set in bold. The
    /// caller decides what a cue names. None sets nothing in bold.
    pub bold_speech: Option<&'a dyn Fn(&str) -> bool>,
}

impl Default for BodyOptions<'_> {
    fn default() -> Self {
        BodyOptions {
            max_file_bytes: DEFAULT_MAX_FILE_BYTES,
            format: FormatOptions::default(),
            images: HashSet::new(),
            image_src: None,
            bold_speech: None,
        }
    }
}

/// Where a figure points inside the EPUB: OEBPS/images/, one up from the
/// body files in OEBPS/text/.
fn book_image_src(file: &str) -> String {
    format!("../images/{file}")
}

struct SceneSection {
    anchor: String,
    title: String,
    html: String,
    page_labels: Vec<String>,
}

/// The page the script opens on, when the script has something on it: a
/// marker ahead of everything else starts the script on its own page.
fn opening_page_of(body: &[&Token]) -> Option<String> {
    let first = body.iter().find(|t| {
        t.kind == TokenType::SceneHeading
            || t.kind == TokenType::Action
            || t.kind == TokenType::Character
            || t.kind == TokenType::Centered
            || t.kind == TokenType::Transition
            || (t.kind == TokenType::Synopsis && page_marker_label(t.text_or_empty()).is_some())
    })?;
    if first.kind == TokenType::Synopsis {
        return None;
    }
    let tokens: Vec<Token> = body
        .iter()
        .filter(|t| t.kind == TokenType::Synopsis)
        .map(|&t| t.clone())
        .collect();
    opening_page(&tokens)
}

/// `tokensToBody(tokens, opts)`: split body tokens into anchored scene
/// sections, then pack sections into as few files as the budget allows.
/// Content before the first scene heading becomes an "Opening" section; a
/// title card that became the cover opens nothing.
pub fn tokens_to_body(tokens: &[Token], opts: &BodyOptions<'_>) -> BookBody {
    let format = &opts.format;
    // A rebuilt title page is drawn on the title page, never in the body.
    let card = title_page_range(tokens).unwrap_or(0..0);
    let title_page = title_page_lines(&tokens[card.clone()], format);
    let body: Vec<&Token> = tokens
        .iter()
        .enumerate()
        .filter(|(i, t)| !t.is_title() && !card.contains(i))
        .map(|(_, t)| t)
        .collect();
    // The cover is found among ALL the tokens (pick_cover passes over the
    // title page itself), and compared by identity like the TypeScript's.
    let cover = pick_cover(tokens, format, &opts.images);
    let mut art = Art {
        cover: cover.as_ref().map(|c| &tokens[c.index]),
        include_images: format.include_images,
        have: &opts.images,
        src: opts.image_src.unwrap_or(&book_image_src),
        used: Vec::new(),
        inline_used: false,
    };

    let mut groups: Vec<(String, Vec<&Token>)> = Vec::new();
    for &t in &body {
        if t.kind == TokenType::SceneHeading && !is_mini_slug(t) {
            groups.push((
                t.text.clone().unwrap_or_else(|| "Scene".to_owned()),
                vec![t],
            ));
        } else {
            // A note that renders nothing may not open the Opening: a group
            // of nothing but such notes is an empty section.
            if groups.is_empty() && t.kind == TokenType::Note && art.in_flow(t).is_none() {
                continue;
            }
            if groups.is_empty() {
                groups.push(("Opening".to_owned(), Vec::new()));
            }
            if let Some(g) = groups.last_mut() {
                g.1.push(t);
            }
        }
    }

    // One marker state for the whole script: a marker at the tail of one
    // scene rides into the next. It opens with the page the script starts
    // on, which the .fountain leaves to be read from the first marker.
    let mut markers = MarkerState {
        pending: opening_page_of(&body).into_iter().collect(),
        landed: Vec::new(),
    };
    let sections: Vec<SceneSection> = groups
        .iter()
        .enumerate()
        .map(|(i, (title, toks))| {
            let anchor = format!("sc-{:03}", i + 1);
            markers.landed = Vec::new();
            let html = format!(
                "<section class=\"scene\" id=\"{anchor}\">\n{}</section>\n",
                render_blocks(toks, format, &mut markers, &mut art, opts.bold_speech).concat()
            );
            SceneSection {
                anchor,
                title: title.clone(),
                html,
                page_labels: std::mem::take(&mut markers.landed),
            }
        })
        .collect();

    // Pack sections into files, starting a new file only when the budget
    // would be exceeded (a file always holds at least one section).
    let mut out = BookBody {
        used_images: Vec::new(),
        cover_image: cover.map(|c| c.file),
        ..BookBody::default()
    };
    let mut pending: Vec<&SceneSection> = Vec::new();
    let mut pending_bytes = 0usize;
    let flush = |pending: &mut Vec<&SceneSection>, out: &mut BookBody| {
        if pending.is_empty() {
            return;
        }
        let id = format!("body{:03}", out.files.len() + 1);
        for s in pending.iter() {
            out.toc.push(TocEntry {
                title: s.title.clone(),
                href: format!("text/{id}.xhtml#{}", s.anchor),
            });
            for label in &s.page_labels {
                out.page_list.push(PageEntry {
                    label: label.clone(),
                    href: format!("text/{id}.xhtml#pg{}", escape_xml(label)),
                });
            }
        }
        let html: String = pending.iter().map(|s| s.html.as_str()).collect();
        out.files.push(BodyFile {
            xhtml: xhtml_doc(&pending[0].title, &html),
            id,
        });
        pending.clear();
    };
    for s in &sections {
        let size = s.html.len();
        if !pending.is_empty() && pending_bytes.saturating_add(size) > opts.max_file_bytes {
            flush(&mut pending, &mut out);
            pending_bytes = 0;
        }
        pending.push(s);
        pending_bytes = pending_bytes.saturating_add(size);
    }
    flush(&mut pending, &mut out);
    out.used_images = art.used;
    out.inline_images = art.inline_used;
    out.title_page = title_page;
    out
}

/// The rebuilt title page's lines as paragraphs: each centered, with its
/// face and size when font shifts are kept.
fn title_page_lines(card: &[Token], format: &FormatOptions) -> Vec<String> {
    card.iter()
        .filter(|t| t.kind == TokenType::Centered)
        .map(|t| {
            let raw = t.text_or_empty();
            let fmt = if format.preserve_font_shifts {
                fmt_classes(raw)
            } else {
                String::new()
            };
            format!(
                "<p class=\"centered{fmt}\">{}</p>\n",
                inline_emphasis(&escape_xml(trim(&strip_notes(raw))))
            )
        })
        .collect()
}

/// One picture by name, for the preview: the bytes a figure's data: URI
/// carries.
pub type PreviewImages = [(String, Vec<u8>)];

/// `tokensToPreviewHtml(tokens, format, images)`: the whole script as ONE
/// self-contained HTML document, the same section markup as the EPUB body
/// with the stylesheet inlined and each figure's picture inside its `<img>`
/// as a data: URI. `images` is first-bytes-wins for a name given twice.
pub fn tokens_to_preview_html(
    tokens: &[Token],
    format: &FormatOptions,
    images: &PreviewImages,
) -> String {
    preview_with_bold_speech(tokens, format, images, None)
}

/// [`tokens_to_preview_html`], with the speech of each cue `bold_speech` says
/// yes to set in bold, as [`BodyOptions::bold_speech`] does for the book.
pub fn preview_with_bold_speech(
    tokens: &[Token],
    format: &FormatOptions,
    images: &PreviewImages,
    bold_speech: Option<&dyn Fn(&str) -> bool>,
) -> String {
    let lookup = |file: &str| {
        images
            .iter()
            .find(|(name, _)| name == file)
            .map(|(_, bytes)| bytes.as_slice())
            .unwrap_or_default()
    };
    let src = |file: &str| format!("data:image/png;base64,{}", base64(lookup(file)));
    let body = tokens_to_body(
        tokens,
        &BodyOptions {
            max_file_bytes: usize::MAX,
            format: *format,
            images: images.iter().map(|(name, _)| name.clone()).collect(),
            image_src: Some(&src),
            bold_speech,
        },
    );
    let doc = body
        .files
        .first()
        .map_or_else(|| xhtml_doc("Script", ""), |f| f.xhtml.clone());
    let css = book_css(format, &body.used_images, body.inline_images, false);
    // .replace(/<link rel="stylesheet"[^>]*\/>/, () => ...): the first one.
    P.stylesheet_link
        .replace_with(&doc, false, |_, _| format!("<style>\n{css}</style>"))
}

/// Standard base64 with padding, as `Buffer.toString('base64')` writes it.
fn base64(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for k in 0..4 {
            if k <= chunk.len() {
                out.push(char::from(ABC[((n >> (18 - 6 * k)) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_node() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foob"), "Zm9vYg==");
    }

    /// The first section's markup, WREN's speech set in bold.
    fn wrens_lines_in_bold(script: &str) -> String {
        let tokens = sp_fountain::tokenize(script).unwrap();
        let asks = |cue: &str| cue.starts_with("WREN");
        let body = tokens_to_body(
            &tokens,
            &BodyOptions {
                bold_speech: Some(&asks),
                ..BodyOptions::default()
            },
        );
        body.files.iter().map(|f| f.xhtml.as_str()).collect()
    }

    #[test]
    fn only_the_words_the_chosen_character_speaks_are_bold() {
        let html = wrens_lines_in_bold(
            "INT. A - DAY\n\nA lamp.\n\nWREN (V.O.)\n(quietly)\nUp the *stairs*.\n\nOTTO\nAgain.\n",
        );
        assert!(
            html.contains("<p class=\"dialogue\"><strong>Up the <em>stairs</em>.</strong></p>"),
            "{html}"
        );
        assert!(html.contains("<p class=\"dialogue\">Again.</p>"), "{html}");
        assert!(
            html.contains("<p class=\"character\">WREN (V.O.)</p>"),
            "{html}"
        );
        assert!(
            html.contains("<p class=\"parenthetical\">(quietly)</p>"),
            "{html}"
        );
        assert!(html.contains("A lamp.</p>"), "{html}");
        assert!(!html.contains("<strong>A lamp"), "{html}");
    }

    #[test]
    fn a_line_with_a_star_in_it_keeps_its_star_and_its_bold() {
        let html = wrens_lines_in_bold("INT. A - DAY\n\nWREN\n2 * 3 is six.\n");
        assert!(html.contains("<strong>2 * 3 is six.</strong>"), "{html}");
    }

    #[test]
    fn a_sung_line_under_the_chosen_cue_is_bold() {
        let html = wrens_lines_in_bold(
            "INT. A - DAY\n\nWREN\n(singing)\n~Over the sea\n~and home.\n\nOTTO\n(singing)\n~Not mine.\n",
        );
        assert!(
            html.contains("<strong>Over the sea\nand home.</strong>"),
            "{html}"
        );
        assert!(!html.contains("<strong>Not mine."), "{html}");
    }

    #[test]
    fn dual_dialogue_is_bold_on_the_chosen_side_alone() {
        let html = wrens_lines_in_bold("INT. A - DAY\n\nOTTO\nOne.\n\nWREN ^\nTwo.\n");
        assert!(html.contains("<strong>Two.</strong>"), "{html}");
        assert!(!html.contains("<strong>One."), "{html}");
    }

    #[test]
    fn a_speech_after_the_chosen_one_is_not_bold() {
        let html = wrens_lines_in_bold("INT. A - DAY\n\nWREN\nOne.\n\nOTTO\nTwo.\n\nThree.\n");
        assert!(html.contains("<strong>One.</strong>"), "{html}");
        assert!(!html.contains("<strong>Two."), "{html}");
        assert!(!html.contains("<strong>Three."), "{html}");
    }

    #[test]
    fn the_preview_takes_the_same_bold() {
        let tokens = sp_fountain::tokenize("INT. A - DAY\n\nWREN\nOne.\n\nOTTO\nTwo.\n").unwrap();
        let asks = |cue: &str| cue.starts_with("WREN");
        let html =
            preview_with_bold_speech(&tokens, &FormatOptions::default(), &Vec::new(), Some(&asks));
        assert!(html.contains("<strong>One.</strong>"), "{html}");
        assert!(!html.contains("<strong>Two."), "{html}");
    }

    #[test]
    fn asked_nothing_no_line_is_bold() {
        let tokens = sp_fountain::tokenize("INT. A - DAY\n\nWREN\nOne.\n").unwrap();
        let body = tokens_to_body(&tokens, &BodyOptions::default());
        let html: String = body.files.iter().map(|f| f.xhtml.as_str()).collect();
        assert!(html.contains("<p class=\"dialogue\">One.</p>"), "{html}");
    }

    #[test]
    fn emphasis_matches_the_regexes() {
        assert_eq!(
            inline_emphasis("***A*** **B** *c* _d_"),
            "<strong><em>A</em></strong> <strong>B</strong> <em>c</em> <span class=\"underline\">d</span>"
        );
        assert_eq!(inline_emphasis("2 * 3 math"), "2 * 3 math");
        assert_eq!(
            inline_emphasis("**_VOID_**"),
            "<strong><span class=\"underline\">VOID</span></strong>"
        );
        assert_eq!(inline_emphasis("* a*"), "* a*");
        // The answers bun gives for the TypeScript's regexes.
        for (input, js) in [
            ("****x****", "<em><strong><em>x</em></strong></em>"),
            ("* a*", "* a*"),
            ("**a* b**", "*<em>a</em> b**"),
            ("*a**b*", "<em>a</em><em>b</em>"),
            ("_a_b_", "<span class=\"underline\">a</span>b_"),
            ("***a** b*", "<em><strong>a</strong> b</em>"),
        ] {
            assert_eq!(inline_emphasis(input), js, "{input}");
        }
    }
}
