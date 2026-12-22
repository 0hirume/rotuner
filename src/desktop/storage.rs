use miette::{IntoDiagnostic as _, Result, WrapErr as _, bail, miette};
use serde_json::{Map, Value as Json};

use crate::{
    configuration::{Entry, Operation},
    export, layer, plan,
    tree::Rules,
};

pub(crate) fn patch(source: &str, entries: &[Entry], rules: &Rules) -> Result<String> {
    let original: Map<String, Json> = serde_json::from_str(source)
        .into_diagnostic()
        .wrap_err("Cannot parse appStorage.json as an object")?;

    let mut storage = original.clone();

    for entry in entries {
        apply(&mut storage, entry, rules)
            .wrap_err_with(|| format!("Entry ({})", entry.describe()))?;
    }

    if storage == original {
        return Ok(source.to_owned());
    }

    serde_json::to_string(&storage).into_diagnostic()
}

fn apply(storage: &mut Map<String, Json>, entry: &Entry, rules: &Rules) -> Result<()> {
    let operation = entry.operation()?;

    if entry.decode.is_empty() {
        match operation {
            Operation::Set(value) => {
                storage.insert(entry.path.clone(), plan::json(value)?);
            }

            Operation::Absent => {
                storage.remove(&entry.path);
            }

            Operation::Under { .. } => {
                return Err(miette!("Only decoded documents have a place to put things"));
            }
        }

        return Ok(());
    }

    let Some(Json::String(text)) = storage.get(&entry.path) else {
        bail!("{} is not a string in appStorage.json", entry.path);
    };

    let edited = layer::edit(text.as_bytes(), &entry.decode, |document| {
        plan::document_edit(document, entry, operation, rules)
    })?;

    let edited = String::from_utf8(edited)
        .into_diagnostic()
        .wrap_err("The edited value is not UTF-8")?;

    storage.insert(entry.path.clone(), Json::String(edited));

    Ok(())
}

pub(crate) fn export(source: &str) -> Result<Vec<(String, Json)>> {
    let storage: Map<String, Json> = serde_json::from_str(source)
        .into_diagnostic()
        .wrap_err("Cannot parse appStorage.json as an object")?;

    let mut entries = Vec::new();

    for (name, value) in storage {
        if matches!(
            name.as_str(),
            "ExperimentCache" | "DiscoveryClientFallbackCache"
        ) {
            continue;
        }

        let serialized = serde_json::to_string(&value)
            .into_diagnostic()
            .map_err(|error| miette!("Cannot serialize {name}: {error}"))?;

        if !export::excluded(value.as_str().unwrap_or(&serialized)) {
            entries.push((name, value));
        }
    }

    Ok(entries)
}
