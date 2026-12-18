//! Limits on what decoding a PDF's streams may produce. Method Reader's
//! addition to hayro-syntax 0.9.0, after craft-libs' patch to 0.7.2
//! (<https://github.com/storytold/craft-libs>, MIT OR Apache-2.0).
//!
//! Two kinds of decoding are limited. A stream the caller asks for may come to
//! [`MAX_STREAM`]. The streams this crate decodes for itself, cross-reference
//! and object streams, may come to [`MAX_OWN_STREAM`] each and [`MAX_OWN`] in
//! all for one document. Past either, the stream fails to decode. Searching a file for its
//! objects has a time limit, except in a build for the browser
//! (`wasm32-unknown-unknown`), which has no clock to time it by.
//!
//! The state is per thread, and [`crate::Pdf::new`] starts it again: a document
//! is read on the thread that opened it.

use alloc::borrow::Cow;
use core::cell::Cell;
use std::time::Duration;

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
    static PRODUCED: Cell<usize> = const { Cell::new(0) };
    static SEARCH_TIME: Cell<Duration> = const { Cell::new(Duration::from_secs(20)) };
}

/// Whether a limit has been hit since this thread last opened a document.
pub fn hit() -> bool {
    HIT.get()
}

/// How much this thread's decoding has produced, at every step of it.
pub fn produced() -> usize {
    PRODUCED.get()
}

/// How long searching a file for its objects, when its cross-reference table is broken, may take:
/// 20 seconds unless this thread says otherwise.
pub fn set_search_time(time: Duration) {
    SEARCH_TIME.set(time);
}

pub(crate) fn add_produced(len: usize) {
    PRODUCED.set(PRODUCED.get().wrapping_add(len));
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

/// Decode one of the crate's own streams.
pub(crate) fn own<'a>(
    decode: impl FnOnce() -> Option<Cow<'a, [u8]>>,
) -> Option<Cow<'a, [u8]>> {
    let max = OWN_LEFT.get().min(MAX_OWN_STREAM);
    if over(1, max) {
        return None;
    }
    // Decoding can resolve an object in another object stream.
    let outer = MAX.replace(max);
    let before = PRODUCED.get();
    let decoded = decode();
    MAX.set(outer);
    let cost = match &decoded {
        Some(d) => PRODUCED.get().wrapping_sub(before).max(d.len()).max(4096),
        // It may have come to anything on the way, and will be tried again for every object in it.
        None => max,
    };
    OWN_LEFT.set(OWN_LEFT.get().saturating_sub(cost));
    decoded
}

/// Spend `n` bytes of [`MAX_OWN`] on what is kept of an own stream, if that many are left.
pub(crate) fn spend(n: usize) -> bool {
    let left = OWN_LEFT.get();
    OWN_LEFT.set(left.saturating_sub(n));
    !over(n, left)
}

/// When a search of the file for its objects has to end. A build for the
/// browser has no clock (`Instant::now` panics there), so its searches have
/// no time limit.
#[derive(Clone, Copy)]
pub(crate) struct Deadline {
    #[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
    at: std::time::Instant,
}

/// The deadline of a search that starts now.
pub(crate) fn search_deadline() -> Deadline {
    #[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
    return Deadline {
        at: std::time::Instant::now() + SEARCH_TIME.get(),
    };
    #[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
    Deadline {}
}

/// Whether a search's time is up, noting it if so.
pub(crate) fn late(deadline: Deadline) -> bool {
    #[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
    let late = std::time::Instant::now() >= deadline.at;
    #[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
    let late = {
        let Deadline {} = deadline;
        false
    };
    if late {
        HIT.set(true);
    }
    late
}
