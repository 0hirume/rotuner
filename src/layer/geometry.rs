use miette::{IntoDiagnostic as _, Result, WrapErr as _, bail, miette};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

use super::reader::Reader;

const MAGIC: u32 = 0x01D9_D0CB;
const VERSION: u16 = 3;
const MAXIMIZED: u8 = 2;
const FULL_SCREEN: u8 = 4;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Geometry {
    minor: u16,
    frame: [i32; 4],
    normal: [i32; 4],
    screen: i32,
    maximized: bool,
    full_screen: bool,
    screen_width: i32,
    bounds: [i32; 4],
}

pub(super) fn decode(bytes: &[u8]) -> Result<Json> {
    let mut reader = Reader(bytes);

    if u32::from_be_bytes(reader.take()?) != MAGIC {
        bail!("Not a window geometry");
    }

    let major = u16::from_be_bytes(reader.take()?);

    if major != VERSION {
        bail!("Unsupported window geometry version {major}");
    }

    let geometry = Geometry {
        minor: u16::from_be_bytes(reader.take()?),
        frame: reader.rectangle()?,
        normal: reader.rectangle()?,
        screen: reader.integer()?,
        maximized: flag(&mut reader, MAXIMIZED)?,
        full_screen: flag(&mut reader, FULL_SCREEN)?,
        screen_width: reader.integer()?,
        bounds: reader.rectangle()?,
    };

    if !reader.0.is_empty() {
        bail!("The window geometry has trailing bytes");
    }

    serde_json::to_value(geometry).into_diagnostic()
}

pub(super) fn encode(value: &Json) -> Result<Vec<u8>> {
    let geometry = Geometry::deserialize(value)
        .into_diagnostic()
        .wrap_err("Invalid window geometry")?;

    let mut bytes = Vec::new();
    bytes.extend(MAGIC.to_be_bytes());
    bytes.extend(VERSION.to_be_bytes());
    bytes.extend(geometry.minor.to_be_bytes());

    bytes.extend(
        geometry
            .frame
            .into_iter()
            .chain(geometry.normal)
            .chain([geometry.screen])
            .flat_map(i32::to_be_bytes),
    );

    bytes.push(if geometry.maximized { MAXIMIZED } else { 0 });

    bytes.push(if geometry.full_screen { FULL_SCREEN } else { 0 });

    bytes.extend(
        [geometry.screen_width]
            .into_iter()
            .chain(geometry.bounds)
            .flat_map(i32::to_be_bytes),
    );

    Ok(bytes)
}

fn flag(reader: &mut Reader<'_>, set: u8) -> Result<bool> {
    match reader.take()? {
        [0] => Ok(false),
        [value] if value == set => Ok(true),
        [value] => Err(miette!("Unknown window state {value}")),
    }
}
