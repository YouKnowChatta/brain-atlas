use std::path::PathBuf;

use brain_atlas::recent::{Group, Heading, recent};
use brain_atlas::vault::{Slots, Vault};

fn fixture() -> Vault {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/vault");
    Vault::load(&root, &Slots::new()).expect("fixture vault loads")
}

fn paths(vault: &Vault, groups: &[Group]) -> Vec<(Heading, Vec<String>)> {
    groups
        .iter()
        .map(|group| {
            let pages = group
                .pages
                .iter()
                .map(|&id| vault.page(id).rel_path.clone())
                .collect();
            (group.heading.clone(), pages)
        })
        .collect()
}

fn updated(date: &str) -> Heading {
    Heading::Updated(date.to_string())
}

#[test]
fn dated_pages_are_grouped_under_their_date_newest_first() {
    let vault = fixture();
    // beta and index have no `updated`; the nowhere ghost has no file.
    assert_eq!(
        paths(&vault, &recent(&vault, &[])),
        [
            (
                updated("2026-11-01"),
                vec!["projects/alpha".to_string(), "system/epsilon".to_string()]
            ),
            (updated("2026-10-15"), vec!["system/gamma".to_string()]),
            (updated("2026-09-01"), vec!["decisions/delta".to_string()]),
            (updated("2025-01-01"), vec!["archive/old".to_string()]),
        ]
    );
}

#[test]
fn visited_pages_come_first_and_are_not_repeated() {
    let vault = fixture();
    // A visited page without a date still counts; a page gone since is skipped.
    let visited = [
        "system/gamma",
        "prefs/beta",
        "system/deleted",
        "projects/alpha",
    ];
    assert_eq!(
        paths(&vault, &recent(&vault, &visited)),
        [
            (
                Heading::Visited,
                vec![
                    "system/gamma".to_string(),
                    "prefs/beta".to_string(),
                    "projects/alpha".to_string()
                ]
            ),
            (updated("2026-11-01"), vec!["system/epsilon".to_string()]),
            (updated("2026-09-01"), vec!["decisions/delta".to_string()]),
            (updated("2025-01-01"), vec!["archive/old".to_string()]),
        ]
    );
}
