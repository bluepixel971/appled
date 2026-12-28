mod catalog;
mod cli;
mod devices;
mod filter;
mod notify;
mod output;
mod platform;
mod settings;
mod software;
mod tui;
mod update;

use std::{error::Error, io, process::ExitCode};

use clap::Parser;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn main() -> ExitCode {
    match cli::Cli::parse().run() {
        Ok(()) => ExitCode::SUCCESS,
        // The reader went away, e.g. `appled devices | head`.
        Err(err)
            if err
                .downcast_ref::<io::Error>()
                .is_some_and(|err| err.kind() == io::ErrorKind::BrokenPipe) =>
        {
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}
