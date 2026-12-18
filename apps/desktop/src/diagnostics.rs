//! Small, local-only Windows incident breadcrumbs. Deliberately not a sink for
//! stdout, document content, panic messages, URLs, or credentials.
use crabtime_ui::updates::CURRENT_REVISION;
use serde::Serialize;
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::{SystemTime, UNIX_EPOCH},
};
use windows_sys::Win32::Storage::Packaging::Appx::GetCurrentPackageFamilyName;

const MAX_BREADCRUMBS: usize = 64;
const RECENT_LOGS: usize = 20;
const SHARE_READ: u32 = 1;
static SESSION: OnceLock<Session> = OnceLock::new();

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Mode {
    Journal,
    Reader,
    Setup,
}

#[derive(Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub(crate) enum Event {
    Started {
        schema: u32,
        pid: u32,
        revision: Option<u32>,
        mode: Mode,
    },
    OpeningJournal,
    JournalConnected,
    JournalConnectionFailed,
    DownloadingUpdate {
        revision: u32,
    },
    UpdateBytesVerified {
        revision: u32,
    },
    UpdateReady {
        revision: u32,
    },
    UpdateStagingFailed {
        revision: u32,
    },
    WindowsTrustRejected {
        code: u32,
    },
    OpeningInstaller {
        revision: u32,
    },
    InstallerOpenFailed {
        code: u32,
    },
    InstallerOpened {
        revision: u32,
    },
    Panic {
        file: Option<String>,
        line: Option<u32>,
    },
    Closed,
}

#[derive(Serialize)]
struct Entry {
    at_ms: u64,
    #[serde(flatten)]
    event: Event,
}

struct Session {
    directory: PathBuf,
    log: Mutex<Log>,
}

struct Log {
    file: File,
    count: usize,
    panicked: bool,
    closed: bool,
}

impl Session {
    fn create(directory: PathBuf, pid: u32, revision: Option<u32>, mode: Mode) -> io::Result<Self> {
        fs::create_dir_all(&directory)?;
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            // Another client or the pruning pass can read this file but can't
            // delete it while the process is alive.
            .share_mode(SHARE_READ)
            .open(directory.join(format!("run-{:013}-{pid}.jsonl", now_ms())))?;
        let mut log = Log {
            file,
            count: 0,
            panicked: false,
            closed: false,
        };
        log.write(Event::Started {
            schema: 1,
            pid,
            revision,
            mode,
        })?;
        prune(&directory);
        Ok(Self {
            directory,
            log: Mutex::new(log),
        })
    }
}

impl Log {
    fn write(&mut self, event: Event) -> io::Result<()> {
        if self.closed {
            return Ok(());
        }
        match event {
            Event::Closed => self.closed = true,
            Event::Panic { .. } if self.panicked => return Ok(()),
            Event::Panic { .. } => self.panicked = true,
            _ if self.count >= MAX_BREADCRUMBS => return Ok(()),
            _ => self.count += 1,
        }
        let mut bytes = serde_json::to_vec(&Entry {
            at_ms: now_ms(),
            event,
        })?;
        bytes.push(b'\n');
        self.file.write_all(&bytes)?;
        // Capture the last checkpoint even when Windows terminates the process.
        self.file.sync_data()
    }
}

pub(crate) fn start(mode: Mode, explicitly_requested: bool) {
    if !explicitly_requested && option_env!("CRABTIME_RELEASE_TRACK") != Some("dev") {
        return;
    }
    let Some(directory) = report_directory() else {
        return;
    };
    let revision = CURRENT_REVISION.and_then(|release| release.parse().ok());
    let Ok(session) = Session::create(directory, std::process::id(), revision, mode) else {
        return; // Diagnostics must not prevent startup on a read-only profile.
    };
    if SESSION.set(session).is_err() {
        return;
    }
    let original = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        if let Some(session) = SESSION.get()
            && let Ok(mut log) = session.log.try_lock()
        {
            let location = panic.location();
            let _ = log.write(Event::Panic {
                file: location.and_then(|location| source_name(location.file())),
                line: location.map(|location| location.line()),
            });
        }
        // Keep normal Rust development output, but never copy the payload or
        // a stack dump into the shareable breadcrumb file.
        original(panic);
    }));
}

pub(crate) fn record(event: Event) {
    if let Some(session) = SESSION.get()
        && let Ok(mut log) = session.log.lock()
    {
        let _ = log.write(event);
    }
}

pub(crate) fn directory() -> Option<PathBuf> {
    SESSION.get().map(|session| session.directory.clone())
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn source_name(path: &str) -> Option<String> {
    let name = Path::new(path).file_name()?.to_str()?;
    (name.ends_with(".rs")
        && name.len() <= 80
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte)))
    .then(|| name.to_owned())
}

fn package_family() -> Option<String> {
    let mut buffer = [0_u16; 256];
    let mut length = buffer.len() as u32;
    // Package family names are OS-issued; unpackaged Setup has no family.
    let result = unsafe { GetCurrentPackageFamilyName(&mut length, buffer.as_mut_ptr()) };
    if result != 0 || !(2..=buffer.len()).contains(&(length as usize)) {
        return None;
    }
    let family = String::from_utf16(&buffer[..length as usize - 1]).ok()?;
    family
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
        .then_some(family)
}

fn report_directory() -> Option<PathBuf> {
    let root = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    if !root.is_absolute() {
        return None;
    }
    Some(match package_family() {
        Some(family) => root
            .join("Packages")
            .join(family)
            .join("LocalState")
            .join("Diagnostics"),
        None => root.join("CrabTime").join("Diagnostics"),
    })
}

fn own_log_name(name: &str) -> bool {
    name.strip_prefix("run-")
        .and_then(|name| name.strip_suffix(".jsonl"))
        .and_then(|stem| stem.split_once('-'))
        .is_some_and(|(time, pid)| {
            time.len() == 13
                && time.bytes().all(|byte| byte.is_ascii_digit())
                && pid.parse::<u32>().is_ok()
        })
}

fn prune(directory: &Path) {
    let Ok(files) = fs::read_dir(directory) else {
        return;
    };
    let mut files: Vec<_> = files
        .filter_map(Result::ok)
        .filter(|entry| {
            entry.file_type().is_ok_and(|kind| kind.is_file())
                && entry.file_name().to_str().is_some_and(own_log_name)
        })
        .collect();
    files.sort_unstable_by_key(|entry| entry.file_name());
    let extra = files.len().saturating_sub(RECENT_LOGS);
    for file in files.into_iter().take(extra) {
        // Only delete old logs we own. Windows rejects deletion of active logs.
        let _ = fs::remove_file(file.path());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_session_records_milestones_even_when_breadcrumb_budget_is_used_up() {
        let tmp = tempfile::tempdir().unwrap();
        let session = Session::create(tmp.path().to_owned(), 1234, Some(5), Mode::Reader).unwrap();
        let mut log = session.log.lock().unwrap();
        for _ in 0..(MAX_BREADCRUMBS + 30) {
            log.write(Event::JournalConnected).unwrap();
        }
        log.write(Event::Panic {
            file: source_name(r"C:\Users\example\secret-folder\main.rs"),
            line: Some(42),
        })
        .unwrap();
        log.write(Event::Closed).unwrap();
        drop(log);
        let file = fs::read_dir(tmp.path())
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let text = fs::read_to_string(file).unwrap();
        assert_eq!(text.lines().count(), MAX_BREADCRUMBS + 2);
        assert!(
            text.contains(
                r#""event":"started","schema":1,"pid":1234,"revision":5,"mode":"reader""#
            )
        );
        assert!(text.contains(r#""event":"panic","file":"main.rs","line":42"#));
        assert!(!text.contains("secret-folder"));
        assert!(text.lines().last().unwrap().contains(r#""event":"closed""#));
        assert!(source_name("not a code location").is_none());
        assert!(!own_log_name("user-notes.jsonl"));
    }
}
