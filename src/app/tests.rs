//! Input and live-reload tests. Each one drives the real `AtlasApp` through egui_kittest's
//! headless harness: no window, no GPU, no desktop input. Expected values are read off the
//! fixture vault in `tests/fixtures/vault/` by hand.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Color32, Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, OutputCommand,
    PointerButton, Pos2, Shape, TouchPhase, Vec2, ViewportId, accesskit::Role, accesskit::Toggled,
    epaint, vec2,
};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

use super::overlay::{DIM, KEYS, Overlay, Stop};
use super::{AtlasApp, StartOptions};
use crate::vault::{Slots, Vault};

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/vault");

fn atlas(vault_dir: &Path, select: Option<&str>) -> Harness<'static, AtlasApp> {
    let options = StartOptions {
        select: select.map(str::to_string),
        query: None,
        screenshot: None,
    };
    build(vault_dir, options, None, None)
}

/// The atlas with the tour on offer: `tour_done` is where it records that it was seen. With
/// `views`, it keeps the vault's view in that folder.
fn build(
    vault_dir: &Path,
    options: StartOptions,
    tour_done: Option<&Path>,
    views: Option<&Path>,
) -> Harness<'static, AtlasApp> {
    let opened = super::open(vault_dir, views).expect("vault loads");
    build_opened(opened, options, tour_done)
}

fn build_opened(
    opened: super::Opened,
    options: StartOptions,
    tour_done: Option<&Path>,
) -> Harness<'static, AtlasApp> {
    let tour_done = tour_done.map(Path::to_path_buf);
    Harness::builder()
        .with_size(vec2(1600.0, 1000.0))
        // A reheated layout cools over about a hundred frames.
        .with_max_steps(400)
        .build_eframe(move |cc| {
            AtlasApp::new(&cc.egui_ctx, opened, options, Arc::default(), tour_done)
        })
}

/// The atlas keeping its view of `vault_dir` in `views`.
fn kept(vault_dir: &Path, views: &Path) -> Harness<'static, AtlasApp> {
    build(vault_dir, StartOptions::default(), None, Some(views))
}

/// The one view file in `views`.
fn view_file(views: &Path) -> PathBuf {
    let files: Vec<PathBuf> = fs::read_dir(views)
        .expect("views folder")
        .map(|entry| entry.expect("dir entry").path())
        .collect();
    assert_eq!(files.len(), 1, "{files:?}");
    files[0].clone()
}

/// A fresh copy of the fixture vault that a test may change.
fn vault_copy(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("brain-atlas-test-{name}-{}", std::process::id()));
    if dir.exists() {
        fs::remove_dir_all(&dir).expect("clear old copy");
    }
    copy_dir(Path::new(FIXTURE), &dir);
    dir
}

/// Best effort: the app's watcher thread outlives the harness and may be scanning the copy.
fn remove_copy(dir: &Path) {
    let _ = fs::remove_dir_all(dir);
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("create dir");
    for entry in fs::read_dir(from).expect("read dir") {
        let entry = entry.expect("dir entry");
        let target = to.join(entry.file_name());
        if entry.file_type().expect("file type").is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), &target).expect("copy file");
        }
    }
}

/// One frame that sees all of `events`, the way a real frame sees every event since the last.
fn frame(harness: &mut Harness<'_, AtlasApp>, events: Vec<Event>) {
    harness.input_mut().events.extend(events);
    harness.step();
}

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

fn key(key: Key, pressed: bool) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

/// Move, press, release at `pos`, one frame each. Returns every platform command those
/// frames produced.
fn click_at(harness: &mut Harness<'_, AtlasApp>, pos: Pos2) -> Vec<OutputCommand> {
    let mut commands = Vec::new();
    for event in [
        Event::PointerMoved(pos),
        button(pos, true),
        button(pos, false),
    ] {
        frame(harness, vec![event]);
        commands.extend(harness.output().platform_output.commands.iter().cloned());
    }
    harness.run();
    commands
}

/// Press at `from`, move to `to` in `steps` frames, release.
fn drag(harness: &mut Harness<'_, AtlasApp>, from: Pos2, to: Pos2, steps: usize) {
    frame(harness, vec![Event::PointerMoved(from)]);
    frame(harness, vec![button(from, true)]);
    for i in 1..=steps {
        let at = from + (to - from) * (i as f32 / steps as f32);
        frame(harness, vec![Event::PointerMoved(at)]);
    }
    frame(harness, vec![button(to, false)]);
}

fn press(harness: &mut Harness<'_, AtlasApp>, key_pressed: Key) {
    harness.key_press(key_pressed);
    harness.run();
}

fn type_text(harness: &mut Harness<'_, AtlasApp>, text: &str) {
    harness.event(Event::Text(text.to_string()));
    harness.run();
}

/// Whether a plain text label with exactly `text` is on screen.
fn shows(harness: &Harness<'_, AtlasApp>, text: &str) -> bool {
    label_rect(harness, text).is_some()
}

fn label_rect(harness: &Harness<'_, AtlasApp>, text: &str) -> Option<egui::Rect> {
    harness
        .query_all_by_value(text)
        .find(|node| node.accesskit_node().role() == Role::Label)
        .map(|node| node.rect())
}

fn search_box_value(harness: &Harness<'_, AtlasApp>) -> String {
    harness
        .get_by_role(Role::TextInput)
        .value()
        .unwrap_or_default()
}

fn search_box_focused(harness: &Harness<'_, AtlasApp>) -> bool {
    harness.get_by_role(Role::TextInput).is_focused()
}

/// Titles of the search result rows, top to bottom.
fn result_titles(harness: &Harness<'_, AtlasApp>) -> Vec<String> {
    harness
        .query_all_by_role(Role::ListBoxOption)
        .map(|node| node.accesskit_node().label().unwrap_or_default())
        .collect()
}

fn highlighted_result(harness: &Harness<'_, AtlasApp>) -> Option<String> {
    harness
        .query_all_by_role(Role::ListBoxOption)
        .find(|node| node.accesskit_node().toggled() == Some(Toggled::True))
        .and_then(|node| node.accesskit_node().label())
}

fn toggled(harness: &Harness<'_, AtlasApp>, role: Role) -> Vec<(String, bool)> {
    harness
        .query_all_by_role(role)
        .map(|node| {
            let node = node.accesskit_node();
            (
                node.label().unwrap_or_default(),
                node.toggled() == Some(Toggled::True),
            )
        })
        .collect()
}

/// Where the page's node is drawn now.
fn node_on_screen(app: &AtlasApp, rel_path: &str) -> Pos2 {
    let id = app.vault.page_by_path(rel_path).expect("page exists").id;
    let slot = app.graph.slot[id.index()].expect("page is in the graph");
    app.camera.to_screen(app.canvas, app.graph.pos(slot))
}

fn world_position(app: &AtlasApp, rel_path: &str) -> [f32; 2] {
    let id = app.vault.page_by_path(rel_path).expect("page exists").id;
    let slot = app.graph.slot[id.index()].expect("page is in the graph");
    app.graph.layout.position(slot)
}

fn graph_paths(app: &AtlasApp) -> Vec<String> {
    let mut paths: Vec<String> = app
        .graph
        .nodes
        .iter()
        .map(|&id| app.vault.page(id).rel_path.clone())
        .collect();
    paths.sort();
    paths
}

/// A canvas point at least 60 px from every node.
fn empty_canvas_point(app: &AtlasApp) -> Pos2 {
    let candidates = [
        app.canvas.left_top() + vec2(40.0, 40.0),
        app.canvas.right_top() + vec2(-40.0, 40.0),
        app.canvas.right_bottom() + vec2(-40.0, -40.0),
    ];
    *candidates
        .iter()
        .find(|&&point| {
            app.graph
                .nodes
                .iter()
                .all(|&id| node_on_screen(app, &app.vault.page(id).rel_path).distance(point) > 60.0)
        })
        .expect("a corner of the canvas is empty")
}

/// Line segments painted on the graph canvas with the 1 px stroke of an unhighlighted edge.
fn painted_edges(harness: &Harness<'_, AtlasApp>) -> usize {
    let canvas = harness.state().canvas;
    harness
        .output()
        .shapes
        .iter()
        .filter(|clipped| clipped.clip_rect == canvas)
        .filter(|clipped| matches!(&clipped.shape, Shape::LineSegment { stroke, .. } if stroke.width == 1.0))
        .count()
}

fn repaint_delay(harness: &Harness<'_, AtlasApp>) -> Duration {
    harness.output().viewport_output[&ViewportId::ROOT].repaint_delay
}

/// Every piece of text painted on the graph canvas this frame.
fn canvas_texts(harness: &Harness<'_, AtlasApp>) -> Vec<String> {
    let canvas = harness.state().canvas;
    harness
        .output()
        .shapes
        .iter()
        .filter(|clipped| clipped.clip_rect == canvas)
        .filter_map(|clipped| match &clipped.shape {
            Shape::Text(text) => Some(text.galley.text().to_string()),
            _ => None,
        })
        .collect()
}

/// The painted text shape whose text is exactly `text` and whose origin lies in `within`.
fn text_shape(
    harness: &Harness<'_, AtlasApp>,
    text: &str,
    within: egui::Rect,
) -> Option<epaint::ClippedShape> {
    harness
        .output()
        .shapes
        .iter()
        .find(|clipped| {
            matches!(&clipped.shape, Shape::Text(shape)
                if shape.galley.text() == text && within.contains(shape.pos))
        })
        .cloned()
}

/// The colour the renderer gives the glyphs of a text shape: tessellate it the way the frame
/// would be and read back the vertex colours.
fn glyph_color(harness: &Harness<'_, AtlasApp>, shape: epaint::ClippedShape) -> Color32 {
    let primitives = harness.ctx.tessellate(vec![shape], 1.0);
    let mut colors: Vec<Color32> = primitives
        .iter()
        .flat_map(|primitive| match &primitive.primitive {
            epaint::Primitive::Mesh(mesh) => mesh.vertices.clone(),
            _ => Vec::new(),
        })
        .map(|vertex| vertex.color)
        .collect();
    colors.dedup();
    assert_eq!(colors.len(), 1, "glyph colours {colors:?}");
    colors[0]
}

fn painted_color(harness: &Harness<'_, AtlasApp>, text: &str, within: egui::Rect) -> Color32 {
    let shape = text_shape(harness, text, within)
        .unwrap_or_else(|| panic!("no text {text:?} painted in {within:?}"));
    glyph_color(harness, shape)
}

/// Text of every plain label on screen.
fn label_values(harness: &Harness<'_, AtlasApp>) -> Vec<String> {
    harness
        .query_all_by_role(Role::Label)
        .filter_map(|node| node.value())
        .collect()
}

#[test]
fn fallback_fonts_draw_arrows_and_the_code_copy_icon() {
    let harness = atlas(Path::new(FIXTURE), Some("system/gamma"));
    assert!(
        harness
            .ctx
            .fonts_mut(|fonts| fonts.has_glyphs(&egui::FontId::proportional(14.0), "←→↔✓🗐"))
    );
}

#[test]
fn detail_panel_opens_about_600_px_wide() {
    let harness = atlas(Path::new(FIXTURE), None);
    // The window is 1600 px wide and the canvas takes what the panel leaves.
    let panel = 1600.0 - harness.state().canvas.right();
    assert!((595.0..=605.0).contains(&panel), "panel is {panel} px wide");
}

#[test]
fn canvas_paints_no_kind_legend() {
    let harness = atlas(Path::new(FIXTURE), None);
    let texts = canvas_texts(&harness);
    assert!(texts.iter().any(|text| text == "alpha"), "{texts:?}");
    for kind in CHIPS {
        assert!(
            !texts.iter().any(|text| text == kind),
            "legend entry {kind} painted: {texts:?}"
        );
    }
}

#[test]
fn panel_with_nothing_selected_has_no_overview() {
    let harness = atlas(Path::new(FIXTURE), None);
    for gone in ["Brain overview", "Orphans", "KINDS", "KEYS"] {
        assert!(!shows(&harness, gone), "{gone} still shown");
    }
}

#[test]
fn status_bar_shows_no_load_clock() {
    let harness = atlas(Path::new(FIXTURE), None);
    let labels = label_values(&harness);
    assert!(labels.iter().any(|label| label == "7 pages"), "{labels:?}");
    assert!(
        !labels.iter().any(|label| label.starts_with("loaded")),
        "{labels:?}"
    );
}

#[test]
fn ctrl_k_focuses_search() {
    let mut harness = atlas(Path::new(FIXTURE), None);
    assert!(!search_box_focused(&harness));

    harness.key_press_modifiers(Modifiers::COMMAND, Key::K);
    harness.run();

    assert!(search_box_focused(&harness));
    assert_eq!(search_box_value(&harness), "");
}

#[test]
fn slash_focuses_search_without_typing_a_slash() {
    let mut harness = atlas(Path::new(FIXTURE), None);

    // A real key press delivers the key and its text in the same frame.
    frame(
        &mut harness,
        vec![key(Key::Slash, true), Event::Text("/".into())],
    );
    frame(&mut harness, vec![key(Key::Slash, false)]);
    harness.run();

    assert!(search_box_focused(&harness));
    assert_eq!(search_box_value(&harness), "");

    // Once the box has focus, `/` is ordinary text.
    frame(
        &mut harness,
        vec![key(Key::Slash, true), Event::Text("/".into())],
    );
    harness.run();
    assert_eq!(search_box_value(&harness), "/");
}

#[test]
fn query_lists_ranked_hits_and_down_enter_opens_one() {
    let mut harness = atlas(Path::new(FIXTURE), None);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::K);
    harness.run();
    type_text(&mut harness, "gamma");

    // gamma: title prefix. alpha: three body mentions. old: one body mention.
    assert_eq!(
        result_titles(&harness),
        ["Gamma network", "Alpha project", "Old network notes"]
    );
    assert_eq!(
        highlighted_result(&harness).as_deref(),
        Some("Gamma network")
    );

    press(&mut harness, Key::ArrowDown);
    assert_eq!(
        highlighted_result(&harness).as_deref(),
        Some("Alpha project")
    );

    press(&mut harness, Key::Enter);
    assert!(shows(&harness, "Alpha project"));
    assert!(shows(&harness, "projects/alpha"));
    assert!(result_titles(&harness).is_empty(), "results close on Enter");
}

#[test]
fn escape_clears_query_then_selection() {
    let mut harness = atlas(Path::new(FIXTURE), None);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::K);
    harness.run();
    type_text(&mut harness, "gamma");
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::Enter);
    assert!(shows(&harness, "projects/alpha"));
    assert_eq!(search_box_value(&harness), "gamma");

    press(&mut harness, Key::Escape);
    assert_eq!(search_box_value(&harness), "");
    assert!(
        shows(&harness, "projects/alpha"),
        "first Esc keeps the selection"
    );

    press(&mut harness, Key::Escape);
    assert!(!shows(&harness, "projects/alpha"));
    assert!(!shows(&harness, "Alpha project"));
}

/// Click the label in the status bar that reads `count`, such as "1 unresolved".
fn click_count(harness: &mut Harness<'_, AtlasApp>, count: &str) {
    harness
        .query_all_by_value(count)
        .find(|node| node.accesskit_node().role() == Role::Label)
        .expect("the status bar shows the count")
        .click();
    harness.run();
}

/// The fixture's one broken link, as its row in the list reads.
const BROKEN_ROW: &str = "projects/alpha → nowhere";

#[test]
fn the_unresolved_count_lists_the_broken_links_and_a_row_flies_to_its_page() {
    let mut harness = atlas(Path::new(FIXTURE), None);
    assert!(shows(&harness, "RECENTLY UPDATED"));

    click_count(&mut harness, "1 unresolved");
    assert!(shows(&harness, "UNRESOLVED LINKS  1"));
    assert!(!shows(&harness, "RECENTLY UPDATED"));
    let row = harness.get_by_role_and_label(Role::Link, BROKEN_ROW).rect();

    // Pan far away, so opening the page has to bring it into view.
    let app = harness.state_mut();
    app.camera.flight = None;
    app.camera.view.center += vec2(5000.0, 0.0);
    harness.run();
    click_at(&mut harness, row.center());
    assert_eq!(open_page(&harness).as_deref(), Some("projects/alpha"));
    assert!(
        harness
            .state()
            .canvas
            .contains(node_on_screen(harness.state(), "projects/alpha"))
    );
}

#[test]
fn with_a_page_open_the_count_shows_the_broken_links_in_its_place() {
    let mut harness = atlas(Path::new(FIXTURE), Some("system/gamma"));
    click_count(&mut harness, "1 unresolved");
    assert_eq!(open_page(&harness), None);
    assert!(shows(&harness, "UNRESOLVED LINKS  1"));
}

#[test]
fn the_broken_links_close_on_the_count_on_close_and_on_esc_after_search_and_selection() {
    let mut harness = atlas(Path::new(FIXTURE), None);
    click_count(&mut harness, "1 unresolved");
    click_count(&mut harness, "1 unresolved");
    assert!(shows(&harness, "RECENTLY UPDATED"));

    click_count(&mut harness, "1 unresolved");
    harness.get_by_label("Close").click();
    harness.run();
    assert!(shows(&harness, "RECENTLY UPDATED"));

    click_count(&mut harness, "1 unresolved");
    let row = harness.get_by_role_and_label(Role::Link, BROKEN_ROW).rect();
    click_at(&mut harness, row.center());
    search_for(&mut harness, "gamma");
    press(&mut harness, Key::Escape);
    assert_eq!(search_box_value(&harness), "");
    assert_eq!(open_page(&harness).as_deref(), Some("projects/alpha"));
    press(&mut harness, Key::Escape);
    assert_eq!(open_page(&harness), None);
    assert!(shows(&harness, "UNRESOLVED LINKS  1"));
    press(&mut harness, Key::Escape);
    assert!(shows(&harness, "RECENTLY UPDATED"));
}

#[test]
fn with_no_broken_link_the_count_opens_nothing() {
    let dir = vault_copy("no-broken-links");
    // Without its link to `nowhere`; beta still links here by the alias.
    fs::write(
        dir.join("projects/alpha.md"),
        "---\naliases: [first-letter]\n---\n# Alpha project\n",
    )
    .expect("write alpha");
    let mut harness = atlas(&dir, None);
    click_count(&mut harness, "0 unresolved");
    assert!(shows(&harness, "RECENTLY UPDATED"));
    assert!(!shows(&harness, "UNRESOLVED LINKS  0"));
    drop(harness);
    remove_copy(&dir);
}

/// The fixture's kind chips: its top-level folders by name, then the fixed kinds that have a
/// page. No page is Other, so it has no chip.
const CHIPS: [&str; 7] = [
    "archive",
    "decisions",
    "prefs",
    "projects",
    "system",
    "Meta",
    "Missing",
];

#[test]
fn clear_search_keeps_the_current_note_and_folder_filters() {
    let mut harness = atlas(Path::new(FIXTURE), Some("system/gamma"));
    harness
        .get_by_role_and_label(Role::CheckBox, "archive")
        .click();
    harness.run();
    harness.key_press_modifiers(Modifiers::COMMAND, Key::F);
    harness.run();
    assert!(search_box_focused(&harness));
    let filters = harness
        .get_by_role_and_label(Role::CheckBox, "archive")
        .rect();
    type_text(&mut harness, "gamma");
    assert_eq!(
        harness
            .get_by_role_and_label(Role::CheckBox, "archive")
            .rect(),
        filters
    );
    assert_eq!(result_titles(&harness), ["Gamma network", "Alpha project"]);
    harness.get_by_label("Clear").click();
    harness.run();
    assert_eq!(search_box_value(&harness), "");
    assert!(result_titles(&harness).is_empty());
    assert_eq!(open_page(&harness).as_deref(), Some("system/gamma"));
    assert!(!graph_paths(harness.state()).contains(&"archive/old".into()));
}

#[test]
fn each_note_keeps_its_own_reading_position() {
    let dir = vault_copy("reading-position");
    for (name, title) in [("one", "First long note"), ("two", "Second long note")] {
        fs::write(
            dir.join(format!("{name}.md")),
            format!("# {title}\n\n{}", "A paragraph.\n\n".repeat(120)),
        )
        .unwrap();
    }
    let mut harness = atlas(&dir, Some("one"));
    let start = label_rect(&harness, "First long note").unwrap();
    frame(&mut harness, vec![Event::PointerMoved(start.center())]);
    frame(
        &mut harness,
        vec![Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(0.0, -64.0),
            phase: TouchPhase::Move,
            source: MouseWheelSource::Wheel,
            modifiers: Modifiers::NONE,
        }],
    );
    harness.run();
    let scrolled = label_rect(&harness, "First long note").unwrap();
    assert!(scrolled.top() < start.top() - 20.0);
    open_hit(&mut harness, "second long");
    let next = label_rect(&harness, "Second long note").unwrap();
    assert!((next.top() - start.top()).abs() < 1.0);
    alt(&mut harness, Key::ArrowLeft);
    let restored = label_rect(&harness, "First long note").unwrap();
    assert!((restored.top() - scrolled.top()).abs() < 1.0);
    drop(harness);
    remove_copy(&dir);
}

#[test]
fn history_buttons_walk_pages_and_close_returns_to_the_list() {
    let mut harness = atlas(Path::new(FIXTURE), Some("projects/alpha"));
    let row = harness.get_by_role_and_label(Role::Link, "delta").rect();
    click_at(&mut harness, row.center());
    harness.get_by_label("← Back").click();
    harness.run();
    assert_eq!(open_page(&harness).as_deref(), Some("projects/alpha"));
    harness.get_by_label("Forward →").click();
    harness.run();
    assert_eq!(open_page(&harness).as_deref(), Some("decisions/delta"));
    harness.get_by_label("Close note").click();
    harness.run();
    assert_eq!(open_page(&harness), None);
    assert!(shows(&harness, "RECENTLY UPDATED"));
}

#[test]
fn shift_click_isolates_a_folder_and_show_all_keeps_the_query() {
    let mut harness = atlas(Path::new(FIXTURE), None);
    search_for(&mut harness, "gamma");
    let chip = harness
        .get_by_role_and_label(Role::CheckBox, "system")
        .rect()
        .center();
    frame(
        &mut harness,
        vec![Event::ModifiersChanged(Modifiers::SHIFT)],
    );
    click_at(&mut harness, chip);
    frame(&mut harness, vec![Event::ModifiersChanged(Modifiers::NONE)]);
    assert_eq!(
        graph_paths(harness.state()),
        ["system/epsilon", "system/gamma"]
    );
    assert_eq!(result_titles(&harness), ["Gamma network"]);
    harness.get_by_label("Show all").click();
    harness.run();
    assert_eq!(search_box_value(&harness), "gamma");
    assert_eq!(
        result_titles(&harness),
        ["Gamma network", "Alpha project", "Old network notes"]
    );
    assert_eq!(graph_paths(harness.state()).len(), 8);
    assert!(harness.query_by_label("Show all").is_none());
}

#[test]
fn minimum_window_keeps_all_folder_chips_away_from_the_index_switch() {
    let mut harness = atlas(Path::new(FIXTURE), None);
    harness.set_size(vec2(960.0, 600.0));
    harness.run();
    let switch = harness.get_by_role(Role::Switch).rect();
    assert!(switch.right() <= 960.0, "{switch:?}");
    let chips: Vec<_> = harness
        .query_all_by_role(Role::CheckBox)
        .map(|chip| chip.rect())
        .collect();
    assert_eq!(chips.len(), CHIPS.len());
    for rect in chips {
        assert!(
            rect.right() <= 960.0 && !rect.intersects(switch),
            "{rect:?}, {switch:?}"
        );
        assert!(rect.bottom() <= harness.state().canvas.top());
    }
    search_for(&mut harness, "e");
    let popup = harness
        .ctx
        .memory(|memory| memory.area_rect(egui::Id::unique("search-results")))
        .unwrap();
    let canvas = harness.state().canvas;
    assert!(
        popup.top() >= canvas.top() && popup.bottom() <= canvas.bottom(),
        "{popup:?}, {canvas:?}"
    );
    harness.get_by_role(Role::Switch).click();
    harness.run();
    assert!(harness.state().show_index_links);
    harness
        .get_by_role_and_label(Role::CheckBox, "Missing")
        .click();
    harness.run();
    assert!(!graph_paths(harness.state()).contains(&"nowhere".into()));
}

#[test]
fn minimum_window_keeps_the_tour_button_on_screen() {
    let mut harness = atlas(Path::new(FIXTURE), None);
    harness.set_size(vec2(960.0, 600.0));
    harness.run();
    press(&mut harness, Key::Questionmark);
    let tour = harness.get_by_label("Take the tour").rect();
    assert!(tour.bottom() <= 600.0, "{tour:?}");
}

#[test]
fn unlinked_rows_distinguish_pages_with_the_same_name_and_reveal_hidden_folders() {
    let dir = vault_copy("same-name");
    fs::write(dir.join("prefs/epsilon.md"), "# Epsilon\n").unwrap();
    let mut harness = atlas(&dir, None);
    harness
        .get_by_role_and_label(Role::CheckBox, "system")
        .click();
    harness.run();
    click_count(&mut harness, "3 unlinked");
    let rows: Vec<_> = harness
        .query_all_by_role(Role::Link)
        .filter_map(|node| node.accesskit_node().label())
        .collect();
    assert_eq!(rows, ["index", "prefs/epsilon", "system/epsilon"]);
    harness
        .get_by_role_and_label(Role::Link, "system/epsilon")
        .click();
    harness.run();
    assert_eq!(open_page(&harness).as_deref(), Some("system/epsilon"));
    assert!(graph_paths(harness.state()).contains(&"system/epsilon".into()));
    press(&mut harness, Key::Escape);
    assert!(
        harness
            .query_by_role_and_label(Role::Link, "prefs/epsilon")
            .is_some()
    );
    press(&mut harness, Key::Escape);
    assert!(shows(&harness, "RECENTLY UPDATED"));
    drop(harness);
    remove_copy(&dir);
}

#[test]
fn unlinked_list_toggles_and_yields_to_the_broken_links_list() {
    let mut harness = atlas(Path::new(FIXTURE), Some("projects/alpha"));
    click_count(&mut harness, "2 unlinked");
    assert_eq!(open_page(&harness), None);
    click_count(&mut harness, "1 unresolved");
    assert!(shows(&harness, "UNRESOLVED LINKS  1"));
    click_count(&mut harness, "2 unlinked");
    assert!(!shows(&harness, "UNRESOLVED LINKS  1"));
    harness.get_by_label("Close").click();
    harness.run();
    assert!(shows(&harness, "RECENTLY UPDATED"));
    click_count(&mut harness, "2 unlinked");
    click_count(&mut harness, "2 unlinked");
    assert!(shows(&harness, "RECENTLY UPDATED"));
}

#[test]
fn a_long_vault_path_keeps_the_status_controls_clickable() {
    let mut harness = atlas(Path::new(FIXTURE), None);
    harness.state_mut().vault.root = PathBuf::from("long-folder-name/".repeat(10));
    harness.set_size(vec2(960.0, 600.0));
    harness.run();
    harness
        .get_by_role_and_label(Role::CheckBox, "archive")
        .click();
    harness.run();
    click_count(&mut harness, "2 unlinked");
    assert!(shows(&harness, "UNLINKED PAGES  2"));
    harness.get_by_label("Show all").click();
    harness.run();
    assert_eq!(graph_paths(harness.state()).len(), 8);
    assert!(!harness.state().change_vault);
}

#[test]
fn unlinked_rows_paint_the_path_then_the_summary_in_the_narrowest_panel() {
    let dir = vault_copy("unlinked-twins");
    let twin = format!("# Twin\n\n{}\n", "The same long summary. ".repeat(8));
    for folder in ["archive", "system"] {
        fs::write(dir.join(folder).join("twin.md"), &twin).expect("write twin");
    }
    let mut harness = atlas(&dir, None);
    harness.set_size(vec2(960.0, 600.0));
    harness.run();
    // Less than the panel allows, so it takes its smallest width.
    harness.get_by_role(Role::Splitter).set_value_accesskit(0.0);
    harness.run();
    let panel = 960.0 - harness.state().canvas.right();
    assert!((315.0..=325.0).contains(&panel), "panel is {panel} px wide");

    click_count(&mut harness, "4 unlinked");
    let heading = label_rect(&harness, "UNLINKED PAGES  4").expect("heading");
    let close = harness.get_by_label("Close").rect();
    assert!(heading.right() < close.left(), "{heading:?} {close:?}");
    assert!(close.right() <= 960.0, "{close:?}");
    for path in ["archive/twin", "system/twin"] {
        let row = harness.get_by_role_and_label(Role::Link, path).rect();
        let texts = texts_in(&harness, row);
        assert_eq!(texts.len(), 1);
        assert!(texts[0].elided);
        let text = shown(&texts[0]);
        assert!(text.starts_with(&format!("{path}   The same")), "{text}");
    }
    drop(harness);
    remove_copy(&dir);
}

#[test]
fn the_unlinked_list_opens_at_its_top_when_the_recent_list_is_scrolled() {
    let dir = vault_copy("unlinked-scroll");
    for i in 0..60 {
        let note = dir.join(format!("note-{i}.md"));
        fs::write(note, "---\nupdated: 2026-01-01\n---\n").expect("write note");
    }
    let mut harness = atlas(&dir, None);
    let recent = label_rect(&harness, "RECENTLY UPDATED").expect("heading");
    frame(&mut harness, vec![Event::PointerMoved(recent.center())]);
    frame(
        &mut harness,
        vec![Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(0.0, -400.0),
            phase: TouchPhase::Move,
            source: MouseWheelSource::Wheel,
            modifiers: Modifiers::NONE,
        }],
    );
    harness.run();
    let scrolled = label_rect(&harness, "RECENTLY UPDATED").expect("heading");
    assert!(scrolled.top() < recent.top() - 100.0, "{scrolled:?}");

    // 60 notes, the index and epsilon. The Close button makes this heading's row a little taller.
    click_count(&mut harness, "62 unlinked");
    let unlinked = label_rect(&harness, "UNLINKED PAGES  62").expect("heading");
    assert!((unlinked.top() - recent.top()).abs() < 10.0, "{unlinked:?}");
    drop(harness);
    remove_copy(&dir);
}

#[test]
fn unlinked_count_tracks_new_links_when_the_vault_is_reloaded() {
    let dir = vault_copy("unlinked-count");
    let mut harness = atlas(&dir, None);
    assert!(shows(&harness, "2 unlinked"));
    fs::write(dir.join("extra.md"), "[[system/epsilon]]").expect("link the isolated note");
    let updated = Vault::load(&dir, &Slots::new()).unwrap();
    harness.state_mut().apply_vault(updated);
    harness.run();
    assert!(shows(&harness, "1 unlinked"));
    click_count(&mut harness, "1 unlinked");
    assert!(
        harness
            .query_by_role_and_label(Role::Link, "system/epsilon")
            .is_none()
    );
    assert!(
        harness
            .query_by_role_and_label(Role::Link, "index")
            .is_some()
    );
    press(&mut harness, Key::Escape);
    fs::write(dir.join("extra.md"), "[[system/epsilon]] [[index]]").unwrap();
    harness
        .state_mut()
        .apply_vault(Vault::load(&dir, &Slots::new()).unwrap());
    harness.run();
    click_count(&mut harness, "0 unlinked");
    assert!(shows(&harness, "RECENTLY UPDATED"));
    drop(harness);
    remove_copy(&dir);
}

#[test]
fn kind_chip_hides_and_restores_a_kind_in_graph_and_search() {
    let mut harness = atlas(Path::new(FIXTURE), None);
    assert_eq!(
        toggled(&harness, Role::CheckBox),
        CHIPS.map(|chip| (chip.to_string(), true))
    );
    let all = [
        "archive/old",
        "decisions/delta",
        "index",
        "nowhere",
        "prefs/beta",
        "projects/alpha",
        "system/epsilon",
        "system/gamma",
    ];
    assert_eq!(graph_paths(harness.state()), all);

    harness
        .get_by_role_and_label(Role::CheckBox, "system")
        .click();
    harness.run();
    assert_eq!(
        graph_paths(harness.state()),
        [
            "archive/old",
            "decisions/delta",
            "index",
            "nowhere",
            "prefs/beta",
            "projects/alpha",
        ]
    );
    assert!(shows(&harness, "showing 6 of 8"));
    harness.key_press_modifiers(Modifiers::COMMAND, Key::K);
    harness.run();
    type_text(&mut harness, "gamma");
    assert_eq!(
        result_titles(&harness),
        ["Alpha project", "Old network notes"]
    );

    harness
        .get_by_role_and_label(Role::CheckBox, "system")
        .click();
    harness.run();
    assert_eq!(graph_paths(harness.state()), all);
    assert!(!shows(&harness, "showing 6 of 8"));
    assert_eq!(
        result_titles(&harness),
        ["Gamma network", "Alpha project", "Old network notes"]
    );
}

#[test]
fn clicking_a_node_selects_and_empty_canvas_deselects() {
    let mut harness = atlas(Path::new(FIXTURE), None);
    assert!(!shows(&harness, "projects/alpha"));

    let alpha = node_on_screen(harness.state(), "projects/alpha");
    click_at(&mut harness, alpha);
    assert!(shows(&harness, "Alpha project"));
    assert!(shows(&harness, "projects/alpha"));

    let empty = empty_canvas_point(harness.state());
    click_at(&mut harness, empty);
    assert!(!shows(&harness, "projects/alpha"));
    assert!(!shows(&harness, "Alpha project"));
}

#[test]
fn wikilink_in_page_body_navigates_inside_the_app() {
    for link in ["system/gamma", "the gamma box"] {
        let mut harness = atlas(Path::new(FIXTURE), Some("projects/alpha"));
        let target = harness
            .get_by_role_and_label(Role::Link, link)
            .rect()
            .center();

        let commands = click_at(&mut harness, target);

        assert!(shows(&harness, "Gamma network"), "after clicking {link}");
        assert!(!shows(&harness, "projects/alpha"));
        assert!(
            !commands
                .iter()
                .any(|command| matches!(command, OutputCommand::OpenUrl(_))),
            "clicking {link} asked to open a URL: {commands:?}"
        );
    }
}

#[test]
fn links_out_and_backlinks_entries_navigate() {
    let mut harness = atlas(Path::new(FIXTURE), Some("projects/alpha"));
    // Out: gamma, beta, delta, nowhere. In: index (an index link), beta.
    let links_out = label_rect(&harness, "LINKS OUT  4")
        .expect("heading")
        .center()
        .y;
    let backlinks = label_rect(&harness, "BACKLINKS  2")
        .expect("heading")
        .center()
        .y;
    let delta_row = harness.get_by_role_and_label(Role::Link, "delta").rect();
    let index_row = harness.get_by_role_and_label(Role::Link, "index").rect();
    assert!(links_out < delta_row.center().y && delta_row.center().y < backlinks);
    assert!(backlinks < index_row.center().y);

    click_at(&mut harness, delta_row.center());
    assert!(shows(&harness, "Delta decision: adopt Tailscale"));
    assert!(shows(&harness, "decisions/delta"));

    let mut harness = atlas(Path::new(FIXTURE), Some("projects/alpha"));
    let index_row = harness.get_by_role_and_label(Role::Link, "index").rect();
    click_at(&mut harness, index_row.center());
    assert!(shows(&harness, "Fixture index"));
    assert!(!shows(&harness, "projects/alpha"));
}

/// Painted text shapes whose origin lies in `within`, with the galley of each.
fn texts_in(harness: &Harness<'_, AtlasApp>, within: egui::Rect) -> Vec<Arc<egui::Galley>> {
    harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            Shape::Text(text) if within.contains(text.pos) => Some(text.galley.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn link_rows_show_the_summary_instead_of_the_title_again() {
    let harness = atlas(Path::new(FIXTURE), Some("projects/alpha"));
    // beta has no heading, so its title is its slug; it is both a link out and a backlink.
    // The body's own [[beta]] link sits above the lists.
    let lists_top = label_rect(&harness, "LINKS OUT  4").expect("heading").top();
    let rows: Vec<egui::Rect> = harness
        .query_all_by_role_and_label(Role::Link, "beta")
        .map(|node| node.rect())
        .filter(|rect| rect.top() > lists_top)
        .collect();
    assert_eq!(rows.len(), 2);
    for row in rows {
        let texts: Vec<String> = texts_in(&harness, row)
            .iter()
            .map(|galley| galley.text().to_string())
            .collect();
        assert!(
            texts
                .iter()
                .any(|text| text.contains("Beta is a preference page without frontmatter.")),
            "{texts:?}"
        );
        assert!(
            !texts.iter().any(|text| text.contains("beta   beta")),
            "{texts:?}"
        );
    }
}

#[test]
fn hover_card_shows_the_summary_in_at_most_two_lines() {
    let dir = vault_copy("long-summary");
    let long = "Beta answers a long question. ".repeat(12);
    fs::write(
        dir.join("prefs/beta.md"),
        format!("{long}\n\nSee [[first-letter]].\n"),
    )
    .expect("write beta");
    let mut harness = atlas(&dir, None);
    let beta = node_on_screen(harness.state(), "prefs/beta");
    frame(&mut harness, vec![Event::PointerMoved(beta)]);
    harness.run();

    let canvas = harness.state().canvas;
    let summary = texts_in(&harness, canvas)
        .into_iter()
        .find(|galley| galley.text().starts_with("Beta answers a long question."))
        .expect("the hover card shows beta's summary");
    assert_eq!(summary.rows.len(), 2);
    assert!(summary.elided);
    drop(harness);
    remove_copy(&dir);
}

/// The parts of a painted text that carry a highlight background.
fn marked(galley: &egui::Galley) -> Vec<String> {
    galley
        .job
        .sections
        .iter()
        .filter(|section| section.format.background != Color32::TRANSPARENT)
        .map(|section| {
            galley.job.text[section.byte_range.start.0..section.byte_range.end.0].to_string()
        })
        .collect()
}

/// The characters a galley shows after wrapping and cutting.
fn shown(galley: &egui::Galley) -> String {
    galley
        .rows
        .iter()
        .flat_map(|row| row.glyphs.iter().map(|glyph| glyph.chr))
        .collect()
}

/// The painted text in the result row titled `title` that starts with `start`.
fn row_text(harness: &Harness<'_, AtlasApp>, title: &str, start: &str) -> Arc<egui::Galley> {
    let row = harness
        .get_by_role_and_label(Role::ListBoxOption, title)
        .rect();
    texts_in(harness, row)
        .into_iter()
        .find(|galley| galley.text().starts_with(start))
        .unwrap_or_else(|| panic!("no text starting {start:?} in the {title} row"))
}

fn search_for(harness: &mut Harness<'_, AtlasApp>, query: &str) {
    harness.key_press_modifiers(Modifiers::COMMAND, Key::K);
    harness.run();
    type_text(harness, query);
}

#[test]
fn all_matching_pages_stay_highlighted_but_only_the_popup_rows_get_previews() {
    let dir = vault_copy("many-matches");
    for i in 0..43 {
        fs::write(dir.join(format!("sensor-{i}.md")), "UniqueSensorReading").unwrap();
    }
    let mut harness = atlas(&dir, None);
    search_for(&mut harness, "UniqueSensorReading");
    assert!(shows(&harness, "43 pages, top 40 shown"));
    let search = &harness.state().search;
    assert_eq!(
        search.matched.iter().filter(|&&matched| matched).count(),
        43
    );
    assert_eq!(
        search.hits.iter().filter(|hit| hit.line.is_some()).count(),
        40
    );
    drop(harness);
    remove_copy(&dir);
}

#[test]
fn result_rows_show_the_whole_fact_line_with_matched_words_marked() {
    let mut harness = atlas(Path::new(FIXTURE), None);
    search_for(&mut harness, "tailscale");

    let gamma = row_text(&harness, "Gamma network", "Reached");
    assert_eq!(gamma.text(), "Reached over tailscale at 100.64.0.7.");
    assert_eq!(marked(&gamma), ["tailscale"]);
    let delta = row_text(
        &harness,
        "Delta decision: adopt Tailscale",
        "Delta decision",
    );
    assert_eq!(marked(&delta), ["Tailscale"]);
}

#[test]
fn results_popup_shows_six_whole_rows_before_it_scrolls() {
    let mut harness = atlas(Path::new(FIXTURE), None);
    // Every fixture page has an "e" somewhere.
    search_for(&mut harness, "e");
    let rows: Vec<egui::Rect> = harness
        .query_all_by_role(Role::ListBoxOption)
        .map(|node| node.rect())
        .collect();
    assert_eq!(rows.len(), 8);
    let popup = harness
        .ctx
        .memory(|memory| memory.area_rect(egui::Id::unique("search-results")))
        .expect("the results popup is open");
    assert!(
        rows[5].bottom() <= popup.bottom(),
        "{:?} {popup:?}",
        rows[5]
    );
    assert!(
        rows[6].top() >= popup.bottom() - 8.0,
        "{:?} {popup:?}",
        rows[6]
    );
}

#[test]
fn a_long_fact_line_wraps_to_two_rows_with_its_match_in_view() {
    let dir = vault_copy("long-fact");
    let filler = "and then some more words about the disks ".repeat(8);
    fs::write(
        dir.join("system/epsilon.md"),
        format!("# Epsilon\n\nFirst line.\n\n- {filler}offsite copy lives here.\n"),
    )
    .expect("write epsilon");
    let mut harness = atlas(&dir, None);
    search_for(&mut harness, "offsite");

    let fact = row_text(&harness, "Epsilon", "\u{2026} ");
    assert!(fact.rows.len() <= 2, "{} rows", fact.rows.len());
    assert!(shown(&fact).contains("offsite"), "{:?}", shown(&fact));
    assert_eq!(marked(&fact), ["offsite"]);
    drop(harness);
    remove_copy(&dir);
}

#[test]
fn open_page_lists_its_matching_lines_above_the_body() {
    let mut harness = atlas(Path::new(FIXTURE), Some("projects/alpha"));
    assert!(
        !label_values(&harness)
            .iter()
            .any(|label| label.starts_with("MATCHES"))
    );
    search_for(&mut harness, "alpha");

    let heading = label_rect(&harness, "MATCHES  2").expect("a Matches heading");
    let line = label_rect(&harness, "Self reference alpha is dropped.").expect("a matching line");
    let body_link = harness
        .get_by_role_and_label(Role::Link, "system/gamma")
        .rect();
    assert!(heading.bottom() <= line.top(), "{heading:?} {line:?}");
    assert!(line.bottom() < body_link.top(), "{line:?} {body_link:?}");
}

/// Search for `query` and open the top hit, clearing any earlier query first.
fn open_hit(harness: &mut Harness<'_, AtlasApp>, query: &str) {
    if !search_box_value(harness).is_empty() {
        press(harness, Key::Escape);
    }
    search_for(harness, query);
    press(harness, Key::Enter);
}

fn alt(harness: &mut Harness<'_, AtlasApp>, arrow: Key) {
    harness.key_press_modifiers(Modifiers::ALT, arrow);
    harness.run();
}

fn side_button(harness: &mut Harness<'_, AtlasApp>, button: PointerButton) {
    let pos = harness.state().canvas.center();
    for pressed in [true, false] {
        frame(
            harness,
            vec![Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: Modifiers::NONE,
            }],
        );
    }
    harness.run();
}

/// The page the detail panel shows, by its path line.
fn open_page(harness: &Harness<'_, AtlasApp>) -> Option<String> {
    let app = harness.state();
    app.vault
        .pages
        .iter()
        .map(|page| page.rel_path.clone())
        .find(|path| label_values(harness).contains(path))
}

#[test]
fn alt_arrows_walk_back_and_forward_and_fly_to_the_page() {
    let mut harness = atlas(Path::new(FIXTURE), Some("projects/alpha"));
    let delta_row = harness.get_by_role_and_label(Role::Link, "delta").rect();
    click_at(&mut harness, delta_row.center());
    assert_eq!(open_page(&harness).as_deref(), Some("decisions/delta"));
    open_hit(&mut harness, "epsilon");
    assert_eq!(open_page(&harness).as_deref(), Some("system/epsilon"));

    // Pan far away, so going back has to bring delta into view.
    let app = harness.state_mut();
    app.camera.flight = None;
    app.camera.view.center += vec2(5000.0, 0.0);
    harness.run();
    assert!(
        !harness
            .state()
            .canvas
            .contains(node_on_screen(harness.state(), "decisions/delta"))
    );

    alt(&mut harness, Key::ArrowLeft);
    assert_eq!(open_page(&harness).as_deref(), Some("decisions/delta"));
    assert!(
        harness
            .state()
            .canvas
            .contains(node_on_screen(harness.state(), "decisions/delta"))
    );
    alt(&mut harness, Key::ArrowLeft);
    assert_eq!(open_page(&harness).as_deref(), Some("projects/alpha"));
    alt(&mut harness, Key::ArrowLeft);
    assert_eq!(open_page(&harness).as_deref(), Some("projects/alpha"));

    alt(&mut harness, Key::ArrowRight);
    assert_eq!(open_page(&harness).as_deref(), Some("decisions/delta"));
    alt(&mut harness, Key::ArrowRight);
    assert_eq!(open_page(&harness).as_deref(), Some("system/epsilon"));
}

#[test]
fn mouse_side_buttons_walk_back_and_forward_through_clicked_nodes() {
    let mut harness = atlas(Path::new(FIXTURE), None);
    let gamma = node_on_screen(harness.state(), "system/gamma");
    click_at(&mut harness, gamma);
    let alpha = node_on_screen(harness.state(), "projects/alpha");
    click_at(&mut harness, alpha);
    assert_eq!(open_page(&harness).as_deref(), Some("projects/alpha"));

    side_button(&mut harness, PointerButton::Extra1);
    assert_eq!(open_page(&harness).as_deref(), Some("system/gamma"));
    side_button(&mut harness, PointerButton::Extra2);
    assert_eq!(open_page(&harness).as_deref(), Some("projects/alpha"));
}

#[test]
fn back_skips_a_page_deleted_since_it_was_visited() {
    let dir = vault_copy("history-reload");
    let mut harness = atlas(&dir, Some("projects/alpha"));
    // Nothing links to epsilon, so deleting it leaves no ghost behind.
    open_hit(&mut harness, "epsilon");
    open_hit(&mut harness, "gamma");
    assert_eq!(open_page(&harness).as_deref(), Some("system/gamma"));

    fs::remove_file(dir.join("system/epsilon.md")).expect("delete epsilon");
    wait_for_reload(&mut harness, |app| {
        app.vault.page_by_path("system/epsilon").is_none()
    });
    harness.run();
    alt(&mut harness, Key::ArrowLeft);
    assert_eq!(open_page(&harness).as_deref(), Some("projects/alpha"));
    drop(harness);
    remove_copy(&dir);
}

#[test]
fn empty_panel_lists_recently_updated_pages_under_their_dates() {
    let mut harness = atlas(Path::new(FIXTURE), None);
    assert!(shows(&harness, "RECENTLY UPDATED"));
    let date_y: Vec<f32> = ["2026-11-01", "2026-10-15", "2026-09-01", "2025-01-01"]
        .iter()
        .map(|date| label_rect(&harness, date).expect(date).center().y)
        .collect();
    assert!(
        date_y.windows(2).all(|pair| pair[0] < pair[1]),
        "{date_y:?}"
    );
    let row_y = |slug: &str| {
        harness
            .get_by_role_and_label(Role::Link, slug)
            .rect()
            .center()
            .y
    };
    let (alpha, epsilon, gamma, delta, old) = (
        row_y("alpha"),
        row_y("epsilon"),
        row_y("gamma"),
        row_y("delta"),
        row_y("old"),
    );
    assert!(date_y[0] < alpha && alpha < epsilon && epsilon < date_y[1]);
    assert!(date_y[1] < gamma && gamma < date_y[2]);
    assert!(date_y[2] < delta && delta < date_y[3]);
    assert!(date_y[3] < old);
    // Pages without a date are not listed.
    assert_eq!(
        harness
            .query_all_by_role_and_label(Role::Link, "beta")
            .count(),
        0
    );
    let hints = label_values(&harness);
    assert!(
        hints.iter().any(|label| label.contains("search")
            && label.contains("back, forward")
            && label.contains("fit")),
        "{hints:?}"
    );

    let gamma_row = harness.get_by_role_and_label(Role::Link, "gamma").rect();
    click_at(&mut harness, gamma_row.center());
    assert_eq!(open_page(&harness).as_deref(), Some("system/gamma"));
}

#[test]
fn empty_search_box_offers_visited_pages_then_recent_ones() {
    let mut harness = atlas(Path::new(FIXTURE), None);
    let gamma = node_on_screen(harness.state(), "system/gamma");
    click_at(&mut harness, gamma);
    press(&mut harness, Key::Escape);
    assert_eq!(open_page(&harness), None);

    harness.key_press_modifiers(Modifiers::COMMAND, Key::K);
    harness.run();
    assert_eq!(
        result_titles(&harness),
        [
            "Gamma network",
            "Alpha project",
            "Epsilon",
            "Delta decision: adopt Tailscale",
            "Old network notes",
        ]
    );
    assert!(shows(&harness, "VISITED"));

    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::Enter);
    assert_eq!(open_page(&harness).as_deref(), Some("projects/alpha"));
}

#[test]
fn index_links_switch_changes_visible_links() {
    let mut harness = atlas(Path::new(FIXTURE), None);
    assert_eq!(
        toggled(&harness, Role::Switch),
        [("Index links hidden".to_string(), false)]
    );
    // Body links: old->gamma, beta->alpha, alpha->gamma, alpha->beta, alpha->delta, alpha->nowhere.
    assert_eq!(painted_edges(&harness), 6);

    harness.get_by_role(Role::Switch).click();
    harness.run();
    assert_eq!(
        toggled(&harness, Role::Switch),
        [("Index links shown".to_string(), true)]
    );
    // Plus index->alpha and index->beta.
    assert_eq!(painted_edges(&harness), 8);

    harness.get_by_role(Role::Switch).click();
    harness.run();
    assert_eq!(painted_edges(&harness), 6);
}

#[test]
fn hidden_index_links_do_not_affect_layout() {
    let without_links = vault_copy("no-index-links");
    fs::write(
        without_links.join("index.md"),
        "# Fixture index\n\nNo links.\n",
    )
    .expect("write");

    let with_links = atlas(Path::new(FIXTURE), None);
    let control = atlas(&without_links, None);

    for path in [
        "archive/old",
        "decisions/delta",
        "index",
        "nowhere",
        "prefs/beta",
        "projects/alpha",
        "system/epsilon",
        "system/gamma",
    ] {
        assert_eq!(
            world_position(with_links.state(), path),
            world_position(control.state(), path),
            "{path} moved because of hidden index links"
        );
    }
    drop((with_links, control));
    remove_copy(&without_links);
}

#[test]
fn dragging_the_background_pans() {
    let mut harness = atlas(Path::new(FIXTURE), None);
    let alpha_before = node_on_screen(harness.state(), "projects/alpha");
    let from = empty_canvas_point(harness.state());

    drag(&mut harness, from, from + vec2(100.0, 50.0), 10);
    harness.run();

    let moved = node_on_screen(harness.state(), "projects/alpha") - alpha_before;
    assert!(
        (moved - vec2(100.0, 50.0)).length() < 0.5,
        "graph moved by {moved:?}, the pointer by [100 50]"
    );
}

#[test]
fn wheel_zooms_around_the_cursor() {
    let mut harness = atlas(Path::new(FIXTURE), None);
    let app = harness.state();
    let cursor = node_on_screen(app, "projects/alpha") + vec2(30.0, 20.0);
    let zoom_before = app.camera.view.zoom;
    let under_cursor = app.camera.to_world(app.canvas, cursor);
    let gamma_before = node_on_screen(app, "system/gamma");

    frame(&mut harness, vec![Event::PointerMoved(cursor)]);
    frame(
        &mut harness,
        vec![Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(0.0, 120.0),
            phase: TouchPhase::Move,
            source: MouseWheelSource::Wheel,
            modifiers: Modifiers::NONE,
        }],
    );
    harness.run();

    let app = harness.state();
    let ratio = app.camera.view.zoom / zoom_before;
    assert!(ratio > 1.05, "zoom changed by {ratio}");
    let drift = app.camera.to_world(app.canvas, cursor) - under_cursor;
    assert!(
        drift.length() < 0.01,
        "point under the cursor drifted {drift:?}"
    );
    // Every other point moves away from the cursor by the zoom ratio.
    let expected = cursor + (gamma_before - cursor) * ratio;
    let gamma_after = node_on_screen(app, "system/gamma");
    assert!(
        gamma_after.distance(expected) < 0.5,
        "gamma at {gamma_after:?}, expected {expected:?}"
    );
}

#[test]
fn f_fits_the_graph_to_the_view() {
    let mut harness = atlas(Path::new(FIXTURE), None);
    let from = empty_canvas_point(harness.state());
    let canvas = harness.state().canvas;
    let to = if from.x < canvas.center().x {
        Pos2::new(canvas.right() - 20.0, from.y)
    } else {
        Pos2::new(canvas.left() + 20.0, from.y)
    };
    drag(&mut harness, from, to, 10);
    harness.run();
    let outside = |app: &AtlasApp| {
        graph_paths(app)
            .iter()
            .filter(|path| !app.canvas.contains(node_on_screen(app, path)))
            .count()
    };
    assert!(
        outside(harness.state()) > 0,
        "the pan left some nodes off screen"
    );

    press(&mut harness, Key::F);

    let app = harness.state();
    assert_eq!(outside(app), 0);
    let screen: Vec<Pos2> = graph_paths(app)
        .iter()
        .map(|path| node_on_screen(app, path))
        .collect();
    let bounds = egui::Rect::from_points(&screen);
    let off_center = bounds.center() - app.canvas.center();
    assert!(
        off_center.length() < 25.0,
        "graph centre is {off_center:?} from the canvas centre"
    );
}

/// Tab until a kind chip has keyboard focus, as a keyboard user would reach one.
fn focus_a_kind_chip(harness: &mut Harness<'_, AtlasApp>) {
    for _ in 0..4 {
        press(harness, Key::Tab);
        if harness
            .query_all_by_role(Role::CheckBox)
            .any(|node| node.is_focused())
        {
            assert!(!search_box_focused(harness));
            return;
        }
    }
    panic!("Tab never reached a kind chip");
}

#[test]
fn slash_focuses_search_while_a_button_has_focus() {
    let mut harness = atlas(Path::new(FIXTURE), None);
    focus_a_kind_chip(&mut harness);

    frame(
        &mut harness,
        vec![key(Key::Slash, true), Event::Text("/".into())],
    );
    frame(&mut harness, vec![key(Key::Slash, false)]);
    harness.run();

    assert!(search_box_focused(&harness));
    assert_eq!(search_box_value(&harness), "");
}

#[test]
fn f_fits_the_graph_while_a_button_has_focus() {
    let mut harness = atlas(Path::new(FIXTURE), None);
    let from = empty_canvas_point(harness.state());
    let canvas = harness.state().canvas;
    let to = if from.x < canvas.center().x {
        Pos2::new(canvas.right() - 20.0, from.y)
    } else {
        Pos2::new(canvas.left() + 20.0, from.y)
    };
    drag(&mut harness, from, to, 10);
    harness.run();
    let outside = |app: &AtlasApp| {
        graph_paths(app)
            .iter()
            .filter(|path| !app.canvas.contains(node_on_screen(app, path)))
            .count()
    };
    assert!(outside(harness.state()) > 0);
    focus_a_kind_chip(&mut harness);

    press(&mut harness, Key::F);

    assert_eq!(outside(harness.state()), 0);
}

// TEXT and TEXT_WEAK from app.rs; a switched-off chip paints both at 45 % alpha (114 of 255).
const TEXT: [u8; 3] = [0xDA, 0xE0, 0xEA];
const TEXT_WEAK: [u8; 3] = [0x84, 0x8F, 0xA3];

fn rgba([r, g, b]: [u8; 3], alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, alpha)
}

#[test]
fn switched_off_kind_chip_dims_its_text() {
    let mut harness = atlas(Path::new(FIXTURE), None);
    let chip = |harness: &Harness<'_, AtlasApp>, label: &str| {
        harness.get_by_role_and_label(Role::CheckBox, label).rect()
    };
    let system = chip(&harness, "system");
    assert_eq!(painted_color(&harness, "system", system), rgba(TEXT, 255));
    assert_eq!(painted_color(&harness, "2", system), rgba(TEXT_WEAK, 255));

    harness
        .get_by_role_and_label(Role::CheckBox, "system")
        .click();
    harness.run();

    let system = chip(&harness, "system");
    assert_eq!(painted_color(&harness, "system", system), rgba(TEXT, 114));
    assert_eq!(painted_color(&harness, "2", system), rgba(TEXT_WEAK, 114));
    let projects = chip(&harness, "projects");
    assert_eq!(
        painted_color(&harness, "projects", projects),
        rgba(TEXT, 255)
    );
}

#[test]
fn index_links_switch_text_is_weak_while_off() {
    let mut harness = atlas(Path::new(FIXTURE), None);
    let pill = harness.get_by_role(Role::Switch).rect();
    assert_eq!(
        painted_color(&harness, "Index links hidden", pill),
        rgba(TEXT_WEAK, 255)
    );

    harness.get_by_role(Role::Switch).click();
    harness.run();
    let pill = harness.get_by_role(Role::Switch).rect();
    assert_eq!(
        painted_color(&harness, "Index links shown", pill),
        rgba(TEXT, 255)
    );
}

#[test]
fn graph_label_keeps_its_layout_when_its_alpha_changes() {
    let mut harness = atlas(Path::new(FIXTURE), None);
    let canvas = harness.state().canvas;
    let epsilon_label = |harness: &Harness<'_, AtlasApp>| {
        let shape = text_shape(harness, "epsilon", canvas).expect("epsilon is labelled");
        let Shape::Text(text) = &shape.shape else {
            unreachable!()
        };
        (text.galley.clone(), glyph_color(harness, shape.clone()))
    };
    let (galley_before, color_before) = epsilon_label(&harness);

    // Hovering alpha dims every page that is not alpha or one of its neighbours.
    let alpha = node_on_screen(harness.state(), "projects/alpha");
    frame(&mut harness, vec![Event::PointerMoved(alpha)]);
    harness.run();

    let (galley_after, color_after) = epsilon_label(&harness);
    assert!(
        color_after.a() < color_before.a(),
        "{color_before:?} -> {color_after:?}"
    );
    assert!(
        Arc::ptr_eq(&galley_before, &galley_after),
        "a new text layout for every alpha"
    );
}

/// Node labels painted on the canvas, with the rectangle each one covers.
fn painted_labels(harness: &Harness<'_, AtlasApp>) -> Vec<(String, egui::Rect)> {
    let app = harness.state();
    let canvas = app.canvas;
    harness
        .output()
        .shapes
        .iter()
        .filter(|clipped| clipped.clip_rect == canvas)
        .filter_map(|clipped| match &clipped.shape {
            Shape::Text(text) => Some((
                text.galley.text().to_string(),
                egui::Rect::from_min_size(text.pos, text.galley.size()),
            )),
            _ => None,
        })
        .filter(|(text, _)| app.vault.pages.iter().any(|page| &page.slug == text))
        .collect()
}

fn assert_no_overlap(labels: &[(String, egui::Rect)]) {
    for (i, (a, a_rect)) in labels.iter().enumerate() {
        for (b, b_rect) in &labels[i + 1..] {
            assert!(
                !a_rect.intersects(*b_rect),
                "{a} {a_rect:?} overlaps {b} {b_rect:?}"
            );
        }
    }
}

/// Zoom out so far that every node lies within a few pixels of the others.
fn zoom_far_out(harness: &mut Harness<'_, AtlasApp>) {
    let app = harness.state_mut();
    app.camera.flight = None;
    app.camera.view.zoom = 0.1;
    harness.run();
}

#[test]
fn search_matched_labels_do_not_overlap() {
    let mut harness = atlas(Path::new(FIXTURE), None);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::K);
    harness.run();
    // Matches gamma, alpha and old, which link to each other.
    type_text(&mut harness, "gamma");
    zoom_far_out(&mut harness);

    let labels = painted_labels(&harness);
    assert!(!labels.is_empty());
    assert_no_overlap(&labels);
}

#[test]
fn hovered_node_keeps_its_label_and_neighbour_labels_do_not_overlap() {
    let mut harness = atlas(Path::new(FIXTURE), None);
    zoom_far_out(&mut harness);
    // Alpha links to gamma, beta, delta and nowhere.
    let alpha = node_on_screen(harness.state(), "projects/alpha");
    frame(&mut harness, vec![Event::PointerMoved(alpha)]);
    harness.run();

    let labels = painted_labels(&harness);
    assert!(labels.iter().any(|(text, _)| text == "alpha"), "{labels:?}");
    assert_no_overlap(&labels);
}

#[test]
fn dragged_node_moves_and_stays_where_dropped() {
    let mut harness = atlas(Path::new(FIXTURE), None);
    let app = harness.state();
    let grab = node_on_screen(app, "projects/alpha");
    let drop_at = grab + vec2(120.0, -80.0);
    let origin_before = app.camera.to_screen(app.canvas, Vec2::ZERO);

    drag(&mut harness, grab, drop_at, 12);
    harness.run();

    let app = harness.state();
    assert_eq!(
        app.camera.to_screen(app.canvas, Vec2::ZERO),
        origin_before,
        "the drag panned the view instead of moving the node"
    );
    let alpha = node_on_screen(app, "projects/alpha");
    assert!(
        alpha.distance(drop_at) < 0.5,
        "alpha at {alpha:?}, dropped at {drop_at:?}"
    );

    // Reheat the layout: the dropped node still does not move.
    harness.get_by_role(Role::Switch).click();
    harness.run();
    let alpha = node_on_screen(harness.state(), "projects/alpha");
    assert!(alpha.distance(drop_at) < 0.5, "alpha drifted to {alpha:?}");
}

#[test]
fn quick_grab_of_a_node_moves_the_node() {
    // A brisk hand covers more than a node's radius in the frame where the drag is recognised.
    let mut harness = atlas(Path::new(FIXTURE), None);
    let app = harness.state();
    let grab = node_on_screen(app, "projects/alpha");
    let drop_at = grab + vec2(120.0, -80.0);
    let origin_before = app.camera.to_screen(app.canvas, Vec2::ZERO);

    // 24 px in the first frame: about 1,400 px/s at 60 Hz. Alpha's reach at this zoom is 18 px.
    drag(&mut harness, grab, drop_at, 6);
    harness.run();

    let app = harness.state();
    assert_eq!(
        app.camera.to_screen(app.canvas, Vec2::ZERO),
        origin_before,
        "the drag panned the view instead of moving the node"
    );
    let alpha = node_on_screen(app, "projects/alpha");
    assert!(
        alpha.distance(drop_at) < 0.5,
        "alpha at {alpha:?}, dropped at {drop_at:?}"
    );
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("brain-atlas-tour-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn on_tour(tour_done: &Path) -> Harness<'static, AtlasApp> {
    build(
        Path::new(FIXTURE),
        StartOptions::default(),
        Some(tour_done),
        None,
    )
}

#[test]
fn tour_walks_four_stops_and_records_that_it_was_seen() {
    let dir = temp_dir("walk");
    let tour_done = dir.join("tour-done");
    let mut harness = on_tour(&tour_done);
    assert!(shows(&harness, "1 of 4"));

    press(&mut harness, Key::Enter);
    assert!(shows(&harness, "2 of 4"));
    harness.get_by_label("Next").click();
    harness.run();
    assert!(shows(&harness, "3 of 4"));
    press(&mut harness, Key::Enter);
    assert!(shows(&harness, "4 of 4"));
    assert!(
        label_values(&harness)
            .iter()
            .any(|label| label.contains("press ? for every key")),
        "the last stop mentions the ? key"
    );
    assert!(harness.query_by_label("Next").is_none());
    assert!(!tour_done.exists());

    harness.get_by_label("Done").click();
    harness.run();
    assert!(!shows(&harness, "4 of 4"));
    assert!(tour_done.exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_window_behind_the_tour_takes_no_clicks_or_shortcuts() {
    let dir = temp_dir("behind");
    let mut harness = on_tour(&dir.join("tour-done"));
    let gamma = node_on_screen(harness.state(), "system/gamma");
    click_at(&mut harness, gamma);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::K);
    harness.run();

    assert_eq!(open_page(&harness), None);
    assert!(!search_box_focused(&harness));
    assert!(shows(&harness, "1 of 4"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn escape_and_skip_tour_end_the_tour_and_record_it() {
    type Leave = fn(&mut Harness<'_, AtlasApp>);
    let leaves: [(&str, Leave); 2] = [
        ("escape", |h| press(h, Key::Escape)),
        ("skip", |h| {
            h.get_by_label("Skip tour").click();
            h.run();
        }),
    ];
    let dir = temp_dir("leave");
    for (name, leave) in leaves {
        let tour_done = dir.join(name);
        let mut harness = on_tour(&tour_done);
        assert!(shows(&harness, "1 of 4"), "{name}");
        leave(&mut harness);
        assert!(!shows(&harness, "1 of 4"), "{name}");
        assert!(tour_done.exists(), "{name}");
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn tour_does_not_start_once_seen_or_for_a_page_or_a_search_from_the_command_line() {
    let dir = temp_dir("not-started");
    let seen = dir.join("seen");
    fs::write(&seen, "").expect("write marker");
    let unseen = dir.join("unseen");
    let runs = [
        (StartOptions::default(), &seen),
        (
            StartOptions {
                select: Some("alpha".into()),
                ..StartOptions::default()
            },
            &unseen,
        ),
        (
            StartOptions {
                query: Some("gamma".into()),
                ..StartOptions::default()
            },
            &unseen,
        ),
    ];
    for (options, tour_done) in runs {
        let harness = build(Path::new(FIXTURE), options, Some(tour_done), None);
        assert!(!shows(&harness, "1 of 4"));
    }
    assert!(!unseen.exists());
    let _ = fs::remove_dir_all(&dir);
}

/// Whether one of the tour's dimming rectangles covers `point`.
fn dimmed(harness: &Harness<'_, AtlasApp>, point: Pos2) -> bool {
    harness.output().shapes.iter().any(|clipped| {
        matches!(&clipped.shape, Shape::Rect(rect) if rect.fill == DIM && rect.rect.contains(point))
    })
}

#[test]
fn each_stop_dims_everything_but_its_own_region() {
    let dir = temp_dir("dim");
    let mut harness = on_tour(&dir.join("tour-done"));
    let canvas = harness.state().canvas;
    let folder = harness
        .query_all_by_role(Role::Label)
        .find(|node| {
            node.value()
                .is_some_and(|value| value.replace('\\', "/").ends_with("tests/fixtures/vault"))
        })
        .expect("status bar shows the vault path")
        .rect()
        .center();
    // The search box, the graph, the side panel and the folder path, in the tour's order.
    let points = [
        harness.get_by_role(Role::TextInput).rect().center(),
        canvas.center(),
        Pos2::new(canvas.right() + 100.0, canvas.center().y),
        folder,
    ];
    for stop in 0..points.len() {
        for (region, &point) in points.iter().enumerate() {
            assert_eq!(
                dimmed(&harness, point),
                region != stop,
                "stop {}, region {}",
                stop + 1,
                region + 1
            );
        }
        press(&mut harness, Key::Enter);
    }
    let _ = fs::remove_dir_all(&dir);
}

/// The rows of the README's Keys table, without their code marks.
fn readme_keys() -> Vec<(String, String)> {
    let readme =
        fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/README.md")).expect("README");
    let rows: Vec<(String, String)> = readme
        .lines()
        .skip_while(|line| *line != "## Keys")
        .skip_while(|line| !line.starts_with('|'))
        .take_while(|line| line.starts_with('|'))
        // The header row and the `|---|---|` row.
        .skip(2)
        .map(|row| {
            let cells: Vec<String> = row
                .trim_matches('|')
                .split('|')
                .map(|cell| cell.trim().replace('`', ""))
                .collect();
            (cells[0].clone(), cells[1].clone())
        })
        .collect();
    assert!(!rows.is_empty(), "no Keys table in the README");
    rows
}

#[test]
fn question_mark_shows_the_keys_of_the_readme_and_closes_again() {
    let readme = readme_keys();
    let sheet: Vec<(String, String)> = KEYS
        .iter()
        .map(|&(key, does)| (key.to_string(), does.to_string()))
        .collect();
    assert_eq!(
        sheet, readme,
        "the key sheet and the README's Keys table differ"
    );
    let mut harness = atlas(Path::new(FIXTURE), None);
    assert!(!shows(&harness, "fit the whole graph in view"));

    press(&mut harness, Key::Questionmark);
    for (key, does) in &readme {
        assert!(shows(&harness, key), "{key}");
        assert!(shows(&harness, does), "{does}");
    }

    press(&mut harness, Key::Questionmark);
    assert!(!shows(&harness, "fit the whole graph in view"));
}

#[test]
fn status_bar_button_opens_the_key_sheet_and_escape_closes_only_the_sheet() {
    let mut harness = atlas(Path::new(FIXTURE), Some("projects/alpha"));
    harness.get_by_label("?").click();
    harness.run();
    assert!(shows(&harness, "fit the whole graph in view"));

    press(&mut harness, Key::Escape);
    assert!(!shows(&harness, "fit the whole graph in view"));
    assert_eq!(open_page(&harness).as_deref(), Some("projects/alpha"));
}

#[test]
fn question_mark_in_the_search_box_is_text() {
    let mut harness = atlas(Path::new(FIXTURE), None);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::K);
    harness.run();

    frame(
        &mut harness,
        vec![key(Key::Questionmark, true), Event::Text("?".into())],
    );
    frame(&mut harness, vec![key(Key::Questionmark, false)]);
    harness.run();

    assert_eq!(search_box_value(&harness), "?");
    assert!(!shows(&harness, "fit the whole graph in view"));
}

#[test]
fn the_key_sheet_starts_the_tour() {
    let mut harness = atlas(Path::new(FIXTURE), None);
    press(&mut harness, Key::Questionmark);
    harness.get_by_label("Take the tour").click();
    harness.run();

    assert!(shows(&harness, "1 of 4"));
    assert!(!shows(&harness, "fit the whole graph in view"));
}

thread_local! {
    static OPENED: std::cell::RefCell<Vec<PathBuf>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Stands in for the system's opener: records the file instead of opening an editor window.
pub(super) fn launch(file: &Path) -> std::io::Result<()> {
    OPENED.with_borrow_mut(|opened| opened.push(file.to_path_buf()));
    Ok(())
}

/// The files opened so far in this test, as the file system names them.
fn opened() -> Vec<PathBuf> {
    OPENED.with_borrow(|opened| {
        opened
            .iter()
            .map(|file| fs::canonicalize(file).expect("opened file exists"))
            .collect()
    })
}

#[test]
fn open_file_and_ctrl_enter_open_the_selected_page_in_its_app() {
    let mut harness = atlas(Path::new(FIXTURE), Some("projects/alpha"));
    let alpha = fs::canonicalize(Path::new(FIXTURE).join("projects").join("alpha.md")).unwrap();

    harness.get_by_label("Open file").click();
    harness.run();
    assert_eq!(opened(), vec![alpha.clone()]);

    harness.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
    harness.run();
    assert_eq!(opened(), [alpha.clone(), alpha]);
}

#[test]
fn a_missing_page_has_no_file_to_open() {
    let mut harness = atlas(Path::new(FIXTURE), Some("nowhere"));
    assert!(shows(&harness, "nowhere"));
    assert!(harness.query_by_label("Open file").is_none());

    harness.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
    harness.run();
    assert_eq!(opened(), Vec::<PathBuf>::new());
}

/// Click Copy link and return the text it put on the clipboard.
fn copy_link(harness: &mut Harness<'_, AtlasApp>) -> Option<String> {
    let button = harness.get_by_label("Copy link").rect().center();
    click_at(harness, button)
        .into_iter()
        .find_map(|command| match command {
            OutputCommand::CopyText(text) => Some(text),
            _ => None,
        })
}

#[test]
fn copy_link_copies_the_page_name_when_it_leads_to_the_page_and_else_the_path() {
    let mut harness = atlas(Path::new(FIXTURE), Some("projects/alpha"));
    assert_eq!(copy_link(&mut harness).as_deref(), Some("[[alpha]]"));

    let dir = vault_copy("copy-link");
    // A second page named alpha, so the name alone leads to neither.
    fs::write(dir.join("archive/alpha.md"), "").expect("write a second alpha");
    let mut harness = atlas(&dir, Some("projects/alpha"));
    assert_eq!(
        copy_link(&mut harness).as_deref(),
        Some("[[projects/alpha]]")
    );
    drop(harness);
    remove_copy(&dir);

    let harness = atlas(Path::new(FIXTURE), Some("nowhere"));
    assert!(harness.query_by_label("Copy link").is_none());
}

#[test]
fn a_file_that_is_gone_is_reported_in_the_status_bar() {
    let dir = vault_copy("open-gone");
    let mut harness = atlas(&dir, Some("projects/alpha"));
    // No reload arrives to drop the page before the key press.
    let (_tx, rx) = std::sync::mpsc::channel();
    harness.state_mut().reloads = Some(rx);
    fs::remove_file(dir.join("projects/alpha.md")).expect("delete alpha");

    harness.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
    harness.run();

    assert!(
        label_values(&harness)
            .iter()
            .any(|label| label.starts_with("cannot open ") && label.contains("alpha.md")),
        "{:?}",
        label_values(&harness)
    );
    assert_eq!(OPENED.with_borrow(Vec::len), 0);
    drop(harness);
    remove_copy(&dir);
}

/// Step frames until `reloaded` holds; the watcher polls every 2 s.
fn wait_for_reload(harness: &mut Harness<'_, AtlasApp>, reloaded: impl Fn(&AtlasApp) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !reloaded(harness.state()) {
        assert!(Instant::now() < deadline, "no reload within 10 s");
        std::thread::sleep(Duration::from_millis(50));
        harness.step();
    }
}

fn positions(app: &AtlasApp, paths: &[String]) -> Vec<[f32; 2]> {
    paths.iter().map(|path| world_position(app, path)).collect()
}

#[test]
fn a_page_added_before_the_watcher_starts_appears_in_search() {
    let dir = vault_copy("startup-reload");
    let opened = super::open(&dir, None).expect("vault loads");
    fs::write(dir.join("projects/arrival.md"), "# Arrival\n").expect("write arrival");

    let mut harness = build_opened(opened, StartOptions::default(), None);
    wait_for_reload(&mut harness, |app| {
        app.vault.page_by_path("projects/arrival").is_some()
    });
    open_search(&mut harness, "arrival");
    assert_eq!(highlighted_result(&harness).as_deref(), Some("Arrival"));
    drop(harness);
    remove_copy(&dir);
}

#[test]
fn enter_during_reload_does_not_open_a_different_page() {
    let dir = vault_copy("reload-search");
    let mut harness = atlas(&dir, None);
    open_search(&mut harness, "epsilon");
    assert_eq!(highlighted_result(&harness).as_deref(), Some("Epsilon"));

    fs::remove_file(dir.join("system/epsilon.md")).expect("remove epsilon");
    let (tx, rx) = std::sync::mpsc::channel();
    harness.state_mut().reloads = Some(rx);
    tx.send(Vault::load(&dir, &Slots::new()).expect("edited vault loads"))
        .expect("queue a reload for the Enter frame");
    press(&mut harness, Key::Enter);

    assert!(shows(&harness, "6 pages"));
    assert_eq!(open_page(&harness), None);
    drop(harness);
    remove_copy(&dir);
}

#[test]
fn a_hidden_chip_stays_hidden_when_a_reload_adds_a_folder() {
    let dir = vault_copy("reload-kinds");
    let mut harness = atlas(&dir, None);
    harness
        .get_by_role_and_label(Role::CheckBox, "system")
        .click();
    harness.run();

    // Read without a prior, `aaa` takes the first slot and every other folder moves one along.
    fs::create_dir(dir.join("aaa")).expect("create aaa");
    fs::write(dir.join("aaa/new.md"), "").expect("write new");
    let (tx, rx) = std::sync::mpsc::channel();
    harness.state_mut().reloads = Some(rx);
    tx.send(Vault::load(&dir, &Slots::new()).expect("vault loads"))
        .expect("queue a reload");
    harness.run();

    let chips = toggled(&harness, Role::CheckBox);
    assert!(chips.contains(&("system".to_string(), false)), "{chips:?}");
    assert!(chips.contains(&("aaa".to_string(), true)), "{chips:?}");
    assert!(chips.contains(&("archive".to_string(), true)), "{chips:?}");
    assert!(!graph_paths(harness.state()).contains(&"system/gamma".to_string()));
    drop(harness);
    remove_copy(&dir);
}

#[test]
fn a_folder_added_while_open_takes_a_free_colour_and_the_others_keep_theirs() {
    let dir = vault_copy("reload-colours");
    let mut harness = atlas(&dir, None);
    // `aaa` sorts before every folder of the fixture.
    fs::create_dir(dir.join("aaa")).expect("create aaa");
    fs::write(dir.join("aaa/new.md"), "").expect("write new");
    wait_for_reload(&mut harness, |app| {
        app.vault.page_by_path("aaa/new").is_some()
    });
    harness.run();

    let color = |path: &str| {
        let app = harness.state();
        app.vault
            .page_by_path(path)
            .expect("page exists")
            .kind
            .color()
    };
    // The first six colours of the palette: the fixture's five folders took the first five.
    assert_eq!(color("archive/old"), [0xB3, 0x8B, 0xF7]);
    assert_eq!(color("decisions/delta"), [0xF3, 0x7F, 0xB0]);
    assert_eq!(color("prefs/beta"), [0x63, 0xD8, 0xA9]);
    assert_eq!(color("projects/alpha"), [0xF4, 0xA2, 0x59]);
    assert_eq!(color("system/gamma"), [0x5C, 0xB8, 0xF5]);
    assert_eq!(color("aaa/new"), [0xE6, 0xD0, 0x5C]);
    let chips: Vec<String> = toggled(&harness, Role::CheckBox)
        .into_iter()
        .map(|(label, _)| label)
        .collect();
    assert_eq!(
        chips,
        [
            "aaa",
            "archive",
            "decisions",
            "prefs",
            "projects",
            "system",
            "Meta",
            "Missing"
        ]
    );
    drop(harness);
    remove_copy(&dir);
}

#[test]
fn hidden_chips_and_index_links_are_kept_for_the_next_run() {
    let dir = temp_dir("view-kept");
    let views = dir.join("views");
    let mut harness = kept(Path::new(FIXTURE), &views);
    harness
        .get_by_role_and_label(Role::CheckBox, "system")
        .click();
    harness.run();
    harness.get_by_role(Role::Switch).click();
    harness.run();
    drop(harness);

    assert_eq!(
        fs::read_to_string(view_file(&views)).expect("view file"),
        "index-links on\nhidden system\n\
         color 0 archive\ncolor 1 decisions\ncolor 2 prefs\ncolor 3 projects\ncolor 4 system\n"
    );
    // A run with --select keeps the view as well.
    let options = StartOptions {
        select: Some("alpha".into()),
        ..StartOptions::default()
    };
    let harness = build(Path::new(FIXTURE), options, None, Some(&views));
    let chips = toggled(&harness, Role::CheckBox);
    assert!(chips.contains(&("system".to_string(), false)), "{chips:?}");
    assert!(chips.contains(&("archive".to_string(), true)), "{chips:?}");
    assert_eq!(
        toggled(&harness, Role::Switch),
        [("Index links shown".to_string(), true)]
    );
    assert!(!graph_paths(harness.state()).contains(&"system/gamma".to_string()));
    drop(harness);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn colours_in_the_view_file_hold_on_the_next_run() {
    let dir = temp_dir("view-colours");
    let views = dir.join("views");
    drop(kept(Path::new(FIXTURE), &views));
    let file = view_file(&views);
    fs::write(&file, "color 7 archive\ncolor 0 system\n").expect("edit the view file");

    let harness = kept(Path::new(FIXTURE), &views);
    let color = |path: &str| {
        let app = harness.state();
        app.vault
            .page_by_path(path)
            .expect("page exists")
            .kind
            .color()
    };
    // archive and system keep slots 7 and 0; the other three fill slots 1 to 3 in name order.
    assert_eq!(color("archive/old"), [0xA9, 0xD8, 0x6E]);
    assert_eq!(color("system/gamma"), [0xB3, 0x8B, 0xF7]);
    assert_eq!(color("decisions/delta"), [0xF3, 0x7F, 0xB0]);
    assert_eq!(color("prefs/beta"), [0x63, 0xD8, 0xA9]);
    assert_eq!(color("projects/alpha"), [0xF4, 0xA2, 0x59]);
    drop(harness);
    assert_eq!(
        fs::read_to_string(&file).expect("view file"),
        "color 7 archive\ncolor 1 decisions\ncolor 2 prefs\ncolor 3 projects\ncolor 0 system\n"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_folder_added_while_open_is_saved_with_its_colour() {
    let dir = vault_copy("view-reload");
    let views = temp_dir("view-reload").join("views");
    let mut harness = kept(&dir, &views);
    fs::create_dir(dir.join("aaa")).expect("create aaa");
    fs::write(dir.join("aaa/new.md"), "").expect("write new");
    wait_for_reload(&mut harness, |app| {
        app.vault.page_by_path("aaa/new").is_some()
    });
    harness.run();

    assert_eq!(
        fs::read_to_string(view_file(&views)).expect("view file"),
        "color 5 aaa\n\
         color 0 archive\ncolor 1 decisions\ncolor 2 prefs\ncolor 3 projects\ncolor 4 system\n"
    );
    drop(harness);
    remove_copy(&dir);
    let _ = fs::remove_dir_all(views.parent().expect("temp folder"));
}

#[test]
fn a_view_that_cannot_be_saved_is_reported_in_the_status_bar() {
    let dir = temp_dir("view-blocked");
    let views = dir.join("views");
    let saying_why = |harness: &Harness<'_, AtlasApp>| {
        label_values(harness)
            .iter()
            .any(|label| label.starts_with("cannot save ") && label.contains("views"))
    };
    let mut harness = kept(Path::new(FIXTURE), &views);
    assert!(!saying_why(&harness), "{:?}", label_values(&harness));

    // A folder where the view file should be.
    let file = view_file(&views);
    fs::remove_file(&file).expect("remove the view file");
    fs::create_dir(&file).expect("block the view file");
    harness
        .get_by_role_and_label(Role::CheckBox, "system")
        .click();
    harness.run();
    assert!(saying_why(&harness), "{:?}", label_values(&harness));
    drop(harness);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn live_reload_picks_up_edits_without_restart_and_keeps_positions() {
    let dir = vault_copy("reload");
    let mut harness = atlas(&dir, None);
    assert!(shows(&harness, "7 pages"));
    assert!(shows(&harness, "6 links"));
    let grab = node_on_screen(harness.state(), "system/epsilon");
    drag(&mut harness, grab, grab + vec2(-60.0, 40.0), 12);
    harness.run();
    let existing = graph_paths(harness.state());
    let before = positions(harness.state(), &existing);

    // A text-only edit: picked up, and the graph does not move at all.
    fs::write(
        dir.join("system/epsilon.md"),
        "---
type: system
tags: [storage]
updated: 2026-08-01
---

# Epsilon

Holds the backup disks and the offsite copy.
",
    )
    .expect("edit epsilon");
    wait_for_reload(&mut harness, |app| {
        app.vault
            .page_by_path("system/epsilon")
            .is_some_and(|page| page.body.contains("offsite"))
    });
    harness.run();
    assert_eq!(positions(harness.state(), &existing), before);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::K);
    harness.run();
    type_text(&mut harness, "offsite");
    assert_eq!(result_titles(&harness), ["Epsilon"]);
    press(&mut harness, Key::Escape);

    // A new page and a new link: picked up, and existing nodes continue from where they were.
    fs::write(
        dir.join("system/zeta.md"),
        "---
type: system
---

# Zeta

Backs up to [[epsilon]].
",
    )
    .expect("write zeta");
    fs::write(
        dir.join("prefs/beta.md"),
        "Beta is a preference page without frontmatter.

See [[first-letter]] for the project it serves, and [[delta]].
",
    )
    .expect("edit beta");
    wait_for_reload(&mut harness, |app| {
        app.vault.page_by_path("system/zeta").is_some()
    });
    let at_reload = positions(harness.state(), &existing);
    harness.run();

    // 7 pages + zeta; 6 body links + zeta->epsilon + beta->delta.
    assert!(shows(&harness, "8 pages"));
    assert!(shows(&harness, "8 links"));
    assert!(graph_paths(harness.state()).contains(&"system/zeta".to_string()));
    let epsilon = existing
        .iter()
        .position(|path| path == "system/epsilon")
        .unwrap();
    assert_eq!(
        at_reload[epsilon], before[epsilon],
        "the dropped node moved"
    );
    assert_eq!(
        world_position(harness.state(), "system/epsilon"),
        before[epsilon],
        "the dropped node moved while the layout settled"
    );
    // The new link pulls its ends, so the reload frame's three layout steps move nodes a
    // little (measured: at most 15.5). Laid out from scratch instead, nodes land up to 105.5
    // away. Half a link length separates the two.
    for ((path, was), now) in existing.iter().zip(&before).zip(&at_reload) {
        let moved = Vec2::new(now[0] - was[0], now[1] - was[1]).length();
        assert!(moved < 30.0, "{path} jumped {moved} on reload");
    }

    drop(harness);
    remove_copy(&dir);
}

#[test]
fn settled_app_requests_no_repaint() {
    let mut harness = atlas(Path::new(FIXTURE), None);
    harness.step();
    assert_eq!(repaint_delay(&harness), Duration::MAX);

    // Also after an interaction has finished animating, with the pointer resting on a node.
    let alpha = node_on_screen(harness.state(), "projects/alpha");
    click_at(&mut harness, alpha);
    harness.step();
    assert_eq!(repaint_delay(&harness), Duration::MAX);
}

/// Steps frames with no new input until the app stops asking for an immediate repaint. With
/// no text field focused it must then ask for no repaint at all; a focused text field may keep
/// a slow timer for its blinking cursor.
fn check_goes_quiet(
    harness: &mut Harness<'_, AtlasApp>,
    state: &str,
    typing: bool,
    failures: &mut Vec<String>,
) {
    const FRAMES: usize = 150;
    for _ in 0..FRAMES {
        let delay = repaint_delay(harness);
        if delay > Duration::ZERO {
            if !typing && delay != Duration::MAX {
                failures.push(format!("{state}: quiet but asks again after {delay:?}"));
            }
            return;
        }
        harness.step();
    }
    failures.push(format!(
        "{state}: still repainting after {FRAMES} frames, {:?}",
        harness.ctx.repaint_causes()
    ));
}

fn open_search(harness: &mut Harness<'_, AtlasApp>, query: &str) {
    harness.key_press_modifiers(Modifiers::COMMAND, Key::K);
    harness.run_steps(2);
    if !query.is_empty() {
        harness.event(Event::Text(query.to_string()));
        harness.run_steps(2);
    }
}

/// Press on alpha and move it a little, leaving the button down.
fn hold_alpha(harness: &mut Harness<'_, AtlasApp>) {
    let grab = node_on_screen(harness.state(), "projects/alpha");
    frame(harness, vec![Event::PointerMoved(grab)]);
    frame(harness, vec![button(grab, true)]);
    for i in 1..=6 {
        frame(
            harness,
            vec![Event::PointerMoved(grab + vec2(10.0 * i as f32, 0.0))],
        );
    }
}

#[test]
fn every_idle_state_stops_repainting() {
    type Setup = fn(&mut Harness<'_, AtlasApp>);
    let states: [(&str, bool, Setup); 17] = [
        ("after dropping a dragged node", false, |h| {
            let grab = node_on_screen(h.state(), "projects/alpha");
            drag(h, grab, grab + vec2(80.0, 40.0), 8);
        }),
        ("with a node held still", false, hold_alpha),
        // Windows hands mouse capture to another window and winit sends no button release.
        ("after the window lost focus mid-drag", false, |h| {
            hold_alpha(h);
            frame(h, vec![Event::WindowFocused(false), Event::PointerGone]);
        }),
        ("after a kind chip off and on", false, |h| {
            let chip = h
                .get_by_role_and_label(Role::CheckBox, "system")
                .rect()
                .center();
            click_at(h, chip);
            click_at(h, chip);
        }),
        ("with every kind chip off", false, |h| {
            for label in CHIPS {
                let chip = h
                    .get_by_role_and_label(Role::CheckBox, label)
                    .rect()
                    .center();
                click_at(h, chip);
            }
        }),
        ("after the index-links switch", false, |h| {
            let switch = h.get_by_role(Role::Switch).rect().center();
            click_at(h, switch);
        }),
        ("after select then Esc", false, |h| {
            let alpha = node_on_screen(h.state(), "projects/alpha");
            click_at(h, alpha);
            frame(h, vec![key(Key::Escape, true), key(Key::Escape, false)]);
        }),
        ("after a search, box focused", true, |h| {
            open_search(h, "gamma")
        }),
        ("after a search and Enter", false, |h| {
            open_search(h, "gamma");
            frame(h, vec![key(Key::Enter, true), key(Key::Enter, false)]);
        }),
        ("with the search box focused and empty", true, |h| {
            open_search(h, "")
        }),
        ("with the pointer resting over a node", false, |h| {
            let alpha = node_on_screen(h.state(), "projects/alpha");
            frame(h, vec![Event::PointerMoved(alpha)]);
        }),
        ("with the pointer resting over a kind chip", false, |h| {
            let chip = h
                .get_by_role_and_label(Role::CheckBox, "system")
                .rect()
                .center();
            frame(h, vec![Event::PointerMoved(chip)]);
        }),
        ("with the tour open", false, |h| {
            h.state_mut().overlay = Some(Overlay::Tour(Stop::Graph));
        }),
        ("with the key sheet open", false, |h| {
            frame(
                h,
                vec![key(Key::Questionmark, true), key(Key::Questionmark, false)],
            );
        }),
        ("with the broken links listed", false, |h| {
            click_count(h, "1 unresolved")
        }),
        ("with the unlinked pages listed", false, |h| {
            click_count(h, "2 unlinked")
        }),
        ("with the pointer resting over a result row", true, |h| {
            open_search(h, "gamma");
            let row = h
                .query_all_by_role(Role::ListBoxOption)
                .next()
                .unwrap()
                .rect()
                .center();
            frame(h, vec![Event::PointerMoved(row)]);
        }),
    ];
    let mut failures = Vec::new();
    for (state, typing, setup) in states {
        let mut harness = atlas(Path::new(FIXTURE), None);
        setup(&mut harness);
        check_goes_quiet(&mut harness, state, typing, &mut failures);
    }

    let dir = vault_copy("quiet-after-reload");
    let mut harness = atlas(&dir, None);
    fs::write(
        dir.join("prefs/beta.md"),
        "Beta links to [[delta]] now.
",
    )
    .expect("edit beta");
    wait_for_reload(&mut harness, |app| {
        app.vault
            .page_by_path("prefs/beta")
            .is_some_and(|page| page.body.contains("now"))
    });
    check_goes_quiet(&mut harness, "after a live reload", false, &mut failures);
    drop(harness);
    remove_copy(&dir);

    assert!(failures.is_empty(), "{failures:#?}");
}
