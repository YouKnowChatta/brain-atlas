//! The setup screen, which asks for the notes folder when no vault is known, and `Root`, which
//! switches between it and the atlas.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui::{
    self, Align2, CornerRadius, FontId, Key, Margin, Rect, RichText, Sense, Stroke, StrokeKind,
    vec2,
};

use super::{
    ACCENT, AtlasApp, BORDER, Opened, PANEL, Screenshot, ShotOutcome, Start, StartOptions, TEXT,
    TEXT_WEAK, apply_theme, display_path, kind_color, paint_backdrop, paint_logo,
};
use crate::vault::Kind;
use crate::{example, settings};

pub(super) struct Root {
    /// Where a folder chosen on the setup screen is remembered. `None` when there is no
    /// settings folder to keep it in.
    settings_file: Option<PathBuf>,
    /// Where each atlas records that the tour was seen. `None` offers no tour.
    tour_done: Option<PathBuf>,
    /// The folder that keeps each vault's view file. `None` keeps no view.
    views: Option<PathBuf>,
    screen: Screen,
}

enum Screen {
    Setup(SetupScreen),
    Atlas(Box<AtlasApp>),
}

impl Root {
    pub(super) fn new(
        ctx: &egui::Context,
        start: Start,
        options: StartOptions,
        outcome: ShotOutcome,
        settings_file: Option<PathBuf>,
        tour_done: Option<PathBuf>,
        views: Option<PathBuf>,
    ) -> Root {
        apply_theme(ctx);
        let setup = |path: Option<&Path>, error, options: StartOptions| {
            let screenshot = options
                .screenshot
                .map(|path| Screenshot::new(path, outcome.clone()));
            Screen::Setup(SetupScreen::new(path, error, screenshot))
        };
        let atlas = |opened, options| {
            Screen::Atlas(Box::new(AtlasApp::new(
                ctx,
                opened,
                options,
                outcome.clone(),
                tour_done.clone(),
            )))
        };
        let screen = match start {
            Start::Atlas(opened) => atlas(*opened, options),
            Start::Saved(path) => match open_vault(&path, views.as_deref()) {
                Ok(opened) => atlas(opened, options),
                Err(error) => setup(Some(&path), Some(error), options),
            },
            Start::Setup { error } => setup(None, error, options),
        };
        Root {
            settings_file,
            tour_done,
            views,
            screen,
        }
    }
}

impl eframe::App for Root {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let next = match &mut self.screen {
            Screen::Atlas(atlas) => {
                eframe::App::ui(atlas.as_mut(), ui, frame);
                atlas
                    .change_vault
                    .then(|| Screen::Setup(SetupScreen::new(Some(&atlas.vault.root), None, None)))
            }
            Screen::Setup(setup) => {
                let settings_file = self.settings_file.as_deref();
                let chosen = setup.ui(ui, settings_file);
                let tour_done = self.tour_done.as_deref();
                let views = self.views.as_deref();
                let opened = chosen
                    .map(|choice| open_choice(ui.ctx(), choice, settings_file, tour_done, views));
                match opened {
                    Some(Ok(atlas)) => Some(Screen::Atlas(Box::new(atlas))),
                    Some(Err(error)) => {
                        setup.error = Some(error);
                        None
                    }
                    None => None,
                }
            }
        };
        if let Some(next) = next {
            self.screen = next;
            ui.ctx().request_repaint();
        }
    }
}

/// What the setup screen asks to open.
enum Choice {
    /// A folder dropped or typed, which is remembered once it opens.
    Folder(PathBuf),
    /// The built-in example vault, which is not.
    Example,
}

/// The atlas for `choice`, or one line saying why it cannot open.
fn open_choice(
    ctx: &egui::Context,
    choice: Choice,
    settings_file: Option<&Path>,
    tour_done: Option<&Path>,
    views: Option<&Path>,
) -> Result<AtlasApp, String> {
    let atlas = |opened| {
        let tour_done = tour_done.map(Path::to_path_buf);
        AtlasApp::new(
            ctx,
            opened,
            StartOptions::default(),
            Arc::default(),
            tour_done,
        )
    };
    match choice {
        Choice::Folder(path) => {
            let mut atlas = atlas(open_vault(&path, views)?);
            // Only on failure, so a view the atlas could not save stays reported.
            if let Some(file) = settings_file
                && let Err(err) = settings::write_saved(file, &path)
            {
                atlas.notice = Some(err);
            }
            Ok(atlas)
        }
        Choice::Example => {
            let dir = match settings_file {
                Some(file) => file.with_file_name("example"),
                None => std::env::temp_dir().join("brain-atlas").join("example"),
            };
            example::write(&dir)
                .map_err(|err| format!("cannot write the example to {}: {err}", dir.display()))?;
            Ok(atlas(open_vault(&dir, views)?))
        }
    }
}

/// The folder at `path` as a vault with its view, or one line saying why it is not one.
fn open_vault(path: &Path, views: Option<&Path>) -> Result<Opened, String> {
    let shown = path.display();
    match fs::metadata(path) {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => return Err(format!("{shown} is not a folder")),
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Err(format!("{shown} does not exist"));
        }
        Err(err) => return Err(format!("cannot read {shown}: {err}")),
    }
    let opened = super::open(path, views).map_err(|err| format!("cannot read {shown}: {err}"))?;
    if opened.vault.stats().pages == 0 {
        return Err(format!("{shown} holds no .md file"));
    }
    Ok(opened)
}

struct SetupScreen {
    path: String,
    error: Option<String>,
    screenshot: Option<Screenshot>,
}

impl SetupScreen {
    fn new(path: Option<&Path>, error: Option<String>, screenshot: Option<Screenshot>) -> Self {
        SetupScreen {
            path: path
                .map(|path| path.display().to_string())
                .unwrap_or_default(),
            error,
            screenshot,
        }
    }

    /// Returns what to open once a folder is dropped, or typed and confirmed, or the example
    /// is asked for.
    fn ui(&mut self, ui: &mut egui::Ui, settings_file: Option<&Path>) -> Option<Choice> {
        let ctx = ui.ctx().clone();
        let (hovering, dropped) = ctx.input(|i| {
            let dropped = i
                .raw
                .dropped_files
                .first()
                .map(|file| file.path().to_path_buf());
            (!i.raw.hovered_files.is_empty(), dropped)
        });
        let mut chosen = dropped.map(Choice::Folder);
        egui::CentralPanel::no_frame().show(ui, |ui| {
            let screen = ui.max_rect();
            paint_backdrop(ui.painter(), screen);
            let column = Rect::from_center_size(screen.center(), vec2(560.0, 380.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(column), |ui| {
                ui.horizontal(|ui| {
                    paint_logo(ui);
                    ui.label(RichText::new("Brain Atlas").size(22.0).strong().color(TEXT));
                });
                ui.add_space(6.0);
                ui.label(
                    RichText::new("Brain Atlas needs the folder that holds your markdown notes.")
                        .size(15.0)
                        .color(TEXT),
                );
                ui.add_space(16.0);
                drop_area(ui, hovering);
                ui.add_space(14.0);
                if self.path_row(ui) {
                    let typed = self.path.trim().trim_matches('"');
                    if !typed.is_empty() {
                        let typed = PathBuf::from(typed);
                        chosen = Some(Choice::Folder(std::path::absolute(&typed).unwrap_or(typed)));
                    }
                }
                if let Some(error) = &self.error {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(error)
                            .size(13.0)
                            .color(kind_color(Kind::MISSING)),
                    );
                }
                ui.add_space(18.0);
                let remembered = match settings_file {
                    Some(file) => format!("Your choice is remembered in {}.", display_path(file)),
                    None => {
                        "Your choice cannot be remembered: no settings folder was found.".into()
                    }
                };
                ui.label(RichText::new(remembered).size(12.0).color(TEXT_WEAK));
                ui.add_space(22.0);
                if ui.button("Try the example vault").clicked() {
                    chosen = Some(Choice::Example);
                }
            });
        });
        if let Some(shot) = &mut self.screenshot {
            shot.step(&ctx, true);
        }
        chosen
    }

    /// The path field and its `Open` button. Returns true when either asks to open the path.
    fn path_row(&mut self, ui: &mut egui::Ui) -> bool {
        ui.horizontal(|ui| {
            let button_width = 76.0;
            let field = ui.add(
                egui::TextEdit::singleline(&mut self.path)
                    .hint_text("or paste its path")
                    .desired_width(
                        ui.available_width() - button_width - ui.spacing().item_spacing.x,
                    )
                    .margin(Margin::symmetric(10, 7)),
            );
            let entered = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            let clicked = ui
                .add_sized(
                    vec2(button_width, field.rect.height()),
                    egui::Button::new("Open"),
                )
                .clicked();
            if ui.memory(|m| m.focused().is_none()) {
                field.request_focus();
            }
            entered || clicked
        })
        .inner
    }
}

fn drop_area(ui: &mut egui::Ui, hovering: bool) {
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 150.0), Sense::hover());
    let (stroke, text) = if hovering {
        (Stroke::new(1.5, ACCENT), TEXT)
    } else {
        (Stroke::new(1.0, BORDER), TEXT_WEAK)
    };
    ui.painter().rect(
        area,
        CornerRadius::same(10),
        PANEL,
        stroke,
        StrokeKind::Inside,
    );
    ui.painter().text(
        area.center(),
        Align2::CENTER_CENTER,
        "Drop the folder here",
        FontId::proportional(16.0),
        text,
    );
}

#[cfg(test)]
mod tests;
