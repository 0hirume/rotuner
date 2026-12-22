use std::{collections::BTreeMap, str};

use crate::{
    catalog::Catalog,
    configuration::{Entry, Store, Value},
    fixture,
    layer::Layer,
    preferences::Value as Preference,
    tree::{Element, Rules, Selector},
};

use super::{coerce, preference, setting};

const KEY: &str = "LayoutSettings.Docking.3.edit_";

fn catalog() -> Catalog {
    Catalog::from_dump(fixture::text("catalog/dump.json").as_bytes())
        .expect("the catalog fixture parses")
}

fn dock_entry(select: &str, move_to: &str) -> Entry {
    Entry {
        store: Store::Preferences,
        path: KEY.to_owned(),
        decode: vec![Layer::Xml],
        select: Some(select.to_owned()),
        set: None,
        absent: false,
        under: Some(move_to.to_owned()),
        create: None,
    }
}

#[test]
fn data_preferences_accept_booleans_as_single_bytes() {
    let result = coerce(Some(&Preference::Data(vec![0])), &Value::Boolean(true))
        .expect("a boolean fits a data byte");

    assert_eq!(result, Preference::Data(vec![1]));
}

#[test]
fn preferences_keep_the_type_they_are_stored_with() {
    let error = coerce(
        Some(&Preference::Boolean(false)),
        &Value::String("on".to_owned()),
    )
    .expect_err("a string does not fit a boolean");

    assert!(error.to_string().contains("a boolean"));
}

#[test]
fn new_preferences_take_the_type_of_the_value() {
    assert_eq!(
        coerce(None, &Value::Float(0.5)).expect("a float is a real"),
        Preference::Real(0.5)
    );

    assert_eq!(
        coerce(None, &Value::Integer(3)).expect("an integer is an integer"),
        Preference::Integer(3)
    );
}

#[test]
fn a_dock_panel_moves_through_decode_layers() {
    let bytes = fixture::text("dock/layout.xml").into_bytes();
    let current = BTreeMap::from([(KEY.to_owned(), Preference::Data(bytes))]);
    let mut entries = BTreeMap::new();

    let entry = dock_entry(
        "/*/Panels/Panel/Panels/Panel[@ID='edit_user_Rojo*']",
        "/*/Panels/Panel/Panels[Panel[@ID='propertiesWidgetPanel']]",
    );

    preference(
        &mut entries,
        &current,
        &entry,
        &Rules::bundled().expect("the bundled rules parse"),
    )
    .expect("the move applies");

    let Some(Preference::Data(edited)) = entries.get(KEY) else {
        panic!("the preference is rewritten as data");
    };

    let root = Element::parse(str::from_utf8(edited).expect("the result is UTF-8"))
        .expect("the result is XML");

    let landed = Selector::parse(
        "/*/Panels/Panel[Panels/Panel[@ID='propertiesWidgetPanel']]/Panels/Panel[@ID='edit_user_Rojo.rbxm_Rojo 7.8.1']",
    )
    .expect("the selector parses")
    .select(&root);

    assert_eq!(landed.len(), 1);
}

#[test]
fn wildcard_keys_edit_every_matching_preference() {
    let current = BTreeMap::from([
        ("Output.Alpha".to_owned(), Preference::Boolean(false)),
        ("Output.Beta".to_owned(), Preference::Boolean(false)),
        ("Other.Gamma".to_owned(), Preference::Boolean(false)),
    ]);

    let mut entries = BTreeMap::new();
    let entry = Entry::set(Store::Preferences, "Output.*", Value::Boolean(true));

    preference(&mut entries, &current, &entry, &Rules::default()).expect("the keys match");

    assert_eq!(
        entries,
        BTreeMap::from([
            ("Output.Alpha".to_owned(), Preference::Boolean(true)),
            ("Output.Beta".to_owned(), Preference::Boolean(true)),
        ])
    );
}

#[test]
fn a_wildcard_that_matches_nothing_is_an_error() {
    let entry = Entry::set(Store::Preferences, "Absent.*", Value::Boolean(true));

    let error = preference(
        &mut BTreeMap::new(),
        &BTreeMap::new(),
        &entry,
        &Rules::default(),
    )
    .expect_err("nothing matches");

    assert!(error.to_string().contains("No preference matches"));
}

#[test]
fn a_missing_preference_cannot_be_decoded() {
    let entry = dock_entry("/*/Panels", "/*/Panels");

    let error = preference(
        &mut BTreeMap::new(),
        &BTreeMap::new(),
        &entry,
        &Rules::default(),
    )
    .expect_err("there is nothing to decode");

    assert!(error.to_string().contains("does not exist"));
}

#[test]
fn enum_settings_resolve_names_through_the_catalog() {
    let mut settings = BTreeMap::new();

    let entry = Entry::set(
        Store::Client,
        "ControlMode",
        Value::String("Classic".to_owned()),
    );

    setting(&mut settings, &catalog(), &entry).expect("the setting is valid");

    let value = &settings["GlobalBasicSettings_13.xml"]["UserGameSettings"]["ControlMode"];
    assert_eq!(*value, Value::Integer(1));
}

#[test]
fn unknown_and_non_persistent_settings_are_rejected() {
    for name in ["Absent", "ComputerMovementMode"] {
        let entry = Entry::set(Store::Client, name, Value::Integer(1));

        assert!(setting(&mut BTreeMap::new(), &catalog(), &entry).is_err());
    }
}

#[test]
fn studio_settings_are_addressed_by_class_and_name() {
    let mut settings = BTreeMap::new();

    let entry = Entry::set(
        Store::Studio,
        "Studio.Auto Closing Brackets",
        Value::Boolean(true),
    );

    setting(&mut settings, &catalog(), &entry).expect("the setting is valid");

    assert!(settings["GlobalSettings_13.xml"]["Studio"].contains_key("Auto Closing Brackets"));

    let entry = Entry::set(Store::Studio, "Auto Closing Brackets", Value::Boolean(true));
    assert!(setting(&mut BTreeMap::new(), &catalog(), &entry).is_err());
}

#[test]
fn settings_cannot_be_absent() {
    let mut entry = Entry::set(Store::Client, "BadgeVisible", Value::Boolean(false));
    entry.set = None;
    entry.absent = true;

    assert!(setting(&mut BTreeMap::new(), &catalog(), &entry).is_err());
}

#[test]
fn an_entry_needs_exactly_one_statement() {
    let mut entry = Entry::set(Store::Storage, "Zoom", Value::Float(1.0));
    entry.operation().expect("a single set is valid");

    entry.absent = true;
    entry.operation().expect_err("set and absent conflict");

    entry.set = None;
    entry.absent = false;

    entry
        .operation()
        .expect_err("an entry without a statement is invalid");
}

#[test]
fn decode_layers_and_selects_go_together() {
    let mut entry = Entry::set(Store::Storage, "Windows", Value::Integer(1));
    entry.select = Some("main.width".to_owned());
    entry.operation().expect_err("a select needs decode layers");

    entry.select = None;
    entry.decode = vec![Layer::Json];
    entry.operation().expect_err("decode layers need a select");
}
