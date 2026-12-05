//! Search result rows and the Matches block: fact lines with the query's words marked.

use std::ops::Range;

use eframe::egui::{
    self, Color32, CornerRadius, FontId, Margin, Pos2, Rect, Sense, Stroke, StrokeKind, WidgetInfo,
    accesskit::Role,
    text::{LayoutJob, TextFormat, TextWrapping},
    vec2,
};

use super::{ACCENT, BORDER, CANVAS, TEXT, TEXT_WEAK, kind_color, section_heading, with_alpha};
use crate::search::{MatchedLine, Query};
use crate::vault::Page;

/// Characters of a fact line kept before its first match. A result shows two rows of about
/// 80 characters, so a match this close to the start is always in view.
const LEAD: usize = 50;
/// About what two rows of a result hold; a match near the end of a long line keeps this much
/// of the line before it.
const ROW_CHARS: usize = 140;
const FACT_SIZE: f32 = 12.5;

/// Every result row is this tall, room for two rows of fact line, so a list shows whole rows.
pub(super) fn row_height(ctx: &egui::Context) -> f32 {
    let fact_row = ctx.fonts_mut(|fonts| fonts.row_height(&FontId::proportional(FACT_SIZE)));
    36.0 + 2.0 * fact_row + 10.0
}

/// One search result: kind, title and path, then the matching fact line (or, when only the
/// title or path matched, the page summary) wrapped to two rows.
pub(super) fn row(
    ui: &mut egui::Ui,
    page: &Page,
    line: Option<&MatchedLine>,
    query: &Query,
    active: bool,
) -> egui::Response {
    let width = ui.available_width();
    let font = FontId::proportional(FACT_SIZE);
    let fact = match line {
        Some(line) => {
            let tail = line
                .matches
                .first()
                .map_or(0, |first| line.text[first.start..].chars().count());
            let line = line.from_first_match(LEAD.max(ROW_CHARS.saturating_sub(tail)));
            marked_job(&line.text, &line.matches, font, TEXT_WEAK)
        }
        None => marked_job(&page.summary, &[], font, TEXT_WEAK),
    };
    let fact = ui.painter().layout_job(wrapped(fact, width - 28.0, 2));
    let (rect, response) =
        ui.allocate_exact_size(vec2(width, row_height(ui.ctx())), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::ListBoxOption, true, active, &page.title));
    let painter = ui.painter();
    if active {
        painter.rect_filled(rect, CornerRadius::same(8), with_alpha(ACCENT, 0.12));
        painter.rect_filled(
            Rect::from_min_size(rect.min + vec2(0.0, 12.0), vec2(3.0, rect.height() - 24.0)),
            CornerRadius::same(2),
            ACCENT,
        );
    } else if response.hovered() {
        painter.rect_filled(
            rect,
            CornerRadius::same(8),
            with_alpha(Color32::WHITE, 0.03),
        );
    }
    let color = kind_color(page.kind);
    let badge = painter.layout_no_wrap(
        page.kind.name().to_uppercase(),
        FontId::proportional(10.0),
        color,
    );
    let badge_rect =
        Rect::from_min_size(rect.min + vec2(14.0, 10.0), badge.size() + vec2(10.0, 4.0));
    painter.rect(
        badge_rect,
        CornerRadius::same(4),
        with_alpha(color, 0.14),
        Stroke::NONE,
        StrokeKind::Inside,
    );
    painter.galley(badge_rect.min + vec2(5.0, 2.0), badge, color);

    let path = painter.layout_job(marked_job(
        &page.rel_path,
        &query.ranges(&page.rel_path),
        FontId::monospace(11.0),
        TEXT_WEAK,
    ));
    let path_pos = Pos2::new(
        rect.right() - 12.0 - path.size().x,
        badge_rect.center().y - path.size().y / 2.0,
    );
    let title_left = badge_rect.right() + 8.0;
    let title_width = (path_pos.x - 12.0 - title_left).max(40.0);
    let title = painter.layout_job(wrapped(
        marked_job(
            &page.title,
            &query.ranges(&page.title),
            FontId::proportional(14.0),
            TEXT,
        ),
        title_width,
        1,
    ));
    painter.galley(
        Pos2::new(title_left, badge_rect.center().y - title.size().y / 2.0),
        title,
        TEXT,
    );
    painter.galley(path_pos, path, TEXT_WEAK);
    painter.galley(rect.min + vec2(14.0, 34.0), fact, TEXT_WEAK);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Every line of the open page that holds a query word, so the answer reads before the body.
pub(super) fn matches_block(ui: &mut egui::Ui, body: &str, query: &Query) {
    let lines = query.matching_lines(body);
    if lines.is_empty() {
        return;
    }
    ui.add_space(14.0);
    section_heading(ui, &format!("Matches  {}", lines.len()));
    egui::Frame::new()
        .fill(CANVAS)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            for line in &lines {
                ui.label(marked_job(
                    &line.text,
                    &line.matches,
                    FontId::proportional(13.5),
                    TEXT,
                ));
            }
        });
}

/// `text` in `color`, with the `marks` ranges picked out on a tinted background.
fn marked_job(text: &str, marks: &[Range<usize>], font: FontId, color: Color32) -> LayoutJob {
    let plain = TextFormat::simple(font, color);
    let mark = TextFormat {
        color: Color32::WHITE,
        background: with_alpha(ACCENT, 0.32),
        ..plain.clone()
    };
    let mut job = LayoutJob::default();
    let mut append = |piece: &str, format: &TextFormat| {
        if !piece.is_empty() {
            job.append(piece, 0.0, format.clone());
        }
    };
    let mut last = 0;
    for range in marks {
        append(&text[last..range.start], &plain);
        append(&text[range.clone()], &mark);
        last = range.end;
    }
    append(&text[last..], &plain);
    job
}

/// Wrap at `width` into at most `rows` rows, the last cut with an ellipsis. One row breaks
/// anywhere, like a title; more rows break between words.
fn wrapped(mut job: LayoutJob, width: f32, rows: usize) -> LayoutJob {
    job.wrap = TextWrapping {
        max_width: width.max(1.0),
        max_rows: rows,
        break_anywhere: rows == 1,
        overflow_character: Some('…'),
    };
    job
}
