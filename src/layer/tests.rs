use base64::{Engine as _, engine::general_purpose::STANDARD};

use crate::fixture;

use super::{Document, Layer, decode, edit};

fn encoded_layout() -> Vec<u8> {
    STANDARD
        .encode(fixture::text("dock/layout.xml"))
        .into_bytes()
}

#[test]
fn unchanged_documents_keep_their_original_bytes() {
    let original = encoded_layout();

    let result = edit(&original, &[Layer::Base64, Layer::Xml], |_| Ok(()))
        .expect("an unchanged document is accepted");

    assert_eq!(result, original);
}

#[test]
fn changed_documents_are_written_back_through_every_layer() {
    let original = encoded_layout();

    let result = edit(&original, &[Layer::Base64, Layer::Xml], |document| {
        let Document::Xml(root) = document else {
            panic!("the last layer is xml");
        };

        root.set_attribute("version", "9.9");

        Ok(())
    })
    .expect("the edit applies");

    let Document::Xml(root) =
        decode(&result, &[Layer::Base64, Layer::Xml]).expect("the result decodes")
    else {
        panic!("the last layer is xml");
    };

    assert_eq!(root.attribute("version"), Some("9.9"));
}

#[test]
fn json_documents_round_trip() {
    let result = edit(br#"{"a":{"b":1}}"#, &[Layer::Json], |document| {
        let Document::Json(root) = document else {
            panic!("the last layer is json");
        };

        root["a"]["b"] = 2.into();

        Ok(())
    })
    .expect("the edit applies");

    assert_eq!(result, br#"{"a":{"b":2}}"#);
}

#[test]
fn document_layers_must_come_last() {
    decode(b"<a/>", &[Layer::Xml, Layer::Base64]).expect_err("xml cannot be wrapped");
    decode(b"<a/>", &[Layer::Base64]).expect_err("base64 cannot end the layers");
    decode(b"<a/>", &[]).expect_err("layers are required");
}

#[test]
fn invalid_base64_is_reported() {
    decode(b"@@@@", &[Layer::Base64, Layer::Xml]).expect_err("the base64 is invalid");
}
