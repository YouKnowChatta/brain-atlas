//! The example vault, built into the program so a first run has notes to show without a
//! download of the repository.

use std::fs;
use std::io;
use std::path::Path;

/// Each page of `examples/vault`: its path under the vault, then its text.
const PAGES: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/example_vault.rs"));

/// Write the example vault to `dir`, replacing whatever `dir` held.
pub fn write(dir: &Path) -> io::Result<()> {
    match fs::remove_dir_all(dir) {
        Err(err) if err.kind() != io::ErrorKind::NotFound => return Err(err),
        _ => {}
    }
    for (rel_path, text) in PAGES {
        let file = dir.join(rel_path);
        if let Some(parent) = file.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(file, text)?;
    }
    Ok(())
}
