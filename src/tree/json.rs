use miette::{Result, bail};
use serde_json::{Map, Value};

use crate::preferences::key;

pub(crate) fn set(root: &mut Value, path: &str, value: Value) -> Result<bool> {
    let parts = key::decode(path)?;

    let Some((last, parents)) = parts.split_last() else {
        bail!("Empty key path");
    };

    let mut current = root;

    for part in parents {
        let Value::Object(map) = current else {
            bail!("{part} is not inside an object");
        };

        current = map
            .entry(part.clone())
            .or_insert_with(|| Value::Object(Map::new()));
    }

    let Value::Object(map) = current else {
        bail!("{last} is not inside an object");
    };

    if map.get(last) == Some(&value) {
        return Ok(false);
    }

    map.insert(last.clone(), value);

    Ok(true)
}

pub(crate) fn remove(root: &mut Value, path: &str) -> Result<bool> {
    let parts = key::decode(path)?;

    let Some((last, parents)) = parts.split_last() else {
        bail!("Empty key path");
    };

    let mut current = root;

    for part in parents {
        let Some(next) = current.get_mut(part) else {
            return Ok(false);
        };

        current = next;
    }

    let Value::Object(map) = current else {
        bail!("{path} is not inside an object");
    };

    Ok(map.remove(last).is_some())
}
