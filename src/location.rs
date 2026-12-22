use std::path::{Path, PathBuf};

#[cfg(target_os = "linux")]
use std::{env, ffi::OsStr, fs};

#[cfg(not(target_os = "linux"))]
use miette::bail;

use miette::{Result, miette};

pub(crate) struct Location {
    pub(crate) directory: PathBuf,

    #[cfg(not(windows))]
    pub(crate) preferences: Option<PathBuf>,
}

pub(crate) fn resolve(prefix: Option<&Path>) -> Result<Location> {
    platform(prefix)
}

#[cfg(any(windows, target_os = "macos"))]
fn reject(prefix: Option<&Path>) -> Result<()> {
    if prefix.is_some() {
        bail!("--prefix applies only to Rosemary prefixes on Linux");
    }

    Ok(())
}

#[cfg(windows)]
fn platform(prefix: Option<&Path>) -> Result<Location> {
    reject(prefix)?;

    let directory = dirs::data_local_dir()
        .ok_or_else(|| miette!("Cannot locate the Roblox settings directory"))?
        .join("Roblox");

    Ok(Location { directory })
}

#[cfg(target_os = "macos")]
fn platform(prefix: Option<&Path>) -> Result<Location> {
    reject(prefix)?;

    let directory = dirs::home_dir()
        .ok_or_else(|| miette!("Cannot locate the Roblox settings directory"))?
        .join("Library")
        .join("Roblox");

    Ok(Location {
        directory,
        preferences: None,
    })
}

#[cfg(target_os = "linux")]
fn platform(prefix: Option<&Path>) -> Result<Location> {
    if let Some(prefix) = prefix {
        let library = library(prefix).ok_or_else(|| {
            miette!(
                "{} is not a Rosemary prefix with a user Library directory",
                prefix.display()
            )
        })?;

        return Ok(from_library(&library));
    }

    let candidates = candidates();

    let found: Vec<(&PathBuf, PathBuf)> = candidates
        .iter()
        .filter_map(|prefix| {
            let library = library(prefix)?;

            library.join("Roblox").is_dir().then_some((prefix, library))
        })
        .collect();

    match found.as_slice() {
        [(_, library)] => Ok(from_library(library)),

        [] => Err(miette!(
            "Cannot find Roblox settings in a Rosemary prefix; run Roblox once or pass --prefix. Searched: {}",
            listing(candidates.iter())
        )),

        _ => Err(miette!(
            "Several Rosemary prefixes contain Roblox settings; pass --prefix to choose one: {}",
            listing(found.iter().map(|(prefix, _)| *prefix))
        )),
    }
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn platform(_prefix: Option<&Path>) -> Result<Location> {
    bail!("Roblox settings are supported on Windows, macOS and Linux");
}

#[cfg(target_os = "linux")]
fn from_library(library: &Path) -> Location {
    Location {
        directory: library.join("Roblox"),

        preferences: Some(
            library
                .join("Preferences")
                .join("com.roblox.RobloxStudio.plist"),
        ),
    }
}

#[cfg(target_os = "linux")]
fn listing<'prefix>(prefixes: impl Iterator<Item = &'prefix PathBuf>) -> String {
    prefixes
        .map(|prefix| prefix.display().to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(target_os = "linux")]
fn candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();

    if let Some(data) = dirs::data_dir() {
        candidates.push(data.join("quadra").join("prefix"));
        candidates.push(data.join("stud").join("prefix"));
        candidates.push(data.join("rosemary").join("prefixes").join("default"));
    }

    if let Some(home) = dirs::home_dir() {
        let flatpak = home.join(".var").join("app");

        for (application, name) in [
            ("org.quadrahq.Quadra", "quadra"),
            ("io.github.catpieleaf.Stud", "stud"),
        ] {
            candidates.push(
                flatpak
                    .join(application)
                    .join("data")
                    .join(name)
                    .join("prefix"),
            );
        }
    }

    candidates
}

#[cfg(target_os = "linux")]
fn library(prefix: &Path) -> Option<PathBuf> {
    let users = prefix.join("root").join("Users");

    let named = env::var_os("USER")
        .map(|name| users.join(name))
        .filter(|home| home.is_dir());

    let library = named.or_else(|| only_user(&users))?.join("Library");

    library.is_dir().then_some(library)
}

#[cfg(target_os = "linux")]
fn only_user(users: &Path) -> Option<PathBuf> {
    let mut homes = fs::read_dir(users)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir() && path.file_name() != Some(OsStr::new("Shared")));

    let first = homes.next()?;

    homes.next().is_none().then_some(first)
}
