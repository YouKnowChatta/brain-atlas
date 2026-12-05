use brain_atlas::placement::{WindowFrame, right_edge};
use eframe::egui::{Rect, pos2, vec2};

/// Windows 11 at 100 %: 8 px frame on the sides and bottom (7 of them an invisible resize
/// border), 31 px on top including the caption.
const WIN11_FRAME: WindowFrame = WindowFrame {
    left: 8.0,
    top: 31.0,
    right: 8.0,
    bottom: 8.0,
    invisible: 7.0,
};

#[test]
fn window_sits_top_right_of_a_wide_work_area() {
    // A 5120x1440 ultrawide with a 48 px taskbar, work area 5120x1392 at (0, 0).
    let work = Rect::from_min_max(pos2(0.0, 0.0), pos2(5120.0, 1392.0));
    let (outer_pos, inner) = right_edge(work, vec2(1600.0, 1000.0), WIN11_FRAME);
    // Outer width 1616; 8 px visible gap = 1 px beyond the 7 px invisible border.
    assert_eq!(outer_pos, pos2(3503.0, 8.0));
    assert_eq!(inner, vec2(1600.0, 1000.0));
}

#[test]
fn window_shrinks_to_fit_a_small_work_area() {
    let work = Rect::from_min_max(pos2(0.0, 0.0), pos2(1280.0, 720.0));
    let (outer_pos, inner) = right_edge(work, vec2(1600.0, 1000.0), WIN11_FRAME);
    // Width: 1280 - 16 frame - 2 x 1 gap = 1262. Height: 720 - 39 frame - 8 top - 1 bottom = 672.
    assert_eq!(inner, vec2(1262.0, 672.0));
    assert_eq!(outer_pos, pos2(1.0, 8.0));
}

#[test]
fn frameless_window_keeps_the_full_margin() {
    let frameless = WindowFrame {
        left: 0.0,
        top: 0.0,
        right: 0.0,
        bottom: 0.0,
        invisible: 0.0,
    };
    let work = Rect::from_min_max(pos2(100.0, 40.0), pos2(1920.0, 1080.0));
    let (outer_pos, inner) = right_edge(work, vec2(800.0, 600.0), frameless);
    assert_eq!(outer_pos, pos2(1112.0, 48.0));
    assert_eq!(inner, vec2(800.0, 600.0));
}
