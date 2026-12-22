use serde_json::Value as Json;

use crate::{
    configuration::{Entry, Store, Value},
    fixture,
    layer::Layer,
    tree::Rules,
};

use super::patch;

fn parsed(source: &str) -> Json {
    serde_json::from_str(source).expect("the result is JSON")
}

#[test]
fn values_are_set_and_removed() {
    let mut remove = Entry::set(Store::Storage, "MinimizeToTray", Value::Boolean(false));
    remove.set = None;
    remove.absent = true;

    let entries = [
        Entry::set(
            Store::Storage,
            "AuthenticatedTheme",
            Value::String("light".to_owned()),
        ),
        remove,
    ];

    let result = patch(
        &fixture::text("storage/appStorage.json"),
        &entries,
        &Rules::default(),
    )
    .expect("the entries apply");

    let storage = parsed(&result);
    assert_eq!(storage["AuthenticatedTheme"], "light");
    assert!(storage.get("MinimizeToTray").is_none());
    assert_eq!(storage["Zoom"], 1.5);
}

#[test]
fn unchanged_storage_keeps_its_bytes() {
    let source = fixture::text("storage/appStorage.json");

    let entry = Entry::set(
        Store::Storage,
        "AuthenticatedTheme",
        Value::String("dark".to_owned()),
    );

    assert_eq!(
        patch(&source, &[entry], &Rules::default()).expect("the entry applies"),
        source
    );
}

#[test]
fn json_layers_edit_values_nested_inside_a_string() {
    let mut entry = Entry::set(Store::Storage, "Windows", Value::Integer(1024));
    entry.decode = vec![Layer::Json];
    entry.select = Some("main.width".to_owned());

    let result = patch(
        &fixture::text("storage/appStorage.json"),
        &[entry],
        &Rules::default(),
    )
    .expect("the entry applies");

    let windows = parsed(&result)["Windows"]
        .as_str()
        .map(parsed)
        .expect("Windows stays a JSON string");

    assert_eq!(windows["main"]["width"], 1024);
    assert_eq!(windows["main"]["height"], 600);
    assert_eq!(windows["popout"]["width"], 320);
}

#[test]
fn a_key_that_is_already_absent_changes_nothing() {
    let mut entry = Entry::set(Store::Storage, "Absent", Value::Boolean(false));
    entry.set = None;
    entry.absent = true;

    let source = fixture::text("storage/appStorage.json");
    let result = patch(&source, &[entry], &Rules::default()).expect("an absent key is fine");

    assert_eq!(result, source);
}

#[test]
fn decoding_a_value_that_is_not_a_string_is_an_error() {
    let mut entry = Entry::set(Store::Storage, "Zoom", Value::Integer(2));
    entry.decode = vec![Layer::Json];
    entry.select = Some("a".to_owned());

    patch(
        &fixture::text("storage/appStorage.json"),
        &[entry],
        &Rules::default(),
    )
    .expect_err("a number has no nested document");
}
