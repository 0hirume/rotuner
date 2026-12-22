use std::str;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use miette::{IntoDiagnostic as _, Result, WrapErr as _, bail, miette};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

use crate::tree::Element;

use super::{geometry, state};

#[derive(Clone, Copy, Debug, Deserialize, Eq, JsonSchema, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Layer {
    Base64,
    Xml,
    Json,
    Geometry,
    State,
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

    let again = decode(&encode(&document, layers)?, layers)
        .wrap_err("The document does not survive being written back")?;

    if again != document {
        bail!("The document does not survive being written back unchanged");
    }

    let before = document.clone();
    change(&mut document)?;

    if document == before {
        return Ok(bytes.to_vec());
    }

    encode(&document, layers)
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

            Layer::Xml | Layer::Json | Layer::Geometry | Layer::State => {
                return Err(miette!("Only base64 can wrap another decode layer"));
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

        Layer::Geometry => Ok(Document::Json(geometry::decode(&bytes)?)),

        Layer::State => Ok(Document::Json(state::decode(&bytes)?)),

        Layer::Base64 => Err(miette!("base64 cannot be the last decode layer")),
    }
}

fn encode(document: &Document, layers: &[Layer]) -> Result<Vec<u8>> {
    let mut bytes = match document {
        Document::Xml(element) => element.render().into_bytes(),

        Document::Json(value) if layers.last() == Some(&Layer::Geometry) => {
            geometry::encode(value)?
        }

        Document::Json(value) if layers.last() == Some(&Layer::State) => state::encode(value)?,

        Document::Json(value) => value.to_string().into_bytes(),
    };

    for layer in layers.iter().rev().skip(1) {
        if *layer == Layer::Base64 {
            bytes = STANDARD.encode(&bytes).into_bytes();
        }
    }

    Ok(bytes)
}
