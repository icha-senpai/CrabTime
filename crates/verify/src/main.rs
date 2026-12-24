//! Offline verification tools. No access to an application session.
mod sources;
mod visual;

use std::{env, error::Error, path::Path};
type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn main() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("sources") => sources::analyze(&args[1..]),
        Some("compare") if args.len() == 5 => visual::compare(
            Path::new(&args[1]), Path::new(&args[2]), Path::new(&args[3]), Path::new(&args[4]),
        ),
        _ => Err("Usage: crabtime-verify sources [changed paths...] | compare suite.json reference-dir candidate-dir evidence-dir".into()),
    }
}
