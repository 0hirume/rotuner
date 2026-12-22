use std::fs;

pub(crate) fn text(path: &str) -> String {
    fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/").to_owned() + path)
        .unwrap_or_else(|error| panic!("fixture {path}: {error}"))
}
