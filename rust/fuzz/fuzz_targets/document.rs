//! A whole document: opened, its pages read, and every picture they paint
//! decoded, as a conversion does. Looks for too much memory, too much time and
//! anything that ends the process. A panic is caught here, as it is there, but
//! one in sp-pdf's own code is still a bug, and is reported.
#![no_main]

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Once;

use libfuzzer_sys::fuzz_target;

static HOOK: Once = Once::new();

fuzz_target!(|data: &[u8]| {
    HOOK.call_once(|| {
        let report = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |panic| {
            if panic.location().is_some_and(|l| l.file().contains("sp-pdf")) {
                report(panic);
            }
        }));
    });
    let Ok(Ok(doc)) = catch_unwind(|| sp_pdf::Document::load(data.to_vec())) else {
        return;
    };
    let mut reader = doc.reader();
    let facts = sp_pdf::read_pages(&doc, &mut reader);
    let mut pictures = 0;
    for page in &facts.pages {
        for op in page.ops.iter().flatten() {
            if let sp_parser::facts::Op::PaintImageXObject { obj_id: Some(id), .. } = op {
                // A conversion stops at 20 seconds of them.
                pictures += 1;
                if pictures > 20 {
                    return;
                }
                let _ = catch_unwind(AssertUnwindSafe(|| sp_pdf::image_fact(&reader, id)));
            }
        }
    }
});
