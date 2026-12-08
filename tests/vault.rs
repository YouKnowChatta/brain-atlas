use std::fs;
use std::path::PathBuf;

use brain_atlas::vault::{Kind, LinkOrigin, Stats, Vault, plain_line};

fn fixture() -> Vault {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/vault");
    Vault::load(&root).expect("fixture vault loads")
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("brain-atlas-vault-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn link_rows(vault: &Vault) -> Vec<(String, String, LinkOrigin)> {
    let mut rows: Vec<_> = vault
        .links
        .iter()
        .map(|link| {
            (
                vault.page(link.from).rel_path.clone(),
                vault.page(link.to).rel_path.clone(),
                link.origin,
            )
        })
        .collect();
    rows.sort();
    rows
}

#[test]
fn every_link_form_resolves_to_its_real_target() {
    let vault = fixture();
    let expected: Vec<(String, String, LinkOrigin)> = [
        ("archive/old", "system/gamma", LinkOrigin::Body),
        ("index", "prefs/beta", LinkOrigin::Index),
        ("index", "projects/alpha", LinkOrigin::Index),
        ("prefs/beta", "projects/alpha", LinkOrigin::Body),
        ("projects/alpha", "decisions/delta", LinkOrigin::Body),
        ("projects/alpha", "nowhere", LinkOrigin::Body),
        ("projects/alpha", "prefs/beta", LinkOrigin::Body),
        ("projects/alpha", "system/gamma", LinkOrigin::Body),
    ]
    .into_iter()
    .map(|(from, to, origin)| (from.to_string(), to.to_string(), origin))
    .collect();
    assert_eq!(link_rows(&vault), expected);
}

#[test]
fn stats_count_pages_links_and_orphans() {
    let vault = fixture();
    assert_eq!(
        vault.stats(),
        Stats {
            pages: 7,
            links: 6,
            index_links: 2,
            unresolved: 1,
            orphans: 2,
        }
    );
}

#[test]
fn broken_links_become_missing_ghost_pages() {
    let vault = fixture();
    let ghost = vault.page_by_path("nowhere").expect("ghost page exists");
    assert_eq!(ghost.kind, Kind::Missing);
    assert_eq!(ghost.title, "nowhere");
    let unresolved: Vec<(String, String)> = vault
        .unresolved()
        .map(|(from, target)| (from.rel_path.clone(), target.to_string()))
        .collect();
    assert_eq!(
        unresolved,
        vec![("projects/alpha".to_string(), "nowhere".to_string())]
    );
}

#[test]
fn code_spans_and_fences_hold_no_links() {
    let vault = fixture();
    // The same page holds a real broken link outside code, which does become a ghost.
    assert!(vault.page_by_path("nowhere").is_some());
    assert!(vault.page_by_path("not-a-link").is_none());
    assert!(vault.page_by_path("fenced-link").is_none());
}

#[test]
fn quoted_fences_indented_blocks_and_wrapped_code_spans_hold_no_links() {
    let dir = temp_dir("code");
    fs::write(
        dir.join("note.md"),
        "> ```sh\n> [[quoted-code]]\n> ```\n\n    [[indented-code]]\n\n`wrapped\n[[inline-code]]` [[target]]\n",
    )
    .unwrap();
    fs::write(dir.join("target.md"), "").unwrap();
    let vault = Vault::load(&dir).expect("vault loads");
    let _ = fs::remove_dir_all(&dir);

    assert_eq!(
        link_rows(&vault),
        [("note".to_string(), "target".to_string(), LinkOrigin::Body)]
    );
}

#[test]
fn embeds_and_footnotes_hold_links() {
    let dir = temp_dir("embeds");
    fs::write(
        dir.join("note.md"),
        "![[target]]\n\nText[^1]\n\n[^1]: [[other]]\n",
    )
    .unwrap();
    fs::write(dir.join("target.md"), "").unwrap();
    fs::write(dir.join("other.md"), "").unwrap();
    let vault = Vault::load(&dir).expect("vault loads");
    let _ = fs::remove_dir_all(&dir);

    assert_eq!(
        link_rows(&vault),
        [
            ("note".to_string(), "other".to_string(), LinkOrigin::Body),
            ("note".to_string(), "target".to_string(), LinkOrigin::Body),
        ]
    );
}

#[test]
fn escaped_pipe_in_a_table_separates_target_and_label() {
    let dir = temp_dir("table");
    fs::write(
        dir.join("note.md"),
        "| Page | Why |\n|---|---|\n| [[target\\|Shown]] | it is |\n",
    )
    .unwrap();
    fs::write(dir.join("target.md"), "").unwrap();
    let vault = Vault::load(&dir).expect("vault loads");
    let _ = fs::remove_dir_all(&dir);

    assert_eq!(
        link_rows(&vault),
        [("note".to_string(), "target".to_string(), LinkOrigin::Body)]
    );
    assert_eq!(
        plain_line("| [[target\\|Shown]] | it is |"),
        "| Shown | it is |"
    );
}

#[test]
fn repeated_aliases_for_one_page_still_resolve() {
    let dir = temp_dir("aliases");
    fs::write(
        dir.join("lunch.md"),
        "---\naliases: [Meal, Meal, meal, shared]\n---\n",
    )
    .unwrap();
    fs::write(dir.join("dinner.md"), "---\naliases: [shared]\n---\n").unwrap();
    fs::write(dir.join("today.md"), "[[Meal]] [[MEAL]] [[shared]]\n").unwrap();
    let vault = Vault::load(&dir).expect("vault loads");
    let _ = fs::remove_dir_all(&dir);

    assert_eq!(vault.stats().links, 2);
    assert_eq!(
        vault
            .unresolved()
            .map(|(_, target)| target)
            .collect::<Vec<_>>(),
        ["shared"]
    );
    let lunch = vault.page_by_path("lunch").unwrap().id;
    assert_eq!(vault.resolve("Meal"), Some(lunch));
    assert_eq!(vault.resolve("MEAL"), Some(lunch));
}

#[test]
fn frontmatter_fields_are_parsed() {
    let vault = fixture();
    let alpha = vault.page_by_path("projects/alpha").unwrap();
    assert_eq!(alpha.slug, "alpha");
    assert_eq!(alpha.title, "Alpha project");
    assert_eq!(alpha.kind, Kind::Project);
    assert_eq!(alpha.tags, vec!["repos", "workflow"]);
    assert_eq!(alpha.aliases, vec!["first-letter", "the-alpha"]);
    assert_eq!(alpha.updated.as_deref(), Some("2026-11-01"));
    assert_eq!(alpha.review_days, Some(30));
    assert_eq!(alpha.verify.as_deref(), Some("test -f ~/alpha/README.md"));
    assert!(alpha.body.contains("# Alpha project"));
    assert!(!alpha.body.contains("type: project"));
}

#[test]
fn page_without_heading_takes_slug_as_title() {
    let vault = fixture();
    let beta = vault.page_by_path("prefs/beta").unwrap();
    assert_eq!(beta.title, "beta");
    assert_eq!(beta.kind, Kind::Pref);
    assert!(beta.tags.is_empty());
    assert_eq!(beta.updated, None);
}

#[test]
fn kind_comes_from_the_folder() {
    let vault = fixture();
    let kind_of = |path: &str| vault.page_by_path(path).unwrap().kind;
    assert_eq!(kind_of("index"), Kind::Meta);
    assert_eq!(kind_of("system/gamma"), Kind::System);
    assert_eq!(kind_of("decisions/delta"), Kind::Decision);
    // Frontmatter says `type: system`; the folder wins.
    assert_eq!(kind_of("archive/old"), Kind::Other);
}

#[test]
fn missing_vault_is_an_error() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/no-such-vault");
    assert!(Vault::load(&root).is_err());
}

#[cfg(unix)]
#[test]
fn markdown_symlinks_are_loaded_only_if_they_point_to_files() {
    use std::os::unix::fs::symlink;

    let dir = temp_dir("symlinks");
    fs::create_dir(dir.join("notes")).unwrap();
    fs::write(dir.join("notes/target.md"), "# Real note\n").unwrap();
    symlink("notes/target.md", dir.join("linked.md")).unwrap();
    symlink("notes", dir.join("folder.md")).unwrap();
    symlink("gone", dir.join("dangling.md")).unwrap();
    let loaded = Vault::load(&dir);
    let _ = fs::remove_dir_all(&dir);

    let vault = loaded.expect("vault loads");
    assert_eq!(vault.stats().pages, 2);
    assert_eq!(vault.page_by_path("linked").unwrap().title, "Real note");
}

#[test]
fn summary_is_the_first_paragraph_as_plain_text() {
    let vault = fixture();
    let summary = |path: &str| vault.page_by_path(path).unwrap().summary.clone();
    // `Answers:` dropped; the heading above it skipped.
    assert_eq!(summary("projects/alpha"), "what alpha is and how it links.");
    assert_eq!(
        summary("prefs/beta"),
        "Beta is a preference page without frontmatter."
    );
    // Backticks dropped.
    assert_eq!(
        summary("system/gamma"),
        "Reached over tailscale at 100.64.0.7."
    );
    // `## Why` is a heading, so the line under it.
    assert_eq!(
        summary("decisions/delta"),
        "Remote access without opening ports."
    );
    // A paragraph hard-wrapped over two lines reads as one.
    assert_eq!(
        summary("system/epsilon"),
        "Holds the backup disks. Nothing links here."
    );
    // Wikilink brackets dropped.
    assert_eq!(
        summary("archive/old"),
        "Replaced by Gamma. A misspelled epslon lives here."
    );
    // A list marker dropped; the next item is not part of the paragraph.
    assert_eq!(summary("index"), "projects/alpha — the alpha project");
    assert_eq!(summary("nowhere"), "");
}

#[test]
fn plain_line_reads_markdown_as_text() {
    assert_eq!(
        plain_line("- Runs on [[system/gamma]], which is also [[gamma|the gamma box]]."),
        "Runs on system/gamma, which is also the gamma box."
    );
    assert_eq!(
        plain_line("  > 1. **Bold** call `rg -n` per [[decisions/delta#Why]]"),
        "Bold call rg -n per decisions/delta"
    );
    assert_eq!(
        plain_line("#tag stays, ## heading marks go"),
        "#tag stays, ## heading marks go"
    );
    assert_eq!(plain_line("## Ports"), "Ports");
}
