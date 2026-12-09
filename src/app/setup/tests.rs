//! The setup screen and the switch to and from the atlas, driven headless through `Root`. Each
//! test keeps its settings file in its own temp folder.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui::{DroppedFile, accesskit::Role, accesskit::Toggled, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

use super::{Root, Screen};
use crate::app::{Start, StartOptions, open};

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/vault");

fn temp_dir(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("brain-atlas-setup-{test}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn root(start: Start, settings_file: &Path) -> Harness<'static, Root> {
    build(start, Some(settings_file), None, None)
}

fn build(
    start: Start,
    settings_file: Option<&Path>,
    tour_done: Option<&Path>,
    views: Option<&Path>,
) -> Harness<'static, Root> {
    let settings_file = settings_file.map(Path::to_path_buf);
    let tour_done = tour_done.map(Path::to_path_buf);
    let views = views.map(Path::to_path_buf);
    Harness::builder()
        .with_size(vec2(1600.0, 1000.0))
        .with_max_steps(400)
        .build_eframe(move |cc| {
            Root::new(
                &cc.egui_ctx,
                start,
                StartOptions::default(),
                Arc::default(),
                settings_file,
                tour_done,
                views,
            )
        })
}

/// Every file in the folder `views`.
fn view_files(views: &Path) -> Vec<PathBuf> {
    fs::read_dir(views)
        .expect("views folder")
        .map(|entry| entry.expect("dir entry").path())
        .collect()
}

fn on_setup(harness: &Harness<'_, Root>) -> bool {
    matches!(harness.state().screen, Screen::Setup(_))
}

fn atlas_root(harness: &Harness<'_, Root>) -> Option<PathBuf> {
    match &harness.state().screen {
        Screen::Atlas(atlas) => Some(atlas.vault.root.clone()),
        Screen::Setup(_) => None,
    }
}

fn path_field(harness: &Harness<'_, Root>) -> String {
    harness
        .get_by_role(Role::TextInput)
        .value()
        .unwrap_or_default()
}

fn shows(harness: &Harness<'_, Root>, text: &str) -> bool {
    harness
        .query_all_by_value(text)
        .any(|node| node.accesskit_node().role() == Role::Label)
}

fn open_typed(harness: &mut Harness<'_, Root>, path: &Path) {
    harness.get_by_role(Role::TextInput).focus();
    harness.run();
    harness
        .get_by_role(Role::TextInput)
        .type_text(&path.display().to_string());
    harness.run();
    harness.get_by_label("Open").click();
    harness.run();
}

#[test]
fn typed_folder_opens_the_atlas_and_is_remembered() {
    let dir = temp_dir("typed");
    let settings_file = dir.join("settings").join("vault.txt");
    let mut harness = root(Start::Setup { error: None }, &settings_file);
    assert!(on_setup(&harness));

    let vault = PathBuf::from(FIXTURE);
    open_typed(&mut harness, &vault);

    assert_eq!(atlas_root(&harness), Some(PathBuf::from(FIXTURE)));
    let saved = fs::read_to_string(&settings_file).expect("settings written");
    assert_eq!(saved.lines().count(), 1);
    assert!(saved.ends_with('\n'));
    assert_eq!(Path::new(saved.trim_end()), Path::new(FIXTURE));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn enter_in_the_path_field_opens_the_folder() {
    let dir = temp_dir("enter");
    let mut harness = root(Start::Setup { error: None }, &dir.join("vault.txt"));

    harness.get_by_role(Role::TextInput).focus();
    harness.run();
    harness.get_by_role(Role::TextInput).type_text(FIXTURE);
    harness.run();
    harness.key_press(eframe::egui::Key::Enter);
    harness.run();

    assert_eq!(atlas_root(&harness), Some(PathBuf::from(FIXTURE)));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn missing_folder_shows_an_error_and_stays() {
    let dir = temp_dir("missing");
    let settings_file = dir.join("vault.txt");
    let mut harness = root(Start::Setup { error: None }, &settings_file);

    let missing = dir.join("no-such-notes");
    open_typed(&mut harness, &missing);

    assert!(on_setup(&harness));
    assert!(shows(
        &harness,
        &format!("{} does not exist", missing.display())
    ));
    assert!(!settings_file.exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn folder_without_markdown_shows_an_error() {
    let dir = temp_dir("no-markdown");
    let notes = dir.join("notes");
    fs::create_dir_all(&notes).unwrap();
    fs::write(notes.join("todo.txt"), "not markdown\n").unwrap();
    let mut harness = root(Start::Setup { error: None }, &dir.join("vault.txt"));

    open_typed(&mut harness, &notes);

    assert!(on_setup(&harness));
    assert!(shows(
        &harness,
        &format!("{} holds no .md file", notes.display())
    ));
    let _ = fs::remove_dir_all(&dir);
}

#[derive(Debug)]
struct DroppedFolder(PathBuf);

impl DroppedFile for DroppedFolder {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        Err("a folder has no bytes".into())
    }
}

#[test]
fn dropped_folder_opens_the_atlas() {
    let dir = temp_dir("dropped");
    let settings_file = dir.join("vault.txt");
    let mut harness = root(Start::Setup { error: None }, &settings_file);

    harness
        .input_mut()
        .dropped_files
        .push(Arc::new(DroppedFolder(PathBuf::from(FIXTURE))));
    harness.run();

    assert_eq!(atlas_root(&harness), Some(PathBuf::from(FIXTURE)));
    assert!(settings_file.exists());
    let _ = fs::remove_dir_all(&dir);
}

fn page_count(harness: &Harness<'_, Root>) -> usize {
    match &harness.state().screen {
        Screen::Atlas(atlas) => atlas.vault.stats().pages,
        Screen::Setup(_) => 0,
    }
}

#[test]
fn example_button_opens_the_example_next_to_the_settings_and_does_not_remember_it() {
    let dir = temp_dir("example");
    let settings_file = dir.join("settings").join("vault.txt");
    let mut harness = root(Start::Setup { error: None }, &settings_file);

    harness.get_by_label("Try the example vault").click();
    harness.run();

    let example = dir.join("settings").join("example");
    assert_eq!(atlas_root(&harness), Some(example.clone()));
    assert_eq!(page_count(&harness), 50);
    assert!(!settings_file.exists());

    // Back on the setup screen, the example opens again as it was built.
    fs::write(example.join("index.md"), "edited").unwrap();
    fs::write(example.join("stray.md"), "added").unwrap();
    harness
        .query_all_by_role(Role::Label)
        .find(|node| node.value().is_some_and(|value| value.ends_with("example")))
        .expect("status bar shows the example path")
        .click();
    harness.run();
    harness.get_by_label("Try the example vault").click();
    harness.run();

    assert_eq!(page_count(&harness), 50);
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/vault/index.md");
    assert_eq!(
        fs::read(example.join("index.md")).unwrap(),
        fs::read(repository).unwrap()
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_example_keeps_its_view_in_a_file_of_its_own() {
    let dir = temp_dir("example-view");
    let settings = dir.join("settings");
    let views = settings.join("views");
    let mut harness = build(
        Start::Setup { error: None },
        Some(&settings.join("vault.txt")),
        None,
        Some(&views),
    );

    harness.get_by_label("Try the example vault").click();
    harness.run();

    let files = view_files(&views);
    assert_eq!(files.len(), 1, "{files:?}");
    let name = files[0].file_name().expect("file name").to_string_lossy();
    let (hash, extension) = name.split_at(16);
    assert!(
        hash.bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)),
        "{name}"
    );
    assert_eq!(extension, ".txt");
    assert_eq!(
        fs::read_to_string(&files[0]).expect("view file"),
        "color 0 decisions\ncolor 1 prefs\ncolor 2 principles\ncolor 3 projects\ncolor 4 system\n"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_saved_folder_opens_as_its_view_file_left_it() {
    let dir = temp_dir("saved-view");
    let views = dir.join("views");
    let open = || {
        build(
            Start::Saved(PathBuf::from(FIXTURE)),
            Some(&dir.join("vault.txt")),
            None,
            Some(&views),
        )
    };
    drop(open());
    let file = view_files(&views).remove(0);
    let colours = fs::read_to_string(&file).expect("view file");
    fs::write(&file, format!("hidden system\n{colours}")).expect("hide a chip");

    let harness = open();
    let system = harness.get_by_role_and_label(Role::CheckBox, "system");
    assert_eq!(system.accesskit_node().toggled(), Some(Toggled::False));
    let archive = harness.get_by_role_and_label(Role::CheckBox, "archive");
    assert_eq!(archive.accesskit_node().toggled(), Some(Toggled::True));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn without_a_settings_folder_the_example_goes_in_the_temp_folder() {
    let mut harness = build(Start::Setup { error: None }, None, None, None);

    harness.get_by_label("Try the example vault").click();
    harness.run();

    let example = std::env::temp_dir().join("brain-atlas").join("example");
    assert_eq!(atlas_root(&harness), Some(example));
    assert_eq!(page_count(&harness), 50);
}

fn click_status_bar_path(harness: &mut Harness<'_, Root>) {
    harness
        .query_all_by_role(Role::Label)
        .find(|node| {
            node.value()
                .is_some_and(|value| value.replace('\\', "/").ends_with("tests/fixtures/vault"))
        })
        .expect("status bar shows the vault path")
        .click();
    harness.run();
}

#[test]
fn tour_starts_when_the_first_atlas_opens_and_not_once_it_was_seen() {
    let dir = temp_dir("tour");
    let tour_done = dir.join("tour-done");
    let mut harness = build(
        Start::Setup { error: None },
        Some(&dir.join("vault.txt")),
        Some(&tour_done),
        None,
    );
    assert!(!shows(&harness, "1 of 4"));

    open_typed(&mut harness, Path::new(FIXTURE));
    assert!(shows(&harness, "1 of 4"));
    harness.key_press(eframe::egui::Key::Escape);
    harness.run();
    assert!(!shows(&harness, "1 of 4"));
    assert!(tour_done.exists());

    click_status_bar_path(&mut harness);
    assert!(on_setup(&harness));
    harness.get_by_label("Open").click();
    harness.run();
    assert_eq!(atlas_root(&harness), Some(PathBuf::from(FIXTURE)));
    assert!(!shows(&harness, "1 of 4"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn saved_folder_that_is_gone_opens_setup_saying_why() {
    let dir = temp_dir("saved-gone");
    let gone = dir.join("moved-away");
    let harness = root(Start::Saved(gone.clone()), &dir.join("vault.txt"));

    assert!(on_setup(&harness));
    assert_eq!(path_field(&harness), gone.display().to_string());
    assert!(shows(
        &harness,
        &format!("{} does not exist", gone.display())
    ));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn clicking_the_status_bar_path_returns_to_setup_with_the_path_filled_in() {
    let dir = temp_dir("change");
    let opened = open(Path::new(FIXTURE), None).expect("vault loads");
    let mut harness = root(Start::Atlas(Box::new(opened)), &dir.join("vault.txt"));
    assert!(atlas_root(&harness).is_some());

    harness
        .query_all_by_role(Role::Label)
        .find(|node| {
            node.value()
                .is_some_and(|value| value.replace('\\', "/").ends_with("tests/fixtures/vault"))
        })
        .expect("status bar shows the vault path")
        .click();
    harness.run();

    assert!(on_setup(&harness));
    assert_eq!(path_field(&harness), FIXTURE);
    let _ = fs::remove_dir_all(&dir);
}
