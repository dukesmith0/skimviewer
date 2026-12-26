//! What the Help menu shows, in front of everything else.

use crate::app::{App, short};
use egui::{Align, Button, ColorImage, Frame, Grid, Id as Key, Label, Layout, Modal, ScrollArea, TextStyle, TextureOptions, Ui, vec2};
use skimview_core::PRODUCT;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dialog {
    Keys,
    Assistant { copied: bool },
    Licenses,
    About,
    /// Library mode would close tabs.
    Library,
}

/// Only text, because the app itself never goes online.
const ADDRESS: &str = "github.com/dukesmith0/skimviewer";
const REQUEST: &str = "Set up SkimViewer for me, following github.com/dukesmith0/skimviewer-ai";

pub fn show(ui: &Ui, app: &mut App) {
    let Some(dialog) = app.dialog else { return };
    let space = ui.ctx().content_rect().size();
    let modal = Modal::new(Key::unique("dialog")).frame(Frame::popup(ui.style()).inner_margin(16)).show(ui.ctx(), |ui| {
        ui.set_width((space.x - 80.).min(if dialog == Dialog::Licenses { 720. } else { 400. }));
        match dialog {
            Dialog::Keys => _ = ScrollArea::vertical().max_height(space.y - 100.).show(ui, |ui| keys(ui, app.settings.middle_rotates)),
            Dialog::Assistant { copied } => assistant(ui, app, copied),
            Dialog::Licenses => licenses(ui, app.notices.get_or_insert_with(notices), space.y - 160.),
            Dialog::About => about(ui),
            Dialog::Library => {
                ui.heading("Change to library mode?");
                let others = app.tabs.len() - 1;
                ui.label(format!("It shows one file at a time. This closes the other {others} {}, and keeps the one that is shown.", if others == 1 { "tab" } else { "tabs" }));
            }
        }
        ui.add_space(8.);
        let (close, sure) = ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            let asks = dialog == Dialog::Library;
            (ui.add(filled(ui, if asks { "Cancel" } else { "Close" })), asks && ui.add(filled(ui, "Close the other tabs")).clicked())
        }).inner;
        if ui.memory(|m| m.focused().is_none()) {
            close.request_focus(); // so that Enter works at once
        }
        if sure {
            app.close_others();
            app.use_library(true);
        }
        close.clicked() || sure
    });
    if modal.should_close() || modal.inner {
        (app.dialog, app.notices) = (None, None);
    }
}

/// A button that also looks like one when the mouse is elsewhere.
pub fn filled(ui: &Ui, text: &'static str) -> Button<'static> {
    Button::new(text).fill(ui.visuals().widgets.hovered.weak_bg_fill)
}

/// README.md has the same list.
const KEYBOARD: [(&str, &str); 15] = [
    ("Ctrl+O", "Open one or more files, each in a tab"),
    ("Ctrl+← →", "Previous and next tab, or file of the folder in library mode"),
    ("Ctrl+W", "Close the tab"),
    ("F5", "Reload the file, and keep looking at the same place"),
    ("Ctrl+C", "Copy the value or the text that is selected"),
    ("Ctrl+Shift+C", "Copy the picture, at any time"),
    ("4", "Home view"),
    ("F", "Fit everything into the view"),
    ("Shift+← → ↑ ↓", "Turn to the next view of the cube"),
    ("M", "Measure"),
    ("Shift+T", "Solid or transparent"),
    ("Ctrl+Plus, Ctrl+Minus", "Larger and smaller text and buttons"),
    ("Ctrl+0", "Normal size of text and buttons"),
    ("F1", "This list"),
    ("Esc", "Put the tool away, or close the tab, and the window after the last one"),
];

fn mouse(middle_rotates: bool) -> [(&'static str, &'static str); 9] {
    let (rotate, pan) = if middle_rotates { ("Middle drag", "Left drag, Shift + drag") } else { ("Left drag", "Middle drag, Shift + drag") };
    [
        (rotate, "Rotate"),
        (pan, "Pan"),
        ("Wheel", "Zoom in and out where the pointer is"),
        ("Click", "Select a face, an edge or a body"),
        ("Click again", "Select the body it belongs to"),
        ("Double click", "In the list of bodies: zoom in on it"),
        ("Ctrl + click", "Select more, or less"),
        ("Shift + click", "While measuring: exactly this point"),
        ("Right click", "Hide, isolate and fit"),
    ]
}

fn keys(ui: &mut Ui, middle_rotates: bool) {
    ui.spacing_mut().interact_size.y = 0.; // rows as high as their text, so that all fit
    for (title, rows) in [("Mouse", &mouse(middle_rotates)[..]), ("Keyboard", &KEYBOARD)] {
        ui.heading(title);
        Grid::new(title).num_columns(2).min_col_width(150.).spacing([10., 4.]).show(ui, |ui| {
            for (key, what) in rows {
                ui.label(*key);
                ui.weak(*what);
                ui.end_row();
            }
        });
        ui.add_space(6.);
    }
}

fn assistant(ui: &mut Ui, app: &mut App, copied: bool) {
    ui.heading("Connect an AI assistant");
    ui.label("Claude Code, Codex and others can open, measure and check models with SkimViewer. Give your assistant this sentence:");
    ui.add_space(4.);
    Frame::group(ui.style()).show(ui, |ui| ui.add(Label::new(REQUEST).wrap().selectable(true)));
    ui.add_space(4.);
    if ui.add(filled(ui, if copied { "Copied" } else { "Copy" })).clicked() {
        ui.ctx().copy_text(REQUEST.into());
        app.dialog = Some(Dialog::Assistant { copied: true });
    }
    ui.weak("The assistant needs the network for this. SkimViewer itself only goes online for new versions, and only if you want that.");
}

fn licenses(ui: &mut Ui, lines: &[String], height: f32) {
    ui.heading("Licenses");
    let row = ui.text_style_height(&TextStyle::Body);
    ScrollArea::both().auto_shrink(false).max_height(height.max(80.)).show_rows(ui, row, lines.len(), |ui, rows| {
        for line in &lines[rows] {
            ui.add(Label::new(short(line)).extend());
        }
    });
}

/// The licenses of all that comes with this program, one line each.
fn notices() -> Vec<String> {
    let file = std::env::current_exe().unwrap_or_default().with_file_name("THIRD_PARTY_NOTICES.txt");
    match std::fs::read_to_string(&file) {
        Ok(text) => text.lines().map(str::to_string).collect(),
        Err(error) => vec![format!("{} cannot be read: {error}", file.display())],
    }
}

fn about(ui: &mut Ui) {
    ui.vertical_centered(|ui| {
        if let Some(logo) = logo() {
            // Pixel for pixel, because the logo must not be scaled.
            let size = vec2(logo.width() as f32, logo.height() as f32) / ui.ctx().pixels_per_point();
            let texture = ui.ctx().load_texture_cached("logo", Key::unique("logo"), logo, TextureOptions::NEAREST);
            ui.image((texture.id(), size));
        }
        ui.heading(PRODUCT);
        ui.label(format!("Version {}", env!("CARGO_PKG_VERSION")));
        ui.weak("A fast viewer for STEP and STL files. MIT license.");
        ui.add(Label::new(ADDRESS).selectable(true));
    });
}

fn logo() -> Option<ColorImage> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(include_bytes!("../../../assets/skimviewer-icons/png/skimviewer-128.png"))).read_info().ok()?;
    let mut pixels = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut pixels).ok()?;
    Some(ColorImage::from_rgba_unmultiplied([info.width as usize, info.height as usize], &pixels))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_readme_has_the_same_keys() {
        let readme = include_str!("../../../README.md");
        let there: Vec<&str> = readme.lines().filter(|l| l.starts_with("| `")).collect();
        let here: Vec<String> = mouse(false).iter().chain(&KEYBOARD).map(|(key, what)| format!("| `{key}` | {what} |")).collect();
        assert_eq!(there, here);
    }

    #[test]
    fn the_logo_can_be_drawn() {
        let logo = logo().unwrap();
        assert_eq!(logo.resolution(), [128, 128]);
        assert!(logo.pixels().iter().any(|p| p.a() == 0) && logo.pixels().iter().any(|p| p.a() == 255));
    }
}
