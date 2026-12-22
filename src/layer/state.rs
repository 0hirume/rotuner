use std::collections::BTreeMap;

use miette::{IntoDiagnostic as _, Result, WrapErr as _, bail, miette};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

use super::reader::Reader;

const VERSION_MARKER: i32 = 0xFF;
const DOCKS_MARKER: u8 = 0xFD;
const TOOLBARS_MARKER: u8 = 0xFC;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct State {
    version: i32,
    central: [i32; 2],
    corners: [i32; 4],
    toolbars: BTreeMap<String, Toolbar>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Toolbar {
    line: usize,
    index: usize,
    area: i32,
    shown: bool,
    position: i32,
    size: i32,
    floating: [i32; 2],
}

pub(super) fn decode(bytes: &[u8]) -> Result<Json> {
    let mut reader = Reader(bytes);

    if reader.integer()? != VERSION_MARKER {
        bail!("Not a window state");
    }

    let version = reader.integer()?;

    if reader.take()? != [DOCKS_MARKER] || reader.integer()? != 0 {
        bail!("Window states holding dock widgets are not supported");
    }

    let central = [reader.integer()?, reader.integer()?];
    let corners = reader.rectangle()?;

    if reader.take()? != [TOOLBARS_MARKER] {
        bail!("Unsupported toolbar layout");
    }

    let mut toolbars = BTreeMap::new();

    for line in 0..length(&mut reader)? {
        let area = reader.integer()?;

        for index in 0..length(&mut reader)? {
            let name = name(&mut reader)?;

            let shown = match reader.take()? {
                [0] => false,
                [1] => true,
                [value] => return Err(miette!("Unknown toolbar visibility {value}")),
            };

            let toolbar = Toolbar {
                line,
                index,
                area,
                shown,
                position: reader.integer()?,
                size: reader.integer()?,
                floating: [reader.integer()?, reader.integer()?],
            };

            if toolbars.insert(name, toolbar).is_some() {
                bail!("The window state repeats a toolbar name");
            }
        }
    }

    if !reader.0.is_empty() {
        bail!("The window state has trailing bytes");
    }

    serde_json::to_value(State {
        version,
        central,
        corners,
        toolbars,
    })
    .into_diagnostic()
}

pub(super) fn encode(value: &Json) -> Result<Vec<u8>> {
    let state = State::deserialize(value)
        .into_diagnostic()
        .wrap_err("Invalid window state")?;

    let mut lines: BTreeMap<usize, Vec<(&String, &Toolbar)>> = BTreeMap::new();

    for (name, toolbar) in &state.toolbars {
        lines.entry(toolbar.line).or_default().push((name, toolbar));
    }

    let mut bytes = Vec::new();
    bytes.extend(VERSION_MARKER.to_be_bytes());
    bytes.extend(state.version.to_be_bytes());
    bytes.push(DOCKS_MARKER);
    bytes.extend(0_i32.to_be_bytes());

    bytes.extend(
        state
            .central
            .into_iter()
            .chain(state.corners)
            .flat_map(i32::to_be_bytes),
    );

    bytes.push(TOOLBARS_MARKER);
    bytes.extend(count(lines.len())?);

    for toolbars in lines.values_mut() {
        toolbars.sort_by_key(|(_, toolbar)| toolbar.index);

        let area = toolbars.first().map_or(0, |(_, toolbar)| toolbar.area);
        bytes.extend(area.to_be_bytes());
        bytes.extend(count(toolbars.len())?);

        for (name, toolbar) in toolbars {
            let text: Vec<u8> = name.encode_utf16().flat_map(u16::to_be_bytes).collect();
            bytes.extend(count(text.len())?);
            bytes.extend(text);
            bytes.push(u8::from(toolbar.shown));

            bytes.extend(
                [toolbar.position, toolbar.size]
                    .into_iter()
                    .chain(toolbar.floating)
                    .flat_map(i32::to_be_bytes),
            );
        }
    }

    Ok(bytes)
}

fn length(reader: &mut Reader<'_>) -> Result<usize> {
    usize::try_from(reader.integer()?).into_diagnostic()
}

fn count(length: usize) -> Result<[u8; 4]> {
    Ok(i32::try_from(length).into_diagnostic()?.to_be_bytes())
}

fn name(reader: &mut Reader<'_>) -> Result<String> {
    let mut units = Vec::new();

    for _ in 0..length(reader)? / 2 {
        units.push(u16::from_be_bytes(reader.take()?));
    }

    String::from_utf16(&units)
        .into_diagnostic()
        .wrap_err("A toolbar name is not valid UTF-16")
}
