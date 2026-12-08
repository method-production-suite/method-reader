//! How near real scripts come to the limits: reads every PDF in a folder and
//! prints the most any spent, and how many went past a limit. Counts only,
//! never names. `cargo run --release -p sp-pdf --example limits -- <folder>`

use sp_pdf::cmap::CMAP_BUDGET;
use sp_pdf::obj::WORK_BUDGET;

fn main() {
    let folder = std::env::args().nth(1).expect("a folder of PDFs");
    let (mut read, mut unread, mut most, mut past, mut work) = (0, 0, 0, 0, 0);
    for entry in std::fs::read_dir(folder).expect("the folder").flatten() {
        let path = entry.path();
        if !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
        {
            continue;
        }
        let Some(doc) = std::fs::read(&path)
            .ok()
            .and_then(|b| sp_pdf::Document::load(b).ok())
        else {
            unread += 1;
            continue;
        };
        let mut reader = doc.reader();
        sp_pdf::read_pages(&doc, &mut reader);
        read += 1;
        most = most.max(reader.cmap_spent());
        work = work.max(reader.work_spent());
        past += usize::from(reader.limit_hit());
    }
    println!("{read} read, {unread} not; {past} past a limit");
    println!("CMaps: the most any spent is {most} of {CMAP_BUDGET} bytes");
    println!("Pages: the most any spent is {work} of {WORK_BUDGET} bytes");
}
