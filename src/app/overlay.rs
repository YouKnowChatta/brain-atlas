//! What can cover the window: the first-run tour and the key sheet. Each one dims the window,
//! takes the clicks and keys meant for what is behind it, and shows a card.

use std::fs;

use eframe::egui::{
    self, Align, Color32, CornerRadius, FontId, Id, Key, Layout, Margin, Modifiers, Order, Rect,
    RichText, Sense, Stroke, StrokeKind, UiBuilder, Vec2, pos2, vec2,
};

use super::{ACCENT, AtlasApp, BORDER, RAISED, TEXT, TEXT_WEAK, with_alpha};

/// Fill of the dimmed part of the window.
pub(super) const DIM: Color32 = Color32::from_black_alpha(160);
const CARD_WIDTH: f32 = 340.0;
const PADDING: f32 = 16.0;
const BUTTON_HEIGHT: f32 = 28.0;
/// Between the card text and its buttons, and between the card and its region.
const GAP: f32 = 14.0;
const SHEET_WIDTH: f32 = 700.0;

/// Every key, in the words of the README's Keys table.
pub(super) const KEYS: [(&str, &str); 13] = [
    (
        "Ctrl K, Ctrl F or /",
        "focus the search box. / and F work unless a text field has focus",
    ),
    ("Up, Down, Enter", "move through the results and open one"),
    (
        "Ctrl Enter",
        "open the selected page's file in the app your system uses for it",
    ),
    (
        "Esc",
        "clear the search, then close the page, then close the list",
    ),
    ("F", "fit the whole graph in view"),
    (
        "Alt Left, Alt Right, mouse back and forward buttons",
        "go back and forward through the pages you opened",
    ),
    ("drag the background", "pan"),
    ("mouse wheel", "zoom at the cursor"),
    ("drag a node", "move it. It stays where you drop it"),
    (
        "click a node, or empty space",
        "select it, or clear the selection",
    ),
    (
        "Shift-click a chip",
        "show only that group. Show all restores every group",
    ),
    (
        "click the unresolved or unlinked count",
        "list broken links or unlinked pages. Click a row to open its page",
    ),
    (
        "?",
        "show this list of keys. ? works unless a text field has focus",
    ),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Overlay {
    Tour(Stop),
    Keys,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stop {
    Search,
    Graph,
    Panel,
    Folder,
}

impl Stop {
    const ALL: [Stop; 4] = [Stop::Search, Stop::Graph, Stop::Panel, Stop::Folder];

    fn next(self) -> Option<Stop> {
        Stop::ALL.get(self as usize + 1).copied()
    }

    fn text(self) -> &'static str {
        match self {
            Stop::Search => {
                "Type here to search every page. Each result shows the line that matched, and \
                 Enter opens it."
            }
            Stop::Graph => {
                "Each dot is a page, coloured by its top-level folder, and each line is a link. \
                 Click a dot to open it, drag to pan and scroll to zoom."
            }
            Stop::Panel => {
                "The open page shows here, with its links out and its backlinks. With nothing \
                 open, this lists pages by their updated date."
            }
            Stop::Folder => {
                "This is the folder on show. Click it to switch to another one, and press ? for \
                 every key."
            }
        }
    }

    /// Where the card goes: below the search box, inside the graph, left of the panel and
    /// above the folder path, kept on screen.
    fn card(self, region: Rect, size: Vec2, screen: Rect) -> Rect {
        let min = match self {
            Stop::Search => region.left_bottom() + vec2(0.0, GAP),
            Stop::Graph => region.left_bottom() + vec2(2.0 * GAP, -2.0 * GAP - size.y),
            Stop::Panel => pos2(region.left() - GAP - size.x, region.top() + 4.0 * GAP),
            Stop::Folder => region.right_top() - vec2(size.x, GAP + size.y),
        };
        let margin = Vec2::splat(8.0);
        let min = min.min(screen.max - margin - size).max(screen.min + margin);
        Rect::from_min_size(min, size)
    }
}

impl AtlasApp {
    /// Dims the window but for `region` and shows the card for `stop`. Enter or Next moves on,
    /// Esc or Skip tour leaves.
    pub(super) fn show_tour(&mut self, ctx: &egui::Context, stop: Stop, region: Rect) {
        let screen = ctx.content_rect();
        let region = region.expand(3.0).intersect(screen);
        let text = ctx.fonts_mut(|fonts| {
            fonts.layout(
                stop.text().to_string(),
                FontId::proportional(14.0),
                TEXT,
                CARD_WIDTH - 2.0 * PADDING,
            )
        });
        let height = PADDING + text.size().y + GAP + BUTTON_HEIGHT + PADDING;
        let card = stop.card(region, vec2(CARD_WIDTH, height), screen);
        let last = stop.next().is_none();

        let (mut next, mut leave) = ctx.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::Enter),
                i.consume_key(Modifiers::NONE, Key::Escape),
            )
        });
        cover(ctx, Some(region), |ui| {
            ui.painter().rect(
                card,
                CornerRadius::same(12),
                RAISED,
                Stroke::new(1.0, BORDER),
                StrokeKind::Inside,
            );
            let inner = card.shrink(PADDING);
            ui.scope_builder(UiBuilder::new().max_rect(inner), |ui| ui.label(text));
            let buttons = Rect::from_min_max(
                pos2(inner.left(), inner.bottom() - BUTTON_HEIGHT),
                inner.max,
            );
            let layout = Layout::right_to_left(Align::Center);
            ui.scope_builder(UiBuilder::new().max_rect(buttons).layout(layout), |ui| {
                let label = if last { "Done" } else { "Next" };
                let forward = egui::Button::new(RichText::new(label).color(TEXT))
                    .fill(with_alpha(ACCENT, 0.3))
                    .stroke(Stroke::new(1.0, with_alpha(ACCENT, 0.8)))
                    .min_size(vec2(0.0, BUTTON_HEIGHT));
                next |= ui.add(forward).on_hover_text("Enter").clicked();
                if !last {
                    let skip = egui::Button::new("Skip tour").min_size(vec2(0.0, BUTTON_HEIGHT));
                    leave |= ui.add(skip).on_hover_text("Esc").clicked();
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let number = stop as usize + 1;
                    let count = format!("{number} of {}", Stop::ALL.len());
                    ui.label(RichText::new(count).size(12.0).color(TEXT_WEAK));
                });
            });
        });

        if leave || (next && last) {
            self.end_tour();
        } else if next {
            self.overlay = stop.next().map(Overlay::Tour);
        }
    }

    /// Close the tour and record that it was seen, so it does not start again.
    fn end_tour(&mut self) {
        self.overlay = None;
        let Some(marker) = &self.tour_done else {
            return;
        };
        let written = match marker.parent() {
            Some(folder) => fs::create_dir_all(folder).and_then(|()| fs::write(marker, "")),
            None => fs::write(marker, ""),
        };
        if let Err(err) = written {
            self.notice = Some(format!("cannot save {}: {err}", marker.display()));
        }
    }

    /// The list of keys, with a way into the tour. Esc, ? or a click beside it closes it.
    pub(super) fn show_keys(&mut self, ctx: &egui::Context) {
        let close = ctx.input_mut(|i| {
            i.consume_key(Modifiers::NONE, Key::Escape)
                || i.consume_key(Modifiers::NONE, Key::Questionmark)
        });
        let screen = ctx.content_rect();
        let inset = ((screen.height() - 560.0) * 0.5).clamp(8.0, 80.0);
        let sheet = Rect::from_min_size(
            pos2(screen.center().x - SHEET_WIDTH / 2.0, screen.top() + inset),
            vec2(SHEET_WIDTH, screen.height() - 2.0 * inset),
        );
        let mut tour = false;
        let beside = cover(ctx, None, |ui| {
            // The sense keeps a click on the sheet from counting as a click beside it.
            let builder = UiBuilder::new()
                .max_rect(sheet)
                .sense(Sense::CLICK | Sense::DRAG);
            ui.scope_builder(builder, |ui| {
                egui::Frame::new()
                    .fill(RAISED)
                    .stroke(Stroke::new(1.0, BORDER))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::same(20))
                    .show(ui, |ui| {
                        ui.set_width(SHEET_WIDTH - 40.0);
                        ui.label(RichText::new("Keys").size(16.0).strong().color(TEXT));
                        ui.add_space(10.0);
                        egui::Grid::new("keys")
                            .num_columns(2)
                            .spacing(vec2(20.0, 8.0))
                            .max_col_width((SHEET_WIDTH - 60.0) / 2.0)
                            .show(ui, |ui| {
                                for (key, does) in KEYS {
                                    let key = RichText::new(key).color(TEXT);
                                    ui.add(egui::Label::new(key).wrap());
                                    let does = RichText::new(does).color(TEXT_WEAK);
                                    ui.add(egui::Label::new(does).wrap());
                                    ui.end_row();
                                }
                            });
                        ui.add_space(16.0);
                        ui.horizontal(|ui| {
                            tour = ui.button("Take the tour").clicked();
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let hint = RichText::new("Esc or ? closes this").size(12.0);
                                ui.label(hint.color(TEXT_WEAK));
                            });
                        });
                    });
            });
        });
        if tour {
            self.overlay = Some(Overlay::Tour(Stop::Search));
        } else if close || beside {
            self.overlay = None;
        }
    }
}

/// Dims the window but for `hole`, takes every click and drag meant for what is behind, and
/// shows `content` on top. Returns whether the dimmed part was clicked.
fn cover(ctx: &egui::Context, hole: Option<Rect>, content: impl FnOnce(&mut egui::Ui)) -> bool {
    let screen = ctx.content_rect();
    let area = egui::Area::new(Id::unique("overlay"))
        .order(Order::Foreground)
        .fixed_pos(screen.min)
        .fade_in(false);
    ctx.memory_mut(|memory| memory.set_modal_layer(area.layer()));
    area.show(ctx, |ui| {
        let mut backdrop = ui.new_child(
            UiBuilder::new()
                .sense(Sense::CLICK | Sense::DRAG)
                .max_rect(screen),
        );
        backdrop.set_min_size(screen.size());
        let painter = ui.painter();
        match hole {
            Some(hole) => {
                for part in around(screen, hole) {
                    painter.rect_filled(part, CornerRadius::ZERO, DIM);
                }
                painter.rect_stroke(
                    hole,
                    CornerRadius::same(6),
                    Stroke::new(2.0, ACCENT),
                    StrokeKind::Outside,
                );
            }
            None => {
                painter.rect_filled(screen, CornerRadius::ZERO, DIM);
            }
        }
        content(ui);
        backdrop.response().clicked()
    })
    .inner
}

/// The four parts of `screen` around `hole`.
fn around(screen: Rect, hole: Rect) -> [Rect; 4] {
    [
        Rect::from_min_max(screen.min, pos2(screen.right(), hole.top())),
        Rect::from_min_max(pos2(screen.left(), hole.bottom()), screen.max),
        Rect::from_min_max(pos2(screen.left(), hole.top()), hole.left_bottom()),
        Rect::from_min_max(hole.right_top(), pos2(screen.right(), hole.bottom())),
    ]
}
