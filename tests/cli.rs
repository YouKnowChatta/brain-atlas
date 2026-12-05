use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const FIXTURE_CHECK: &str = "pages=7 links=6 index_links=2 unresolved=1 orphans=2\n\
                             unresolved: projects/alpha -> nowhere\n";

/// Runs the binary with its settings folder moved to `config`, so no test touches the real one,
/// and with BRAIN_ATLAS_VAULT unset unless `vault_env` sets it.
fn brain_atlas(config: &Path, vault_env: Option<&Path>, args: &[&str]) -> std::process::Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_brain-atlas"));
    command
        .args(args)
        .env("APPDATA", config)
        .env("XDG_CONFIG_HOME", config)
        .env_remove("BRAIN_ATLAS_VAULT");
    if let Some(vault) = vault_env {
        command.env("BRAIN_ATLAS_VAULT", vault);
    }
    command.output().expect("binary runs")
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

/// An empty settings folder for one test.
fn config_dir(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("brain-atlas-cli-{test}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    dir
}

#[test]
fn check_prints_counts_and_each_broken_link() {
    let root = fixture("vault");
    let config = config_dir("counts");
    let output = brain_atlas(&config, None, &[root.to_str().unwrap(), "--check"]);
    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout), FIXTURE_CHECK);
}

#[test]
fn check_fails_on_an_unreadable_vault() {
    let root = fixture("no-such-vault");
    let config = config_dir("unreadable");
    let output = brain_atlas(&config, None, &[root.to_str().unwrap(), "--check"]);
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
}

#[test]
fn unknown_flag_is_rejected() {
    let config = config_dir("unknown-flag");
    let output = brain_atlas(&config, None, &["--check", "--bogus"]);
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn no_vault_is_a_usage_error() {
    let config = config_dir("no-vault");
    let output = brain_atlas(&config, None, &["--check"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.starts_with(
            "brain-atlas: no vault given; pass VAULT_DIR or set BRAIN_ATLAS_VAULT\nusage: brain-atlas "
        ),
        "{stderr}"
    );
}

#[test]
fn empty_vault_variable_counts_as_unset() {
    let config = config_dir("empty-variable");
    let output = brain_atlas(&config, Some(Path::new("")), &["--check"]);
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn vault_variable_opens_that_vault() {
    let config = config_dir("variable");
    let output = brain_atlas(&config, Some(&fixture("vault")), &["--check"]);
    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout), FIXTURE_CHECK);
}

#[test]
fn vault_argument_wins_over_the_variable() {
    let root = fixture("vault");
    let config = config_dir("argument-wins");
    let output = brain_atlas(
        &config,
        Some(&fixture("no-such-vault")),
        &[root.to_str().unwrap(), "--check"],
    );
    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout), FIXTURE_CHECK);
}

#[test]
fn check_falls_back_to_the_saved_vault() {
    let config = config_dir("saved");
    fs::create_dir_all(config.join("brain-atlas")).unwrap();
    let saved = format!("{}\n", fixture("vault").display());
    fs::write(config.join("brain-atlas").join("vault.txt"), saved).unwrap();
    let output = brain_atlas(&config, None, &["--check"]);
    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout), FIXTURE_CHECK);
    let _ = fs::remove_dir_all(&config);
}
