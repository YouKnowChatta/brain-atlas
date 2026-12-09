//! The view file: how the atlas last showed one vault, so the next run opens it the same way.
//! Each vault has its own plain-text file in a `views` folder, one fact per line:
//!
//! ```text
//! index-links on
//! hidden <chip label>
//! color <slot> <folder name>
//! ```

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::vault::{Kind, KindSet, Kinds, Slots};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ViewState {
    pub index_links: bool,
    /// The chip labels of the hidden kinds: folder names, `Meta`, `Other` or `Missing`.
    pub hidden: Vec<String>,
    /// The palette slot of each folder, the prior for the vault's first load.
    pub colors: Slots,
}

impl ViewState {
    /// The view of a vault with `kinds` that shows the kinds in `shown`.
    pub fn new(kinds: &Kinds, shown: KindSet, index_links: bool) -> ViewState {
        ViewState {
            index_links,
            hidden: kinds
                .iter()
                .filter(|&kind| !shown.contains(kind))
                .map(|kind| kinds.label(kind).to_string())
                .collect(),
            colors: kinds.slots(),
        }
    }

    /// The kinds of `kinds` to show: all but those whose chip label is hidden.
    pub fn shown(&self, kinds: &Kinds) -> KindSet {
        let mut shown = KindSet::ALL;
        for kind in kinds.iter() {
            if self.hidden.iter().any(|label| label == kinds.label(kind)) {
                shown.toggle(kind);
            }
        }
        shown
    }

    /// The facts of a view file. A line it does not know, or cannot read, is skipped.
    pub fn parse(text: &str) -> ViewState {
        let mut view = ViewState::default();
        for line in text.lines() {
            match line.split_once(' ') {
                Some(("index-links", "on")) => view.index_links = true,
                Some(("hidden", label)) if !label.is_empty() => view.hidden.push(label.to_string()),
                Some(("color", slot_and_name)) => {
                    if let Some((slot, name)) = slot_and_name.split_once(' ')
                        && let Some(kind) = slot.parse().ok().and_then(Kind::folder)
                        && !name.is_empty()
                    {
                        view.colors.insert(name.to_string(), kind);
                    }
                }
                _ => {}
            }
        }
        view
    }
}

/// The text of the view file.
impl fmt::Display for ViewState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.index_links {
            writeln!(f, "index-links on")?;
        }
        for label in &self.hidden {
            writeln!(f, "hidden {label}")?;
        }
        for (name, kind) in &self.colors {
            writeln!(f, "color {} {name}", kind.index())?;
        }
        Ok(())
    }
}

/// The view file in `views` of the vault at `root`, named by the FNV-1a hash of the root's full
/// path: the same however the path was written, and on any Rust version.
pub fn file(views: &Path, root: &Path) -> PathBuf {
    let root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let hash = root
        .to_string_lossy()
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
    views.join(format!("{hash:016x}.txt"))
}

/// What `file` holds. A file that is missing or cannot be read is the default view, so a view
/// file never keeps a vault from opening.
pub fn read(file: &Path) -> ViewState {
    match fs::read(file) {
        Ok(bytes) => ViewState::parse(&String::from_utf8_lossy(&bytes)),
        Err(_) => ViewState::default(),
    }
}

pub fn write(file: &Path, view: &ViewState) -> Result<(), String> {
    let failed = |err: io::Error| format!("cannot save {}: {err}", file.display());
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent).map_err(failed)?;
    }
    fs::write(file, view.to_string()).map_err(failed)
}
