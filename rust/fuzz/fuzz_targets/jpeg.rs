//! A JPEG.
#![no_main]

use libfuzzer_sys::fuzz_target;
use sp_pdf::jpeg::JpegImage;

fuzz_target!(|data: &[u8]| {
    if let Ok(image) = JpegImage::parse(data, None) {
        let _ = image.get_data(image.width, image.height, true);
    }
});
