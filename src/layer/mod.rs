mod pipeline;

#[cfg(test)]
mod tests;

pub(super) use self::pipeline::{Document, Layer, decode, edit};
