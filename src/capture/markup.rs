use std::collections::BTreeMap;

use miette::Result;

use crate::{
    configuration::{Entry, Store, Value},
    layer::Layer,
    tree::{self, Action, Element, Rules, Selector},
};

pub(super) struct Found {
    pub entries: Vec<Entry>,
    pub notes: Vec<String>,
}

pub(super) fn diff(path: &str, before: &Element, after: &Element, rules: &Rules) -> Result<Found> {
    let mut found = Found {
        entries: Vec::new(),
        notes: Vec::new(),
    };

    let old = index(before);
    let new = index(after);

    let removed: Vec<_> = old
        .iter()
        .filter(|(key, _)| !new.contains_key(*key))
        .collect();

    let added: Vec<_> = new
        .iter()
        .filter(|(key, _)| !old.contains_key(*key))
        .collect();

    let mut replay = before.clone();

    for (_, source) in &removed {
        let Some(element) = before.at(source) else {
            continue;
        };

        let Some(identifier) = element.attribute("ID") else {
            continue;
        };

        let destination = added.iter().find_map(|(_, candidate)| {
            let moved = after.at(candidate)?;

            (moved.name == element.name
                && moved.attribute("ID") == Some(identifier)
                && moved.children == element.children)
                .then_some(candidate)
        });

        let Some(destination) = destination else {
            continue;
        };

        let Some((_, parent)) = destination.split_last() else {
            continue;
        };

        let select = selector(before, source);
        let target = selector(after, parent);

        if tree::apply(
            &mut replay,
            &Selector::parse(&select)?,
            &Action::Under {
                parent: Selector::parse(&target)?,
                create: None,
            },
            rules,
        )
        .is_ok()
        {
            found.entries.push(entry(path, select, Some(target), None));
        }
    }

    if replay != *after {
        residual(path, &replay, after, &mut found);
    }

    Ok(found)
}

fn entry(path: &str, select: String, move_to: Option<String>, set: Option<Value>) -> Entry {
    Entry {
        store: Store::Preferences,
        path: path.to_owned(),
        decode: vec![Layer::Xml],
        select: Some(select),
        set,
        absent: false,
        under: move_to,
        create: None,
    }
}

fn residual(path: &str, replay: &Element, after: &Element, found: &mut Found) {
    let mut stack = vec![(Vec::new(), replay, after)];

    while let Some((position, left, right)) = stack.pop() {
        if left.name != right.name || left.children.len() != right.children.len() {
            found.notes.push(format!(
                "{path}: the structure differs at {}, which an entry cannot express",
                selector(replay, &position)
            ));

            continue;
        }

        for (name, value) in &right.attributes {
            if left.attribute(name) != Some(value.as_str()) {
                found.entries.push(entry(
                    path,
                    format!("{}/@{name}", selector(replay, &position)),
                    None,
                    Some(Value::String(value.clone())),
                ));
            }
        }

        for (name, _) in &left.attributes {
            if right.attribute(name).is_none() {
                found.notes.push(format!(
                    "{path}: attribute {name} was removed at {}",
                    selector(replay, &position)
                ));
            }
        }

        for (index, (before, after)) in left.children.iter().zip(&right.children).enumerate() {
            let mut next = position.clone();
            next.push(index);
            stack.push((next, before, after));
        }
    }
}

fn index(root: &Element) -> BTreeMap<String, Vec<usize>> {
    let mut entries = BTreeMap::new();
    walk(root, &mut Vec::new(), &mut String::new(), &mut entries);

    entries
}

fn walk(
    element: &Element,
    position: &mut Vec<usize>,
    address: &mut String,
    entries: &mut BTreeMap<String, Vec<usize>>,
) {
    let length = address.len();
    address.push('/');
    address.push_str(&segment(element));

    entries.insert(address.clone(), position.clone());

    for (index, child) in element.children.iter().enumerate() {
        position.push(index);
        walk(child, position, address, entries);
        position.pop();
    }

    address.truncate(length);
}

fn segment(element: &Element) -> String {
    element.attribute("ID").map_or_else(
        || element.name.clone(),
        |identifier| format!("{}[@ID='{identifier}']", element.name),
    )
}

fn selector(root: &Element, position: &[usize]) -> String {
    let mut output = String::new();
    let mut current = root;
    output.push('/');
    output.push_str(&segment(current));

    for index in position {
        let Some(child) = current.children.get(*index) else {
            break;
        };

        output.push('/');
        output.push_str(&segment(child));
        current = child;
    }

    output
}
