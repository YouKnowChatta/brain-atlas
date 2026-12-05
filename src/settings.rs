//! Which vault to open, and the one-line file that remembers the folder picked on the setup
//! screen.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VaultChoice {
    /// From the `VAULT_DIR` argument or `BRAIN_ATLAS_VAULT`.
    Given(PathBuf),
    /// From the settings file.
    Saved(PathBuf),
    None,
}

/// The argument, then `BRAIN_ATLAS_VAULT`, then the saved folder. An empty variable is unset.
pub fn resolve_vault(
    arg: Option<PathBuf>,
    env: Option<OsString>,
    saved: Option<PathBuf>,
) -> VaultChoice {
    match arg.or_else(|| env.filter(|value| !value.is_empty()).map(PathBuf::from)) {
        Some(path) => VaultChoice::Given(path),
        None => saved.map_or(VaultChoice::None, VaultChoice::Saved),
    }
}

/// `%APPDATA%\brain-atlas\vault.txt` on Windows; elsewhere `$XDG_CONFIG_HOME/brain-atlas/vault.txt`,
/// or `~/.config/brain-atlas/vault.txt`. `var` reads one environment variable; empty is unset.
pub fn file_location(windows: bool, var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let dir = |name: &str| {
        var(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    let config = if windows {
        dir("APPDATA")?
    } else {
        dir("XDG_CONFIG_HOME").or_else(|| dir("HOME").map(|home| home.join(".config")))?
    };
    Some(config.join("brain-atlas").join("vault.txt"))
}

/// The saved folder; `None` when the file is missing or empty.
pub fn read_saved(file: &Path) -> Result<Option<PathBuf>, String> {
    match fs::read_to_string(file) {
        Ok(text) => {
            let line = text.lines().next().unwrap_or("").trim();
            Ok((!line.is_empty()).then(|| PathBuf::from(line)))
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(format!("cannot read {}: {err}", file.display())),
    }
}

pub fn write_saved(file: &Path, vault: &Path) -> Result<(), String> {
    let failed = |err: io::Error| format!("cannot save {}: {err}", file.display());
    let line = vault
        .to_str()
        .ok_or_else(|| format!("cannot save {}: the path is not UTF-8", vault.display()))?;
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent).map_err(failed)?;
    }
    fs::write(file, format!("{line}\n")).map_err(failed)
}
