use std::{collections::BTreeMap, env, fs, io::ErrorKind, path::PathBuf};

use miette::{IntoDiagnostic as _, Result, WrapErr as _, bail, miette};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

use super::{layer::Layer, preferences, tree::Rules};

pub(super) type Properties = BTreeMap<String, Value>;
pub(super) type Classes = BTreeMap<String, Properties>;

#[derive(Default, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Configuration {
    #[serde(default, skip_serializing_if = "Properties::is_empty")]
    pub client: Properties,

    #[serde(default, skip_serializing_if = "Properties::is_empty")]
    pub playtest: Properties,

    #[serde(default, skip_serializing_if = "Properties::is_empty")]
    pub studio: Properties,

    #[serde(default, skip_serializing_if = "Properties::is_empty")]
    pub storage: Properties,

    #[serde(default, skip_serializing_if = "Properties::is_empty")]
    pub preferences: Properties,

    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ensure: Vec<Entry>,

    #[serde(default, skip_serializing_if = "Rules::is_empty")]
    pub rules: Rules,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, JsonSchema, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Store {
    Client,
    Playtest,
    Studio,
    Storage,
    Preferences,
}

impl Store {
    pub(super) fn is_settings(self) -> bool {
        matches!(self, Self::Client | Self::Playtest | Self::Studio)
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Client => "client",
            Self::Playtest => "playtest",
            Self::Studio => "studio",
            Self::Storage => "storage",
            Self::Preferences => "preferences",
        }
    }
}

#[derive(Clone, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Entry {
    pub store: Store,
    pub path: String,

    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub decode: Vec<Layer>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub select: Option<String>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set: Option<Value>,

    #[serde(default, skip_serializing_if = "is_false")]
    pub absent: bool,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub under: Option<String>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub create: Option<String>,
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde passes skip_serializing_if predicates by reference"
)]
fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Operation<'entry> {
    Set(&'entry Value),
    Absent,

    Under {
        parent: &'entry str,
        create: Option<&'entry str>,
        closed: bool,
    },
}

impl Entry {
    pub(super) fn set(store: Store, path: impl Into<String>, value: Value) -> Self {
        Self {
            store,
            path: path.into(),
            decode: Vec::new(),
            select: None,
            set: Some(value),
            absent: false,
            under: None,
            create: None,
        }
    }

    pub(super) fn describe(&self) -> String {
        match &self.select {
            Some(select) => format!("{} {} {select}", self.store.name(), self.path),
            None => format!("{} {}", self.store.name(), self.path),
        }
    }

    pub(super) fn operation(&self) -> Result<Operation<'_>> {
        let operation = match (&self.set, self.absent, &self.under, &self.create) {
            (Some(value), false, None, None) => Operation::Set(value),
            (None, true, None, None) => Operation::Absent,

            (None, closed, Some(parent), create) => Operation::Under {
                parent,
                create: create.as_deref(),
                closed,
            },

            _ => {
                return Err(miette!(
                    "Use set, absent or under; absent may join under, and create goes with under"
                ));
            }
        };

        match (self.decode.is_empty(), self.select.is_some()) {
            (true, true) => return Err(miette!("select needs decode layers")),
            (false, false) => return Err(miette!("decode layers need a select")),
            _ => {}
        }

        if self.select.is_none() && matches!(operation, Operation::Under { .. }) {
            bail!("under needs decode layers and a select");
        }

        if !self.decode.is_empty() && self.store.is_settings() {
            bail!("Settings are plain values and have no decode layers");
        }

        Ok(operation)
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, JsonSchema)]
#[serde(untagged)]
pub(super) enum Value {
    Boolean(bool),
    Integer(i64),
    Float(f64),
    String(String),
    Typed(preferences::Value),
    Components(BTreeMap<String, f64>),
    Json(Json),
}

impl Configuration {
    pub(super) fn load(path: Option<PathBuf>) -> Result<Self> {
        let path = match path {
            Some(path) => path,
            None => discover()?,
        };

        let source = fs::read_to_string(&path)
            .into_diagnostic()
            .wrap_err_with(|| format!("Cannot read {}", path.display()))?;

        let configuration: Self = toml::from_str(&source)
            .into_diagnostic()
            .wrap_err_with(|| format!("Invalid configuration in {}", path.display()))?;

        Ok(configuration)
    }

    pub(super) fn needs_catalog(&self) -> bool {
        !self.client.is_empty()
            || !self.playtest.is_empty()
            || !self.studio.is_empty()
            || self.ensure.iter().any(|entry| entry.store.is_settings())
    }

    pub(super) fn entries(&self) -> Vec<Entry> {
        [
            (Store::Client, &self.client),
            (Store::Playtest, &self.playtest),
            (Store::Studio, &self.studio),
            (Store::Storage, &self.storage),
            (Store::Preferences, &self.preferences),
        ]
        .into_iter()
        .flat_map(|(store, table)| {
            table
                .iter()
                .map(move |(path, value)| Entry::set(store, path.clone(), value.clone()))
        })
        .chain(self.ensure.iter().cloned())
        .collect()
    }

    pub(super) fn push(&mut self, entry: Entry) {
        let plain = entry.decode.is_empty()
            && entry.select.is_none()
            && !entry.absent
            && entry.create.is_none();

        let (true, Some(value), None) = (plain, entry.set.clone(), &entry.under) else {
            self.ensure.push(entry);

            return;
        };

        let table = match entry.store {
            Store::Client => &mut self.client,
            Store::Playtest => &mut self.playtest,
            Store::Studio => &mut self.studio,
            Store::Storage => &mut self.storage,
            Store::Preferences => &mut self.preferences,
        };

        table.insert(entry.path, value);
    }
}

fn discover() -> Result<PathBuf> {
    let current = env::current_dir()
        .into_diagnostic()
        .wrap_err("Cannot locate the current directory")?;

    let mut paths = vec![current.join("rotuner.toml"), current.join("config.toml")];

    let directories = dirs::config_dir()
        .into_iter()
        .chain(dirs::home_dir().map(|home| home.join(".config")));

    for directory in directories {
        let path = directory.join("rotuner").join("config.toml");

        if !paths.contains(&path) {
            paths.push(path);
        }
    }

    for path in &paths {
        match fs::symlink_metadata(path) {
            Ok(_) => return Ok(path.clone()),
            Err(error) if error.kind() == ErrorKind::NotFound => {}

            Err(error) => {
                return Err(error)
                    .into_diagnostic()
                    .wrap_err_with(|| format!("Cannot access {}", path.display()));
            }
        }
    }

    let searched = paths
        .iter()
        .map(|path| format!("  {}", path.display()))
        .collect::<Vec<_>>()
        .join("\n");

    bail!("No configuration found. Searched:\n{searched}\nPass a file path to rotuner apply.");
}
