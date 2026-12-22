use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, JsonSchema)]
#[serde(
    tag = "type",
    content = "value",
    rename_all = "lowercase",
    deny_unknown_fields
)]
pub(crate) enum Value {
    Boolean(bool),
    Integer(i64),
    Unsigned(u64),
    Real(f64),
    String(String),

    #[serde(rename = "expanded-string")]
    ExpandedString(String),

    Date(String),

    Data(
        #[serde(with = "super::encoding")]
        #[schemars(with = "String")]
        Vec<u8>,
    ),

    Array(Vec<Self>),
    Dictionary(BTreeMap<String, Self>),
}

impl Value {
    pub(crate) fn kind(&self) -> &'static str {
        match self {
            Self::Boolean(_) => "a boolean",
            Self::Integer(_) => "an integer",
            Self::Unsigned(_) => "an unsigned integer",
            Self::Real(_) => "a real number",
            Self::String(_) => "a string",
            Self::ExpandedString(_) => "an expanded string",
            Self::Date(_) => "a date",
            Self::Data(_) => "data",
            Self::Array(_) => "an array",
            Self::Dictionary(_) => "a dictionary",
        }
    }
}
