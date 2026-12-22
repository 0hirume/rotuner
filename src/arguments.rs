use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};

#[derive(Parser)]
#[command(version, about)]
pub(super) struct Arguments {
    #[arg(
        long,
        global = true,
        env = "ROTUNER_PREFIX",
        value_name = "DIRECTORY",
        help = "Rosemary prefix holding the Roblox settings (Linux); omit to detect Quadra and Stud"
    )]
    pub prefix: Option<PathBuf>,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub(super) enum Command {
    #[command(about = "Apply a TOML configuration while Roblox and Studio are closed")]
    Apply {
        #[arg(help = "Config file; omit to search local and user config directories")]
        configuration: Option<PathBuf>,
    },

    #[command(about = "Validate a TOML configuration against the current settings without writing")]
    Check {
        #[arg(help = "Config file; omit to search local and user config directories")]
        configuration: Option<PathBuf>,
    },

    #[command(about = "Export current Roblox and Studio settings as TOML")]
    Export {
        #[arg(value_enum, help = "Source to export; omit to export all sources")]
        source: Option<Source>,
    },

    #[command(about = "Record a snapshot, or with --finish print what changed since it")]
    Capture {
        #[arg(long, help = "Diff the current settings against the snapshot")]
        finish: bool,
    },

    #[command(about = "List supported settings and enum choices")]
    Catalog {
        #[arg(help = "Filter by configuration path or setting name")]
        filter: Option<String>,
    },

    #[command(about = "Print the configuration JSON Schema")]
    Schema,
}

#[derive(Clone, Copy, ValueEnum)]
pub(super) enum Source {
    Settings,
    ClientStorage,
    StudioPreferences,
}
