use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use brain_atlas::settings::{VaultChoice, file_location, read_saved, resolve_vault, write_saved};

fn env<'a>(vars: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<OsString> + 'a {
    move |name| {
        vars.iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| OsString::from(value))
    }
}

#[test]
fn windows_keeps_the_file_under_appdata() {
    let vars = [
        ("APPDATA", "C:/Users/sam/AppData/Roaming"),
        ("HOME", "C:/Users/sam"),
    ];
    assert_eq!(
        file_location(true, env(&vars)),
        Some(PathBuf::from(
            "C:/Users/sam/AppData/Roaming/brain-atlas/vault.txt"
        ))
    );
}

#[test]
fn windows_without_appdata_has_no_file() {
    assert_eq!(file_location(true, env(&[("APPDATA", "")])), None);
    assert_eq!(file_location(true, env(&[])), None);
}

#[test]
fn linux_prefers_xdg_config_home() {
    let vars = [("XDG_CONFIG_HOME", "/home/sam/cfg"), ("HOME", "/home/sam")];
    assert_eq!(
        file_location(false, env(&vars)),
        Some(PathBuf::from("/home/sam/cfg/brain-atlas/vault.txt"))
    );
}

#[test]
fn linux_falls_back_to_dot_config_when_xdg_is_unset_or_empty() {
    let expected = Some(PathBuf::from("/home/sam/.config/brain-atlas/vault.txt"));
    assert_eq!(
        file_location(false, env(&[("HOME", "/home/sam")])),
        expected
    );
    assert_eq!(
        file_location(
            false,
            env(&[("XDG_CONFIG_HOME", ""), ("HOME", "/home/sam")])
        ),
        expected
    );
    assert_eq!(file_location(false, env(&[])), None);
}

#[test]
fn argument_comes_first() {
    assert_eq!(
        resolve_vault(
            Some(PathBuf::from("/notes/arg")),
            Some(OsString::from("/notes/env")),
            Some(PathBuf::from("/notes/saved")),
        ),
        VaultChoice::Given(PathBuf::from("/notes/arg"))
    );
}

#[test]
fn variable_comes_before_the_saved_setting() {
    assert_eq!(
        resolve_vault(
            None,
            Some(OsString::from("/notes/env")),
            Some(PathBuf::from("/notes/saved")),
        ),
        VaultChoice::Given(PathBuf::from("/notes/env"))
    );
}

#[test]
fn saved_setting_comes_last_and_an_empty_variable_counts_as_unset() {
    let saved = Some(PathBuf::from("/notes/saved"));
    assert_eq!(
        resolve_vault(None, None, saved.clone()),
        VaultChoice::Saved(PathBuf::from("/notes/saved"))
    );
    assert_eq!(
        resolve_vault(None, Some(OsString::new()), saved),
        VaultChoice::Saved(PathBuf::from("/notes/saved"))
    );
    assert_eq!(resolve_vault(None, None, None), VaultChoice::None);
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "brain-atlas-settings-{name}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    dir
}

#[test]
fn saved_path_round_trips_through_a_one_line_file() {
    let dir = temp_dir("round-trip");
    let file = dir.join("brain-atlas").join("vault.txt");
    assert_eq!(read_saved(&file), Ok(None));

    write_saved(&file, Path::new("D:/notes/my vault")).expect("writes");
    assert_eq!(fs::read_to_string(&file).unwrap(), "D:/notes/my vault\n");
    assert_eq!(
        read_saved(&file),
        Ok(Some(PathBuf::from("D:/notes/my vault")))
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn empty_file_counts_as_unset() {
    let dir = temp_dir("empty");
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("vault.txt");
    fs::write(&file, "\n").unwrap();
    assert_eq!(read_saved(&file), Ok(None));
    let _ = fs::remove_dir_all(&dir);
}
