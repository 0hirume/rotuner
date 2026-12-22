use std::{
    fs,
    io::{ErrorKind, Write as _},
    path::{Path, PathBuf},
};

#[cfg(not(target_os = "linux"))]
use std::process::Command;

use miette::{IntoDiagnostic as _, Result, WrapErr as _, bail, miette};
use tempfile::NamedTempFile;

use super::{
    arguments::Source,
    catalog::Catalog,
    configuration::{Classes, Configuration, Entry, Store, Value},
    desktop,
    location::Location,
    plan::{CLIENT_FILE, PLAYTEST_FILE, Plan, STUDIO_FILE},
    preferences::{self, Value as Preference},
    xml,
};

#[derive(Clone, Copy)]
pub(super) enum Mode {
    Apply,
    Check,
}

struct Change {
    path: PathBuf,
    original: String,
    replacement: NamedTempFile,
    rollback: NamedTempFile,
}

pub(super) fn apply(location: &Location, plan: &Plan, mode: Mode) -> Result<usize> {
    if matches!(mode, Mode::Apply) {
        ensure_closed()?;
    }

    let mut changes = Vec::new();
    let preferences = preferences::Change::prepare(&plan.preferences, location)?;

    if !plan.storage.is_empty() {
        let path = location
            .directory
            .join("LocalStorage")
            .join("appStorage.json");

        changes.extend(prepare(path, |source| {
            desktop::patch(source, &plan.storage, &plan.rules)
        })?);
    }

    for (filename, classes) in &plan.settings {
        changes.extend(prepare(location.directory.join(filename), |source| {
            xml::patch(source, classes)
        })?);
    }

    if matches!(mode, Mode::Check) {
        return Ok(changes.len() + usize::from(preferences.is_some()));
    }

    ensure_closed()?;

    for change in &changes {
        ensure_regular(&change.path)?;

        if fs::read_to_string(&change.path).into_diagnostic()? != change.original {
            bail!(
                "{} changed during preparation; nothing was applied",
                change.path.display()
            );
        }
    }

    commit(changes, preferences)
}

pub(super) fn export(location: &Location, source: Option<Source>) -> Result<Configuration> {
    let mut configuration = Configuration::default();

    if matches!(source, None | Some(Source::Settings)) {
        let catalog = Catalog::load()?;

        for (filename, store) in [
            (CLIENT_FILE, Store::Client),
            (PLAYTEST_FILE, Store::Playtest),
        ] {
            let mut classes = export_xml(&location.directory.join(filename), &catalog)?;

            for (name, value) in classes.remove("UserGameSettings").unwrap_or_default() {
                configuration.push(Entry::set(store, name, value));
            }
        }

        let classes = export_xml(&location.directory.join(STUDIO_FILE), &catalog)?;

        for (class, properties) in classes {
            for (name, value) in properties {
                configuration.push(Entry::set(Store::Studio, format!("{class}.{name}"), value));
            }
        }
    }

    if matches!(source, None | Some(Source::ClientStorage))
        && let Some(source) = read_optional(
            &location
                .directory
                .join("LocalStorage")
                .join("appStorage.json"),
        )?
    {
        for (name, value) in desktop::export(&source)? {
            configuration.push(Entry::set(Store::Storage, name, storage_literal(value)));
        }
    }

    if matches!(source, None | Some(Source::StudioPreferences)) {
        for (name, value) in preferences::export(location)? {
            configuration.push(Entry::set(
                Store::Preferences,
                name,
                preference_literal(value),
            ));
        }
    }

    Ok(configuration)
}

fn storage_literal(value: serde_json::Value) -> Value {
    match value {
        serde_json::Value::Bool(value) => Value::Boolean(value),
        serde_json::Value::String(value) => Value::String(value),

        serde_json::Value::Number(number) => number.as_i64().map_or_else(
            || {
                number
                    .as_f64()
                    .map_or_else(|| Value::Json(number.clone().into()), Value::Float)
            },
            Value::Integer,
        ),

        other => Value::Json(other),
    }
}

fn preference_literal(value: Preference) -> Value {
    match value {
        Preference::Boolean(value) => Value::Boolean(value),
        Preference::Integer(value) => Value::Integer(value),
        Preference::Real(value) => Value::Float(value),
        Preference::String(value) => Value::String(value),
        other => Value::Typed(other),
    }
}

fn export_xml(path: &Path, catalog: &Catalog) -> Result<Classes> {
    read_optional(path)?.map_or_else(
        || Ok(Classes::new()),
        |source| {
            xml::export(&source, catalog)
                .wrap_err_with(|| format!("Cannot export {}", path.display()))
        },
    )
}

fn read_optional(path: &Path) -> Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(source) => Ok(Some(source)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),

        Err(error) => Err(error)
            .into_diagnostic()
            .wrap_err_with(|| format!("Cannot read {}", path.display())),
    }
}

#[cfg(target_os = "linux")]
fn ensure_closed() -> Result<()> {
    for entry in fs::read_dir("/proc")
        .into_diagnostic()
        .wrap_err("Cannot check running Roblox applications")?
        .flatten()
    {
        if !entry
            .file_name()
            .to_string_lossy()
            .bytes()
            .all(|byte| byte.is_ascii_digit())
        {
            continue;
        }

        let Ok(command) = fs::read(entry.path().join("cmdline")) else {
            continue;
        };

        let running = command.split(|byte| *byte == 0).any(|argument| {
            let argument = String::from_utf8_lossy(argument);

            argument.contains("RobloxPlayer.app") || argument.contains("RobloxStudio.app")
        });

        if running {
            bail!("Close Roblox and Studio before applying settings");
        }
    }

    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn ensure_closed() -> Result<()> {
    let (program, arguments) = if cfg!(windows) {
        ("tasklist.exe", ["/FO", "CSV", "/NH"])
    } else {
        ("/bin/ps", ["-A", "-o", "comm="])
    };

    let output = Command::new(program)
        .args(arguments)
        .output()
        .into_diagnostic()
        .wrap_err("Cannot check running Roblox applications")?;

    if !output.status.success() {
        bail!("Could not enumerate running applications");
    }

    let processes = String::from_utf8_lossy(&output.stdout);

    for line in processes.lines() {
        let name = if cfg!(windows) {
            line.split(',').next().unwrap_or_default().trim_matches('"')
        } else {
            line.trim().rsplit('/').next().unwrap_or_default()
        };

        if name.eq_ignore_ascii_case("RobloxPlayerBeta.exe")
            || name.eq_ignore_ascii_case("RobloxStudioBeta.exe")
            || matches!(name, "RobloxPlayer" | "RobloxStudio")
        {
            bail!("Close Roblox and Studio before applying settings");
        }
    }

    Ok(())
}

fn ensure_regular(path: &Path) -> Result<()> {
    let metadata = fs::symlink_metadata(path)
        .into_diagnostic()
        .wrap_err_with(|| format!("Cannot access {}", path.display()))?;

    if !metadata.file_type().is_file() || metadata.permissions().readonly() {
        bail!("{} must be a writable regular file", path.display());
    }

    Ok(())
}

fn prepare(path: PathBuf, update: impl FnOnce(&str) -> Result<String>) -> Result<Option<Change>> {
    if !path.try_exists().into_diagnostic()? {
        return Ok(None);
    }

    ensure_regular(&path)?;

    let original = fs::read_to_string(&path)
        .into_diagnostic()
        .wrap_err_with(|| format!("Cannot read {}", path.display()))?;

    let updated =
        update(&original).wrap_err_with(|| format!("Cannot update {}", path.display()))?;

    if updated == original {
        return Ok(None);
    }

    Ok(Some(Change {
        replacement: stage(&path, &updated)?,
        rollback: stage(&path, &original)?,
        path,
        original,
    }))
}

fn stage(path: &Path, contents: &str) -> Result<NamedTempFile> {
    let parent = path
        .parent()
        .ok_or_else(|| miette!("Missing settings directory"))?;

    let mut temporary = NamedTempFile::new_in(parent).into_diagnostic()?;
    temporary.write_all(contents.as_bytes()).into_diagnostic()?;
    temporary.as_file().sync_all().into_diagnostic()?;

    Ok(temporary)
}

fn commit(changes: Vec<Change>, preferences: Option<preferences::Change>) -> Result<usize> {
    let mut completed = Vec::new();

    let result: Result<usize> = (|| {
        for change in changes {
            change
                .replacement
                .persist(&change.path)
                .into_diagnostic()
                .wrap_err_with(|| format!("Cannot write {}", change.path.display()))?;

            completed.push((change.path, change.rollback));
        }

        if let Some(preferences) = preferences {
            return Ok(completed.len() + preferences.commit()?);
        }

        Ok(completed.len())
    })();

    let error = match result {
        Ok(count) => return Ok(count),
        Err(error) => error,
    };

    let mut failures = Vec::new();

    for (path, rollback) in completed.into_iter().rev() {
        if let Err(mut error) = rollback.persist(&path) {
            error.file.disable_cleanup(true);

            failures.push(format!(
                "{}: {}; original retained at {}",
                path.display(),
                error.error,
                error.file.path().display()
            ));
        }
    }

    if !failures.is_empty() {
        return Err(error).wrap_err(format!("Rollback failed: {}", failures.join("; ")));
    }

    Err(error).wrap_err("Previous file changes were restored")
}
