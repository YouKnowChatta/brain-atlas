//! The detail panel with nothing selected: the recent list and one line of key hints.

use eframe::egui::{self, Margin, RichText, Stroke};

use super::{AtlasApp, BORDER, PANEL, TEXT_WEAK, section_heading};
use crate::recent::{Heading, recent};
use crate::vault::PageId;

const KEY_HINTS: &str = "/  search    ·    Alt ← →  back, forward    ·    F  fit";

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
