//! The verbs: dispatch (`resolveCommand`), the one flag table every verb
//! refuses foreign flags from, and each verb's printing. The handlers are
//! sp-engine's and sp-device's; they return results, and this wraps them in
//! the `{ ok, ... }` envelope or a person's lines.

use serde_json::Value;
use sp_device::{ListDevicesOptions, Platform};
use sp_engine::commands::app_settings::{
    AppSettingsDeps, AppSettingsOptions, app_settings_command,
};
use sp_engine::commands::export::{ExportDeps, ExportOptions, export_command};
use sp_engine::commands::kfx::{
    KfxCommandDeps, install_lines, kfx_install_command, kfx_status_command, setup_lines,
};
use sp_engine::commands::library::{LibraryScript, library_command};
use sp_engine::commands::library_remove::{library_remove_command, moved_line};
use sp_engine::commands::library_rename::{library_rename_command, renamed_line};
use sp_engine::commands::library_report::{library_report_command, report_lines};
use sp_engine::commands::library_sides::{
    library_lines_command, library_sides_command, lines_line, sides_line,
};
use sp_engine::commands::routes::{
    RouteDeps, RouteOptions, remember_route, route_command, routes_command, routes_lines,
};
use sp_engine::commands::settings::{SettingsOptions, settings_command};
use sp_engine::commands::shape::shape_command;
use sp_engine::env::{Env, host_platform};
use sp_engine::errors::EngineError;
use sp_engine::export::kfx_setup::kfx_possible;
use sp_engine::export::renderers::Books;
use sp_engine::export::route_facts::{RouteProbes, route_facts};
use sp_engine::jsjson;
use sp_engine::library::library_root;
use sp_engine::nodepath::host;
use sp_engine::settings::app::app_settings_path;
use sp_engine::update::{update_decision_command, update_should_check_command};

use crate::args::{self, Parsed, Spec, flag, short, string};
use crate::out::{Io, Run, Stop};
use crate::usage::*;

/// `VERBS`, in their order.
pub const VERBS: [&str; 22] = [
    "devices",
    "send",
    "settings",
    "export",
    "update-decision",
    "update-should-check",
    "kfx-status",
    "kfx-install",
    "app-settings",
    "reveal",
    "routes",
    "route",
    "eject",
    "device-books",
    "device-remove",
    "shape",
    "library",
    "library-remove",
    "library-rename",
    "library-report",
    "library-sides",
    "library-lines",
];

/// `resolveCommand(argv)`: the FIRST argument is a verb only when it is one
/// exactly AND no file of that name exists. A FOLDER of that name does not
/// count (the TypeScript's `existsSync` let it): a folder is never a script,
/// and the window runs its verbs in whatever folder it was opened from,
/// which from Finder is `/`, where `/Library` answers to `library` on a
/// disk whose names ignore case (1.2.0's Library tab, broken by it).
pub fn resolve_command(argv: &[String]) -> Option<(&'static str, &[String])> {
    let first = argv.first()?;
    let verb = VERBS.iter().find(|v| **v == first.as_str())?;
    if std::path::Path::new(first).is_file() {
        return None;
    }
    Some((verb, &argv[1..]))
}

const VERB_SPECS: &[Spec] = &[
    string("device"),
    string("set"),
    string("for"),
    string("fountain"),
    string("options-json"),
    string("out"),
    string("offered"),
    string("current"),
    flag("opted-in"),
    string("last-checked"),
    flag("quick"),
    flag("check"),
    flag("json"),
    short(flag("help"), 'h'),
];

/// `VERB_FLAGS`: the flags each verb acts on.
fn verb_flags(verb: &str) -> &'static [&'static str] {
    match verb {
        "devices" | "routes" => &["--quick"],
        "send" => &["--device"],
        "settings" | "app-settings" => &["--set"],
        "export" => &["--for", "--fountain", "--options-json", "--out", "--check"],
        "update-decision" => &["--offered", "--current"],
        "update-should-check" => &["--opted-in", "--last-checked"],
        "route" => &["--out", "--fountain", "--options-json"],
        _ => &[],
    }
}

const UPDATE_FLAGS: [&str; 4] = ["--offered", "--current", "--last-checked", "--opted-in"];
const OTHER_FLAGS: [&str; 8] = [
    "--out",
    "--device",
    "--set",
    "--for",
    "--fountain",
    "--options-json",
    "--quick",
    "--check",
];

/// `foreignFlagRefusal(verb, values)`.
fn foreign_flag_refusal(verb: &str, values: &Parsed) -> Option<String> {
    let is_update = verb == "update-decision" || verb == "update-should-check";
    let order: Vec<&str> = if is_update {
        OTHER_FLAGS.iter().chain(&UPDATE_FLAGS).copied().collect()
    } else {
        UPDATE_FLAGS.iter().chain(&OTHER_FLAGS).copied().collect()
    };
    for f in order {
        let name = &f[2..];
        let given = values.string(name).is_some() || values.flag(name);
        if !given || verb_flags(verb).contains(&f) {
            continue;
        }
        let owners: Vec<&str> = VERBS
            .iter()
            .copied()
            .filter(|v| verb_flags(v).contains(&f))
            .collect();
        let aside = if verb == "devices" && f == "--device" {
            ": it lists every reader"
        } else {
            ""
        };
        return Some(format!(
            "{verb} takes no {f}{aside} ({f} belongs to {})",
            owners.join(" and ")
        ));
    }
    None
}

fn verb_usage(verb: &str) -> &'static str {
    match verb {
        "devices" => DEVICES_USAGE,
        "settings" => SETTINGS_USAGE,
        "export" => EXPORT_USAGE,
        "kfx-status" => KFX_STATUS_USAGE,
        "kfx-install" => KFX_INSTALL_USAGE,
        "routes" => ROUTES_USAGE,
        "route" => ROUTE_USAGE,
        "update-decision" => UPDATE_DECISION_USAGE,
        "update-should-check" => UPDATE_SHOULD_CHECK_USAGE,
        "app-settings" => APP_SETTINGS_USAGE,
        "reveal" => REVEAL_USAGE,
        "eject" => EJECT_USAGE,
        "device-books" => DEVICE_BOOKS_USAGE,
        "device-remove" => DEVICE_REMOVE_USAGE,
        "shape" => SHAPE_USAGE,
        "library" => LIBRARY_USAGE,
        "library-remove" => LIBRARY_REMOVE_USAGE,
        "library-rename" => LIBRARY_RENAME_USAGE,
        "library-report" => LIBRARY_REPORT_USAGE,
        "library-sides" => LIBRARY_SIDES_USAGE,
        "library-lines" => LIBRARY_LINES_USAGE,
        _ => SEND_USAGE,
    }
}

/// An engine failure: a contract error as itself, anything else through
/// the catch-all.
fn engine(err: EngineError) -> Stop {
    match err {
        EngineError::Cli(e) => Stop::fail(e.code.as_str(), e.message),
        EngineError::Fs(e) => Stop::Internal(format!("Error: {}", e.message)),
        EngineError::Named { name, message } => Stop::Internal(format!("{name}: {message}")),
    }
}

fn device(err: sp_device::CliError) -> Stop {
    Stop::fail(err.code.as_str(), err.message)
}

fn value<T: serde::Serialize>(answer: &T) -> Value {
    serde_json::to_value(answer).expect("an answer serializes")
}

/// `deviceSeams()`: METHOD_READER_VOLUME_ROOTS and METHOD_READER_REMARKABLE_ENDPOINT.
fn device_seams(skip_remarkable: bool) -> ListDevicesOptions<'static> {
    ListDevicesOptions {
        skip_remarkable,
        ..ListDevicesOptions::from_env()
    }
}

fn settings_file() -> String {
    app_settings_path(host_platform(), &Env::process())
}

/// macOS's camera-import pause for a copy to an MTP Kindle (sp-device),
/// its marker in the folder the app settings file is in.
pub fn camera_import() -> sp_device::camera_import::CameraImportDeps {
    let settings = settings_file();
    let folder = std::path::Path::new(&settings)
        .parent()
        .unwrap_or_else(|| std::path::Path::new("."));
    sp_device::camera_import::CameraImportDeps::host(folder)
}

fn no_arguments(verb: &str, positionals: &[String]) -> Run {
    match positionals.first() {
        Some(p) => Err(Stop::usage(format!(
            "{verb} takes no arguments (got \"{p}\")"
        ))),
        None => Ok(()),
    }
}

/// One count, singular or plural: "1 scene", "11 scenes".
fn counted(n: u64, one: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {one}s")
    }
}

/// A library script on one line: its name, then pages (when its
/// `.fountain` carries page markers) and scenes.
fn library_line(script: &LibraryScript) -> String {
    let scenes = counted(script.scenes as u64, "scene");
    match script.pages {
        Some(pages) => format!(
            "{}: {}, {scenes}",
            script.name,
            counted(u64::from(pages), "page")
        ),
        None => format!("{}: {scenes}", script.name),
    }
}

fn now_ms() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_millis() as f64)
}

/// JavaScript's `String(value)` for a settings value.
fn js_display(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n
            .as_f64()
            .map_or_else(|| n.to_string(), jsjson::number_to_string),
        Value::Null => "null".into(),
        other => jsjson::stringify(other),
    }
}

pub fn run_verb(io: &mut Io, verb: &'static str, rest: &[String]) -> Run {
    let parsed = args::parse(rest, VERB_SPECS).map_err(Stop::usage)?;
    io.json = parsed.flag("json");
    if parsed.flag("help") {
        return Err(io.help(verb_usage(verb)));
    }
    if let Some(refusal) = foreign_flag_refusal(verb, &parsed) {
        return Err(Stop::usage(refusal));
    }
    let pos = &parsed.positionals;
    match verb {
        "devices" => {
            if let Some(p) = pos.first() {
                return Err(Stop::usage(format!(
                    "devices takes no arguments (got \"{p}\")"
                )));
            }
            let result = sp_device::commands::devices_command(
                &device_seams(parsed.flag("quick")),
                Platform::host(),
            );
            if io.json {
                io.ok(value(&result));
            } else if result.devices.is_empty() {
                io.say("no devices connected");
            } else {
                for d in &result.devices {
                    io.say(&format!("{} ({}): {}", d.name, d.kind.as_str(), d.id));
                }
            }
            Ok(())
        }
        "update-decision" => {
            no_arguments(verb, pos)?;
            let decision =
                update_decision_command(parsed.string("offered"), parsed.string("current"))
                    .map_err(Stop::usage)?;
            if io.json {
                io.ok(value(&decision));
            } else {
                io.say(&match &decision {
                    sp_engine::update::UpdateDecision::Offer { version, .. } => {
                        format!("offer {version}")
                    }
                    sp_engine::update::UpdateDecision::Refuse { reason, .. } => {
                        format!("no: {reason}")
                    }
                });
            }
            Ok(())
        }
        "update-should-check" => {
            no_arguments(verb, pos)?;
            let answer = update_should_check_command(
                parsed.flag("opted-in"),
                parsed.string("last-checked"),
                now_ms(),
            )
            .map_err(Stop::usage)?;
            if io.json {
                io.ok(value(&answer));
            } else {
                io.say(if answer.check {
                    "check"
                } else {
                    "do not check"
                });
            }
            Ok(())
        }
        "kfx-status" => {
            no_arguments(verb, pos)?;
            let setup = kfx_status_command(&KfxCommandDeps::default());
            if io.json {
                io.ok(value(&setup));
            } else {
                for line in setup_lines(&setup) {
                    io.say(&line);
                }
            }
            Ok(())
        }
        "kfx-install" => {
            no_arguments(verb, pos)?;
            if !io.json && kfx_possible(host_platform()) {
                io.err("installing the KFX plugin from Calibre's plugin index...");
            }
            let installed = kfx_install_command(&KfxCommandDeps::default()).map_err(engine)?;
            if io.json {
                io.ok(value(&installed));
            } else {
                for line in install_lines(&installed) {
                    io.say(&line);
                }
            }
            Ok(())
        }
        "settings" => {
            if pos.len() != 1 {
                return Err(Stop::usage("expected exactly one .fountain (see --help)"));
            }
            let result = settings_command(&SettingsOptions {
                fountain: pos[0].clone(),
                set: parsed.string("set").map(str::to_owned),
                app_settings_path: settings_file(),
            })
            .map_err(engine)?;
            if io.json {
                io.ok(value(&result));
            } else {
                io.say(&format!(
                    "settings for {}: {}",
                    host::basename(&pos[0]),
                    result.sidecar
                ));
                if let Value::Object(m) = value(&result.settings) {
                    for (k, v) in &m {
                        io.say(&format!("  {k}: {}", js_display(v)));
                    }
                }
            }
            Ok(())
        }
        "export" => {
            if pos.len() != 1 {
                return Err(Stop::usage(
                    "expected exactly one .epub to export (see --help)",
                ));
            }
            let result = export_command(
                &ExportOptions {
                    epub: pos[0].clone(),
                    for_: parsed.string("for").map(str::to_owned),
                    fountain: parsed.string("fountain").map(str::to_owned),
                    options_json: parsed.string("options-json").map(str::to_owned),
                    out: parsed.string("out").map(str::to_owned),
                    check: parsed.flag("check"),
                },
                &ExportDeps::default(),
                &Books,
            )
            .map_err(engine)?;
            if io.json {
                io.ok(result.to_json());
            } else {
                for stage in &result.stages {
                    io.say(&format!("  {stage}"));
                }
                io.say(&format!("{}\n  {}", result.label, result.path));
                if let Some(fresh) = result.fresh {
                    io.say(if fresh {
                        "  built, and current"
                    } else {
                        "  not built yet, or older than the book"
                    });
                }
            }
            Ok(())
        }
        "app-settings" => {
            no_arguments(verb, pos)?;
            let result = app_settings_command(
                &AppSettingsOptions {
                    set: parsed.string("set").map(str::to_owned),
                },
                &AppSettingsDeps::default(),
            )
            .map_err(engine)?;
            if io.json {
                io.ok(value(&result));
            } else {
                let where_ = if result.library.from_env {
                    "set by METHOD_READER_LIBRARY"
                } else if result.library.chosen.is_some() {
                    "the folder you chose"
                } else {
                    "the default folder"
                };
                io.say(&format!(
                    "books are saved in {} ({where_})",
                    result.library.path
                ));
                io.say(if result.customized {
                    "new scripts start from: your own defaults"
                } else {
                    "new scripts start from: Method Reader's defaults"
                });
                io.say(if result.keep_script_settings {
                    "when a PDF is converted: keep its settings"
                } else {
                    "when a PDF is converted: follow the defaults"
                });
            }
            Ok(())
        }
        "reveal" => {
            if pos.len() != 1 {
                return Err(Stop::usage(
                    "expected exactly one file to reveal (see --help)",
                ));
            }
            let result = sp_device::reveal::reveal_here(&pos[0]).map_err(device)?;
            if io.json {
                io.ok(value(&result));
            }
            Ok(())
        }
        "eject" => {
            if pos.len() != 1 {
                return Err(Stop::usage(
                    "expected exactly one reader volume to eject (see --help)",
                ));
            }
            let list = || sp_device::list_devices(&device_seams(true));
            let deps = sp_device::eject::EjectDeps {
                devices: Some(&list),
                ..Default::default()
            };
            let result = sp_device::eject::eject_command(&pos[0], &deps).map_err(device)?;
            if io.json {
                io.ok(value(&result));
            } else {
                io.say(&format!(
                    "Ejected {}. It is safe to unplug.",
                    result.ejected
                ));
            }
            Ok(())
        }
        "device-books" => {
            if pos.len() != 1 {
                return Err(Stop::usage(
                    "expected exactly one reader volume (see --help)",
                ));
            }
            let list = || sp_device::list_devices(&device_seams(true));
            let deps = sp_device::books::BooksDeps {
                devices: Some(&list),
            };
            let mut result =
                sp_device::books::device_books_command(&pos[0], &deps).map_err(device)?;
            // Which are Method Reader's: the library, byte for byte.
            let platform = host_platform();
            let env = Env::process();
            let settings_file = app_settings_path(platform, &env);
            let root = library_root(platform, &env, Some(&settings_file));
            sp_engine::device_library::mark_library_books(&mut result.books, &root);
            if io.json {
                io.ok(value(&result));
            } else if result.books.is_empty() {
                io.say(&format!("no books in {}", result.folder));
            } else {
                for b in &result.books {
                    let ours = b
                        .library
                        .as_deref()
                        .map(|l| format!("  (from {l})"))
                        .unwrap_or_default();
                    io.say(&format!("{}  {} bytes{ours}", b.name, b.size));
                }
            }
            Ok(())
        }
        "device-remove" => {
            if pos.len() != 2 {
                return Err(Stop::usage(
                    "expected a reader volume and one book on it (see --help)",
                ));
            }
            let list = || sp_device::list_devices(&device_seams(true));
            let deps = sp_device::books::BooksDeps {
                devices: Some(&list),
            };
            let result =
                sp_device::books::device_remove_command(&pos[0], &pos[1], &deps).map_err(device)?;
            if io.json {
                io.ok(value(&result));
            } else {
                for gone in &result.removed {
                    io.say(&format!("removed {gone}"));
                }
            }
            Ok(())
        }
        "shape" => {
            if pos.len() != 1 {
                return Err(Stop::usage("expected exactly one .fountain (see --help)"));
            }
            let shape = shape_command(&pos[0]).map_err(engine)?;
            if io.json {
                io.ok(value(&shape));
            } else {
                if let Some(pages) = shape.pages {
                    io.say(&format!("pages: {pages}"));
                }
                io.say(&format!("scene headings: {}", shape.scene_headings));
                io.say(&format!("cues: {}", shape.cues));
                io.say(&format!("dialogue blocks: {}", shape.dialogue_blocks));
                io.say(&format!(
                    "dual-dialogue exchanges: {}",
                    shape.dual_exchanges
                ));
                io.say(&format!("pictures: {}", shape.pictures));
                io.say(&format!("transitions: {}", shape.transitions));
            }
            Ok(())
        }
        "library" => {
            no_arguments(verb, pos)?;
            let listing = library_command(host_platform(), &Env::process(), Some(&settings_file()));
            if io.json {
                io.ok(value(&listing));
            } else if listing.scripts.is_empty() {
                io.say(&format!("no scripts in the library yet ({})", listing.root));
            } else {
                for script in &listing.scripts {
                    io.say(&library_line(script));
                }
            }
            Ok(())
        }
        "library-remove" => {
            if pos.len() != 1 {
                return Err(Stop::usage(
                    "expected exactly one script folder in the library (see --help)",
                ));
            }
            let removed = library_remove_command(
                host_platform(),
                &Env::process(),
                Some(&settings_file()),
                &pos[0],
            )
            .map_err(engine)?;
            if io.json {
                io.ok(value(&removed));
            } else {
                io.say(&moved_line(&removed.removed, cfg!(windows)));
            }
            Ok(())
        }
        "library-rename" => {
            if pos.len() != 2 {
                return Err(Stop::usage(
                    "expected one script folder in the library and its new name (see --help)",
                ));
            }
            let renamed = library_rename_command(
                host_platform(),
                &Env::process(),
                Some(&settings_file()),
                &pos[0],
                &pos[1],
            )
            .map_err(engine)?;
            // The book, made again under its new name by the conversion a
            // reopen runs.
            crate::convert::rebuild_book(io, &renamed.fountain, &renamed.epub)?;
            if io.json {
                io.ok(value(&renamed));
            } else {
                io.say(&renamed_line(&renamed));
            }
            Ok(())
        }
        "library-report" => {
            if pos.len() != 1 {
                return Err(Stop::usage(
                    "expected exactly one script folder in the library (see --help)",
                ));
            }
            let report = library_report_command(
                host_platform(),
                &Env::process(),
                Some(&settings_file()),
                &pos[0],
            )
            .map_err(engine)?;
            if io.json {
                io.ok(value(&report));
            } else {
                io.say(&report_lines(&report));
            }
            Ok(())
        }
        "library-sides" => {
            if pos.len() != 2 {
                return Err(Stop::usage(
                    "expected one script folder in the library and a character (see --help)",
                ));
            }
            let sides = library_sides_command(
                host_platform(),
                &Env::process(),
                Some(&settings_file()),
                &pos[0],
                &pos[1],
            )
            .map_err(engine)?;
            if io.json {
                io.ok(value(&sides));
            } else {
                io.say(&sides_line(&sides));
            }
            Ok(())
        }
        "library-lines" => {
            if pos.len() != 2 {
                return Err(Stop::usage(
                    "expected one script folder in the library and a character (see --help)",
                ));
            }
            let lines = library_lines_command(
                host_platform(),
                &Env::process(),
                Some(&settings_file()),
                &pos[0],
                &pos[1],
            )
            .map_err(engine)?;
            if io.json {
                io.ok(value(&lines));
            } else {
                io.say(&lines_line(&lines));
            }
            Ok(())
        }
        "routes" => {
            if pos.len() != 1 {
                return Err(Stop::usage("expected exactly one .epub (see --help)"));
            }
            let options = device_seams(parsed.flag("quick"));
            let facts = || route_facts(&RouteProbes::default(), &options);
            let answer = routes_command(&pos[0], &facts, None).map_err(engine)?;
            if io.json {
                io.ok(value(&answer));
            } else {
                for line in routes_lines(&answer) {
                    io.say(&line);
                }
            }
            Ok(())
        }
        "route" => {
            if pos.is_empty() || pos.len() > 2 {
                return Err(Stop::usage(
                    "expected a route key and one .epub (see --help)",
                ));
            }
            let answer = route_command(
                &RouteOptions {
                    key: pos[0].clone(),
                    epub: pos.get(1).cloned(),
                    out: parsed.string("out").map(str::to_owned),
                    fountain: parsed.string("fountain").map(str::to_owned),
                    options_json: parsed.string("options-json").map(str::to_owned),
                },
                RouteDeps::default(),
                &Books,
            )
            .map_err(engine)?;
            if io.json {
                io.ok(value(&answer));
            } else {
                io.say(&answer.note);
            }
            Ok(())
        }
        _ => send(io, pos, &parsed),
    }
}

fn send(io: &mut Io, pos: &[String], parsed: &Parsed) -> Run {
    if pos.len() != 1 {
        return Err(Stop::usage(
            "expected exactly one file to send (see --help)",
        ));
    }
    let remember = |key: &str| remember_route(key, None);
    let mut options = sp_device::commands::SendOptions::new(pos[0].clone(), &remember);
    // A library book goes by its script folder's name on the reader, so two
    // scripts whose PDFs share a name never land on one file there.
    options.name = Some(sp_engine::library::reader_file_name(&pos[0]));
    options.device_id = parsed.string("device").map(str::to_owned);
    options.list = device_seams(false);
    options.camera_import = Some(camera_import());
    let sent = sp_device::commands::send_command(&options).map_err(device)?;
    if io.json {
        // `destination` is OMITTED for a reMarkable, which has no path;
        // `uploaded` takes its place. Which shape is read off the result.
        let mut m = serde_json::Map::new();
        m.insert("device".into(), value(&sent.device));
        if sent.uploaded == Some(true) {
            m.insert("uploaded".into(), Value::Bool(true));
        } else {
            m.insert(
                "destination".into(),
                sent.destination.clone().map_or(Value::Null, Value::String),
            );
        }
        if let Some(safe) = sent.safe_to_unplug {
            m.insert("safeToUnplug".into(), Value::Bool(safe));
        }
        if let Some(paused) = sent.camera_import_paused {
            m.insert("cameraImportPaused".into(), Value::Bool(paused));
        }
        io.ok(Value::Object(m));
        return Ok(());
    }
    let name = host::basename(&pos[0]);
    io.say(&if sent.uploaded == Some(true) {
        format!("sent {name} to {}", sent.device.name)
    } else {
        format!(
            "sent {name} to {}: {}",
            sent.device.name,
            sent.destination.unwrap_or_default()
        )
    });
    Ok(())
}
