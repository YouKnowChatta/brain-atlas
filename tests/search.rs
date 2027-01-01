#![expect(
    clippy::single_range_in_vec_init,
    reason = "a line with one match holds a list of one range"
)]

use std::ops::Range;
use std::path::PathBuf;

use brain_atlas::search::{MatchedLine, Query, SearchIndex};
use brain_atlas::vault::{Kind, KindSet, Slots, Vault};

fn fixture() -> Vault {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/vault");
    Vault::load(&root, &Slots::new()).expect("fixture vault loads")
}

fn hit_paths(vault: &Vault, query: &str, kinds: KindSet) -> Vec<String> {
    let index = SearchIndex::new(vault);
    index
        .search(query, kinds)
        .iter()
        .map(|hit| vault.page(hit.page).rel_path.clone())
        .collect()
}

#[test]
fn title_hit_outranks_body_hit() {
    let vault = fixture();
    // "Tailscale" is in the delta decision's title and only in the gamma page's body.
    assert_eq!(
        hit_paths(&vault, "tailscale", KindSet::ALL),
        ["decisions/delta", "system/gamma"]
    );
}

#[test]
fn tokens_are_anded_and_case_insensitive() {
    let vault = fixture();
    assert_eq!(
        hit_paths(&vault, "GAMMA tailscale", KindSet::ALL),
        ["system/gamma"]
    );
}

fn system(vault: &Vault) -> Kind {
    vault.page_by_path("system/gamma").unwrap().kind
}

#[test]
fn kind_filter_limits_hits() {
    let vault = fixture();
    assert_eq!(
        hit_paths(&vault, "tailscale", KindSet::only(system(&vault))),
        ["system/gamma"]
    );
}

#[test]
fn empty_query_with_kind_filter_lists_that_kind_by_title() {
    let vault = fixture();
    // Titles "Epsilon" and "Gamma network", in that order.
    assert_eq!(
        hit_paths(&vault, "", KindSet::only(system(&vault))),
        ["system/epsilon", "system/gamma"]
    );
    assert!(hit_paths(&vault, "  ", KindSet::ALL).is_empty());
}

#[test]
fn typo_matches_title_as_subsequence() {
    let vault = fixture();
    assert_eq!(hit_paths(&vault, "gama", KindSet::ALL), ["system/gamma"]);
}

#[test]
fn typo_match_ranks_below_a_real_hit() {
    let vault = fixture();
    // "epslon" is written verbatim in the old page's body; "Epsilon" only matches by subsequence.
    assert_eq!(
        hit_paths(&vault, "epslon", KindSet::ALL),
        ["archive/old", "system/epsilon"]
    );
}

fn line(text: &str, matches: &[Range<usize>]) -> MatchedLine {
    MatchedLine {
        text: text.to_string(),
        matches: matches.to_vec(),
    }
}

#[test]
fn hit_carries_its_first_matching_body_line() {
    let vault = fixture();
    let hits = SearchIndex::new(&vault).search("tailscale", KindSet::ALL);
    let line_of = |path: &str| {
        hits.iter()
            .find(|hit| vault.page(hit.page).rel_path == path)
            .unwrap()
            .line
            .clone()
    };
    // Backticks around the address are dropped; "tailscale" is bytes 13..22.
    assert_eq!(
        line_of("system/gamma"),
        Some(line("Reached over tailscale at 100.64.0.7.", &[13..22]))
    );
    // Delta has the word only in its title heading, which is not a fact line.
    assert_eq!(line_of("decisions/delta"), None);
}

#[test]
fn every_query_word_is_marked_in_the_line() {
    let vault = fixture();
    let hits = SearchIndex::new(&vault).search("gamma box", KindSet::ALL);
    assert_eq!(hits.len(), 1);
    assert_eq!(
        hits[0].line,
        Some(line(
            "Runs on system/gamma, which is also the gamma box.",
            &[15..20, 40..45, 46..49]
        ))
    );
}

#[test]
fn preview_prefers_the_line_with_the_most_distinct_query_words() {
    let vault = fixture();
    let index = SearchIndex::new(&vault);
    let query = "alpha ALPHA gamma box";
    let hits = index.search(query, KindSet::ALL);
    let once = index.search("alpha gamma box", KindSet::ALL);
    assert!(hits[0].score > once[0].score);
    assert_eq!(hits[0].line, once[0].line);

    let preview = line(
        "Runs on system/gamma, which is also the gamma box.",
        &[15..20, 40..45, 46..49],
    );
    assert_eq!(hits[0].line.as_ref(), Some(&preview));
    assert_eq!(
        Query::new(query).matching_lines(&vault.page(hits[0].page).body),
        vec![
            line("Answers: what alpha is and how it links.", &[14..19]),
            preview,
            line("Self reference alpha is dropped.", &[15..20]),
        ]
    );
}

#[test]
fn preview_counts_overlapping_words_even_when_highlights_merge() {
    let vault = fixture();
    let hits = SearchIndex::new(&vault).search("alpha sys system", KindSet::ALL);
    assert_eq!(
        hits[0].line,
        Some(line(
            "Runs on system/gamma, which is also the gamma box.",
            &[8..14]
        ))
    );
}

#[test]
fn preview_keeps_the_first_line_when_a_later_one_repeats_a_word() {
    let vault = fixture();
    let hits = SearchIndex::new(&vault).search("alpha gamma", KindSet::ALL);
    assert_eq!(
        hits[0].line,
        Some(line("Answers: what alpha is and how it links.", &[14..19]))
    );
}

#[test]
fn preview_limit_follows_rank_without_losing_scores_or_lower_hits() {
    let vault = fixture();
    let index = SearchIndex::new(&vault);
    let hits = index.search_with_line_limit("gamma", KindSet::ALL, 2);
    let ranked: Vec<_> = hits
        .iter()
        .map(|hit| (vault.page(hit.page).rel_path.as_str(), hit.score))
        .collect();
    assert_eq!(
        ranked,
        [
            ("system/gamma", 126),
            ("projects/alpha", 23),
            ("archive/old", 21)
        ]
    );
    assert_eq!(hits[0].line, None);
    assert_eq!(
        hits[1].line,
        Some(line(
            "Runs on system/gamma, which is also the gamma box.",
            &[15..20, 40..45]
        ))
    );
    assert_eq!(hits[2].line, None);
    assert_eq!(
        index.search("gamma", KindSet::ALL)[2].line,
        Some(line(
            "Replaced by Gamma. A misspelled epslon lives here.",
            &[12..17]
        ))
    );
}

#[test]
fn matching_lines_lists_every_body_line_with_a_query_word() {
    let vault = fixture();
    let alpha = vault.page_by_path("projects/alpha").unwrap();
    // The `# Alpha project` heading is skipped; `[[alpha]]` reads as `alpha`.
    assert_eq!(
        Query::new("ALPHA").matching_lines(&alpha.body),
        vec![
            line("Answers: what alpha is and how it links.", &[14..19]),
            line("Self reference alpha is dropped.", &[15..20]),
        ]
    );
}

#[test]
fn ranges_mark_query_words_in_any_text() {
    assert_eq!(
        Query::new("tailscale adopt").ranges("Delta decision: adopt Tailscale"),
        vec![16..21, 22..31]
    );
    assert!(Query::new("  ").ranges("anything").is_empty());
}

#[test]
fn a_late_first_match_is_brought_into_view() {
    let text = format!("{}needle end", "aaaa ".repeat(30));
    let late = line(&text, &[150..156]);
    let shown = late.from_first_match(40);
    // The cut starts on the word 40 characters before the match; "… " is 4 bytes.
    assert_eq!(shown.text, format!("… {}needle end", "aaaa ".repeat(8)));
    assert_eq!(shown.matches, vec![44..50]);

    let early = line("needle at the start", &[0..6]);
    assert_eq!(early.from_first_match(40), early);
}
