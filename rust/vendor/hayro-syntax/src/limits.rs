//! Limits on what decoding a PDF's streams may produce. Method Reader's
//! addition to hayro-syntax 0.9.0, after craft-libs' patch to 0.7.2
//! (<https://github.com/storytold/craft-libs>, MIT OR Apache-2.0).
//!
//! Two kinds of decoding are limited. A stream the caller asks for may come to
//! [`MAX_STREAM`]. The streams this crate decodes for itself, cross-reference
//! and object streams, may come to [`MAX_OWN_STREAM`] each and [`MAX_OWN`] in
//! all for one document. Past either, the stream fails to decode.
//!
//! The state is per thread, and [`crate::Pdf::new`] starts it again: a document
//! is read on the thread that opened it.

use alloc::borrow::Cow;
use core::cell::Cell;

// Nothing here limits these: the other Flate decoder and the image decoders.
#[cfg(any(feature = "unsafe", feature = "images", not(feature = "std")))]
compile_error!("Method Reader's hayro-syntax is built with the feature \"std\" alone");

/// The most one stream may decode to, in bytes.
pub const MAX_STREAM: usize = 256 << 20;
/// The most one cross-reference or object stream may decode to.
pub const MAX_OWN_STREAM: usize = 64 << 20;
/// The most all of a document's cross-reference and object streams may, counting each time.
pub const MAX_OWN: usize = 256 << 20;
/// The most objects cross-reference and object streams may list.
pub const MAX_OBJECTS: usize = 1 << 21;

std::thread_local! {
    static MAX: Cell<usize> = const { Cell::new(MAX_STREAM) };
    static OWN_LEFT: Cell<usize> = const { Cell::new(MAX_OWN) };
    static HIT: Cell<bool> = const { Cell::new(false) };
}

/// Whether a limit has been hit since this thread last opened a document.
pub fn hit() -> bool {
    HIT.get()
}

pub(crate) fn start() {
    MAX.set(MAX_STREAM);
    OWN_LEFT.set(MAX_OWN);
    HIT.set(false);
}

/// The most the stream being decoded may come to.
pub(crate) fn max() -> usize {
    MAX.get()
}

/// Whether `len` is past a limit, noting it if so.
pub(crate) fn over(len: usize, limit: usize) -> bool {
    if len > limit {
        HIT.set(true);
    }
    len > limit
}

/// Decode one of the crate's own streams, whose encoded length is `encoded`.
pub(crate) fn own<'a>(
    encoded: usize,
    decode: impl FnOnce() -> Option<Cow<'a, [u8]>>,
) -> Option<Cow<'a, [u8]>> {
    let max = OWN_LEFT.get().min(MAX_OWN_STREAM);
    if over(1, max) {
        return None;
    }
    // Decoding can resolve an object in another object stream.
    let outer = MAX.replace(max);
    let decoded = decode();
    MAX.set(outer);
    // One that failed may have come to anything on the way, and will be tried again for every
    // object in it.
    let cost = match &decoded {
        Some(d) => d.len(),
        None => encoded.saturating_mul(1024).clamp(4096, max),
    };
    OWN_LEFT.set(OWN_LEFT.get().saturating_sub(cost.max(1)));
    decoded
}
