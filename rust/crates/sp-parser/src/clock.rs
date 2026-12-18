//! The one clock the time limits read.
//!
//! Reading a PDF's pages and encoding its pictures each have a time limit.
//! A build for the browser (`wasm32-unknown-unknown`) has no clock: there,
//! `std::time::Instant::now` panics the first time it runs. So on that
//! target no time passes, and a time limit never ends anything. The limits
//! that count work instead of time (what a document's streams may unpack
//! to, how large a picture may be) hold on every target.

use std::time::Duration;

/// Whether this build has a clock.
pub const HAS_CLOCK: bool = cfg!(not(all(target_arch = "wasm32", target_os = "unknown")));

/// Time since [`Stopwatch::start`]; always zero where there is no clock.
#[derive(Debug, Clone, Copy)]
pub struct Stopwatch {
    #[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
    started: std::time::Instant,
}

impl Stopwatch {
    #[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
    pub fn start() -> Self {
        Self {
            started: std::time::Instant::now(),
        }
    }

    #[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
    pub fn start() -> Self {
        Self {}
    }

    #[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
    pub fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }

    #[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
    pub fn elapsed(&self) -> Duration {
        Duration::ZERO
    }
}

#[cfg(test)]
mod tests {
    use super::{HAS_CLOCK, Stopwatch};
    use std::time::Duration;

    #[test]
    fn time_passes_where_there_is_a_clock() {
        let watch = Stopwatch::start();
        std::thread::sleep(Duration::from_millis(2));
        assert_eq!(watch.elapsed() >= Duration::from_millis(2), HAS_CLOCK);
    }
}
