//! Lists the pages of `examples/vault` for `src/example.rs`, which builds them into the program.

use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

fn main() -> io::Result<()> {
    println!("cargo::rerun-if-changed=examples/vault");
    let root =
        Path::new(&env::var_os("CARGO_MANIFEST_DIR").expect("set by cargo")).join("examples/vault");
    let mut pages = Vec::new();
    collect(&root, &root, &mut pages)?;
    pages.sort();
    let mut list = String::from("&[\n");
    for (rel_path, path) in pages {
        let path = path.to_str().expect("the example vault path is UTF-8");
        list.push_str(&format!("    ({rel_path:?}, include_str!({path:?})),\n"));
    }
    list.push_str("]\n");
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("set by cargo"));
    fs::write(out.join("example_vault.rs"), list)
}

/// Every `.md` file under `dir`, with its path under `root` in forward slashes.
fn collect(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            collect(root, &path, out)?;
        } else if path.extension().is_some_and(|ext| ext == "md") {
            let rel_path = path
                .strip_prefix(root)
                .expect("under root")
                .to_string_lossy();
            out.push((rel_path.replace('\\', "/"), path));
        }
    }
    Ok(())
}
