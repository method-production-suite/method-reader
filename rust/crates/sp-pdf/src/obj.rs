//! An owned PDF object model in pdf.js's shape, over hayro-syntax.
//!
//! hayro-syntax does the file-level work (xref tables and streams, repair,
//! decryption, object streams, filters). This module copies what it reads
//! into owned values shaped the way pdf.js's evaluator sees them: every
//! number is a double, names and strings are byte strings read as Latin-1
//! (pdf.js holds them as JavaScript strings of char codes 0-255), and an
//! indirect reference stays a reference until something asks for it with
//! `get`, exactly as pdf.js's `Dict.get` / `Dict.getRaw` split works.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use hayro_syntax::object::{MaybeRef, Object, ObjectIdentifier};
use sp_parser::clock::Stopwatch;

/// An indirect reference. `num` is wider than hayro-syntax's unsigned
/// object number so that a reference read from a content stream keeps
/// whatever integer pdf.js would have kept, a negative one included;
/// such a reference names no object, and fetches as null.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct Ref {
    pub num: i64,
    pub generation: i32,
}

impl Ref {
    /// hayro-syntax's identifier for this reference, or none when the
    /// object number cannot be one in a file.
    pub(crate) fn id(self) -> Option<ObjectIdentifier> {
        u32::try_from(self.num)
            .ok()
            .map(|num| ObjectIdentifier::new(num, self.generation))
    }

    pub(crate) fn from_id(id: ObjectIdentifier) -> Self {
        Ref {
            num: i64::from(id.obj_number),
            generation: id.gen_number,
        }
    }
}

impl std::fmt::Display for Ref {
    /// pdf.js's `Ref.toString()`: `12R`, or `12R3` for a non-zero generation.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.generation == 0 {
            write!(f, "{}R", self.num)
        } else {
            write!(f, "{}R{}", self.num, self.generation)
        }
    }
}

/// A PDF object. `Cmd` only ever comes out of a content stream.
#[derive(Clone, Debug)]
pub enum Obj {
    Null,
    Bool(bool),
    Num(f64),
    Str(Rc<[u8]>),
    Name(Rc<str>),
    Array(Rc<Vec<Obj>>),
    Dict(Rc<Dict>),
    Ref(Ref),
    Stream(Rc<Stream>),
    Cmd(Rc<str>),
}

impl Obj {
    pub fn num(&self) -> Option<f64> {
        match self {
            Obj::Num(n) => Some(*n),
            _ => None,
        }
    }
    /// `Number.isInteger(x)`.
    pub fn int(&self) -> Option<f64> {
        match self {
            Obj::Num(n) if n.is_finite() && n.fract() == 0.0 => Some(*n),
            _ => None,
        }
    }
    pub fn name(&self) -> Option<&str> {
        match self {
            Obj::Name(n) => Some(n),
            _ => None,
        }
    }
    pub fn is_name(&self, n: &str) -> bool {
        self.name() == Some(n)
    }
    pub fn dict(&self) -> Option<&Rc<Dict>> {
        match self {
            Obj::Dict(d) => Some(d),
            _ => None,
        }
    }
    /// The dictionary of a dict or of a stream.
    pub fn dict_or_stream_dict(&self) -> Option<&Rc<Dict>> {
        match self {
            Obj::Dict(d) => Some(d),
            Obj::Stream(s) => Some(&s.dict),
            _ => None,
        }
    }
    pub fn array(&self) -> Option<&Rc<Vec<Obj>>> {
        match self {
            Obj::Array(a) => Some(a),
            _ => None,
        }
    }
    pub fn stream(&self) -> Option<&Rc<Stream>> {
        match self {
            Obj::Stream(s) => Some(s),
            _ => None,
        }
    }
    pub fn str_bytes(&self) -> Option<&[u8]> {
        match self {
            Obj::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_ref(&self) -> Option<Ref> {
        match self {
            Obj::Ref(r) => Some(*r),
            _ => None,
        }
    }
    pub fn is_null(&self) -> bool {
        matches!(self, Obj::Null)
    }
    /// True for a value JavaScript would call truthy, for the handful of
    /// `x || y` defaults pdf.js writes over dictionary lookups.
    pub fn truthy(&self) -> bool {
        match self {
            Obj::Null => false,
            Obj::Bool(b) => *b,
            Obj::Num(n) => *n != 0.0 && !n.is_nan(),
            Obj::Str(s) => !s.is_empty(),
            _ => true,
        }
    }
}

/// A dictionary. Entries keep the order they were read in.
#[derive(Debug, Default)]
pub struct Dict {
    pub entries: Vec<(Rc<str>, Obj)>,
    /// The indirect object this dictionary is, when it is one.
    pub obj_id: Option<Ref>,
    /// Where each key is in `entries`, made once there are enough to search.
    index: OnceCell<HashMap<Rc<str>, usize>>,
}

impl Dict {
    /// Few enough entries to look through one by one.
    const FEW: usize = 32;

    fn position(&self, key: &str) -> Option<usize> {
        let one_by_one = || self.entries.iter().position(|(k, _)| &**k == key);
        if self.entries.len() <= Self::FEW {
            return one_by_one();
        }
        let index = self.index.get_or_init(|| {
            let keys = self.entries.iter().enumerate().rev();
            keys.map(|(i, (k, _))| (k.clone(), i)).collect()
        });
        // `entries` is open to all, so it may have changed since.
        if index.len() != self.entries.len() {
            return one_by_one();
        }
        index.get(key).copied()
    }
    pub fn get_raw(&self, key: &str) -> Option<&Obj> {
        self.position(key).map(|i| &self.entries[i].1)
    }
    pub fn has(&self, key: &str) -> bool {
        self.position(key).is_some()
    }
    pub fn set(&mut self, key: &str, value: Obj) {
        if let Some(i) = self.position(key) {
            self.entries[i].1 = value;
            return;
        }
        let key: Rc<str> = Rc::from(key);
        if let Some(index) = self.index.get_mut() {
            index.insert(key.clone(), self.entries.len());
        }
        self.entries.push((key, value));
    }
}

/// Where a stream's bytes come from.
#[derive(Debug)]
pub enum StreamSource {
    /// An indirect stream in the file, decoded on demand through hayro.
    Indirect(Ref),
    /// An inline image: the bytes between `ID` and `EI`, still encoded.
    Inline(Vec<u8>),
}

#[derive(Debug)]
pub struct Stream {
    pub dict: Rc<Dict>,
    pub source: StreamSource,
}

/// Deepest nesting copied out of a file. pdf.js has no explicit limit, but
/// its recursion would hit the JavaScript stack long before a real file
/// needs this; a hostile file must not hit Rust's.
const MAX_DEPTH: usize = 64;

/// Latin-1: one char per byte, as pdf.js reads names and strings.
pub fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| b as char).collect()
}

/// The document's objects, fetched and copied on demand, with a cache so the
/// same reference always yields the same `Rc` (pdf.js caches parsed objects
/// too, and a few of its caches key on object identity).
pub struct XRef<'p> {
    pdf: &'p hayro_syntax::Pdf,
    cache: RefCell<HashMap<Ref, Obj>>,
    /// What the document's CMaps have left to spend.
    cmap_budget: Cell<u64>,
    /// What is left of [`WORK_BUDGET`].
    work: Cell<u64>,
    /// How long reading pages has taken and may take, and whether that is
    /// up. A build with no clock (`sp_parser::clock`) never runs out.
    started: Stopwatch,
    time: Duration,
    time_up: Cell<bool>,
    /// Whether a limit has left part of the document unread.
    limit_hit: Cell<bool>,
}

/// What reading one document's pages may spend, in bytes: what its streams
/// unpack to, its content streams each time one is run ([`RUN_COST`] a run),
/// and roughly what is kept of them. A form or pattern may run others, and
/// those others again, so the file's own size is no limit. Pictures are not
/// in it: they have limits of their own.
pub const WORK_BUDGET: u64 = 512 << 20;

/// How long reading one document's pages may take. [`WORK_BUDGET`] is what
/// should stop it; this is for work that budget does not count. A whole
/// script takes well under a second.
pub const READ_TIME: Duration = Duration::from_secs(60);

/// What running a content stream spends, besides its length.
pub const RUN_COST: u64 = 4096;

/// What keeping one inline image spends, besides what its dictionary holds.
pub const INLINE_IMAGE_COST: u64 = 1024;

/// What each object in its dictionary, at any depth, spends.
pub const INLINE_IMAGE_OBJECT_COST: u64 = 192;

/// How many saved states (`q`) a content stream may leave unrestored at
/// once. A real one saves a few deep.
pub const MAX_SAVES: usize = 10_000;

impl<'p> XRef<'p> {
    pub fn new(pdf: &'p hayro_syntax::Pdf) -> Self {
        Self::within(pdf, READ_TIME)
    }

    /// [`Self::new`], with this long to read the pages.
    pub fn within(pdf: &'p hayro_syntax::Pdf, time: Duration) -> Self {
        Self {
            pdf,
            cache: RefCell::new(HashMap::new()),
            cmap_budget: Cell::new(crate::cmap::CMAP_BUDGET),
            work: Cell::new(WORK_BUDGET),
            started: Stopwatch::start(),
            time,
            time_up: Cell::new(false),
            limit_hit: Cell::new(false),
        }
    }

    /// An embedded CMap, read within what the document's CMaps have left.
    pub fn parse_cmap(&self, data: &[u8]) -> Result<crate::cmap::CMap, crate::cmap::CMapError> {
        let mut left = self.cmap_budget.get();
        let read = crate::cmap::parse_cmap_within(data, &mut left);
        self.cmap_budget.set(left);
        if matches!(read, Err(crate::cmap::CMapError::TooLarge)) {
            self.limit_hit.set(true);
        }
        read
    }

    /// Spend `n` of the document's [`WORK_BUDGET`]. False when that was the
    /// end of it: nothing more is read.
    pub fn spend(&self, n: u64) -> bool {
        let left = self.work.get().saturating_sub(n);
        self.work.set(left);
        if left == 0 {
            self.limit_hit.set(true);
        }
        left > 0
    }

    /// Whether a page's content has to stop here: the work is spent, the
    /// time is up, or it has `saves` states saved.
    pub fn must_stop(&self, saves: usize) -> bool {
        if saves > MAX_SAVES {
            self.limit_hit.set(true);
        }
        if !self.time_up.get() && self.started.elapsed() >= self.time {
            self.time_up.set(true);
            self.limit_hit.set(true);
        }
        saves > MAX_SAVES || self.time_up.get() || self.work.get() == 0
    }

    /// What the document's pages have spent of [`WORK_BUDGET`].
    pub fn work_spent(&self) -> u64 {
        WORK_BUDGET - self.work.get()
    }

    /// What the document's CMaps have spent of their budget.
    pub fn cmap_spent(&self) -> u64 {
        crate::cmap::CMAP_BUDGET - self.cmap_budget.get()
    }

    /// Whether a limit has left part of the document unread, so what was
    /// read may be wrong.
    pub fn limit_hit(&self) -> bool {
        self.limit_hit.get() || hayro_syntax::limits::hit()
    }

    pub fn pdf(&self) -> &'p hayro_syntax::Pdf {
        self.pdf
    }

    /// `xref.fetch(ref)`: the object, or null for one that is not there.
    pub fn fetch(&self, r: Ref) -> Obj {
        if let Some(o) = self.cache.borrow().get(&r) {
            return o.clone();
        }
        let obj = match r.id().and_then(|id| self.pdf.xref().get::<Object<'_>>(id)) {
            Some(o) => convert(&o, 0, Some(r)),
            None => Obj::Null,
        };
        self.cache.borrow_mut().insert(r, obj.clone());
        obj
    }

    /// `xref.fetchIfRef(obj)`.
    pub fn resolve(&self, obj: &Obj) -> Obj {
        match obj {
            Obj::Ref(r) => self.fetch(*r),
            o => o.clone(),
        }
    }

    /// `dict.get(key)`: the value with one reference resolved.
    pub fn get(&self, dict: &Dict, key: &str) -> Obj {
        match dict.get_raw(key) {
            Some(o) => self.resolve(o),
            None => Obj::Null,
        }
    }

    /// `dict.get(key1, key2)`: the first key present.
    pub fn get2(&self, dict: &Dict, k1: &str, k2: &str) -> Obj {
        if dict.has(k1) {
            self.get(dict, k1)
        } else {
            self.get(dict, k2)
        }
    }

    /// `dict.getArray(key)`: the array with every element resolved.
    pub fn get_array(&self, dict: &Dict, key: &str) -> Option<Vec<Obj>> {
        let a = self.get(dict, key);
        a.array()
            .map(|a| a.iter().map(|o| self.resolve(o)).collect())
    }

    /// A stream's decoded bytes. `None` when hayro could not decode it,
    /// which is what pdf.js's best-effort streams also arrive at as empty.
    /// `None` too once the document's work is spent; see [`WORK_BUDGET`].
    pub fn stream_bytes(&self, s: &Stream) -> Option<Vec<u8>> {
        if self.must_stop(0) {
            return None;
        }
        // What every filter made on the way counts, not only the last.
        let before = hayro_syntax::limits::produced();
        let bytes = self.picture_bytes(s);
        let made = hayro_syntax::limits::produced().wrapping_sub(before);
        // A stream that fails is no cheaper than reading it.
        let read = match &bytes {
            Some(b) => b.len(),
            None => self.stream_raw(s).map_or(0, |b| b.len()),
        };
        self.spend(made.max(read).max(1024) as u64)
            .then_some(bytes)?
    }

    /// [`Self::stream_bytes`] for a picture, which spends none of the work.
    pub fn picture_bytes(&self, s: &Stream) -> Option<Vec<u8>> {
        match &s.source {
            StreamSource::Indirect(r) => {
                let st = self
                    .pdf
                    .xref()
                    .get::<hayro_syntax::object::Stream<'_>>(r.id()?)?;
                // Not `decoded()`: it would run a picture's decoder on any
                // stream that names one, past the limits images.rs sets.
                st.decoded_data().ok().map(|c| c.into_owned())
            }
            StreamSource::Inline(_) => None,
        }
    }

    /// A stream's raw (decrypted, undecoded) bytes.
    pub fn stream_raw(&self, s: &Stream) -> Option<Vec<u8>> {
        match &s.source {
            StreamSource::Indirect(r) => {
                let st = self
                    .pdf
                    .xref()
                    .get::<hayro_syntax::object::Stream<'_>>(r.id()?)?;
                Some(st.raw_data().into_owned())
            }
            StreamSource::Inline(b) => Some(b.clone()),
        }
    }
}

fn convert_maybe(m: &MaybeRef<Object<'_>>, depth: usize) -> Obj {
    match m {
        MaybeRef::Ref(r) => Obj::Ref(Ref {
            num: i64::from(r.obj_number),
            generation: r.gen_number,
        }),
        MaybeRef::NotRef(o) => convert(o, depth, None),
    }
}

fn convert_dict(d: &hayro_syntax::object::Dict<'_>, depth: usize, id: Option<Ref>) -> Dict {
    let mut out = Dict {
        entries: Vec::new(),
        // Only the indirect object itself carries an id. hayro's own
        // `obj_id` on a nested dictionary names the object it sits in.
        obj_id: id,
        ..Default::default()
    };
    if depth >= MAX_DEPTH {
        return out;
    }
    // Not `entries()`: it unwraps a re-read that a damaged file can fail,
    // and it sorts by name, where pdf.js keeps the file's order.
    let mut keys: Vec<Vec<u8>> = d.keys().map(|k| k.as_ref().to_vec()).collect();
    let order = key_order(d.data());
    keys.sort_by_key(|k| (order.get(k).copied().unwrap_or(usize::MAX), k.clone()));
    for k in keys {
        if let Some(v) = d.get_raw::<Object<'_>>(&k) {
            out.entries
                .push((Rc::from(latin1(&k).as_str()), convert_maybe(&v, depth + 1)));
        }
    }
    out
}

/// Where each of a dictionary's keys first appears in its bytes: 0 for the
/// first key, and so on. Values are skipped one object at a time (a reference is three
/// tokens), so a name used as a value is never taken for a key.
fn key_order(data: &[u8]) -> HashMap<Vec<u8>, usize> {
    use crate::lexer::{Lexer, Tok};
    let mut toks: Vec<Obj> = Vec::new();
    let mut lexer = Lexer::new(data, false);
    // Collect only as far as the dictionary's own closing ">>": the data
    // hayro hands over can run on past it.
    let mut depth = 0i32;
    while toks.len() < 100_000 {
        let before = lexer.stream.pos;
        match lexer.get_obj() {
            Ok(Tok::Obj(o)) => {
                let (open, close) = match &o {
                    Obj::Cmd(x) => (&**x == "<<" || &**x == "[", &**x == ">>" || &**x == "]"),
                    _ => (false, false),
                };
                if toks.is_empty() && !open {
                    depth = 1;
                }
                if open {
                    depth += 1;
                } else if close {
                    depth -= 1;
                }
                toks.push(o);
                if depth <= 0 {
                    break;
                }
            }
            Ok(Tok::Eof) => break,
            Err(_) if lexer.stream.pos > before => continue,
            Err(_) => break,
        }
    }
    let is_cmd = |o: &Obj, c: &str| matches!(o, Obj::Cmd(x) if &**x == c);
    let mut i = 0;
    if toks.first().is_some_and(|t| is_cmd(t, "<<")) {
        i = 1;
    }
    // Skips one value starting at `i`, returning the index after it.
    fn skip_value(toks: &[Obj], mut i: usize) -> usize {
        let is_cmd = |o: &Obj, c: &str| matches!(o, Obj::Cmd(x) if &**x == c);
        let Some(t) = toks.get(i) else { return i };
        if is_cmd(t, "<<") || is_cmd(t, "[") {
            let mut depth = 0i32;
            while let Some(t) = toks.get(i) {
                if is_cmd(t, "<<") || is_cmd(t, "[") {
                    depth += 1;
                } else if is_cmd(t, ">>") || is_cmd(t, "]") {
                    depth -= 1;
                    if depth == 0 {
                        return i + 1;
                    }
                }
                i += 1;
            }
            return i;
        }
        if matches!(t, Obj::Num(_))
            && matches!(toks.get(i + 1), Some(Obj::Num(_)))
            && toks.get(i + 2).is_some_and(|t| is_cmd(t, "R"))
        {
            return i + 3;
        }
        i + 1
    }
    let mut out: HashMap<Vec<u8>, usize> = HashMap::new();
    while let Some(t) = toks.get(i) {
        if is_cmd(t, ">>") {
            break;
        }
        match t {
            Obj::Name(n) => {
                let k: Vec<u8> = n.chars().map(|c| c as u32 as u8).collect();
                let next = out.len();
                out.entry(k).or_insert(next);
                i = skip_value(&toks, i + 1);
            }
            _ => i += 1,
        }
    }
    out
}

fn convert(o: &Object<'_>, depth: usize, id: Option<Ref>) -> Obj {
    match o {
        Object::Null(_) => Obj::Null,
        Object::Boolean(b) => Obj::Bool(*b),
        Object::Number(n) => Obj::Num(n.as_f64()),
        Object::String(s) => Obj::Str(Rc::from(s.as_bytes())),
        Object::Name(n) => Obj::Name(Rc::from(latin1(n.as_ref()).as_str())),
        Object::Dict(d) => Obj::Dict(Rc::new(convert_dict(d, depth, id))),
        Object::Array(a) => {
            if depth >= MAX_DEPTH {
                return Obj::Array(Rc::new(Vec::new()));
            }
            Obj::Array(Rc::new(
                a.raw_iter().map(|m| convert_maybe(&m, depth + 1)).collect(),
            ))
        }
        Object::Stream(s) => {
            let sid = s.obj_id();
            let r = id.unwrap_or(Ref::from_id(sid));
            let mut dict = convert_dict(s.dict(), depth, Some(r));
            dict.obj_id = Some(r);
            Obj::Stream(Rc::new(Stream {
                dict: Rc::new(dict),
                source: StreamSource::Indirect(r),
            }))
        }
    }
}
