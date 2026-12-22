use std::{
    io::{self, Write as _},
    path::{Path, PathBuf},
};

use clap::Parser as _;
use miette::{IntoDiagnostic as _, Result};

use super::{
    arguments::{Arguments, Command},
    capture,
    catalog::{self, Catalog},
    configuration::Configuration,
    diagnostics, location, plan,
    settings::{self, Mode},
};

pub(super) fn run() -> Result<()> {
    miette::set_hook(Box::new(|_| Box::new(diagnostics::handler()))).into_diagnostic()?;

    let arguments = Arguments::parse();
    let prefix = arguments.prefix.as_deref();

    match arguments.command {
        Command::Apply { configuration } => {
            let (entries, changed) = execute(prefix, configuration, Mode::Apply)?;
            println!("Applied {entries} item(s); updated {changed} settings store(s).");
        }

        Command::Check { configuration } => {
            let (entries, changed) = execute(prefix, configuration, Mode::Check)?;
            println!("{entries} item(s) are valid; {changed} settings store(s) would change.");
        }

        Command::Export { source } => {
            let location = location::resolve(prefix)?;

            let configuration = settings::export(&location, source)?;
            let source = toml::to_string_pretty(&configuration).into_diagnostic()?;

            io::stdout()
                .lock()
                .write_all(source.as_bytes())
                .into_diagnostic()?;
        }

        Command::Capture { finish } => {
            let location = location::resolve(prefix)?;

            if finish {
                capture::finish(&location)?;
            } else {
                capture::start(&location)?;
            }
        }

        Command::Catalog { filter } => catalog::print(&Catalog::load()?, filter.as_deref())?,

        Command::Schema => {
            let mut output = io::stdout().lock();

            serde_json::to_writer_pretty(&mut output, &Catalog::load()?.schema()?)
                .into_diagnostic()?;

            writeln!(output).into_diagnostic()?;
        }
    }

    Ok(())
}

fn execute(
    prefix: Option<&Path>,
    configuration: Option<PathBuf>,
    mode: Mode,
) -> Result<(usize, usize)> {
    let configuration = Configuration::load(configuration)?;
    let location = location::resolve(prefix)?;

    let catalog = if configuration.needs_catalog() {
        Some(Catalog::load()?)
    } else {
        None
    };

    let plan = plan::build(&configuration, catalog.as_ref(), &location)?;
    let changed = settings::apply(&location, &plan, mode)?;

    Ok((configuration.entries().len(), changed))
}
