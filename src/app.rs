//! The egui front end: graph canvas, command-palette search, kind filters, detail panel and
//! status line. It owns no vault logic; everything it shows comes from `vault`, `search` and
//! `layout`.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use eframe::egui::{
    self, Align2, Color32, ColorImage, CornerRadius, FontId, Id, Key, Margin, Modifiers,
    PointerButton, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, TextStyle, Vec2, WidgetInfo,
    accesskit::Role, epaint, vec2,
};
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};

use crate::history::History;
use crate::layout::{Layout, LayoutNode};
use crate::placement;
use crate::recent::{Heading, recent};
use crate::search::{Hit, Query, SearchIndex};
use crate::vault::{self, Kind, KindSet, LinkOrigin, MAX_KINDS, PageId, Slots, Vault};
use crate::view::{self, ViewState};

mod overlay;
mod recent;
mod results;
mod setup;

use overlay::{Overlay, Stop};
use recent::Listing;
use setup::Root;
#[cfg(test)]
use tests::launch;

const CANVAS: Color32 = Color32::from_rgb(0x0A, 0x0D, 0x13);
const CANVAS_GLOW: Color32 = Color32::from_rgb(0x13, 0x19, 0x26);
const PANEL: Color32 = Color32::from_rgb(0x0F, 0x13, 0x1B);
const RAISED: Color32 = Color32::from_rgb(0x17, 0x1D, 0x28);
const BORDER: Color32 = Color32::from_rgb(0x24, 0x2C, 0x3A);
const TEXT: Color32 = Color32::from_rgb(0xDA, 0xE0, 0xEA);
const TEXT_WEAK: Color32 = Color32::from_rgb(0x84, 0x8F, 0xA3);
const ACCENT: Color32 = Color32::from_rgb(0x82, 0xAA, 0xFF);

const WINDOW_SIZE: Vec2 = vec2(1600.0, 1000.0);
const MIN_WINDOW_SIZE: Vec2 = vec2(960.0, 600.0);
const LAYOUT_STEPS_PER_FRAME: usize = 3;
const CAMERA_SECONDS: f64 = 0.6;
const SEARCH_ROWS_SHOWN: usize = 40;
/// Result rows in view at once; the list scrolls for the rest.
const SEARCH_ROWS_IN_VIEW: f32 = 6.0;
const RELOAD_POLL: Duration = Duration::from_secs(2);

/// What the window opens on.
pub enum Start {
    Atlas(Box<Opened>),
    /// The saved folder: the atlas when it still reads as a vault, else the setup screen
    /// saying why not.
    Saved(PathBuf),
    /// The setup screen, with `error` under its path field.
    Setup {
        error: Option<String>,
    },
}

#[derive(Default)]
pub struct StartOptions {
    pub select: Option<String>,
    pub query: Option<String>,
    pub screenshot: Option<PathBuf>,
}

type ShotOutcome = Arc<Mutex<Option<Result<(), String>>>>;

/// `settings_file` is where a folder chosen on the setup screen is saved, and `views` the folder
/// of view files; without it no view is kept.
pub fn run(
    start: Start,
    options: StartOptions,
    settings_file: Option<PathBuf>,
    views: Option<PathBuf>,
) -> Result<(), String> {
    let wants_screenshot = options.screenshot.is_some();
    let outcome: ShotOutcome = Arc::default();
    let app_outcome = outcome.clone();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Brain Atlas")
        .with_inner_size(WINDOW_SIZE)
        .with_min_inner_size(MIN_WINDOW_SIZE)
        // A screenshot run opens without taking keyboard focus from whatever the user is doing.
        .with_active(!wants_screenshot);
    if let Some((work_area, frame)) = placement::desktop() {
        let (outer_pos, inner) = placement::right_edge(work_area, WINDOW_SIZE, frame);
        viewport = viewport
            .with_position(outer_pos)
            .with_inner_size(inner)
            .with_min_inner_size(MIN_WINDOW_SIZE.min(inner));
    }
    let native = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    let tour_done = settings_file
        .as_ref()
        .map(|file| file.with_file_name("tour-done"));
    eframe::run_native(
        "Brain Atlas",
        native,
        Box::new(move |cc| {
            Ok(Box::new(Root::new(
                &cc.egui_ctx,
                start,
                options,
                app_outcome,
                settings_file,
                tour_done,
                views,
            )))
        }),
    )
    .map_err(|err| err.to_string())?;

    if !wants_screenshot {
        return Ok(());
    }
    let result = outcome
        .lock()
        .map_err(|_| "screenshot state poisoned".to_string())?
        .take();
    result.unwrap_or_else(|| Err("window closed before the screenshot was taken".into()))
}

/// A vault read for the atlas, with the view it was last left in.
pub struct Opened {
    vault: Vault,
    stamp: vault::Stamp,
    /// Where the view is kept; `None` keeps none.
    view_file: Option<PathBuf>,
    view: ViewState,
}

/// Read the vault at `root` with the colours its view file in `views` keeps. Without `views` the
/// vault opens as on a first run and its view is not kept.
pub fn open(root: &Path, views: Option<&Path>) -> io::Result<Opened> {
    let view_file = views.map(|views| view::file(views, root));
    let view = view_file.as_deref().map(view::read).unwrap_or_default();
    let (vault, stamp) = Vault::stamp_then_load(root, &view.colors)?;
    Ok(Opened {
        vault,
        stamp,
        view_file,
        view,
    })
}

fn kind_color(kind: Kind) -> Color32 {
    let [r, g, b] = kind.color();
    Color32::from_rgb(r, g, b)
}

fn with_alpha(color: Color32, alpha: f32) -> Color32 {
    let [r, g, b, _] = color.to_array();
    Color32::from_rgba_unmultiplied(r, g, b, (alpha.clamp(0.0, 1.0) * 255.0) as u8)
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The visible part of the vault as a graph: which pages are nodes, which links are edges.
struct Graph {
    layout: Layout,
    nodes: Vec<PageId>,
    /// Layout slot of each page, by page index; `None` when filtered out.
    slot: Vec<Option<usize>>,
    edges: Vec<(usize, usize)>,
    neighbors: Vec<Vec<usize>>,
    radius: Vec<f32>,
}

impl Graph {
    fn new() -> Graph {
        Graph {
            layout: Layout::new(),
            nodes: Vec::new(),
            slot: Vec::new(),
            edges: Vec::new(),
            neighbors: Vec::new(),
            radius: Vec::new(),
        }
    }

    fn rebuild(&mut self, vault: &Vault, kinds: KindSet, show_index_links: bool) {
        self.nodes = vault
            .pages
            .iter()
            .filter(|page| kinds.contains(page.kind))
            .map(|page| page.id)
            .collect();
        self.slot = vec![None; vault.pages.len()];
        for (slot, id) in self.nodes.iter().enumerate() {
            self.slot[id.index()] = Some(slot);
        }
        self.edges = vault
            .links
            .iter()
            .filter(|link| show_index_links || link.origin == LinkOrigin::Body)
            .filter_map(|link| Some((self.slot[link.from.index()]?, self.slot[link.to.index()]?)))
            .collect();
        self.neighbors = vec![Vec::new(); self.nodes.len()];
        for &(a, b) in &self.edges {
            self.neighbors[a].push(b);
            self.neighbors[b].push(a);
        }
        self.radius = self
            .neighbors
            .iter()
            .map(|n| 4.5 + 2.3 * (n.len() as f32).sqrt())
            .collect();
        let layout_nodes: Vec<LayoutNode> = self
            .nodes
            .iter()
            .map(|&id| {
                let page = vault.page(id);
                LayoutNode {
                    key: page.rel_path.clone(),
                    group: page.kind.index(),
                }
            })
            .collect();
        self.layout.set_graph(&layout_nodes, &self.edges);
    }

    fn pos(&self, slot: usize) -> Vec2 {
        let [x, y] = self.layout.position(slot);
        vec2(x, y)
    }

    fn bounds(&self, slots: impl Iterator<Item = usize>) -> Option<Rect> {
        slots.fold(None, |acc: Option<Rect>, slot| {
            let p = self.pos(slot).to_pos2();
            let r = Rect::from_center_size(p, Vec2::splat(self.radius[slot] * 2.0));
            Some(acc.map_or(r, |acc| acc.union(r)))
        })
    }
}

#[derive(Clone, Copy)]
struct View {
    center: Vec2,
    zoom: f32,
}

struct Camera {
    view: View,
    flight: Option<(View, View, f64)>,
}

impl Camera {
    fn to_screen(&self, canvas: Rect, world: Vec2) -> Pos2 {
        canvas.center() + (world - self.view.center) * self.view.zoom
    }

    fn to_world(&self, canvas: Rect, screen: Pos2) -> Vec2 {
        self.view.center + (screen - canvas.center()) / self.view.zoom
    }

    /// Node radii grow slower than distances so a zoomed-out graph stays readable.
    fn node_scale(&self) -> f32 {
        self.view.zoom.powf(0.6)
    }

    fn fit(canvas: Rect, bounds: Rect, margin: f32, max_zoom: f32) -> View {
        let bounds = bounds.expand(margin);
        let zoom = (canvas.width() / bounds.width()).min(canvas.height() / bounds.height());
        View {
            center: bounds.center().to_vec2(),
            zoom: zoom.clamp(0.05, max_zoom),
        }
    }

    fn fly_to(&mut self, target: View, now: f64) {
        self.flight = Some((self.view, target, now));
    }

    /// Advance an eased flight. Returns true while still moving.
    fn tick(&mut self, now: f64) -> bool {
        let Some((from, to, start)) = self.flight else {
            return false;
        };
        let t = (((now - start) / CAMERA_SECONDS) as f32).clamp(0.0, 1.0);
        let eased = if t < 0.5 {
            4.0 * t * t * t
        } else {
            1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
        };
        self.view.center = from.center + (to.center - from.center) * eased;
        self.view.zoom = (from.zoom.ln() + (to.zoom.ln() - from.zoom.ln()) * eased).exp();
        if t >= 1.0 {
            self.flight = None;
        }
        self.flight.is_some()
    }
}

#[derive(Default)]
struct SearchState {
    query: String,
    hits: Vec<Hit>,
    /// With the box empty and every kind shown, `hits` is the recent list; these are its
    /// headings, by the row each one stands above.
    headings: Vec<(usize, String)>,
    cursor: usize,
    open: bool,
    computed_for: Option<(String, KindSet)>,
    /// Per page index: matched by a non-empty query.
    matched: Vec<bool>,
    scroll_to_cursor: bool,
}

impl SearchState {
    fn is_active(&self) -> bool {
        !self.query.trim().is_empty()
    }

    fn refresh(&mut self, index: &SearchIndex, vault: &Vault, history: &History, kinds: KindSet) {
        if self
            .computed_for
            .as_ref()
            .is_some_and(|(q, k)| *q == self.query && *k == kinds)
        {
            return;
        }
        self.headings.clear();
        if !self.is_active() && kinds.is_all() {
            self.hits.clear();
            for group in recent(vault, &history.visited()) {
                let heading = match group.heading {
                    Heading::Visited => "Visited".to_string(),
                    Heading::Updated(date) => date,
                };
                self.headings.push((self.hits.len(), heading));
                self.hits.extend(group.pages.into_iter().map(|page| Hit {
                    page,
                    score: 0,
                    line: None,
                }));
            }
        } else {
            self.hits = index.search_with_line_limit(&self.query, kinds, SEARCH_ROWS_SHOWN);
        }
        self.cursor = 0;
        self.matched = vec![false; vault.pages.len()];
        if self.is_active() {
            for hit in &self.hits {
                self.matched[hit.page.index()] = true;
            }
        }
        self.computed_for = Some((self.query.clone(), kinds));
    }
}

/// The selected page's body, with wikilinks rewritten to `atlas:<id>` links that the viewer
/// reports back as clicks.
struct RenderedBody {
    page: PageId,
    markdown: String,
    targets: Vec<(String, PageId)>,
}

fn linked_markdown(vault: &Vault, page: PageId) -> RenderedBody {
    let page_ref = vault.page(page);
    let body = without_title_heading(&page_ref.body, &page_ref.title);
    let mut markdown = String::with_capacity(body.len() + 256);
    let mut targets = Vec::new();
    let mut last = 0;
    for link in vault::wikilinks(body) {
        markdown.push_str(&body[last..link.range.start]);
        let label = link
            .label
            .unwrap_or(link.target)
            .replace('[', "\\[")
            .replace(']', "\\]");
        match vault.resolve(link.target) {
            Some(id) => {
                let destination = format!("atlas:{}", id.0);
                markdown.push_str(&format!("[{label}]({destination})"));
                targets.push((destination, id));
            }
            None => markdown.push_str(&label),
        }
        last = link.range.end;
    }
    markdown.push_str(&body[last..]);
    RenderedBody {
        page,
        markdown,
        targets,
    }
}

/// The panel already shows the title, so drop a leading `# Title` line from the body.
fn without_title_heading<'a>(body: &'a str, title: &str) -> &'a str {
    let trimmed = body.trim_start();
    match trimmed.split_once('\n') {
        Some((first, rest)) if first.trim_end().strip_prefix("# ") == Some(title) => rest,
        None if trimmed.trim_end().strip_prefix("# ") == Some(title) => "",
        _ => body,
    }
}

struct Screenshot {
    path: PathBuf,
    outcome: ShotOutcome,
    ready_frames: u32,
    requested: bool,
}

struct AtlasApp {
    vault: Vault,
    index: SearchIndex,
    stats: vault::Stats,
    unlinked: Vec<PageId>,
    graph: Graph,
    camera: Camera,
    camera_placed: bool,
    canvas: Rect,
    kinds: KindSet,
    kind_counts: [usize; MAX_KINDS],
    show_index_links: bool,
    selected: Option<PageId>,
    /// What the detail panel lists while `selected` is `None`.
    listing: Listing,
    hovered: Option<usize>,
    dragging: Option<usize>,
    search: SearchState,
    history: History,
    focus_search: bool,
    body: Option<RenderedBody>,
    markdown_cache: CommonMarkCache,
    copied_at: Option<f64>,
    reloads: Option<Receiver<Vault>>,
    notice: Option<String>,
    screenshot: Option<Screenshot>,
    /// Set when the status bar path was clicked; `Root` then shows the setup screen.
    change_vault: bool,
    overlay: Option<Overlay>,
    /// The file whose presence records that the tour was seen.
    tour_done: Option<PathBuf>,
    /// Where the view is kept; `None` keeps none.
    view_file: Option<PathBuf>,
}

impl AtlasApp {
    /// The tour starts when `tour_done` is given and absent, unless the command line asked for
    /// a page, a search or a screenshot.
    fn new(
        ctx: &egui::Context,
        opened: Opened,
        options: StartOptions,
        outcome: ShotOutcome,
        tour_done: Option<PathBuf>,
    ) -> AtlasApp {
        let Opened {
            vault,
            stamp,
            view_file,
            view,
        } = opened;
        apply_theme(ctx);
        let scripted =
            options.select.is_some() || options.query.is_some() || options.screenshot.is_some();
        let overlay = (!scripted && tour_done.as_ref().is_some_and(|marker| !marker.exists()))
            .then_some(Overlay::Tour(Stop::Search));
        let screenshot = options
            .screenshot
            .map(|path| Screenshot::new(path, outcome));
        let reloads = screenshot
            .is_none()
            .then(|| spawn_watcher(vault.root.clone(), vault.kinds.slots(), stamp, ctx.clone()));
        let (stats, unlinked) = vault.stats_and_unlinked();
        let mut app = AtlasApp {
            index: SearchIndex::new(&vault),
            stats,
            unlinked,
            graph: Graph::new(),
            camera: Camera {
                view: View {
                    center: Vec2::ZERO,
                    zoom: 1.0,
                },
                flight: None,
            },
            camera_placed: false,
            canvas: Rect::NOTHING,
            kinds: view.shown(&vault.kinds),
            kind_counts: [0; MAX_KINDS],
            show_index_links: view.index_links,
            selected: None,
            listing: Listing::Recent,
            hovered: None,
            dragging: None,
            search: SearchState::default(),
            history: History::default(),
            focus_search: false,
            body: None,
            markdown_cache: CommonMarkCache::default(),
            copied_at: None,
            reloads,
            notice: None,
            screenshot,
            change_vault: false,
            overlay,
            tour_done,
            view_file,
            vault,
        };
        app.count_kinds();
        app.graph
            .rebuild(&app.vault, app.kinds, app.show_index_links);
        // Settle before the first frame: the graph opens finished instead of wobbling into place.
        while !app.graph.layout.step() {}
        // The file has other slots on a first run, or when a folder came or went since.
        if view.colors != app.vault.kinds.slots() {
            app.save_view();
        }

        if let Some(name) = options.select {
            match app.vault.resolve(&name) {
                Some(id) => app.selected = Some(id),
                None => app.notice = Some(format!("no page named \"{name}\"")),
            }
        }
        if let Some(query) = options.query {
            app.search.query = query;
            app.search.open = true;
            app.focus_search = true;
        }
        app
    }

    fn count_kinds(&mut self) {
        self.kind_counts = [0; MAX_KINDS];
        for page in &self.vault.pages {
            self.kind_counts[page.kind.index()] += 1;
        }
    }

    fn apply_vault(&mut self, vault: Vault) {
        let selected_path = self.selected.map(|id| self.vault.page(id).rel_path.clone());
        let slots_changed = vault.kinds.slots() != self.vault.kinds.slots();
        self.kinds = vault.kinds.carry(&self.vault.kinds, self.kinds);
        self.vault = vault;
        self.index = SearchIndex::new(&self.vault);
        (self.stats, self.unlinked) = self.vault.stats_and_unlinked();
        self.selected = selected_path
            .and_then(|path| self.vault.page_by_path(&path))
            .map(|page| page.id);
        self.hovered = None;
        self.dragging = None;
        self.body = None;
        self.search.computed_for = None;
        self.count_kinds();
        self.graph
            .rebuild(&self.vault, self.kinds, self.show_index_links);
        if slots_changed {
            self.save_view();
        }
    }

    fn set_kinds(&mut self, kinds: KindSet) {
        self.kinds = kinds;
        self.hovered = None;
        self.dragging = None;
        self.graph
            .rebuild(&self.vault, self.kinds, self.show_index_links);
        self.save_view();
    }

    /// Write the view file, when the vault keeps one, so the next run opens the vault as it is
    /// shown now.
    fn save_view(&mut self) {
        let Some(file) = &self.view_file else {
            return;
        };
        let view = ViewState::new(&self.vault.kinds, self.kinds, self.show_index_links);
        if let Err(err) = view::write(file, &view) {
            self.notice = Some(err);
        }
    }

    /// Open a page as a step that Back returns from.
    fn select(&mut self, page: PageId, fly: bool, now: f64) {
        self.history.visit(&self.vault.page(page).rel_path);
        self.search.computed_for = None;
        self.show(page, fly, now);
    }

    /// Go back, or forward, to the nearest page in the history that still exists.
    fn step_history(&mut self, back: bool, now: f64) {
        let vault = &self.vault;
        let exists = |path: &str| vault.page_by_path(path).is_some();
        let target = if back {
            self.history.back(exists)
        } else {
            self.history.forward(exists)
        };
        self.search.computed_for = None;
        if let Some(page) =
            target.and_then(|path| self.vault.page_by_path(&path).map(|page| page.id))
        {
            self.show(page, true, now);
        }
    }

    /// Select a page and, when asked, fly the camera to it and its neighbours.
    fn show(&mut self, page: PageId, fly: bool, now: f64) {
        let kind = self.vault.page(page).kind;
        if !self.kinds.contains(kind) {
            let mut kinds = self.kinds;
            kinds.toggle(kind);
            self.set_kinds(kinds);
        }
        self.selected = Some(page);
        if fly && let Some(target) = self.neighbourhood_view(page) {
            if self.screenshot.is_some() {
                self.camera.view = target;
            } else {
                self.camera.fly_to(target, now);
            }
        }
    }

    fn neighbourhood_view(&self, page: PageId) -> Option<View> {
        let slot = self.graph.slot[page.index()]?;
        let around = std::iter::once(slot).chain(self.graph.neighbors[slot].iter().copied());
        let bounds = self.graph.bounds(around)?;
        Some(Camera::fit(self.canvas, bounds, 90.0, 1.8).max_zoom_out(0.75))
    }

    fn fit_all_view(&self) -> Option<View> {
        let bounds = self.graph.bounds(0..self.graph.nodes.len())?;
        Some(Camera::fit(self.canvas, bounds, 40.0, 2.5))
    }

    fn choose_hit(&mut self, index: usize, now: f64) {
        if let Some(page) = self.search.hits.get(index).map(|hit| hit.page) {
            self.search.open = false;
            self.select(page, true, now);
        }
    }

    fn clear_search(&mut self, ctx: &egui::Context) {
        self.search.query.clear();
        self.search.open = false;
        ctx.memory_mut(|m| m.surrender_focus(search_id()));
    }

    fn handle_keys(&mut self, ctx: &egui::Context, now: f64) {
        let text_focused = ctx.text_edit_focused();
        let (focus_search, slash, fit, escape, up, down, enter) = ctx.input_mut(|i| {
            let focus_search = i.consume_key(Modifiers::COMMAND, Key::K)
                || i.consume_key(Modifiers::COMMAND, Key::F);
            let slash = !text_focused && i.consume_key(Modifiers::NONE, Key::Slash);
            if slash {
                i.events
                    .retain(|event| !matches!(event, egui::Event::Text(t) if t == "/"));
            }
            let fit = !text_focused && i.consume_key(Modifiers::NONE, Key::F);
            let escape = i.consume_key(Modifiers::NONE, Key::Escape);
            let navigating = self.search.open && !self.search.hits.is_empty();
            let up = navigating && i.consume_key(Modifiers::NONE, Key::ArrowUp);
            let down = navigating && i.consume_key(Modifiers::NONE, Key::ArrowDown);
            let enter = navigating && i.consume_key(Modifiers::NONE, Key::Enter);
            (focus_search, slash, fit, escape, up, down, enter)
        });
        let (back, forward) = ctx.input_mut(|i| {
            (
                i.consume_key(Modifiers::ALT, Key::ArrowLeft)
                    || i.pointer.button_pressed(PointerButton::Extra1),
                i.consume_key(Modifiers::ALT, Key::ArrowRight)
                    || i.pointer.button_pressed(PointerButton::Extra2),
            )
        });
        if back || forward {
            self.step_history(back, now);
        }
        if !text_focused && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Questionmark)) {
            self.overlay = Some(Overlay::Keys);
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Enter))
            && let Some(file) = self.selected.and_then(|page| self.vault.file(page))
        {
            self.notice = open_file(&file).err();
        }

        if focus_search || slash {
            self.focus_search = true;
            self.search.open = true;
        }
        if fit && let Some(view) = self.fit_all_view() {
            self.camera.fly_to(view, now);
        }
        if escape {
            if self.search.open || self.search.is_active() {
                self.clear_search(ctx);
            } else if self.selected.is_some() {
                self.selected = None;
            } else {
                self.listing = Listing::Recent;
            }
        }
        let count = self.search.hits.len().min(SEARCH_ROWS_SHOWN);
        if down && count > 0 {
            self.search.cursor = (self.search.cursor + 1) % count;
            self.search.scroll_to_cursor = true;
        }
        if up && count > 0 {
            self.search.cursor = (self.search.cursor + count - 1) % count;
            self.search.scroll_to_cursor = true;
        }
        if enter {
            self.choose_hit(self.search.cursor, now);
            ctx.memory_mut(|m| m.surrender_focus(search_id()));
        }
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) -> Rect {
        let mut search_rect = Rect::NOTHING;
        egui::Panel::top("top-bar")
            .default_size(58.0)
            .frame(
                egui::Frame::new()
                    .fill(PANEL)
                    .inner_margin(Margin::symmetric(16, 11))
                    .stroke(Stroke::new(1.0, BORDER)),
            )
            .show(ui, |ui| {
                ui.spacing_mut().interact_size.y = 34.0;
                ui.horizontal_wrapped(|ui| {
                    paint_logo(ui);
                    ui.label(
                        egui::RichText::new("Brain Atlas")
                            .size(17.0)
                            .strong()
                            .color(TEXT),
                    );
                    ui.add_space(18.0);
                    search_rect = self.search_box(ui);
                    ui.add_space(14.0);
                    self.kind_chips(ui);
                    let label = if self.show_index_links {
                        "Index links shown"
                    } else {
                        "Index links hidden"
                    };
                    if toggle_pill(ui, label, self.show_index_links).clicked() {
                        self.show_index_links = !self.show_index_links;
                        self.graph
                            .rebuild(&self.vault, self.kinds, self.show_index_links);
                        self.save_view();
                    }
                });
            });
        search_rect
    }

    fn search_box(&mut self, ui: &mut egui::Ui) -> Rect {
        let frame = egui::Frame::new()
            .fill(CANVAS)
            .stroke(Stroke::new(
                1.0,
                if self.search.open {
                    with_alpha(ACCENT, 0.7)
                } else {
                    BORDER
                },
            ))
            .corner_radius(CornerRadius::same(9))
            .inner_margin(Margin::symmetric(10, 6));
        let inner = frame.show(ui, |ui| {
            ui.spacing_mut().interact_size.y = 20.0;
            ui.horizontal(|ui| {
                let (icon, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                paint_search_icon(ui.painter(), icon.center(), TEXT_WEAK);
                let edit = egui::TextEdit::singleline(&mut self.search.query)
                    .id(search_id())
                    .hint_text("Search pages, facts, tags")
                    .frame(egui::Frame::NONE)
                    .font(FontId::proportional(14.5))
                    .desired_width(330.0);
                let response = ui.add(edit);
                if self.focus_search {
                    response.request_focus();
                    self.focus_search = false;
                }
                if response.changed() || response.gained_focus() {
                    self.search.open = true;
                }
                let action_size = vec2(54.0, 20.0);
                if self.search.query.is_empty() {
                    let hint = egui::RichText::new("Ctrl K")
                        .size(11.0)
                        .color(TEXT_WEAK)
                        .monospace();
                    ui.add_sized(action_size, egui::Label::new(hint));
                } else if ui
                    .add_sized(action_size, egui::Button::new("Clear").small())
                    .on_hover_text("Clear search (Esc)")
                    .clicked()
                {
                    self.clear_search(ui.ctx());
                }
            });
        });
        inner.response.rect
    }

    fn kind_chips(&mut self, ui: &mut egui::Ui) {
        for kind in self.vault.kinds.iter() {
            let count = self.kind_counts[kind.index()];
            if count == 0 {
                continue;
            }
            let on = self.kinds.contains(kind);
            if kind_chip(ui, kind, self.vault.kinds.label(kind), count, on).clicked() {
                let mut kinds = self.kinds;
                if ui.input(|i| i.modifiers.shift) {
                    kinds = KindSet::ALL;
                    for other in self.vault.kinds.iter() {
                        if other != kind && self.kind_counts[other.index()] > 0 {
                            kinds.toggle(other);
                        }
                    }
                } else {
                    kinds.toggle(kind);
                }
                self.set_kinds(kinds);
            }
        }
    }

    /// Returns where the folder path is.
    fn status_bar(&mut self, ui: &mut egui::Ui) -> Rect {
        let stats = self.stats;
        let mut folder = Rect::NOTHING;
        egui::Panel::bottom("status")
            .exact_size(28.0)
            .frame(
                egui::Frame::new()
                    .fill(PANEL)
                    .inner_margin(Margin::symmetric(16, 0))
                    .stroke(Stroke::new(1.0, BORDER)),
            )
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    let weak = |text: String| egui::RichText::new(text).size(12.0).color(TEXT_WEAK);
                    ui.label(weak(format!("{} pages", stats.pages)));
                    ui.label(weak("·".into()));
                    ui.label(weak(format!("{} links", stats.links)));
                    for (listing, count, label, color, hint) in [
                        (
                            Listing::Unresolved,
                            stats.unresolved,
                            "unresolved",
                            kind_color(Kind::MISSING),
                            "Show or hide the broken links",
                        ),
                        (
                            Listing::Unlinked,
                            stats.orphans,
                            "unlinked",
                            ACCENT,
                            "Pages with no links in or out, ignoring index links",
                        ),
                    ] {
                        ui.label(weak("·".into()));
                        let text = weak(format!("{count} {label}"));
                        if count == 0 {
                            ui.label(text);
                        } else if ui
                            .add(egui::Label::new(text.color(color)).sense(Sense::click()))
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(hint)
                            .clicked()
                        {
                            let listed = self.selected.is_none() && self.listing == listing;
                            self.selected = None;
                            self.listing = if listed { Listing::Recent } else { listing };
                        }
                    }
                    if self.graph.nodes.len() < self.vault.pages.len() {
                        ui.label(weak("·".into()));
                        ui.label(weak(format!(
                            "showing {} of {}",
                            self.graph.nodes.len(),
                            self.vault.pages.len()
                        )));
                        if ui
                            .small_button("Show all")
                            .on_hover_text("Restore all folder filters")
                            .clicked()
                        {
                            self.set_kinds(KindSet::ALL);
                        }
                    }
                    if let Some(notice) = &self.notice {
                        ui.label(weak("·".into()));
                        ui.label(
                            egui::RichText::new(notice)
                                .size(12.0)
                                .color(kind_color(Kind::MISSING)),
                        );
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let keys = egui::Button::new(weak("?".into())).min_size(vec2(20.0, 18.0));
                        if ui.add(keys).on_hover_text("Keys").clicked() {
                            self.overlay = Some(Overlay::Keys);
                        }
                        let path =
                            egui::Label::new(weak(display_path(&self.vault.root)).monospace())
                                .truncate()
                                .sense(Sense::click());
                        let path = ui
                            .add(path)
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text("Change vault");
                        folder = path.rect;
                        if path.clicked() {
                            self.change_vault = true;
                        }
                    });
                });
            });
        folder
    }

    /// Returns where the panel is.
    fn detail_panel(&mut self, ui: &mut egui::Ui, now: f64) -> Rect {
        let mut navigate: Option<PageId> = None;
        let panel = egui::Panel::right("detail")
            .default_size(600.0)
            .size_range(320.0..=720.0)
            .frame(
                egui::Frame::new()
                    .fill(PANEL)
                    .inner_margin(Margin::same(0))
                    .stroke(Stroke::new(1.0, BORDER)),
            )
            .show(ui, |ui| {
                if self.selected.is_none() {
                    recent::key_hints(ui);
                } else {
                    self.page_navigation(ui, now);
                }
                let scroll_id = match self.selected {
                    Some(id) => egui::IdSalt::new(&self.vault.page(id).rel_path),
                    None => egui::IdSalt::new(self.listing),
                };
                egui::ScrollArea::vertical()
                    .id_salt(scroll_id)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        egui::Frame::new()
                            .inner_margin(Margin::symmetric(22, 20))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                navigate = match (self.selected, self.listing) {
                                    (Some(page), _) => self.page_details(ui, page, now),
                                    (None, Listing::Recent) => self.recent_list(ui),
                                    (None, Listing::Unresolved) => self.unresolved_list(ui),
                                    (None, Listing::Unlinked) => self.unlinked_list(ui),
                                };
                            });
                    });
            })
            .response
            .rect;
        if let Some(page) = navigate {
            self.select(page, true, now);
        }
        panel
    }

    fn page_navigation(&mut self, ui: &mut egui::Ui, now: f64) {
        let exists = |path: &str| self.vault.page_by_path(path).is_some();
        let back = self.history.can_go_back(exists);
        let forward = self.history.can_go_forward(exists);
        egui::Panel::top("page-navigation")
            .exact_size(42.0)
            .frame(
                egui::Frame::new()
                    .fill(PANEL)
                    .inner_margin(Margin::symmetric(14, 0)),
            )
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    if ui
                        .add_enabled(back, egui::Button::new("← Back"))
                        .on_hover_text("Alt Left")
                        .clicked()
                    {
                        self.step_history(true, now);
                    }
                    if ui
                        .add_enabled(forward, egui::Button::new("Forward →"))
                        .on_hover_text("Alt Right")
                        .clicked()
                    {
                        self.step_history(false, now);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Close note").clicked() {
                            self.selected = None;
                        }
                    });
                });
            });
    }

    /// Returns a page to navigate to when a link in the panel was clicked.
    fn page_details(&mut self, ui: &mut egui::Ui, id: PageId, now: f64) -> Option<PageId> {
        let mut navigate = None;
        let page = self.vault.page(id);

        ui.horizontal_wrapped(|ui| {
            kind_badge(ui, page.kind, self.vault.kinds.label(page.kind));
            for tag in &page.tags {
                tag_chip(ui, tag);
            }
        });
        ui.add_space(10.0);
        ui.label(
            egui::RichText::new(&page.title)
                .size(21.0)
                .strong()
                .color(TEXT),
        );
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(&page.rel_path)
                    .monospace()
                    .size(12.0)
                    .color(TEXT_WEAK),
            );
            if page.kind != Kind::MISSING {
                if ui
                    .small_button("Open file")
                    .on_hover_text("Ctrl Enter")
                    .clicked()
                    && let Some(file) = self.vault.file(id)
                {
                    self.notice = open_file(&file).err();
                }
                let link = self.vault.link_to(id);
                if ui
                    .small_button("Copy link")
                    .on_hover_text(link.as_str())
                    .clicked()
                {
                    ui.ctx().copy_text(link);
                }
            }
        });

        let mut facts = Vec::new();
        if let Some(updated) = &page.updated {
            facts.push(format!("updated {updated}"));
        }
        if let Some(days) = page.review_days {
            facts.push(format!("review every {days} d"));
        }
        if !facts.is_empty() {
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(facts.join("  ·  "))
                    .size(12.5)
                    .color(TEXT_WEAK),
            );
        }

        results::matches_block(ui, &page.body, &Query::new(&self.search.query));

        if let Some(verify) = page.verify.clone() {
            ui.add_space(14.0);
            section_heading(ui, "Verify");
            egui::Frame::new()
                .fill(CANVAS)
                .stroke(Stroke::new(1.0, BORDER))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(&verify)
                                .monospace()
                                .size(12.0)
                                .color(TEXT),
                        )
                        .wrap(),
                    );
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let copied = self.copied_at.is_some_and(|at| now - at < 1.5);
                        let label = if copied { "Copied" } else { "Copy command" };
                        if ui
                            .add(egui::Button::new(egui::RichText::new(label).size(12.0)))
                            .clicked()
                        {
                            ui.ctx().copy_text(verify.clone());
                            self.copied_at = Some(now);
                            ui.ctx().request_repaint_after(Duration::from_millis(1600));
                        }
                    });
                });
        }

        if page.kind == Kind::MISSING {
            ui.add_space(14.0);
            ui.label(
                egui::RichText::new("No file in the vault has this name. Pages below link to it.")
                    .color(kind_color(Kind::MISSING)),
            );
        } else {
            ui.add_space(16.0);
            ui.separator();
            ui.add_space(8.0);
            if self.body.as_ref().is_none_or(|body| body.page != id) {
                self.body = Some(linked_markdown(&self.vault, id));
            }
            if let Some(body) = &self.body {
                self.markdown_cache.link_hooks_clear();
                for (destination, _) in &body.targets {
                    self.markdown_cache.add_link_hook(destination.clone());
                }
                CommonMarkViewer::new().show(ui, &mut self.markdown_cache, &body.markdown);
                navigate = body
                    .targets
                    .iter()
                    .find(|(destination, _)| {
                        self.markdown_cache.get_link_hook(destination) == Some(true)
                    })
                    .map(|&(_, target)| target);
            }
        }

        let page = self.vault.page(id);
        let outgoing: Vec<PageId> = self
            .vault
            .links
            .iter()
            .filter(|l| l.from == id)
            .map(|l| l.to)
            .collect();
        let incoming: Vec<PageId> = self
            .vault
            .links
            .iter()
            .filter(|l| l.to == id)
            .map(|l| l.from)
            .collect();
        if page.kind != Kind::MISSING {
            ui.add_space(18.0);
            section_heading(ui, &format!("Links out  {}", outgoing.len()));
            navigate = navigate.or(self.link_list(ui, &outgoing));
        }
        ui.add_space(14.0);
        section_heading(ui, &format!("Backlinks  {}", incoming.len()));
        navigate.or(self.link_list(ui, &incoming))
    }

    fn link_list(&self, ui: &mut egui::Ui, pages: &[PageId]) -> Option<PageId> {
        if pages.is_empty() {
            ui.label(egui::RichText::new("none").color(TEXT_WEAK));
            return None;
        }
        let mut clicked = None;
        for &id in pages {
            let page = self.vault.page(id);
            let sections = vec![
                (page.slug.clone(), 13.5, TEXT),
                (format!("   {}", page.summary), 12.5, TEXT_WEAK),
            ];
            if link_row(ui, page.kind, &page.slug, sections).clicked() {
                clicked = Some(id);
            }
        }
        clicked
    }

    fn results_popup(&mut self, ctx: &egui::Context, anchor: Rect, now: f64) {
        let show = self.search.open
            && (self.search.is_active() || !self.kinds.is_all() || !self.search.hits.is_empty());
        if !show {
            return;
        }
        let width = 560.0;
        let top = self.canvas.top().max(anchor.bottom() + 8.0);
        let mut chosen = None;
        egui::Area::new(Id::unique("search-results"))
            .order(egui::Order::Foreground)
            .fixed_pos(Pos2::new(anchor.left(), top))
            .fade_in(false)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(RAISED)
                    .stroke(Stroke::new(1.0, BORDER))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::same(8))
                    .shadow(epaint::Shadow {
                        offset: [0, 10],
                        blur: 28,
                        spread: 0,
                        color: Color32::from_black_alpha(150),
                    })
                    .show(ui, |ui| {
                        ui.set_width(width);
                        let total = self.search.hits.len();
                        let summary = match total {
                            _ if !self.search.headings.is_empty() => {
                                "Visited and recently updated".to_string()
                            }
                            0 => format!("No pages match \"{}\"", self.search.query.trim()),
                            1 => "1 page".to_string(),
                            n if n > SEARCH_ROWS_SHOWN => {
                                format!("{n} pages, top {SEARCH_ROWS_SHOWN} shown")
                            }
                            n => format!("{n} pages"),
                        };
                        ui.horizontal(|ui| {
                            ui.add_space(6.0);
                            ui.label(egui::RichText::new(summary).size(12.0).color(TEXT_WEAK));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.add_space(6.0);
                                    ui.label(
                                        egui::RichText::new(
                                            "Up/Down choose · Enter open · Esc clear",
                                        )
                                        .size(11.5)
                                        .color(TEXT_WEAK),
                                    );
                                },
                            );
                        });
                        if total == 0 {
                            return;
                        }
                        ui.add_space(4.0);
                        let query = Query::new(&self.search.query);
                        let spacing = ui.spacing().item_spacing.y;
                        let in_view = SEARCH_ROWS_IN_VIEW
                            * (results::row_height(ui.ctx()) + spacing)
                            - spacing;
                        let available = self.canvas.bottom() - ui.next_widget_position().y - 10.0;
                        let in_view = in_view.min(available.max(results::row_height(ui.ctx())));
                        egui::ScrollArea::vertical()
                            .max_height(in_view)
                            // The area keeps its last size; this lets the list grow past it.
                            .min_scrolled_height(in_view)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                for (row, hit) in
                                    self.search.hits.iter().take(SEARCH_ROWS_SHOWN).enumerate()
                                {
                                    if let Some((_, heading)) =
                                        self.search.headings.iter().find(|(at, _)| *at == row)
                                    {
                                        ui.add_space(if row == 0 { 2.0 } else { 8.0 });
                                        ui.horizontal(|ui| {
                                            ui.add_space(8.0);
                                            section_heading(ui, heading);
                                        });
                                    }
                                    let active = row == self.search.cursor;
                                    let page = self.vault.page(hit.page);
                                    let response = results::row(
                                        ui,
                                        page,
                                        self.vault.kinds.label(page.kind),
                                        hit.line.as_ref(),
                                        &query,
                                        active,
                                    );
                                    if active && self.search.scroll_to_cursor {
                                        response.scroll_to_me(None);
                                    }
                                    if response.clicked() {
                                        chosen = Some(row);
                                    }
                                    if response.hovered() && ui.input(|i| i.pointer.is_moving()) {
                                        self.search.cursor = row;
                                    }
                                }
                            });
                        self.search.scroll_to_cursor = false;
                    });
            });
        if let Some(row) = chosen {
            self.choose_hit(row, now);
        }
    }

    fn canvas(&mut self, ui: &mut egui::Ui, now: f64) {
        let rect = ui.max_rect();
        self.canvas = rect;
        let response = ui.allocate_rect(rect, Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        paint_backdrop(&painter, rect);

        if !self.camera_placed && rect.is_positive() {
            self.camera_placed = true;
            if let Some(view) = self.fit_all_view() {
                if self.screenshot.is_some() {
                    self.camera.view = view;
                } else {
                    // Open slightly wide and ease in.
                    self.camera.view = View {
                        center: view.center,
                        zoom: view.zoom * 0.82,
                    };
                    self.camera.fly_to(view, now);
                }
            }
            if let Some(page) = self.selected {
                self.select(page, true, now);
            }
        }

        let pointer = response.hover_pos();
        self.hovered = match self.dragging {
            Some(slot) => Some(slot),
            None => pointer.and_then(|p| self.node_at(rect, p)),
        };

        if response.hovered() {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            let factor = pinch * (scroll * 0.0016).exp();
            if (factor - 1.0).abs() > 1e-4
                && let Some(p) = pointer
            {
                let anchor = self.camera.to_world(rect, p);
                self.camera.flight = None;
                self.camera.view.zoom = (self.camera.view.zoom * factor).clamp(0.05, 8.0);
                self.camera.view.center = anchor - (p - rect.center()) / self.camera.view.zoom;
            }
        }

        if response.drag_started() {
            // By the frame a drag is recognised the pointer may have left the node it pressed.
            self.dragging = ui
                .input(|i| i.pointer.press_origin())
                .and_then(|origin| self.node_at(rect, origin));
            self.search.open = false;
        }
        if response.dragged() {
            match self.dragging {
                Some(slot) => {
                    if let Some(p) = response.interact_pointer_pos() {
                        let world = self.camera.to_world(rect, p);
                        self.graph.layout.drag(slot, [world.x, world.y]);
                    }
                }
                None => {
                    self.camera.flight = None;
                    self.camera.view.center -= response.drag_delta() / self.camera.view.zoom;
                }
            }
        }
        if response.drag_stopped() {
            self.dragging = None;
        }
        if response.clicked() {
            self.search.open = false;
            ui.ctx().memory_mut(|m| m.surrender_focus(search_id()));
            match self.hovered.map(|slot| self.graph.nodes[slot]) {
                Some(page) => self.select(page, false, now),
                None => self.selected = None,
            }
        }
        if self.dragging.is_some() || response.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if self.hovered.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }

        self.paint_graph(&painter, rect);
        if let (Some(slot), None) = (self.hovered, self.dragging) {
            self.paint_hover_card(&painter, rect, slot, pointer);
        }
    }

    fn node_at(&self, canvas: Rect, pointer: Pos2) -> Option<usize> {
        let scale = self.camera.node_scale();
        (0..self.graph.nodes.len())
            .map(|slot| {
                let center = self.camera.to_screen(canvas, self.graph.pos(slot));
                (
                    slot,
                    center.distance(pointer),
                    self.graph.radius[slot] * scale + 4.0,
                )
            })
            .filter(|&(_, distance, reach)| distance <= reach)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(slot, _, _)| slot)
    }

    fn paint_graph(&self, painter: &egui::Painter, canvas: Rect) {
        let graph = &self.graph;
        let n = graph.nodes.len();
        let scale = self.camera.node_scale();
        let screen: Vec<Pos2> = (0..n)
            .map(|slot| self.camera.to_screen(canvas, graph.pos(slot)))
            .collect();
        let focus = self
            .hovered
            .or_else(|| self.selected.and_then(|id| graph.slot[id.index()]));
        let selected_slot = self.selected.and_then(|id| graph.slot[id.index()]);
        let searching = self.search.is_active();
        let matched = |slot: usize| {
            searching
                && self
                    .search
                    .matched
                    .get(graph.nodes[slot].index())
                    .copied()
                    .unwrap_or(false)
        };

        // 0 = dimmed, 1 = normal, 2 = emphasised.
        let mut emphasis = vec![if focus.is_some() || searching { 0u8 } else { 1 }; n];
        if let Some(f) = focus {
            emphasis[f] = 2;
            for &m in &graph.neighbors[f] {
                emphasis[m] = 2;
            }
        }
        for (slot, level) in emphasis.iter_mut().enumerate() {
            if matched(slot) {
                *level = 2;
            }
        }
        let node_alpha = |slot: usize| match emphasis[slot] {
            0 => 0.16,
            1 => 0.92,
            _ => 1.0,
        };

        // Edges: dim ones first so highlighted ones draw on top.
        let view = canvas.expand(40.0);
        let mut bright_edges = Vec::new();
        for &(a, b) in &graph.edges {
            if !view.intersects(Rect::from_two_pos(screen[a], screen[b])) {
                continue;
            }
            let touches_focus = focus.is_some_and(|f| a == f || b == f);
            if touches_focus || (searching && matched(a) && matched(b)) {
                bright_edges.push((a, b, touches_focus));
                continue;
            }
            let alpha = if focus.is_some() || searching {
                0.05
            } else {
                0.22
            };
            let color = with_alpha(edge_tint(self.vault.page(graph.nodes[a]).kind), alpha);
            painter.line_segment([screen[a], screen[b]], Stroke::new(1.0, color));
        }
        for &(a, b, touches_focus) in &bright_edges {
            let tint = edge_tint(
                self.vault
                    .page(
                        graph.nodes[if touches_focus && Some(b) == focus {
                            a
                        } else {
                            b
                        }],
                    )
                    .kind,
            );
            let color = with_alpha(
                tint.lerp_to_gamma(Color32::WHITE, 0.25),
                if touches_focus { 0.9 } else { 0.55 },
            );
            painter.line_segment([screen[a], screen[b]], Stroke::new(1.6, color));
            paint_arrowhead(
                painter,
                screen[a],
                screen[b],
                graph.radius[b] * scale + 2.0,
                color,
            );
        }

        for slot in [focus, selected_slot].into_iter().flatten() {
            let kind = self.vault.page(graph.nodes[slot]).kind;
            let r = graph.radius[slot] * scale;
            for (grow, alpha) in [(14.0, 0.05), (9.0, 0.09), (5.0, 0.16)] {
                painter.circle_filled(screen[slot], r + grow, with_alpha(kind_color(kind), alpha));
            }
        }

        for (slot, &center) in screen.iter().enumerate() {
            if !view.contains(center) {
                continue;
            }
            let kind = self.vault.page(graph.nodes[slot]).kind;
            let r = graph.radius[slot] * scale;
            paint_kind_dot(painter, center, r, kind, node_alpha(slot));
        }
        if let Some(slot) = selected_slot {
            let r = graph.radius[slot] * scale;
            painter.circle_stroke(screen[slot], r + 3.5, Stroke::new(2.0, Color32::WHITE));
        }

        self.paint_labels(painter, canvas, &screen, &emphasis, focus, selected_slot);
    }

    fn paint_labels(
        &self,
        painter: &egui::Painter,
        canvas: Rect,
        screen: &[Pos2],
        emphasis: &[u8],
        focus: Option<usize>,
        selected: Option<usize>,
    ) {
        let graph = &self.graph;
        let zoom = self.camera.view.zoom;
        let scale = self.camera.node_scale();
        let dimming = emphasis.iter().any(|&level| level != 1);

        // (priority, slot, always shown, alpha)
        let mut candidates: Vec<(f32, usize, bool, f32)> = Vec::new();
        for slot in 0..graph.nodes.len() {
            if !canvas.contains(screen[slot]) {
                continue;
            }
            let degree = graph.neighbors[slot].len() as f32;
            let always = Some(slot) == focus || Some(slot) == selected;
            // Matched and neighbour labels show at any zoom but give way like any other label.
            let emphasised = emphasis[slot] == 2 && dimming;
            let alpha = if always || emphasised {
                1.0
            } else {
                // Busy pages get their label at lower zoom than leaf pages.
                let threshold = 0.75 / (0.5 + 0.5 * degree.sqrt());
                let fade = smoothstep(threshold * 0.92, threshold, zoom);
                if emphasis[slot] == 0 {
                    fade * 0.35
                } else {
                    fade
                }
            };
            if alpha < 0.04 {
                continue;
            }
            let priority = match () {
                _ if Some(slot) == focus => 1e6,
                _ if Some(slot) == selected => 1e5,
                _ if emphasised => 1e4 + degree,
                _ => degree,
            };
            candidates.push((priority, slot, always, alpha));
        }
        candidates.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));

        let mut placed: Vec<Rect> = Vec::new();
        for (_, slot, always, alpha) in candidates {
            let page = self.vault.page(graph.nodes[slot]);
            let strong = Some(slot) == focus || Some(slot) == selected;
            let size = if strong { 14.0 } else { 12.5 };
            let color = with_alpha(if strong { Color32::WHITE } else { TEXT }, alpha);
            let galley = painter.layout_no_wrap(
                page.slug.clone(),
                FontId::proportional(size),
                Color32::PLACEHOLDER,
            );
            let gap = vec2(0.0, graph.radius[slot] * scale + 4.0);
            let pad = vec2(5.0, 1.5);
            let below = Align2::CENTER_TOP
                .anchor_size(screen[slot] + gap, galley.size())
                .expand2(pad);
            let above = Align2::CENTER_BOTTOM
                .anchor_size(screen[slot] - gap, galley.size())
                .expand2(pad);
            let rect = if always {
                below
            } else {
                let free = |rect: &Rect| !placed.iter().any(|other| other.intersects(*rect));
                match [below, above].into_iter().find(free) {
                    Some(rect) => rect,
                    None => continue,
                }
            };
            placed.push(rect);
            painter.rect_filled(
                rect,
                CornerRadius::same(5),
                with_alpha(CANVAS, 0.72 * alpha),
            );
            painter.galley(rect.min + vec2(5.0, 1.5), galley, color);
        }
    }

    fn paint_hover_card(
        &self,
        painter: &egui::Painter,
        canvas: Rect,
        slot: usize,
        pointer: Option<Pos2>,
    ) {
        let Some(pointer) = pointer else { return };
        let page = self.vault.page(self.graph.nodes[slot]);
        let width = 300.0;
        let title = painter.layout(page.title.clone(), FontId::proportional(14.0), TEXT, width);
        let mut summary_job = egui::text::LayoutJob::simple(
            page.summary.clone(),
            FontId::proportional(12.5),
            TEXT_WEAK,
            width,
        );
        summary_job.wrap.max_rows = 2;
        summary_job.wrap.overflow_character = Some('…');
        let summary = painter.layout_job(summary_job);
        let meta = painter.layout_no_wrap(
            format!(
                "{}  ·  {}  ·  {} links",
                self.vault.kinds.label(page.kind),
                page.rel_path,
                self.graph.neighbors[slot].len()
            ),
            FontId::proportional(11.5),
            TEXT_WEAK,
        );
        let summary_height = if page.summary.is_empty() {
            0.0
        } else {
            summary.size().y + 4.0
        };
        let size = vec2(
            width.max(meta.size().x).min(width + 80.0),
            title.size().y + summary_height + meta.size().y + 6.0,
        ) + vec2(24.0, 20.0);
        let mut min = pointer + vec2(18.0, 18.0);
        if min.x + size.x > canvas.right() - 8.0 {
            min.x = pointer.x - size.x - 18.0;
        }
        if min.y + size.y > canvas.bottom() - 8.0 {
            min.y = pointer.y - size.y - 18.0;
        }
        let card = Rect::from_min_size(min, size);
        painter.rect(
            card,
            CornerRadius::same(10),
            with_alpha(RAISED, 0.97),
            Stroke::new(1.0, BORDER),
            StrokeKind::Inside,
        );
        painter.rect_filled(
            Rect::from_min_size(card.min + vec2(0.0, 10.0), vec2(3.0, size.y - 20.0)),
            CornerRadius::same(2),
            kind_color(page.kind),
        );
        let title_height = title.size().y;
        painter.galley(card.min + vec2(14.0, 10.0), title, TEXT);
        painter.galley(
            card.min + vec2(14.0, 14.0 + title_height),
            summary,
            TEXT_WEAK,
        );
        painter.galley(
            card.min + vec2(14.0, 16.0 + title_height + summary_height),
            meta,
            TEXT_WEAK,
        );
    }

    fn screenshot_step(&mut self, ctx: &egui::Context) {
        let idle =
            self.graph.layout.is_settled() && self.camera.flight.is_none() && self.camera_placed;
        if let Some(shot) = &mut self.screenshot {
            shot.step(ctx, idle);
        }
    }
}

impl Screenshot {
    fn new(path: PathBuf, outcome: ShotOutcome) -> Screenshot {
        Screenshot {
            path,
            outcome,
            ready_frames: 0,
            requested: false,
        }
    }

    /// Capture once the screen has been `idle` for a few frames, then close the window.
    fn step(&mut self, ctx: &egui::Context, idle: bool) {
        let done = self.outcome.lock().map(|o| o.is_some()).unwrap_or(true);
        if done {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if idle && !self.requested {
            self.ready_frames += 1;
            // A few frames let fonts and panel sizes settle before the capture.
            if self.ready_frames >= 4 {
                self.requested = true;
                let path = self.path.clone();
                let outcome = self.outcome.clone();
                let repaint = ctx.clone();
                ctx.request_screenshot(move |image| {
                    let result = save_png(&path, &image);
                    if let Ok(mut slot) = outcome.lock() {
                        *slot = Some(result);
                    }
                    repaint.request_repaint();
                });
            }
        }
        ctx.request_repaint();
    }
}

impl eframe::App for AtlasApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);

        // While the tour or the key sheet is open, only its own keys work.
        if self.overlay.is_none() {
            self.handle_keys(&ctx, now);
        }
        let latest = self.reloads.as_ref().and_then(|rx| rx.try_iter().last());
        if let Some(vault) = latest {
            self.apply_vault(vault);
        }

        let search_rect = self.top_bar(ui);
        self.search
            .refresh(&self.index, &self.vault, &self.history, self.kinds);
        let folder_rect = self.status_bar(ui);
        let panel_rect = self.detail_panel(ui, now);

        let mut animating = false;
        for _ in 0..LAYOUT_STEPS_PER_FRAME {
            if self.graph.layout.step() {
                break;
            }
            animating = true;
        }
        animating |= self.camera.tick(now);

        egui::CentralPanel::no_frame().show(ui, |ui| self.canvas(ui, now));
        self.results_popup(&ctx, search_rect, now);
        match self.overlay {
            Some(Overlay::Tour(stop)) => {
                let region = match stop {
                    Stop::Search => search_rect,
                    Stop::Graph => self.canvas,
                    Stop::Panel => panel_rect,
                    Stop::Folder => folder_rect,
                };
                self.show_tour(&ctx, stop, region);
            }
            Some(Overlay::Keys) => self.show_keys(&ctx),
            None => {}
        }
        animating |= self.camera.flight.is_some();

        if animating {
            ctx.request_repaint();
        }
        self.screenshot_step(&ctx);
    }
}

fn search_id() -> Id {
    Id::unique("brain-atlas-search")
}

impl View {
    /// Never zoom further out than `min_zoom` when flying to a neighbourhood.
    fn max_zoom_out(self, min_zoom: f32) -> View {
        View {
            zoom: self.zoom.max(min_zoom),
            ..self
        }
    }
}

fn edge_tint(kind: Kind) -> Color32 {
    kind_color(kind).lerp_to_gamma(Color32::from_rgb(0x9A, 0xA4, 0xB8), 0.45)
}

fn paint_kind_dot(painter: &egui::Painter, center: Pos2, radius: f32, kind: Kind, alpha: f32) {
    let color = kind_color(kind);
    if kind == Kind::MISSING {
        painter.circle(
            center,
            radius,
            with_alpha(CANVAS, alpha),
            Stroke::new(1.6, with_alpha(color, alpha)),
        );
    } else {
        painter.circle(
            center,
            radius,
            with_alpha(color, alpha),
            Stroke::new(1.2, with_alpha(CANVAS, alpha * 0.9)),
        );
        // A small highlight gives the nodes a little depth.
        painter.circle_filled(
            center - Vec2::splat(radius * 0.28),
            radius * 0.38,
            with_alpha(Color32::WHITE, 0.16 * alpha),
        );
    }
}

fn paint_arrowhead(painter: &egui::Painter, from: Pos2, to: Pos2, inset: f32, color: Color32) {
    let delta = to - from;
    let length = delta.length();
    if length < inset + 10.0 {
        return;
    }
    let dir = delta / length;
    let tip = to - dir * inset;
    let side = vec2(-dir.y, dir.x) * 3.6;
    let base = tip - dir * 8.0;
    painter.add(Shape::convex_polygon(
        vec![tip, base + side, base - side],
        color,
        Stroke::NONE,
    ));
}

/// Soft radial light in the middle of the canvas.
fn paint_backdrop(painter: &egui::Painter, rect: Rect) {
    painter.rect_filled(rect, CornerRadius::ZERO, CANVAS);
    let mut mesh = epaint::Mesh::default();
    let center = rect.center();
    let radius = rect.size().length() * 0.55;
    mesh.colored_vertex(center, CANVAS_GLOW);
    let segments = 64;
    for i in 0..=segments {
        let angle = i as f32 / segments as f32 * std::f32::consts::TAU;
        mesh.colored_vertex(center + vec2(angle.cos(), angle.sin()) * radius, CANVAS);
    }
    for i in 0..segments {
        mesh.add_triangle(0, i + 1, i + 2);
    }
    painter.add(Shape::mesh(mesh));
}

fn paint_logo(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
    let painter = ui.painter();
    let c = rect.center();
    let points = [c + vec2(-6.0, 5.0), c + vec2(6.5, 3.0), c + vec2(0.0, -7.0)];
    for (i, &a) in points.iter().enumerate() {
        let b = points[(i + 1) % points.len()];
        painter.line_segment([a, b], Stroke::new(1.4, with_alpha(ACCENT, 0.7)));
    }
    let dots = [
        Color32::from_rgb(0xF4, 0xA2, 0x59),
        Color32::from_rgb(0x5C, 0xB8, 0xF5),
        Color32::from_rgb(0x63, 0xD8, 0xA9),
    ];
    for (point, color) in points.iter().zip(dots) {
        painter.circle_filled(*point, 3.6, color);
    }
}

fn paint_search_icon(painter: &egui::Painter, center: Pos2, color: Color32) {
    painter.circle_stroke(center - vec2(1.5, 1.5), 5.0, Stroke::new(1.6, color));
    painter.line_segment(
        [center + vec2(2.2, 2.2), center + vec2(6.0, 6.0)],
        Stroke::new(1.8, color),
    );
}

fn kind_chip(ui: &mut egui::Ui, kind: Kind, text: &str, count: usize, on: bool) -> egui::Response {
    let font = FontId::proportional(13.0);
    // Laid out uncoloured so the paint colour below, which dims a switched-off chip, applies.
    let label = ui
        .painter()
        .layout_no_wrap(text.to_string(), font, Color32::PLACEHOLDER);
    let number = ui.painter().layout_no_wrap(
        count.to_string(),
        FontId::proportional(12.0),
        Color32::PLACEHOLDER,
    );
    let size = vec2(26.0 + label.size().x + 7.0 + number.size().x + 12.0, 28.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, on, text));
    let color = kind_color(kind);
    let hovered = response.hovered();
    let (fill, stroke, text_alpha) = if on {
        (
            with_alpha(color, if hovered { 0.2 } else { 0.13 }),
            Stroke::new(1.0, with_alpha(color, 0.45)),
            1.0,
        )
    } else {
        (
            if hovered {
                RAISED
            } else {
                Color32::TRANSPARENT
            },
            Stroke::new(1.0, BORDER),
            0.45,
        )
    };
    let painter = ui.painter();
    painter.rect(
        rect,
        CornerRadius::same(14),
        fill,
        stroke,
        StrokeKind::Inside,
    );
    paint_kind_dot(
        painter,
        rect.left_center() + vec2(14.0, 0.0),
        4.5,
        kind,
        if on { 1.0 } else { 0.4 },
    );
    let label_pos = rect.left_center() + vec2(26.0, -label.size().y / 2.0);
    let number_pos = Pos2::new(
        label_pos.x + label.size().x + 7.0,
        rect.center().y - number.size().y / 2.0,
    );
    painter.galley(label_pos, label, with_alpha(TEXT, text_alpha));
    painter.galley(number_pos, number, with_alpha(TEXT_WEAK, text_alpha));
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(if on {
            "Click to hide. Shift-click to show only this group."
        } else {
            "Click to show. Shift-click to show only this group."
        })
}

fn toggle_pill(ui: &mut egui::Ui, text: &str, on: bool) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(
        text.to_string(),
        FontId::proportional(12.5),
        Color32::PLACEHOLDER,
    );
    let size = vec2(galley.size().x + 44.0, 28.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Switch, true, on, text));
    let painter = ui.painter();
    let fill = if response.hovered() {
        RAISED
    } else {
        Color32::TRANSPARENT
    };
    painter.rect(
        rect,
        CornerRadius::same(14),
        fill,
        Stroke::new(1.0, BORDER),
        StrokeKind::Inside,
    );
    let track = Rect::from_center_size(rect.left_center() + vec2(19.0, 0.0), vec2(22.0, 12.0));
    painter.rect_filled(
        track,
        CornerRadius::same(6),
        if on { with_alpha(ACCENT, 0.8) } else { BORDER },
    );
    let knob_x = if on {
        track.right() - 6.0
    } else {
        track.left() + 6.0
    };
    painter.circle_filled(
        Pos2::new(knob_x, track.center().y),
        4.5,
        if on { Color32::WHITE } else { TEXT_WEAK },
    );
    painter.galley(
        rect.left_center() + vec2(36.0, -galley.size().y / 2.0),
        galley,
        if on { TEXT } else { TEXT_WEAK },
    );
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text("Links from index.md join every page to one hub; they are hidden by default")
}

fn kind_badge(ui: &mut egui::Ui, kind: Kind, text: &str) {
    let color = kind_color(kind);
    let galley =
        ui.painter()
            .layout_no_wrap(text.to_uppercase(), FontId::proportional(11.0), color);
    let (rect, _) = ui.allocate_exact_size(galley.size() + vec2(16.0, 8.0), Sense::hover());
    ui.painter().rect(
        rect,
        CornerRadius::same(5),
        with_alpha(color, 0.14),
        Stroke::new(1.0, with_alpha(color, 0.4)),
        StrokeKind::Inside,
    );
    ui.painter()
        .galley(rect.min + vec2(8.0, 4.0), galley, color);
}

fn tag_chip(ui: &mut egui::Ui, tag: &str) {
    let galley =
        ui.painter()
            .layout_no_wrap(format!("#{tag}"), FontId::proportional(11.5), TEXT_WEAK);
    let (rect, _) = ui.allocate_exact_size(galley.size() + vec2(14.0, 8.0), Sense::hover());
    ui.painter().rect(
        rect,
        CornerRadius::same(5),
        RAISED,
        Stroke::new(1.0, BORDER),
        StrokeKind::Inside,
    );
    ui.painter()
        .galley(rect.min + vec2(7.0, 4.0), galley, TEXT_WEAK);
}

fn section_heading(ui: &mut egui::Ui, text: &str) {
    ui.label(
        egui::RichText::new(text.to_uppercase())
            .size(11.0)
            .strong()
            .color(TEXT_WEAK),
    );
    ui.add_space(4.0);
}

/// One clickable row of a page list, named `label`: the dot of `kind`, then `sections` on one
/// line.
fn link_row(
    ui: &mut egui::Ui,
    kind: Kind,
    label: &str,
    sections: Vec<(String, f32, Color32)>,
) -> egui::Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, 26.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Link, true, label));
    let painter = ui.painter();
    if response.hovered() {
        painter.rect_filled(rect, CornerRadius::same(6), RAISED);
    }
    paint_kind_dot(
        painter,
        rect.left_center() + vec2(10.0, 0.0),
        4.5,
        kind,
        1.0,
    );
    let text_rect = Rect::from_min_max(rect.min + vec2(22.0, 0.0), rect.max - vec2(6.0, 0.0));
    let galley = painter.layout_job(single_line_job(sections, text_rect.width()));
    painter.galley(
        Pos2::new(text_rect.left(), rect.center().y - galley.size().y / 2.0),
        galley,
        TEXT,
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// One row of text sections, cut with an ellipsis at `width`.
fn single_line_job(sections: Vec<(String, f32, Color32)>, width: f32) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    for (text, size, color) in sections {
        job.append(
            &text,
            0.0,
            egui::TextFormat::simple(FontId::proportional(size), color),
        );
    }
    job.wrap = egui::text::TextWrapping {
        max_width: width.max(1.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    job
}

/// egui's bundled fonts lack arrows and many symbols the vault uses (`→`, `↔`, `✓`).
/// Noto puts these in separate fonts. Use the first installed path in each group.
const FALLBACK_FONTS: &[&[&str]] = &[
    &[
        "C:/Windows/Fonts/seguisym.ttf",
        "C:/Windows/Fonts/segoeui.ttf",
        "/usr/share/fonts/TTF/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
    ],
    &[
        "/usr/share/fonts/noto/NotoSansSymbols-Regular.ttf",
        "/usr/share/fonts/truetype/noto/NotoSansSymbols-Regular.ttf",
    ],
    &[
        "/usr/share/fonts/noto/NotoSansSymbols2-Regular.ttf",
        "/usr/share/fonts/truetype/noto/NotoSansSymbols2-Regular.ttf",
    ],
];

fn add_fallback_fonts(ctx: &egui::Context) {
    for paths in FALLBACK_FONTS {
        let Some((path, bytes)) = paths
            .iter()
            .find_map(|&path| std::fs::read(path).ok().map(|bytes| (path, bytes)))
        else {
            continue;
        };
        let families = [egui::FontFamily::Proportional, egui::FontFamily::Monospace]
            .into_iter()
            .map(|family| egui::epaint::text::InsertFontFamily {
                family,
                priority: egui::epaint::text::FontPriority::Lowest,
            })
            .collect();
        ctx.add_font(egui::epaint::text::FontInsert {
            name: path.into(),
            data: egui::FontData::from_owned(bytes),
            families,
        });
    }
}

fn apply_theme(ctx: &egui::Context) {
    add_fallback_fonts(ctx);
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        let visuals = &mut style.visuals;
        *visuals = egui::Visuals::dark();
        visuals.panel_fill = PANEL;
        visuals.window_fill = RAISED;
        visuals.window_stroke = Stroke::new(1.0, BORDER);
        visuals.extreme_bg_color = CANVAS;
        visuals.faint_bg_color = RAISED;
        visuals.hyperlink_color = ACCENT;
        visuals.selection.bg_fill = with_alpha(ACCENT, 0.35);
        visuals.selection.stroke = Stroke::new(1.0, ACCENT);
        visuals.override_text_color = None;
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
        visuals.widgets.inactive.weak_bg_fill = RAISED;
        visuals.widgets.inactive.bg_fill = RAISED;
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
        visuals.widgets.hovered.weak_bg_fill = BORDER;
        visuals.widgets.hovered.bg_fill = BORDER;
        visuals.widgets.active.weak_bg_fill = with_alpha(ACCENT, 0.4);
        for widget in [
            &mut visuals.widgets.inactive,
            &mut visuals.widgets.hovered,
            &mut visuals.widgets.active,
        ] {
            widget.corner_radius = CornerRadius::same(7);
        }
        style.spacing.item_spacing = vec2(8.0, 6.0);
        style.spacing.button_padding = vec2(10.0, 4.0);
        style
            .text_styles
            .insert(TextStyle::Body, FontId::proportional(14.0));
        style
            .text_styles
            .insert(TextStyle::Button, FontId::proportional(13.5));
        style
            .text_styles
            .insert(TextStyle::Small, FontId::proportional(11.5));
        style
            .text_styles
            .insert(TextStyle::Monospace, FontId::monospace(12.5));
        style
            .text_styles
            .insert(TextStyle::Heading, FontId::proportional(19.0));
    });
}

/// Poll the vault every couple of seconds; on any change re-parse it whole and hand the UI an
/// owned snapshot. Nothing mutable is shared with the UI thread. Each read keeps the slots of
/// the one before, starting from `slots`, so no folder changes colour while the app runs.
fn spawn_watcher(
    root: PathBuf,
    mut slots: Slots,
    initial: vault::Stamp,
    ctx: egui::Context,
) -> Receiver<Vault> {
    let (tx, rx) = mpsc::channel();
    let spawned = thread::Builder::new()
        .name("vault-watch".into())
        .spawn(move || {
            let mut last = Some(initial);
            loop {
                thread::sleep(RELOAD_POLL);
                let now = vault::stamp(&root).ok();
                if now == last {
                    continue;
                }
                last = now;
                if let Ok(vault) = Vault::load(&root, &slots) {
                    slots = vault.kinds.slots();
                    if tx.send(vault).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
            }
        });
    if let Err(err) = spawned {
        eprintln!("brain-atlas: live reload disabled: {err}");
    }
    rx
}

fn save_png(path: &Path, image: &ColorImage) -> Result<(), String> {
    let [width, height] = image.resolution();
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)
            .map_err(|err| format!("cannot create {}: {err}", parent.display()))?;
    }
    image::save_buffer(
        path,
        image.as_raw(),
        width as u32,
        height as u32,
        image::ColorType::Rgba8,
    )
    .map_err(|err| format!("cannot write {}: {err}", path.display()))
}

/// The vault path with the home directory shown as `~`.
fn display_path(path: &Path) -> String {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    match home.and_then(|home| path.strip_prefix(home).ok().map(Path::to_path_buf)) {
        Some(rest) => format!("~/{}", rest.to_string_lossy().replace('\\', "/")),
        None => path.display().to_string(),
    }
}

/// Open `file` in the app the system picks for its type, or say why not.
fn open_file(file: &Path) -> Result<(), String> {
    let file = std::path::absolute(file).unwrap_or_else(|_| file.to_path_buf());
    // Neither opener reports a missing file back, so look for it first.
    std::fs::metadata(&file)
        .and_then(|_| launch(&file))
        .map_err(|err| format!("cannot open {}: {err}", file.display()))
}

/// Calls the shell directly rather than starting `explorer.exe`, which would link the whole
/// process-spawning machinery into the exe.
#[cfg(all(windows, not(test)))]
fn launch(file: &Path) -> std::io::Result<()> {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::{null, null_mut};

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn ShellExecuteW(
            hwnd: *mut c_void,
            operation: *const u16,
            file: *const u16,
            parameters: *const u16,
            directory: *const u16,
            show: i32,
        ) -> *mut c_void;
    }
    const SW_SHOWNORMAL: i32 = 1;

    let file: Vec<u16> = file.as_os_str().encode_wide().chain([0]).collect();
    let verb: Vec<u16> = "open\0".encode_utf16().collect();
    // SAFETY: both strings are live and NUL-terminated; the other pointers may be null.
    let code = unsafe {
        ShellExecuteW(
            null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    } as isize;
    // Above 32 is success. With no app set for `.md`, Windows asks which one to use.
    if code > 32 {
        Ok(())
    } else {
        Err(std::io::Error::other(format!(
            "the shell refused it (code {code})"
        )))
    }
}

#[cfg(all(not(windows), not(test)))]
fn launch(file: &Path) -> std::io::Result<()> {
    let mut child = std::process::Command::new("xdg-open").arg(file).spawn()?;
    // Waited for off the UI thread, so a finished opener does not linger as a zombie process.
    thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
mod tests;
