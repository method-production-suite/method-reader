//! A page's content stream, inline images included.
#![no_main]

use libfuzzer_sys::fuzz_target;
use sp_pdf::obj::Obj;
use sp_pdf::ops::{Preprocessor, StateHooks};

struct NoState;

impl StateHooks for NoState {
    fn save(&mut self) {}
    fn restore(&mut self) {}
    fn transform(&mut self, _: &[Obj]) {}
}

fuzz_target!(|data: &[u8]| {
    if let Ok(mut content) = Preprocessor::new(data) {
        while let Ok(Some(_)) = content.read(&mut NoState) {}
    }
});
