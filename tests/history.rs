use brain_atlas::history::History;

fn visited(pages: &[&str]) -> History {
    let mut history = History::default();
    for page in pages {
        history.visit(page);
    }
    history
}

fn all(_: &str) -> bool {
    true
}

#[test]
fn back_and_forward_walk_the_visits_without_recording_themselves() {
    let mut history = visited(&["a", "b", "c"]);
    assert_eq!(history.back(all).as_deref(), Some("b"));
    assert_eq!(history.back(all).as_deref(), Some("a"));
    assert_eq!(history.back(all), None);
    assert_eq!(history.forward(all).as_deref(), Some("b"));
    assert_eq!(history.forward(all).as_deref(), Some("c"));
    assert_eq!(history.forward(all), None);
    assert_eq!(history.back(all).as_deref(), Some("b"));
}

#[test]
fn a_new_visit_clears_the_forward_stack() {
    let mut history = visited(&["a", "b", "c"]);
    assert_eq!(history.back(all).as_deref(), Some("b"));
    history.visit("d");
    assert_eq!(history.forward(all), None);
    assert_eq!(history.back(all).as_deref(), Some("b"));
    assert_eq!(history.back(all).as_deref(), Some("a"));
}

#[test]
fn opening_the_current_page_again_records_nothing() {
    let mut history = visited(&["a", "b", "b"]);
    assert_eq!(history.back(all).as_deref(), Some("a"));
    assert_eq!(history.back(all), None);

    // Nor does it clear the way forward.
    history.visit("a");
    assert_eq!(history.forward(all).as_deref(), Some("b"));
}

#[test]
fn pages_gone_after_a_reload_are_skipped_both_ways() {
    let mut history = visited(&["a", "b", "c", "d"]);
    let exists = |page: &str| page != "b" && page != "c";
    assert_eq!(history.back(exists).as_deref(), Some("a"));
    assert_eq!(history.forward(exists).as_deref(), Some("d"));

    let mut history = visited(&["a", "b", "c"]);
    assert_eq!(history.back(all).as_deref(), Some("b"));
    assert_eq!(history.back(all).as_deref(), Some("a"));
    assert_eq!(history.forward(|page| page != "b").as_deref(), Some("c"));
}

#[test]
fn visited_lists_every_page_opened_most_recent_first() {
    let mut history = visited(&["a", "b", "c"]);
    assert_eq!(history.back(all).as_deref(), Some("b"));
    history.visit("d");
    // c left the forward stack but was still opened this session.
    assert_eq!(history.visited(), ["d", "b", "c", "a"]);
    history.visit("a");
    assert_eq!(history.visited(), ["a", "d", "b", "c"]);
}
