//! Where the window opens: against the right edge of the monitor's work area, top-aligned,
//! decided before the window exists so it never appears anywhere else first.

use eframe::egui::{Pos2, Rect, Vec2, pos2, vec2};

/// Visible gap between the window and the work-area edges.
const MARGIN: f32 = 8.0;

/// Decoration thickness around the client area, in logical pixels.
#[derive(Clone, Copy, Debug)]
pub struct WindowFrame {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    /// Part of the side and bottom frame that is an invisible resize border (Windows 10/11),
    /// so it already counts toward the visible gap.
    pub invisible: f32,
}

/// Outer position and inner size that put the window top-right in `work`, shrunk to fit.
pub fn right_edge(work: Rect, inner: Vec2, frame: WindowFrame) -> (Pos2, Vec2) {
    let side_gap = (MARGIN - frame.invisible).max(0.0);
    let fits = vec2(
        work.width() - frame.left - frame.right - 2.0 * side_gap,
        work.height() - frame.top - frame.bottom - MARGIN - side_gap,
    );
    let inner = inner.min(fits).max(Vec2::ZERO);
    let outer_width = inner.x + frame.left + frame.right;
    (
        pos2(work.right() - side_gap - outer_width, work.top() + MARGIN),
        inner,
    )
}

/// The primary monitor's work area and the frame a standard resizable window gets, both in
/// logical pixels.
#[cfg(windows)]
pub fn desktop() -> Option<(Rect, WindowFrame)> {
    use std::ffi::c_void;

    #[repr(C)]
    #[derive(Default)]
    struct WinRect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn SystemParametersInfoW(action: u32, param: u32, data: *mut c_void, win_ini: u32) -> i32;
        fn GetDpiForSystem() -> u32;
        fn AdjustWindowRectExForDpi(
            rect: *mut WinRect,
            style: u32,
            menu: i32,
            ex_style: u32,
            dpi: u32,
        ) -> i32;
    }
    const SPI_GETWORKAREA: u32 = 0x0030;
    const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;

    let mut work = WinRect::default();
    let mut frame = WinRect::default();
    // SAFETY: each call writes only into the RECT passed by pointer, which outlives the call.
    let (dpi, ok) = unsafe {
        let dpi = GetDpiForSystem();
        let ok = SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut work).cast(), 0) != 0
            && AdjustWindowRectExForDpi(&raw mut frame, WS_OVERLAPPEDWINDOW, 0, 0, dpi) != 0;
        (dpi, ok)
    };
    if !ok || dpi == 0 {
        return None;
    }
    // Before winit makes the process DPI-aware these are already 96-DPI values (dpi = 96);
    // dividing keeps the result in logical pixels either way.
    let scale = dpi as f32 / 96.0;
    let work = Rect::from_min_max(
        pos2(work.left as f32, work.top as f32) / scale,
        pos2(work.right as f32, work.bottom as f32) / scale,
    );
    let side = frame.right as f32 / scale;
    let frame = WindowFrame {
        left: -frame.left as f32 / scale,
        top: -frame.top as f32 / scale,
        right: side,
        bottom: frame.bottom as f32 / scale,
        // DWM draws one pixel of the side frame; the rest is the invisible resize border.
        invisible: (side - 1.0).max(0.0),
    };
    Some((work, frame))
}

/// On Linux the window manager places the window: Wayland gives clients no positioning, and
/// eframe exposes the X11 monitor only after the window is already shown.
#[cfg(not(windows))]
pub fn desktop() -> Option<(Rect, WindowFrame)> {
    None
}
