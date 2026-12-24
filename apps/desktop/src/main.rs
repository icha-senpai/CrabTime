#![cfg_attr(
    all(windows, not(debug_assertions), not(test)),
    windows_subsystem = "windows"
)]

use crabtime_stdb_client::{Client, DATABASE, HOST};
use crabtime_ui::AdminReady;
use gpui::{App, TaskExt};

#[cfg(windows)]
mod diagnostics;
#[cfg(windows)]
mod updates;

#[cfg(all(windows, not(debug_assertions)))]
fn attach_trace_console() {
    use windows_sys::Win32::{
        Foundation::INVALID_HANDLE_VALUE,
        System::Console::{ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_OUTPUT_HANDLE},
    };

    // Keep redirected or inherited output. For an interactive shell, attach
    // only on request and never allocate a new console if there is no parent.
    unsafe {
        let stdout = GetStdHandle(STD_OUTPUT_HANDLE);
        if stdout.is_null() || stdout == INVALID_HANDLE_VALUE {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

fn preference_file(key: &str) -> Option<std::path::PathBuf> {
    // Neither endpoint nor project names should become path components.
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut namespace = DefaultHasher::new();
    (HOST, DATABASE, key).hash(&mut namespace);
    Some(
        std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
            .join("CrabTime")
            .join("Preferences")
            .join(format!("{:016x}.json", namespace.finish())),
    )
}

fn main() {
    #[cfg(windows)]
    let setup = std::env::args().any(|arg| arg == "--setup")
        || std::env::current_exe()
            .ok()
            .and_then(|path| path.file_stem().map(|s| s.to_owned()))
            .is_some_and(|stem| stem.eq_ignore_ascii_case("CrabTimeSetup"));
    #[cfg(windows)]
    let updates = updates::backend(setup);
    #[cfg(not(windows))]
    let updates = None;
    let trace = std::env::args().any(|arg| arg == "--trace");
    #[cfg(all(windows, not(debug_assertions)))]
    if trace {
        attach_trace_console();
    }
    let reader = std::env::args().any(|arg| arg == "--reader");
    let session_only = std::env::args().any(|arg| arg == "--session-only");
    #[cfg(windows)]
    let diagnostics_folder = {
        let mode = if setup {
            diagnostics::Mode::Setup
        } else if reader {
            diagnostics::Mode::Reader
        } else {
            diagnostics::Mode::Journal
        };
        diagnostics::start(mode, std::env::args().any(|arg| arg == "--diagnostics"));
        diagnostics::directory()
    };
    #[cfg(not(windows))]
    let diagnostics_folder = None;
    let supplied = (!reader)
        .then(|| std::env::var("CRABTIME_ADMIN_TOKEN").ok())
        .flatten()
        .filter(|t| !t.is_empty());
    gpui_platform::application().run(move |cx| {
        #[cfg(windows)]
        if setup && let Some(updates) = updates {
            crabtime_ui::updates::open_setup(updates, cx);
            return;
        }
        let key = format!("{HOST}/{DATABASE}/crabtime-admin");
        let admin_ready = supplied.clone().filter(|_| !session_only).map(|token| {
            let key = key.clone();
            Box::new(move |cx: &App| {
                cx.write_credentials(&key, "CrabTime admin", token.as_bytes())
                    .detach_and_log_err(cx);
            }) as AdminReady
        });
        let stored = (!reader && supplied.is_none()).then(|| cx.read_credentials(&key));
        let executor = cx.background_executor().clone();
        #[cfg(windows)]
        diagnostics::record(diagnostics::Event::OpeningJournal);
        let connecting = async move {
            let token = match stored {
                Some(task) => task
                    .await
                    .map_err(|_| "Could not read Windows Credential Manager. Use --reader to open without admin credentials.".to_owned())?
                    .map(|(_, bytes)| String::from_utf8(bytes))
                    .transpose()
                    .map_err(|_| "Saved CrabTime credential is invalid. Supply CRABTIME_ADMIN_TOKEN or use --reader.".to_owned())?,
                None => supplied,
            };
            let authenticating = token.is_some();
            // The native SDK handshake blocks, so start it off the GPUI window thread.
            let connection = executor.spawn(Client::on_demand(token)).await;
            #[cfg(windows)]
            diagnostics::record(if connection.is_ok() {
                diagnostics::Event::JournalConnected
            } else {
                diagnostics::Event::JournalConnectionFailed
            });
            connection.map_err(|error| {
                if authenticating {
                    format!("{error} Check the admin credential for {DATABASE}, or use --reader.")
                } else {
                    error
                }
            })
        };
        crabtime_ui::open(
            cx,
            connecting,
            crabtime_ui::Options {
                preferences: crabtime_ui::PreferenceStore {
                    read: |key| std::fs::read_to_string(preference_file(key)?).ok(),
                    write: |key, value| {
                        let Some(path) = preference_file(key) else { return false };
                        let staging = path.with_extension(format!("{}.tmp", std::process::id()));
                        std::fs::create_dir_all(path.parent().unwrap()).is_ok()
                            && std::fs::write(&staging, value).is_ok()
                            && std::fs::rename(staging, path).is_ok()
                    },
                },
                session_name: "Windows session",
                save_token: None,
                admin_ready,
                trace: trace.then_some(|message| println!("crabtime {message}")),
                navigation: None,
                updates,
                diagnostics_folder,
                picture_picker: None,
                schema_editor: None,
                popup: None,
            },
        );
    });
    #[cfg(windows)]
    diagnostics::record(diagnostics::Event::Closed);
}
