mod encoding;
mod value;

pub(crate) mod key;

#[cfg(not(windows))]
mod apple;

#[cfg(windows)]
mod windows;

pub(super) use self::value::Value;

#[cfg(not(windows))]
pub(super) use self::apple::{Change, export, read};

#[cfg(windows)]
pub(super) use self::windows::{Change, export, read};
