//! The detail panel with nothing selected: the recent list or the broken links, and one line of
//! key hints.

use eframe::egui::{self, Align, Layout, Margin, RichText, Stroke};

use super::{AtlasApp, BORDER, PANEL, TEXT, TEXT_WEAK, kind_color, link_row, section_heading};
use crate::recent::{Heading, recent};
use crate::vault::{Kind, PageId};

const KEY_HINTS: &str = "/  search    ·    Alt ← →  back, forward    ·    F  fit";

/// What the detail panel lists while no page is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Listing {
    /// Pages by their `updated` date.
    Recent,
    /// Each link that points at no page, opened from the unresolved count in the status bar.
    Unresolved,
}

impl AtlasApp {
    /// Pages by `updated` date, newest first. Returns the page whose row was clicked.
    pub(super) fn recent_list(&self, ui: &mut egui::Ui) -> Option<PageId> {
        section_heading(ui, "Recently updated");
        let mut clicked = None;
        for group in recent(&self.vault, &[]) {
            let Heading::Updated(date) = &group.heading else {
                continue;
            };
            ui.add_space(8.0);
            ui.label(RichText::new(date).monospace().size(12.0).color(TEXT_WEAK));
            clicked = clicked.or(self.link_list(ui, &group.pages));
        }
        clicked
    }

    /// Each broken link as the page it is on and the target it names, with a button that closes
    /// the list. Returns the page whose row was clicked.
    pub(super) fn unresolved_list(&mut self, ui: &mut egui::Ui) -> Option<PageId> {
        let broken: Vec<_> = self.vault.unresolved().collect();
        ui.horizontal(|ui| {
            section_heading(ui, &format!("Unresolved links  {}", broken.len()));
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                if ui.small_button("Close").on_hover_text("Esc").clicked() {
                    self.listing = Listing::Recent;
                }
            });
        });
        if broken.is_empty() {
            ui.label(RichText::new("none").color(TEXT_WEAK));
        }
        let mut clicked = None;
        for (from, target) in broken {
            let arrow = format!(" → {target}");
            let label = format!("{}{arrow}", from.rel_path);
            let sections = vec![
                (from.rel_path.clone(), 13.5, TEXT),
                (arrow, 13.5, kind_color(Kind::MISSING)),
            ];
            if link_row(ui, from.kind, &label, sections).clicked() {
                clicked = Some(from.id);
            }
        }
        clicked
    }
}

/// Pinned to the bottom of the panel, so it stays in view below a long list.
pub(super) fn key_hints(ui: &mut egui::Ui) {
    egui::Panel::bottom("detail-key-hints")
        .exact_size(32.0)
        .frame(
            egui::Frame::new()
                .fill(PANEL)
                .inner_margin(Margin::symmetric(22, 0))
                .stroke(Stroke::new(1.0, BORDER)),
        )
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.label(RichText::new(KEY_HINTS).size(12.0).color(TEXT_WEAK));
            });
        });
}
