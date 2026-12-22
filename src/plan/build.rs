use std::collections::{BTreeMap, BTreeSet};

use miette::{IntoDiagnostic as _, Result, WrapErr as _, bail, miette};

use crate::{
    catalog::Catalog,
    configuration::{Classes, Configuration, Entry, Operation, Store, Value},
    layer::{self, Document},
    location::Location,
    preferences::{self, Value as Preference},
    tree::{self, Action, Element, Rules, Selector},
};

pub(crate) const CLIENT_FILE: &str = "GlobalBasicSettings_13.xml";
pub(crate) const PLAYTEST_FILE: &str = "GlobalBasicSettings_13_Studio.xml";
pub(crate) const STUDIO_FILE: &str = "GlobalSettings_13.xml";

pub(crate) struct Plan {
    pub settings: BTreeMap<&'static str, Classes>,
    pub storage: Vec<Entry>,
    pub preferences: BTreeMap<String, Preference>,
    pub rules: Rules,
}

pub(crate) fn build(
    configuration: &Configuration,
    catalog: Option<&Catalog>,
    location: &Location,
) -> Result<Plan> {
    let mut rules = Rules::bundled()?;
    rules.extend(configuration.rules.clone());

    let entries = configuration.entries();

    let current = if entries
        .iter()
        .any(|entry| entry.store == Store::Preferences)
    {
        preferences::read(location)?
    } else {
        BTreeMap::new()
    };

    let mut plan = Plan {
        settings: BTreeMap::new(),
        storage: Vec::new(),
        preferences: BTreeMap::new(),
        rules,
    };

    for (index, entry) in entries.iter().enumerate() {
        add(&mut plan, catalog, &current, entry)
            .wrap_err_with(|| format!("Entry {} ({})", index + 1, entry.describe()))?;
    }

    plan.preferences
        .retain(|name, value| current.get(name) != Some(value));

    Ok(plan)
}

fn add(
    plan: &mut Plan,
    catalog: Option<&Catalog>,
    current: &BTreeMap<String, Preference>,
    entry: &Entry,
) -> Result<()> {
    match entry.store {
        Store::Client | Store::Playtest | Store::Studio => {
            let catalog = catalog.ok_or_else(|| miette!("The settings catalog was not loaded"))?;

            setting(&mut plan.settings, catalog, entry)
        }

        Store::Storage => {
            entry.operation()?;
            plan.storage.push(entry.clone());

            Ok(())
        }

        Store::Preferences => preference(&mut plan.preferences, current, entry, &plan.rules),
    }
}

pub(crate) fn setting(
    settings: &mut BTreeMap<&'static str, Classes>,
    catalog: &Catalog,
    entry: &Entry,
) -> Result<()> {
    let Operation::Set(value) = entry.operation()? else {
        bail!("Settings can only be set");
    };

    let (file, class, name) = match entry.store {
        Store::Client => (CLIENT_FILE, "UserGameSettings", entry.path.as_str()),
        Store::Playtest => (PLAYTEST_FILE, "UserGameSettings", entry.path.as_str()),

        Store::Studio => {
            let Some((class, name)) = entry.path.split_once('.') else {
                bail!("Studio settings are written as Class.Setting");
            };

            if class == "UserGameSettings" {
                bail!("Use the client or playtest store for gameplay settings");
            }

            (STUDIO_FILE, class, name)
        }

        Store::Storage | Store::Preferences => return Err(miette!("Not a settings store")),
    };

    let mut value = value.clone();
    catalog.resolve(class, name, &mut value)?;

    let properties = settings
        .entry(file)
        .or_default()
        .entry(class.to_owned())
        .or_default();

    if properties.insert(name.to_owned(), value).is_some() {
        bail!("{class}.{name} is set more than once");
    }

    Ok(())
}

pub(crate) fn preference(
    entries: &mut BTreeMap<String, Preference>,
    current: &BTreeMap<String, Preference>,
    entry: &Entry,
    rules: &Rules,
) -> Result<()> {
    if !entry.path.contains('*') {
        return preference_at(entries, current, entry, &entry.path, rules);
    }

    let matcher = tree::glob(&entry.path)?;

    let names: BTreeSet<String> = entries
        .keys()
        .chain(current.keys())
        .filter(|name| matcher.is_match(name))
        .cloned()
        .collect();

    if names.is_empty() {
        bail!("No preference matches {}", entry.path);
    }

    for name in names {
        preference_at(entries, current, entry, &name, rules)
            .wrap_err_with(|| format!("Preference {name}"))?;
    }

    Ok(())
}

fn preference_at(
    entries: &mut BTreeMap<String, Preference>,
    current: &BTreeMap<String, Preference>,
    entry: &Entry,
    name: &str,
    rules: &Rules,
) -> Result<()> {
    let operation = entry.operation()?;
    let existing = entries.get(name).or_else(|| current.get(name));

    if entry.decode.is_empty() {
        let Operation::Set(value) = operation else {
            bail!(
                "Preferences can be set; removing a whole key is not supported, but a decoded document inside one can be edited"
            );
        };

        let replacement = coerce(existing, value)?;
        entries.insert(name.to_owned(), replacement);

        return Ok(());
    }

    let Some(existing) = existing else {
        bail!("The preference does not exist yet; open Studio and close it normally once");
    };

    let bytes = match existing {
        Preference::Data(bytes) => bytes.clone(),
        Preference::String(text) => text.clone().into_bytes(),
        _ => return Err(miette!("Only data and string preferences can be decoded")),
    };

    let edited = layer::edit(&bytes, &entry.decode, |document| {
        document_edit(document, entry, operation, rules)
    })?;

    let replacement = match existing {
        Preference::Data(_) => Preference::Data(edited),

        _ => Preference::String(
            String::from_utf8(edited)
                .into_diagnostic()
                .wrap_err("The edited preference is not UTF-8")?,
        ),
    };

    entries.insert(name.to_owned(), replacement);

    Ok(())
}

pub(crate) fn document_edit(
    document: &mut Document,
    entry: &Entry,
    operation: Operation<'_>,
    rules: &Rules,
) -> Result<()> {
    let select = entry
        .select
        .as_deref()
        .ok_or_else(|| miette!("A decoded document needs a select"))?;

    match document {
        Document::Xml(root) => {
            let selector = Selector::parse(select)?;

            let action = match operation {
                Operation::Set(value) => Action::Set(text(value)?),
                Operation::Absent => Action::Absent,

                Operation::Under { parent, create, .. } => Action::Under {
                    parent: Selector::parse(parent)?,
                    create: create.map(Element::parse).transpose()?,
                },
            };

            tree::apply(root, &selector, &action, rules)?;

            if matches!(operation, Operation::Under { closed: true, .. }) {
                tree::apply(root, &selector, &Action::Absent, rules)?;
            }
        }

        Document::Json(root) => match operation {
            Operation::Set(value) => {
                tree::json_set(root, select, json(value)?)?;
            }

            Operation::Absent => {
                tree::json_remove(root, select)?;
            }

            Operation::Under { .. } => {
                return Err(miette!("JSON documents have no elements to place"));
            }
        },
    }

    Ok(())
}

pub(crate) fn text(value: &Value) -> Result<String> {
    match value {
        Value::Boolean(value) => Ok(value.to_string()),
        Value::Integer(value) => Ok(value.to_string()),
        Value::Float(value) => Ok(value.to_string()),
        Value::String(value) => Ok(value.clone()),
        _ => Err(miette!("XML attributes take a boolean, number or string")),
    }
}

pub(crate) fn json(value: &Value) -> Result<serde_json::Value> {
    Ok(match value {
        Value::Boolean(value) => serde_json::Value::Bool(*value),
        Value::Integer(value) => serde_json::Value::from(*value),

        Value::Float(value) => serde_json::Number::from_f64(*value)
            .map(serde_json::Value::Number)
            .ok_or_else(|| miette!("JSON numbers must be finite"))?,

        Value::String(value) => serde_json::Value::String(value.clone()),

        Value::Components(components) => serde_json::to_value(components).into_diagnostic()?,
        Value::Json(value) => value.clone(),
        Value::Typed(_) => return Err(miette!("Typed values apply to preferences only")),
    })
}

pub(crate) fn coerce(existing: Option<&Preference>, value: &Value) -> Result<Preference> {
    let mismatch = || {
        miette!(
            "The preference holds {}, which does not accept this value",
            existing.map_or("nothing yet", Preference::kind)
        )
    };

    Ok(match (value, existing) {
        (Value::Typed(typed), _) => typed.clone(),

        (Value::Boolean(value), None | Some(Preference::Boolean(_))) => Preference::Boolean(*value),

        (Value::Boolean(value), Some(Preference::Data(_))) => {
            Preference::Data(vec![u8::from(*value)])
        }

        (Value::Integer(value), None | Some(Preference::Integer(_))) => Preference::Integer(*value),

        (Value::Integer(value), Some(Preference::Unsigned(_))) => {
            Preference::Unsigned(u64::try_from(*value).into_diagnostic()?)
        }

        (Value::Integer(value), Some(Preference::Data(_))) => {
            Preference::Data(vec![u8::try_from(*value).into_diagnostic()?])
        }

        (Value::Float(value), None | Some(Preference::Real(_))) => Preference::Real(*value),

        (Value::String(value), None | Some(Preference::String(_))) => {
            Preference::String(value.clone())
        }

        (Value::String(value), Some(Preference::ExpandedString(_))) => {
            Preference::ExpandedString(value.clone())
        }

        (Value::String(value), Some(Preference::Date(_))) => Preference::Date(value.clone()),

        (Value::String(value), Some(Preference::Data(_))) => {
            Preference::Data(value.clone().into_bytes())
        }

        _ => return Err(mismatch()),
    })
}
