//! A font's character map.
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(map) = sp_pdf::cmap::parse_cmap(data) {
        map.read_char_code(&[0x12, 0x34, 0x56, 0x78], 0);
        map.lookup(0x41);
    }
});
