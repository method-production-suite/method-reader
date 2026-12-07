//! The name a book gets on a reader (the owner, 2026-12-05): its script
//! folder's name, so two scripts whose PDFs share a name never land on one
//! file there. The folder is the PDF's name unless another script already
//! had it, so almost every book keeps the name it always had.

mod common;

use common::{Scratch, write};
use sp_engine::library::{library_output, reader_file_name};
use sp_engine::nodepath::host;

/// Two scripts called "Field Station", from two folders, converted into one
/// library: the first keeps the plain folder, the second gets a coded one.
fn two_field_stations(s: &Scratch) -> (String, String) {
    let root = s.dir("library");
    let first = library_output(&s.join("a/Field Station.pdf"), &root).unwrap();
    let second = library_output(&s.join("b/Field Station.pdf"), &root).unwrap();
    (first, second)
}

#[test]
fn the_first_script_keeps_its_name_on_the_reader() {
    let s = Scratch::new("reader-names");
    let (first, _) = two_field_stations(&s);
    let book = format!("{first}.azw3");
    write(&book, "book");
    assert_eq!(reader_file_name(&book), "Field Station.azw3");
}

#[test]
fn a_second_script_with_the_same_name_takes_its_folder_name() {
    let s = Scratch::new("reader-names");
    let (_, second) = two_field_stations(&s);
    let folder = host::basename(&host::dirname(&second));
    assert!(folder.starts_with("Field Station-"), "{folder}");
    for ext in ["azw3", "kfx", "epub", "mobi"] {
        let book = format!("{second}.{ext}");
        write(&book, "book");
        assert_eq!(reader_file_name(&book), format!("{folder}.{ext}"));
    }
}

#[test]
fn sides_and_lines_take_the_folder_name_too() {
    let s = Scratch::new("reader-names");
    let (_, second) = two_field_stations(&s);
    let folder_path = host::dirname(&second);
    let folder = host::basename(&folder_path);
    let sides = host::join(&[&folder_path, "sides", "Field Station sides - MARA.epub"]);
    write(&sides, "book");
    assert_eq!(
        reader_file_name(&sides),
        format!("{folder} sides - MARA.epub")
    );
}

#[test]
fn a_book_from_outside_the_library_keeps_its_own_name() {
    let s = Scratch::new("reader-names");
    let book = s.join("elsewhere/Field Station-1234.azw3");
    write(&book, "book");
    assert_eq!(reader_file_name(&book), "Field Station-1234.azw3");
}

#[test]
fn a_file_a_person_renamed_inside_the_folder_keeps_their_name() {
    let s = Scratch::new("reader-names");
    let (_, second) = two_field_stations(&s);
    let book = host::join(&[&host::dirname(&second), "My copy.epub"]);
    write(&book, "book");
    assert_eq!(reader_file_name(&book), "My copy.epub");
}

/// What a reader's drive (FAT or exFAT) and Windows both take as a name.
#[cfg(not(windows))]
#[test]
fn a_name_a_reader_could_not_hold_is_made_one_it_can() {
    let s = Scratch::new("reader-names");
    for (made, on_reader) in [
        ("Who Goes? Act 1: \"Us\".azw3", "Who Goes- Act 1- -Us-.azw3"),
        ("A*B<C>D|E\\F\u{7}.epub", "A-B-C-D-E-F-.epub"),
        ("Trailing dots...", "Trailing dots"),
        ("con.azw3", "Script con.azw3"),
        ("COM1.epub", "Script COM1.epub"),
        ("...", "Script"),
    ] {
        let book = s.join(made);
        write(&book, "book");
        assert_eq!(reader_file_name(&book), on_reader);
    }
}

#[test]
fn every_other_name_is_left_alone() {
    let s = Scratch::new("reader-names");
    for name in [
        "Field Station.azw3",
        "Édith's Café - v2 (draft) [blue] #3 & more.epub",
        "雨の日.kfx",
        "Console.azw3",
        ".hidden.epub",
    ] {
        let book = s.join(name);
        write(&book, "book");
        assert_eq!(reader_file_name(&book), name);
    }
}

#[test]
fn two_libraries_each_call_their_own_field_station_by_its_plain_name() {
    // Neither knows of the other, so on one reader the second copy replaces
    // the first (docs/device-library.md).
    let s = Scratch::new("reader-names");
    for library in ["one", "two"] {
        let pdf = s.join(&format!("{library}-scripts/Field Station.pdf"));
        let book = format!("{}.azw3", library_output(&pdf, &s.dir(library)).unwrap());
        write(&book, "book");
        assert_eq!(reader_file_name(&book), "Field Station.azw3");
    }
}
