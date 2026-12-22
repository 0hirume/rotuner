use serde_json::Value as Json;

use crate::fixture;

use super::Catalog;

fn catalog() -> Catalog {
    Catalog::from_dump(fixture::text("catalog/dump.json").as_bytes())
        .expect("the catalog fixture parses")
}

fn clauses() -> Vec<Json> {
    let schema = catalog().schema().expect("the schema builds");

    schema["$defs"]["Entry"]["allOf"]
        .as_array()
        .expect("the entry schema carries conditional clauses")
        .clone()
}

fn path_choices(store: &str) -> Vec<String> {
    clauses()
        .into_iter()
        .filter(|clause| {
            clause["if"]["properties"]["store"]["enum"]
                .as_array()
                .is_some_and(|stores| stores.iter().any(|candidate| candidate == store))
                && clause["then"]["properties"]["path"].is_object()
        })
        .flat_map(|clause| {
            clause["then"]["properties"]["path"]["enum"]
                .as_array()
                .expect("path choices are listed")
                .iter()
                .filter_map(|name| name.as_str().map(str::to_owned))
                .collect::<Vec<_>>()
        })
        .collect()
}

#[test]
fn client_paths_list_only_persistent_settings() {
    assert_eq!(
        path_choices("client"),
        ["BadgeVisible", "ControlMode", "MasterVolume"]
    );
}

#[test]
fn studio_paths_include_their_class() {
    assert_eq!(path_choices("studio"), ["Studio.Auto Closing Brackets"]);
}

#[test]
fn each_setting_fixes_the_type_of_its_value() {
    let clause = clauses()
        .into_iter()
        .find(|clause| clause["if"]["properties"]["path"]["const"] == "ControlMode")
        .expect("ControlMode has a clause");

    let choices = &clause["then"]["properties"]["set"]["anyOf"][0]["enum"];
    assert_eq!(choices, &serde_json::json!(["Classic", "MouseLockSwitch"]));

    let clause = clauses()
        .into_iter()
        .find(|clause| clause["if"]["properties"]["path"]["const"] == "BadgeVisible")
        .expect("BadgeVisible has a clause");

    assert_eq!(clause["then"]["properties"]["set"]["type"], "boolean");
}

#[test]
fn store_tables_type_each_setting_directly() {
    let schema = catalog().schema().expect("the schema builds");
    let client = &schema["properties"]["client"];

    assert_eq!(client["additionalProperties"], false);
    assert_eq!(client["properties"]["MasterVolume"]["type"], "number");

    let studio = &schema["properties"]["studio"];

    assert_eq!(
        studio["properties"]["Studio.Auto Closing Brackets"]["type"],
        "boolean"
    );

    assert!(studio["properties"].get("MasterVolume").is_none());
}
