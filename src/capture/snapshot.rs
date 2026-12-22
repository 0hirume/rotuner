use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write as _},
    path::PathBuf,
};

use miette::{IntoDiagnostic as _, Result, WrapErr as _, bail, miette};

use super::markup;

use crate::{
    configuration::{Configuration, Entry, Store, Value},
    layer::{self, Document, Layer},
    location::Location,
    preferences::Value as Preference,
    settings,
    tree::{Element, Rules},
};

pub(crate) fn start(location: &Location) -> Result<()> {
    let snapshot = settings::export(location, None)?;
    let path = state()?;

    let directory = path
        .parent()
        .ok_or_else(|| miette!("Cannot locate the capture directory"))?;

    fs::create_dir_all(directory)
        .into_diagnostic()
        .wrap_err_with(|| format!("Cannot create {}", directory.display()))?;

    fs::write(&path, toml::to_string(&snapshot).into_diagnostic()?)
        .into_diagnostic()
        .wrap_err_with(|| format!("Cannot write {}", path.display()))?;

    println!(
        "Snapshot saved with {} settings. Change what you want in Roblox or Studio, close them, then run: rotuner capture --finish",
        snapshot.entries().len()
    );

    Ok(())
}

pub(crate) fn finish(location: &Location) -> Result<()> {
    let path = state()?;

    let before: Configuration = toml::from_str(
        &fs::read_to_string(&path)
            .into_diagnostic()
            .wrap_err("No snapshot found; run rotuner capture first")?,
    )
    .into_diagnostic()
    .wrap_err("The snapshot is unreadable; run rotuner capture again")?;

    let after = settings::export(location, None)?;
    let rules = Rules::bundled()?;

    let before_entries = before.entries();
    let after_entries = after.entries();
    let mut previous: BTreeMap<(&'static str, &str), &Entry> = BTreeMap::new();

    for entry in &before_entries {
        previous.insert((entry.store.name(), entry.path.as_str()), entry);
    }

    let mut entries = Vec::new();
    let mut notes = Vec::new();

    for entry in &after_entries {
        match previous.remove(&(entry.store.name(), entry.path.as_str())) {
            Some(old) if old.set == entry.set => {}
            Some(old) => changed(old, entry, &rules, &mut entries, &mut notes),
            None => entries.push(entry.clone()),
        }
    }

    for (_, old) in previous {
        if old.store == Store::Storage {
            entries.push(Entry {
                store: old.store,
                path: old.path.clone(),
                decode: Vec::new(),
                select: None,
                set: None,
                absent: true,
                under: None,
                create: None,
            });
        } else {
            notes.push(format!(
                "{} {} disappeared, which a configuration cannot express",
                old.store.name(),
                old.path
            ));
        }
    }

    for note in &notes {
        eprintln!("note: {note}");
    }

    if entries.is_empty() {
        bail!("Nothing changed since the snapshot");
    }

    let mut captured = Configuration::default();

    for entry in entries {
        captured.push(entry);
    }

    let source = toml::to_string_pretty(&captured).into_diagnostic()?;

    io::stdout()
        .lock()
        .write_all(source.as_bytes())
        .into_diagnostic()
}

fn changed(
    old: &Entry,
    new: &Entry,
    rules: &Rules,
    entries: &mut Vec<Entry>,
    notes: &mut Vec<String>,
) {
    if let (Some(before), Some(after)) = (document(old), document(new)) {
        match markup::diff(&new.path, &before, &after, rules) {
            Ok(found) if !found.entries.is_empty() && found.notes.is_empty() => {
                entries.extend(found.entries);

                return;
            }

            Ok(found) => notes.extend(found.notes),
            Err(error) => notes.push(format!("{}: {error}", new.path)),
        }
    }

    entries.push(new.clone());
}

fn document(entry: &Entry) -> Option<Element> {
    let Some(Value::Typed(Preference::Data(bytes))) = &entry.set else {
        return None;
    };

    match layer::decode(bytes, &[Layer::Xml]).ok()? {
        Document::Xml(element) => Some(element),
        Document::Json(_) => None,
    }
}

fn state() -> Result<PathBuf> {
    let directory = dirs::state_dir()
        .or_else(dirs::data_local_dir)
        .ok_or_else(|| miette!("Cannot locate a state directory"))?;

    Ok(directory.join("rotuner").join("capture.toml"))
}
