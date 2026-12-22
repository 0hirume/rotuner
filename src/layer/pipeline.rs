use std::str;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use miette::{IntoDiagnostic as _, Result, WrapErr as _, bail, miette};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

use crate::tree::Element;

#[derive(Clone, Copy, Debug, Deserialize, Eq, JsonSchema, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Layer {
    Base64,
    Xml,
    Json,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Document {
    Xml(Element),
    Json(Json),
}

pub(crate) fn edit(
    bytes: &[u8],
    layers: &[Layer],
    change: impl FnOnce(&mut Document) -> Result<()>,
) -> Result<Vec<u8>> {
    let mut document = decode(bytes, layers)?;

    let again = decode(&encode(&document, layers), layers)
        .wrap_err("The document does not survive being written back")?;

    if again != document {
        bail!("The document does not survive being written back unchanged");
    }

    let before = document.clone();
    change(&mut document)?;

    if document == before {
        return Ok(bytes.to_vec());
    }

    Ok(encode(&document, layers))
}

pub(crate) fn decode(bytes: &[u8], layers: &[Layer]) -> Result<Document> {
    let Some((last, wrappers)) = layers.split_last() else {
        bail!("No decode layers");
    };

    let mut bytes = bytes.to_vec();

    for layer in wrappers {
        match layer {
            Layer::Base64 => {
                let text = str::from_utf8(&bytes)
                    .into_diagnostic()
                    .wrap_err("Base64 text is not UTF-8")?;

                bytes = STANDARD
                    .decode(text.trim())
                    .into_diagnostic()
                    .wrap_err("Invalid base64")?;
            }

            Layer::Xml | Layer::Json => {
                return Err(miette!("xml and json can only be the last decode layer"));
            }
        }
    }

    match last {
        Layer::Xml => {
            let text = str::from_utf8(&bytes)
                .into_diagnostic()
                .wrap_err("The XML document is not UTF-8")?;

            Ok(Document::Xml(Element::parse(text)?))
        }

        Layer::Json => Ok(Document::Json(
            serde_json::from_slice(&bytes)
                .into_diagnostic()
                .wrap_err("Invalid JSON")?,
        )),

        Layer::Base64 => Err(miette!("The last decode layer must be xml or json")),
    }
}

pub(crate) fn encode(document: &Document, layers: &[Layer]) -> Vec<u8> {
    let mut bytes = match document {
        Document::Xml(element) => element.render().into_bytes(),
        Document::Json(value) => value.to_string().into_bytes(),
    };

    for layer in layers.iter().rev().skip(1) {
        if *layer == Layer::Base64 {
            bytes = STANDARD.encode(&bytes).into_bytes();
        }
    }

    bytes
}
