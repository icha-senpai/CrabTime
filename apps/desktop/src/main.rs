use crabtime_stdb_client::{Client, DATABASE, HOST};
use crabtime_ui::AdminReady;
use gpui::{App, TaskExt};

fn main() {
    let trace = std::env::args().any(|arg| arg == "--trace");
    let reader = std::env::args().any(|arg| arg == "--reader");
    let supplied = (!reader)
        .then(|| std::env::var("CRABTIME_ADMIN_TOKEN").ok())
        .flatten()
        .filter(|t| !t.is_empty());
    gpui_platform::application().run(move |cx| {
        let key = format!("{HOST}/{DATABASE}/crabtime-admin");
        let admin_ready = supplied.clone().map(|token| {
            let key = key.clone();
            Box::new(move |cx: &App| {
                cx.write_credentials(&key, "CrabTime admin", token.as_bytes())
                    .detach_and_log_err(cx);
            }) as AdminReady
        });
        let stored = (!reader && supplied.is_none()).then(|| cx.read_credentials(&key));
        let executor = cx.background_executor().clone();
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
            executor.spawn(Client::connect(token)).await.map_err(|error| {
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
                session_name: "Windows session",
                save_token: None,
                admin_ready,
                trace: trace.then_some(|message| println!("crabtime {message}")),
            },
        );
    });
}
