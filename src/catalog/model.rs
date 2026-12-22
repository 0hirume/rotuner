use std::collections::BTreeMap;

use miette::{Result, WrapErr as _, miette};
use schemars::schema_for;
use serde_json::{Value as SchemaValue, json};

use super::{
    property::{self, Kind, Property},
    source,
};

use crate::configuration::{Configuration, Value};

pub(crate) struct Catalog {
    pub(super) classes: BTreeMap<String, BTreeMap<String, Property>>,
}

impl Catalog {
    pub(crate) fn load() -> Result<Self> {
        Ok(Self {
            classes: source::load()?,
        })
    }

    #[cfg(test)]
    pub(crate) fn from_dump(dump: &[u8]) -> Result<Self> {
        Ok(Self {
            classes: source::parse(dump)?,
        })
    }

    pub(crate) fn resolve(&self, class: &str, name: &str, value: &mut Value) -> Result<()> {
        let property = self
            .classes
            .get(class)
            .ok_or_else(|| miette!("Unknown settings class {class}"))?
            .get(name)
            .ok_or_else(|| miette!("Unknown or non-persistent setting {class}.{name}"))?;

        property
            .resolve(value)
            .wrap_err_with(|| format!("Invalid setting {class}.{name}"))
    }

    pub(crate) fn export_value(&self, class: &str, name: &str, value: Value) -> Option<Value> {
        let property = self.classes.get(class)?.get(name)?;

        match (&property.kind, value) {
            (Kind::Unsupported(_), _) => None,

            (Kind::Enumeration { choices, .. }, Value::Integer(number)) => Some(
                choices
                    .iter()
                    .find(|(_, value)| **value == number)
                    .map_or(Value::Integer(number), |(name, _)| {
                        Value::String(name.clone())
                    }),
            ),

            (_, value) => Some(value),
        }
    }

    pub(crate) fn schema(&self) -> Result<SchemaValue> {
        let client = self
            .classes
            .get("UserGameSettings")
            .ok_or_else(|| miette!("Missing UserGameSettings in catalog"))?;

        let mut clauses = Vec::new();

        let client_names: Vec<_> = client.keys().collect();

        clauses.push(json!({
            "if": { "properties": { "store": { "enum": ["client", "playtest"] } }, "required": ["store"] },
            "then": { "properties": { "path": { "enum": client_names } } },
        }));

        for (name, property) in client {
            clauses.push(setting(&json!(["client", "playtest"]), name, property));
        }

        let mut studio = Vec::new();

        for (class, properties) in self
            .classes
            .iter()
            .filter(|(class, _)| *class != "UserGameSettings")
        {
            for (name, property) in properties {
                let path = format!("{class}.{name}");

                clauses.push(setting(&json!(["studio"]), &path, property));
                studio.push(path);
            }
        }

        clauses.push(json!({
            "if": { "properties": { "store": { "enum": ["studio"] } }, "required": ["store"] },
            "then": { "properties": { "path": { "enum": studio } } },
        }));

        let mut schema = schema_for!(Configuration).to_value();

        let tables = schema
            .pointer_mut("/properties")
            .and_then(SchemaValue::as_object_mut)
            .ok_or_else(|| miette!("The configuration schema has no properties"))?;

        tables.insert(
            "client".to_owned(),
            table(
                client
                    .iter()
                    .map(|(name, property)| (name.clone(), property)),
            ),
        );

        tables.insert(
            "playtest".to_owned(),
            table(
                client
                    .iter()
                    .map(|(name, property)| (name.clone(), property)),
            ),
        );

        tables.insert(
            "studio".to_owned(),
            table(
                self.classes
                    .iter()
                    .filter(|(class, _)| *class != "UserGameSettings")
                    .flat_map(|(class, properties)| {
                        properties
                            .iter()
                            .map(move |(name, property)| (format!("{class}.{name}"), property))
                    }),
            ),
        );

        let entry = schema
            .pointer_mut("/$defs/Entry")
            .ok_or_else(|| miette!("The configuration schema has no Entry definition"))?;

        entry["allOf"] = SchemaValue::Array(clauses);
        schema["title"] = json!("rotuner configuration");

        Ok(schema)
    }
}

fn table<'property>(entries: impl Iterator<Item = (String, &'property Property)>) -> SchemaValue {
    property::object(
        entries
            .map(|(name, property)| (name, property.schema()))
            .collect(),
    )
}

fn setting(stores: &SchemaValue, path: &str, property: &Property) -> SchemaValue {
    json!({
        "if": {
            "properties": { "store": { "enum": stores }, "path": { "const": path } },
            "required": ["store", "path"],
        },
        "then": { "properties": { "set": property.schema() }, "required": ["set"] },
    })
}
