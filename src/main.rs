//! Apply configured Roblox client and Studio preferences.

mod application;
mod arguments;
mod capture;
mod catalog;
mod configuration;
mod desktop;
mod diagnostics;
mod export;

#[cfg(test)]
mod fixture;

mod layer;
mod location;
mod plan;
mod preferences;
mod settings;
mod tree;
mod xml;

use std::process::ExitCode;

fn main() -> ExitCode {
    match application::run() {
        Ok(()) => ExitCode::SUCCESS,

        Err(error) => {
            eprintln!("{error:?}");

            ExitCode::FAILURE
        }
    }
}
