use std::fs;
use std::path::{Path, PathBuf};

use brain_atlas::vault::{Kind, KindSet, Slots, Vault};
use brain_atlas::view::{self, ViewState};

fn fixture() -> Vault {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/vault");
    Vault::load(&root, &Slots::new()).expect("fixture vault loads")
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("brain-atlas-view-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    dir
}

fn slot(slot: u8) -> Kind {
    Kind::folder(slot).expect("a folder slot")
}

#[test]
fn each_fact_is_read_from_its_line_and_every_other_line_is_skipped() {
    let text = "\
index-links on
hidden system
hidden Meta
color 4 system
color 12 my notes
color 13 past-the-palette
color x not-a-number
color 3
hidden
colour 1 misspelt
whatever

";
    assert_eq!(
        ViewState::parse(text),
        ViewState {
            index_links: true,
            hidden: vec!["system".into(), "Meta".into()],
            colors: Slots::from([("system".into(), slot(4)), ("my notes".into(), slot(12))]),
        }
    );
}

#[test]
fn the_file_holds_one_fact_per_line_with_the_folder_name_last() {
    let view = ViewState {
        index_links: true,
        hidden: vec!["system".into(), "Missing".into()],
        colors: Slots::from([("my notes".into(), slot(1)), ("archive".into(), slot(0))]),
    };
    assert_eq!(
        view.to_string(),
        "index-links on\nhidden system\nhidden Missing\ncolor 0 archive\ncolor 1 my notes\n"
    );
    assert_eq!(ViewState::parse(&view.to_string()), view);

    let colours_only = ViewState {
        colors: Slots::from([("a".into(), slot(2))]),
        ..ViewState::default()
    };
    assert_eq!(colours_only.to_string(), "color 2 a\n");
}

#[test]
fn the_file_is_named_by_the_fnv1a_hash_of_the_root() {
    // No such folder, so the path stays as given. FNV-1a 64 of "foobar" is 85944171f73967e8 in
    // the FNV reference test vectors.
    assert_eq!(
        view::file(Path::new("views"), Path::new("foobar")),
        Path::new("views").join("85944171f73967e8.txt")
    );
}

#[test]
fn two_spellings_of_one_folder_share_a_file_and_another_folder_has_its_own() {
    let dir = temp_dir("spellings");
    fs::create_dir_all(dir.join("notes").join("sub")).unwrap();
    let views = Path::new("views");
    let plain = view::file(views, &dir.join("notes"));
    let roundabout = view::file(views, &dir.join("notes").join("sub").join(".."));
    let other = view::file(views, &dir.join("notes").join("sub"));
    let _ = fs::remove_dir_all(&dir);

    assert_eq!(plain, roundabout);
    assert_ne!(plain, other);
}

#[test]
fn a_missing_file_reads_as_the_default_view_and_a_written_one_reads_back() {
    let dir = temp_dir("round-trip");
    let file = dir.join("views").join("0123456789abcdef.txt");
    assert_eq!(view::read(&file), ViewState::default());

    let kept = ViewState {
        index_links: true,
        hidden: vec!["prefs".into()],
        colors: Slots::from([("prefs".into(), slot(2))]),
    };
    view::write(&file, &kept).expect("writes, making the folder");
    let back = view::read(&file);
    let _ = fs::remove_dir_all(&dir);

    assert_eq!(back, kept);
}

#[test]
fn a_file_that_cannot_be_written_is_an_error_that_names_it() {
    let dir = temp_dir("blocked");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("views"), "a file where the folder should be").unwrap();
    let file = dir.join("views").join("0123456789abcdef.txt");
    let err = view::write(&file, &ViewState::default()).expect_err("the folder cannot be made");
    let _ = fs::remove_dir_all(&dir);

    assert!(
        err.starts_with(&format!("cannot save {}: ", file.display())),
        "{err}"
    );
}

#[test]
fn hidden_chips_come_back_by_label_and_labels_the_vault_lacks_are_ignored() {
    let vault = fixture();
    let kind = |path: &str| vault.page_by_path(path).unwrap().kind;
    let view = ViewState {
        hidden: vec!["system".into(), "Missing".into(), "gone".into()],
        ..ViewState::default()
    };

    let shown = view.shown(&vault.kinds);
    assert!(!shown.contains(kind("system/gamma")));
    assert!(!shown.contains(kind("nowhere")));
    assert!(shown.contains(kind("projects/alpha")));
    assert!(shown.contains(kind("index")));
}

#[test]
fn the_view_of_an_atlas_lists_its_hidden_chips_in_chip_order_and_every_colour() {
    let vault = fixture();
    let kind = |path: &str| vault.page_by_path(path).unwrap().kind;
    let mut shown = KindSet::ALL;
    for path in ["nowhere", "system/gamma", "archive/old"] {
        shown.toggle(kind(path));
    }

    assert_eq!(
        ViewState::new(&vault.kinds, shown, true),
        ViewState {
            index_links: true,
            hidden: vec!["archive".into(), "system".into(), "Missing".into()],
            colors: Slots::from([
                ("archive".into(), slot(0)),
                ("decisions".into(), slot(1)),
                ("prefs".into(), slot(2)),
                ("projects".into(), slot(3)),
                ("system".into(), slot(4)),
            ]),
        }
    );
}
