use std::fs;
use std::path::PathBuf;

use brain_atlas::vault::{Kind, KindSet, Kinds, LinkOrigin, Slots, Stats, Vault, plain_line};

fn fixture() -> Vault {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/vault");
    Vault::load(&root, &Slots::new()).expect("fixture vault loads")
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
    assert_eq!(ghost.kind, Kind::MISSING);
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
    let vault = Vault::load(&dir, &Slots::new()).expect("vault loads");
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
    let vault = Vault::load(&dir, &Slots::new()).expect("vault loads");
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
    let vault = Vault::load(&dir, &Slots::new()).expect("vault loads");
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
    let vault = Vault::load(&dir, &Slots::new()).expect("vault loads");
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
fn a_link_to_a_page_is_its_name_when_that_leads_there_and_else_its_path() {
    let vault = fixture();
    let link = |path: &str| vault.link_to(vault.page_by_path(path).unwrap().id);
    assert_eq!(link("projects/alpha"), "[[alpha]]");
    assert_eq!(link("index"), "[[index]]");

    let dir = temp_dir("names");
    for path in [
        "note.md",
        "a/note.md",
        "c/twin.md",
        "d/twin.md",
        "d/single.md",
    ] {
        let file = dir.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, "").unwrap();
    }
    let vault = Vault::load(&dir, &Slots::new()).expect("vault loads");
    let _ = fs::remove_dir_all(&dir);
    let link = |path: &str| vault.link_to(vault.page_by_path(path).unwrap().id);

    // `note` is the top-level page's path, so the bare name leads there and not to a/note.
    assert_eq!(link("note"), "[[note]]");
    assert_eq!(link("a/note"), "[[a/note]]");
    // Two pages are called twin, so the name alone leads to neither.
    assert_eq!(link("c/twin"), "[[c/twin]]");
    assert_eq!(link("d/twin"), "[[d/twin]]");
    assert_eq!(link("d/single"), "[[single]]");
}

#[test]
fn frontmatter_fields_are_parsed() {
    let vault = fixture();
    let alpha = vault.page_by_path("projects/alpha").unwrap();
    assert_eq!(alpha.slug, "alpha");
    assert_eq!(alpha.title, "Alpha project");
    assert_eq!(vault.kinds.label(alpha.kind), "projects");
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
    assert_eq!(vault.kinds.label(beta.kind), "prefs");
    assert!(beta.tags.is_empty());
    assert_eq!(beta.updated, None);
}

#[test]
fn kind_comes_from_the_top_level_folder() {
    let vault = fixture();
    let label = |path: &str| vault.kinds.label(vault.page_by_path(path).unwrap().kind);
    assert_eq!(vault.page_by_path("index").unwrap().kind, Kind::META);
    assert_eq!(label("index"), "Meta");
    assert_eq!(label("system/gamma"), "system");
    assert_eq!(label("decisions/delta"), "decisions");
    // Frontmatter says `type: system`; the folder wins.
    assert_eq!(label("archive/old"), "archive");
    assert_eq!(label("nowhere"), "Missing");
}

fn labels(kinds: &Kinds) -> Vec<&str> {
    kinds.iter().map(|kind| kinds.label(kind)).collect()
}

#[test]
fn kinds_are_the_folders_in_name_order_then_the_fixed_three() {
    assert_eq!(
        labels(&fixture().kinds),
        [
            "archive",
            "decisions",
            "prefs",
            "projects",
            "system",
            "Meta",
            "Other",
            "Missing"
        ]
    );
}

fn color_of(vault: &Vault, path: &str) -> [u8; 3] {
    vault.page_by_path(path).unwrap().kind.color()
}

#[test]
fn folders_take_the_palette_in_name_order() {
    let dir = temp_dir("palette");
    for folder in ["zoo", "Attic", "mid"] {
        fs::create_dir(dir.join(folder)).unwrap();
        fs::write(dir.join(folder).join("page.md"), "").unwrap();
    }
    let vault = Vault::load(&dir, &Slots::new()).expect("vault loads");
    let _ = fs::remove_dir_all(&dir);

    // Byte order puts capitals first: Attic, mid, zoo.
    assert_eq!(color_of(&vault, "Attic/page"), [0xB3, 0x8B, 0xF7]);
    assert_eq!(color_of(&vault, "mid/page"), [0xF3, 0x7F, 0xB0]);
    assert_eq!(color_of(&vault, "zoo/page"), [0x63, 0xD8, 0xA9]);
}

#[test]
fn the_example_vault_keeps_its_five_colours() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/vault");
    let vault = Vault::load(&root, &Slots::new()).expect("example vault loads");
    assert_eq!(color_of(&vault, "projects/printer"), [0xF4, 0xA2, 0x59]);
    assert_eq!(color_of(&vault, "system/atlas"), [0x5C, 0xB8, 0xF5]);
    assert_eq!(
        color_of(&vault, "decisions/internal-ca"),
        [0xB3, 0x8B, 0xF7]
    );
    assert_eq!(color_of(&vault, "prefs/editor"), [0xF3, 0x7F, 0xB0]);
    assert_eq!(
        color_of(&vault, "principles/local-first"),
        [0x63, 0xD8, 0xA9]
    );
    assert_eq!(color_of(&vault, "index"), [0xEE, 0xE6, 0xCF]);
    assert_eq!(color_of(&vault, "doorbell"), [0xF0, 0x5D, 0x5E]);
}

#[test]
fn only_the_thirteen_fullest_folders_get_a_kind() {
    let dir = temp_dir("many-folders");
    // f05 has one page and the rest two. Of the fourteen tied at two, f15 sorts last.
    for n in 1..=15 {
        let folder = dir.join(format!("f{n:02}"));
        fs::create_dir(&folder).unwrap();
        let pages = if n == 5 { 1 } else { 2 };
        for page in 0..pages {
            fs::write(folder.join(format!("p{page}.md")), "").unwrap();
        }
    }
    let vault = Vault::load(&dir, &Slots::new()).expect("vault loads");
    let _ = fs::remove_dir_all(&dir);

    assert_eq!(
        labels(&vault.kinds),
        [
            "f01", "f02", "f03", "f04", "f06", "f07", "f08", "f09", "f10", "f11", "f12", "f13",
            "f14", "Meta", "Other", "Missing"
        ]
    );
    assert_eq!(vault.page_by_path("f05/p0").unwrap().kind, Kind::OTHER);
    assert_eq!(vault.page_by_path("f15/p1").unwrap().kind, Kind::OTHER);
}

/// A folder-to-slot map from literal pairs.
fn slots(pairs: &[(&str, u8)]) -> Slots {
    pairs
        .iter()
        .map(|&(name, slot)| (name.to_string(), Kind::folder(slot).expect("a folder slot")))
        .collect()
}

#[test]
fn without_a_prior_folders_take_the_slots_in_name_order() {
    let kinds = Kinds::assign(["zoo", "Attic", "mid"], &Slots::new());
    assert_eq!(
        kinds.slots(),
        slots(&[("Attic", 0), ("mid", 1), ("zoo", 2)])
    );
}

#[test]
fn a_folder_keeps_its_prior_slot_and_the_rest_fill_the_lowest_free_ones_in_name_order() {
    let kinds = Kinds::assign(["a", "b", "c", "d"], &slots(&[("c", 0), ("a", 2)]));
    assert_eq!(
        kinds.slots(),
        slots(&[("a", 2), ("b", 1), ("c", 0), ("d", 3)])
    );
}

#[test]
fn a_folder_gone_from_the_vault_drops_out_and_frees_its_slot() {
    let kinds = Kinds::assign(["b", "new"], &slots(&[("a", 0), ("b", 1)]));
    assert_eq!(kinds.slots(), slots(&[("b", 1), ("new", 0)]));
}

#[test]
fn of_two_folders_with_the_same_prior_slot_the_first_by_name_keeps_it() {
    let kinds = Kinds::assign(["x", "y"], &slots(&[("x", 3), ("y", 3)]));
    assert_eq!(kinds.slots(), slots(&[("x", 3), ("y", 0)]));
}

#[test]
fn chips_stay_in_name_order_whatever_the_slots() {
    let kinds = Kinds::assign(["a", "b", "c"], &slots(&[("c", 0), ("b", 1), ("a", 2)]));
    assert_eq!(labels(&kinds), ["a", "b", "c", "Meta", "Other", "Missing"]);
}

#[test]
fn thirteen_slots_hold_folders() {
    assert!(Kind::folder(12).is_some());
    assert_eq!(Kind::folder(13), None);
}

#[test]
fn a_load_with_the_last_slots_keeps_each_colour_and_gives_a_new_folder_a_free_one() {
    let before = fixture();
    let dir = temp_dir("prior");
    for folder in ["aaa", "archive", "decisions", "prefs", "projects", "system"] {
        fs::create_dir(dir.join(folder)).unwrap();
        fs::write(dir.join(folder).join("page.md"), "").unwrap();
    }
    let after = Vault::load(&dir, &before.kinds.slots()).expect("vault loads");
    let _ = fs::remove_dir_all(&dir);

    // The fixture's five folders took the first five colours; `aaa` gets the sixth.
    assert_eq!(color_of(&after, "archive/page"), [0xB3, 0x8B, 0xF7]);
    assert_eq!(color_of(&after, "decisions/page"), [0xF3, 0x7F, 0xB0]);
    assert_eq!(color_of(&after, "prefs/page"), [0x63, 0xD8, 0xA9]);
    assert_eq!(color_of(&after, "projects/page"), [0xF4, 0xA2, 0x59]);
    assert_eq!(color_of(&after, "system/page"), [0x5C, 0xB8, 0xF5]);
    assert_eq!(color_of(&after, "aaa/page"), [0xE6, 0xD0, 0x5C]);
}

#[test]
fn hidden_kinds_carry_over_to_a_reload_by_folder_name() {
    let before = fixture();
    let dir = temp_dir("carry");
    for (path, text) in [
        ("aaa/new.md", ""),
        ("system/gamma.md", ""),
        ("projects/alpha.md", "[[nowhere]]"),
    ] {
        let file = dir.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
    let after = Vault::load(&dir, &Slots::new()).expect("vault loads");
    let _ = fs::remove_dir_all(&dir);

    let kind = |vault: &Vault, path: &str| vault.page_by_path(path).unwrap().kind;
    let mut shown = KindSet::ALL;
    shown.toggle(kind(&before, "system/gamma"));
    shown.toggle(kind(&before, "nowhere"));

    let carried = after.kinds.carry(&before.kinds, shown);
    assert!(!carried.contains(kind(&after, "system/gamma")));
    assert!(!carried.contains(kind(&after, "nowhere")));
    assert!(carried.contains(kind(&after, "aaa/new")));
    assert!(carried.contains(kind(&after, "projects/alpha")));
}

#[test]
fn a_page_has_its_markdown_file_and_a_ghost_has_none() {
    let vault = fixture();
    let id = |path: &str| vault.page_by_path(path).unwrap().id;
    let file = vault
        .file(id("projects/alpha"))
        .expect("a real page has a file");
    assert_eq!(
        fs::canonicalize(file).unwrap(),
        fs::canonicalize(vault.root.join("projects").join("alpha.md")).unwrap()
    );
    assert_eq!(vault.file(id("nowhere")), None);
}

#[test]
fn missing_vault_is_an_error() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/no-such-vault");
    assert!(Vault::load(&root, &Slots::new()).is_err());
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
    let loaded = Vault::load(&dir, &Slots::new());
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
