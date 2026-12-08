use std::fs;
use std::path::{Path, PathBuf};

use brain_atlas::example;

fn temp_dir(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("brain-atlas-example-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    dir
}

/// Every file under `dir` as (path with forward slashes, bytes), sorted.
fn files(dir: &Path) -> Vec<(String, Vec<u8>)> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        for entry in fs::read_dir(dir).expect("read dir") {
            let path = entry.expect("dir entry").path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let rel_path = path.strip_prefix(root).unwrap().to_string_lossy();
                out.push((rel_path.replace('\\', "/"), fs::read(&path).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

#[test]
fn written_example_is_the_example_vault_in_the_repository() {
    let dir = temp_dir("copy");
    example::write(&dir).expect("example written");
    let repository = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/vault");
    let written = files(&dir);
    let _ = fs::remove_dir_all(&dir);

    assert_eq!(written.len(), 50);
    assert!(written == files(&repository), "the copies differ");
}

#[test]
fn writing_again_replaces_what_was_changed() {
    let dir = temp_dir("again");
    example::write(&dir).expect("example written");
    fs::write(dir.join("index.md"), "edited").unwrap();
    fs::write(dir.join("stray.md"), "added").unwrap();

    example::write(&dir).expect("example written again");
    let index = fs::read(dir.join("index.md")).unwrap();
    let stray = dir.join("stray.md").exists();
    let _ = fs::remove_dir_all(&dir);

    let repository = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/vault/index.md");
    assert_eq!(index, fs::read(repository).unwrap());
    assert!(!stray);
}
