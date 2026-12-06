//! A native dialog never holds the window's frame. One that did ran its own
//! event loop inside winit's handler, and on macOS 27 a mouse movement in
//! the Save dialog then aborted the app (1.2.2). So the window goes on
//! drawing while one is up, and takes no input until it closes.

mod common;

use common::*;
use egui::accesskit::Role;
use egui::{Key, Modifiers, ViewportCommand, ViewportEvent, ViewportId};
use egui_kittest::kittest::Queryable;
use serde_json::json;
use std::sync::atomic::Ordering;

use sp_app::engine::{Reply, Request, default_answer};
use sp_app::model::convert::Platform;

const SAVED_TO: &str = "/Users/reader/Desktop/Field Station.fdx";

fn stay_open(w: &World) {
    w.fakes.dialogs.stays_open.store(true, Ordering::Relaxed);
}

fn asked(w: &World) -> Vec<String> {
    w.fakes.dialogs.asked.lock().unwrap().clone()
}

/// A converted script with "Save FDX…" on screen.
fn ready_to_save(w: &World, h: &mut H) {
    convert(w, h);
    h.get_by_role_and_label(Role::Button, "Other ways")
        .click_accesskit();
    steps(h);
    w.fakes.dialogs.asked.lock().unwrap().clear();
    stay_open(w);
}

fn world_with_a_reader() -> World {
    let w = world();
    let mut a = default_answer(&Request::AppSettings);
    a["readerDevice"] = json!("kobo");
    w.engine.always("app-settings", Reply::ok(a));
    w
}

fn tall(w: &World) -> H {
    harness_sized(w, Platform::Mac, [1280.0, 3000.0])
}

#[test]
fn nothing_in_the_app_opens_a_dialog_that_waits() {
    fn look(dir: &std::path::Path) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                look(&path);
            } else {
                let text = std::fs::read_to_string(&path).unwrap();
                for waits in ["rfd::FileDialog", "rfd::MessageDialog"] {
                    assert!(!text.contains(waits), "{path:?} uses {waits}");
                }
            }
        }
    }
    look(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"));
}

#[test]
fn the_window_draws_while_the_open_dialog_is_up_and_converts_when_it_closes() {
    let w = world();
    let mut h = harness(&w, Platform::Mac);
    stay_open(&w);
    h.key_press_modifiers(Modifiers::COMMAND, Key::O);
    steps(&mut h);
    assert!(h.state().dialogs.is_open());
    assert!(w.engine.calls_of("convert").is_empty());
    w.fakes.dialogs.close(Some("/scripts/field-station.pdf"));
    steps(&mut h);
    assert!(!h.state().dialogs.is_open());
    assert_eq!(w.engine.calls_of("convert").len(), 1);
}

#[test]
fn with_a_dialog_up_no_key_click_or_screen_reader_press_does_anything() {
    let w = world_with_a_reader();
    let mut h = tall(&w);
    ready_to_save(&w, &mut h);
    let save = "Save FDX…";
    h.get_by_role_and_label(Role::Button, save)
        .click_accesskit();
    steps(&mut h);
    let opened = asked(&w);
    assert_eq!(opened.len(), 1, "{opened:?}");
    let (calls, surface) = (w.engine.calls().len(), h.state().surface);

    h.get_by_role_and_label(Role::Button, save)
        .click_accesskit();
    steps(&mut h);
    h.get_by_role_and_label(Role::Button, save).click();
    steps(&mut h);
    h.get_by_role_and_label(Role::Tab, "Settings").click();
    steps(&mut h);
    h.key_press_modifiers(Modifiers::COMMAND, Key::O);
    steps(&mut h);
    assert_eq!(asked(&w), opened);
    assert_eq!(w.engine.calls().len(), calls);
    assert_eq!(h.state().surface, surface);

    w.fakes.dialogs.close(Some(SAVED_TO));
    steps(&mut h);
    assert_eq!(w.engine.calls_of("export").len(), 1);
    // And the window listens again.
    h.get_by_role_and_label(Role::Tab, "Settings").click();
    steps(&mut h);
    assert_ne!(h.state().surface, surface);
}

#[test]
fn a_window_asked_to_close_stays_while_a_dialog_is_up() {
    let w = world();
    let mut h = harness(&w, Platform::Windows);
    stay_open(&w);
    h.key_press_modifiers(Modifiers::COMMAND, Key::O);
    steps(&mut h);
    let cancelled = |h: &mut H| {
        h.input_mut()
            .viewports
            .entry(ViewportId::ROOT)
            .or_default()
            .events
            .push(ViewportEvent::Close);
        h.step();
        h.input_mut()
            .viewports
            .entry(ViewportId::ROOT)
            .or_default()
            .events
            .clear();
        h.output().viewport_output[&ViewportId::ROOT]
            .commands
            .contains(&ViewportCommand::CancelClose)
    };
    assert!(cancelled(&mut h));
    w.fakes.dialogs.close(None);
    steps(&mut h);
    assert!(!cancelled(&mut h));
}

#[test]
fn a_dialog_that_dies_unanswered_is_a_cancelled_one() {
    let w = world();
    let mut h = harness(&w, Platform::Linux);
    stay_open(&w);
    h.key_press_modifiers(Modifiers::COMMAND, Key::O);
    steps(&mut h);
    w.fakes.dialogs.die();
    steps(&mut h);
    assert!(!h.state().dialogs.is_open());
    assert!(w.engine.calls_of("convert").is_empty());
    h.key_press_modifiers(Modifiers::COMMAND, Key::O);
    steps(&mut h);
    assert_eq!(asked(&w).len(), 2);
}

#[test]
fn a_save_is_of_the_script_its_dialog_opened_for() {
    let w = world_with_a_reader();
    let mut h = tall(&w);
    ready_to_save(&w, &mut h);
    h.get_by_role_and_label(Role::Button, "Save FDX…")
        .click_accesskit();
    steps(&mut h);
    let book = h
        .state()
        .script
        .as_ref()
        .unwrap()
        .epub_path
        .clone()
        .unwrap();
    // A conversion that was already running put another on screen.
    let app = h.state_mut();
    app.script.as_mut().unwrap().epub_path = Some("/books/another.epub".into());
    app.panel.era += 1;
    w.fakes.dialogs.close(Some(SAVED_TO));
    steps(&mut h);
    let exports = w.engine.calls_of("export");
    assert!(
        matches!(&exports[..], [Request::Export { epub, out, .. }]
            if *epub == book && out.as_deref() == Some(SAVED_TO)),
        "{exports:?}"
    );
}
