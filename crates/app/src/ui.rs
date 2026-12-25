//! Panels, menus, tree and mouse.

use crate::app::{App, Tool, name_of, short};
use crate::cube;
use crate::dialogs::{self, Dialog, filled};
use crate::icons::{self, Icon};
use crate::settings::Display;
use crate::theme;
use egui::containers::menu::{MenuButton, MenuConfig};
use egui::text_selection::LabelSelectionState;
use egui::{Align, Align2, Area, Button, CentralPanel, CollapsingHeader, ColorImage, ComboBox, CursorIcon, DragValue, FontId, Frame, Grid, Id as Key, Key as K, Layout, Margin, MenuBar, Modifiers, Panel, PointerButton, Popup, PopupCloseBehavior, Rect, RectAlign, RichText, ScrollArea, Sense, Stroke, Ui, vec2};
use glam::{DQuat, DVec2, DVec3, Vec3};
use skimview_core::PRODUCT;
use skimview_core::annotate::box_lines;
use skimview_core::cache::Cache;
use skimview_core::camera::Up;
use skimview_core::measure::{self, Basis, Item, Spot};
use skimview_core::model::{EDGE_KINDS, FACE_FAILED, FACE_KINDS, FINE, Id, UNITS};
use skimview_core::render::{Colors, Pick, Renderer, Style};
use skimview_core::section::{self, Section};
use skimview_core::shot::graphics;
use std::cmp::Reverse;
use std::f64::consts::TAU;
use std::sync::Arc;

/// What only the window can do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ask {
    ChooseFile,
    /// Of everything, or of one body.
    ExportStl(Option<u32>),
    /// Of the 3D view as it is.
    ExportPicture,
    ShowInExplorer,
    Exit,
}

// From "Segoe MDL2 Assets", which every Windows has.
const RIGHT: &str = "\u{e76c}";
const DOWN: &str = "\u{e70d}";
const SEEN: &str = "\u{e7b3}";
const HIDDEN: &str = "\u{ed1a}";
const ROW: f32 = 22.;

/// `wide` adds the large fonts for Chinese, Japanese and Korean, which take a moment to read.
pub fn fonts(wide: bool) -> Result<egui::FontDefinitions, String> {
    let folder = std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap_or("C:\\Windows".into())).join("Fonts");
    let mut fonts = egui::FontDefinitions::empty();
    let more: &[&str] = if wide { &["msyh.ttc", "YuGothM.ttc", "malgun.ttf"] } else { &[] };
    for name in ["segoeui.ttf", "arial.ttf", "segmdl2.ttf"].iter().chain(more) {
        if *name == "arial.ttf" && !fonts.font_data.is_empty() {
            continue; // only in place of the first
        }
        let Ok(bytes) = std::fs::read(folder.join(name)) else { continue };
        fonts.font_data.insert(name.to_string(), Arc::new(egui::FontData::from_owned(bytes)));
        fonts.families.values_mut().for_each(|f| f.push(name.to_string()));
    }
    if fonts.font_data.is_empty() { Err(format!("There are no fonts in {}", folder.display())) } else { Ok(fonts) }
}

pub fn style(ctx: &egui::Context) {
    theme::apply(ctx);
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = vec2(6., 4.);
        style.spacing.button_padding = vec2(8., 4.);
        style.spacing.menu_margin = Margin::same(6);
        style.interaction.selectable_labels = false;
        style.animation_time = 0.; // everything is there at once
        for (text, size) in [(egui::TextStyle::Body, 13.), (egui::TextStyle::Button, 13.), (egui::TextStyle::Small, 11.), (egui::TextStyle::Heading, 18.), (egui::TextStyle::Monospace, 13.)] {
            style.text_styles.insert(text, FontId::proportional(size));
        }
    });
}

pub fn show(ui: &mut Ui, app: &mut App, renderer: &mut Renderer) -> Option<Ask> {
    app.theme = theme::now(ui);
    let mut ask = keys(ui, app, renderer);
    Panel::top("menu").show(ui, |ui| ask = menu(ui, app, renderer).or(ask));
    let mut sidebar = app.sidebar;
    Panel::left("sidebar").default_size(270.).size_range(180.0..=600.).show_collapsible(ui, &mut sidebar, |ui| side(ui, app));
    app.sidebar = sidebar;
    CentralPanel::default().frame(Frame::NONE).show(ui, |ui| {
        let rect = ui.max_rect();
        canvas(ui, app, renderer, rect);
        if app.document.is_none() && app.loading.is_none() {
            ask = welcome(ui, rect).or(ask);
        }
        notes(ui, app, rect);
        view_buttons(ui, app, rect);
        bottom(ui, app, rect);
        if app.tool == Tool::Measure && app.document.is_some() {
            measured(ui, app, rect);
        }
    });
    dialogs::show(ui, app);
    app.focused = ui.ctx().egui_wants_keyboard_input();
    ask
}

fn keys(ui: &Ui, app: &mut App, renderer: &Renderer) -> Option<Ask> {
    let ctx = ui.ctx();
    if app.dialog.is_some() || ctx.egui_wants_keyboard_input() {
        return None;
    }
    let pressed = |modifiers: Modifiers, key: K| ctx.input_mut(|i| i.consume_key(modifiers, key));
    if pressed(Modifiers::COMMAND, K::O) {
        return Some(Ask::ChooseFile);
    }
    // egui itself closes an open menu, and has already left the field or button that the keyboard was on.
    if !Popup::is_any_open(ctx) && !app.focused && pressed(Modifiers::NONE, K::Escape) {
        if app.tool == Tool::Select {
            return Some(Ask::Exit);
        }
        app.use_tool(Tool::Select);
    }
    if pressed(Modifiers::NONE, K::M) {
        app.use_tool(if app.tool == Tool::Measure { Tool::Select } else { Tool::Measure });
    }
    for (key, step) in [(K::ArrowLeft, -1), (K::ArrowRight, 1)] {
        if pressed(Modifiers::NONE, key)
            && let Some(path) = app.neighbour(step)
        {
            app.open(path);
        }
    }
    if pressed(Modifiers::NONE, K::F1) {
        app.dialog = Some(Dialog::Keys);
    }
    if pressed(Modifiers::NONE, K::F5) {
        app.reload();
    }
    // Selected text is copied by egui.
    let text = ctx.with_plugin(|labels: &mut LabelSelectionState| labels.has_selection()) == Some(true);
    if !text && app.document.as_ref().is_some_and(|d| !d.too_large) && ctx.input(|i| i.events.contains(&egui::Event::Copy)) {
        copy_picture(ui, app, renderer);
    }
    if pressed(Modifiers::NONE, K::Num4) {
        app.home();
    }
    if pressed(Modifiers::NONE, K::F) {
        app.fit();
    }
    if pressed(Modifiers::SHIFT, K::T) {
        app.display.style = if app.display.style == Style::Solid { Style::Transparent } else { Style::Solid };
    }
    None
}

fn menu(ui: &mut Ui, app: &mut App, renderer: &Renderer) -> Option<Ask> {
    let mut ask = None;
    ui.spacing_mut().interact_size.y = 28.; // as high as the icon, so that the words are in the middle
    let wider = |style: &mut egui::Style| {
        egui::containers::menu::menu_style(style);
        style.spacing.button_padding.x = 6.;
    };
    MenuBar::new().style(egui::style::StyleModifier::new(wider)).ui(ui, |ui| {
        if ui.menu_button("File", |ui| ask = file(ui, app, renderer)).inner.is_none() {
            app.beside = None; // looked for again the next time
        }
        let shown = MenuButton::new("Preferences").config(stay_open()).ui(ui, |ui| preferences(ui, app)).1;
        if shown.is_none() {
            app.cache_size = None; // counted again the next time
        }
        ui.menu_button("Help", |ui| {
            for (name, key, dialog) in [("Mouse and keyboard", "F1", Dialog::Keys), ("Connect an AI assistant…", "", Dialog::Assistant { copied: false }), ("Licenses", "", Dialog::Licenses), ("About SkimViewer", "", Dialog::About)] {
                if ui.add(Button::new(name).shortcut_text(key)).clicked() {
                    app.dialog = Some(dialog);
                }
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if icons::button(ui, Icon::Sidebar, if app.sidebar { "Hide sidebar" } else { "Show sidebar" }, "", false).clicked() {
                app.sidebar = !app.sidebar;
            }
        });
    });
    ask
}

fn file(ui: &mut Ui, app: &mut App, renderer: &Renderer) -> Option<Ask> {
    let mut ask = None;
    if ui.add(Button::new("Open…").shortcut_text("Ctrl+O")).clicked() {
        ask = Some(Ask::ChooseFile);
    }
    ui.add_enabled_ui(!app.settings.recent.is_empty(), |ui| {
        ui.menu_button("Open recent", |ui| {
            for path in app.settings.recent.clone() {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                if ui.button(name).on_hover_text(path.display().to_string()).clicked() {
                    app.open(path);
                }
            }
            ui.separator();
            if ui.button("Clear this list").clicked() {
                app.settings.clear_recent();
            }
        });
    });
    ui.separator();
    if app.beside.is_none() {
        app.beside = Some([-1, 1].map(|step| app.neighbour(step)));
    }
    for ((name, key), path) in [("Previous file", "←"), ("Next file", "→")].into_iter().zip(app.beside.clone().into_iter().flatten()) {
        if ui.add_enabled(path.is_some(), Button::new(name).shortcut_text(key)).clicked()
            && let Some(path) = path
        {
            app.open(path);
        }
    }
    let shown = app.document.as_ref().is_some_and(|d| !d.too_large);
    if ui.add_enabled(app.document.is_some(), Button::new("Reload").shortcut_text("F5")).clicked() {
        app.reload();
    }
    ui.separator();
    let idle = !app.saving();
    ui.add_enabled_ui(app.document.is_some() && idle, |ui| {
        ui.menu_button("Export", |ui| {
            let complete = app.document.as_ref().is_some_and(|d| d.complete);
            if ui.add_enabled(complete, Button::new("STL…")).clicked() {
                ask = Some(Ask::ExportStl(None));
            }
            if let (true, [id]) = (complete && app.document.as_ref().is_some_and(|d| d.scene.instances.len() > 1), &app.selection[..])
                && ui.button("This body as STL…").clicked()
            {
                ask = Some(Ask::ExportStl(Some(id.body())));
            }
            if ui.add_enabled(shown, Button::new("PNG…")).clicked() {
                ask = Some(Ask::ExportPicture);
            }
        });
    });
    if ui.add_enabled(shown, Button::new("Copy picture").shortcut_text("Ctrl+C")).clicked() {
        copy_picture(ui, app, renderer);
    }
    if ui.add_enabled(app.document.is_some(), Button::new("Show in Explorer")).clicked() {
        ask = Some(Ask::ShowInExplorer);
    }
    ui.separator();
    if ui.add(Button::new("Exit").shortcut_text("Esc")).clicked() {
        ask = Some(Ask::Exit);
    }
    ask
}

/// The 3D view as it is, the same as the export.
fn copy_picture(ui: &Ui, app: &mut App, renderer: &Renderer) {
    match renderer.image() {
        Ok(image) => ui.ctx().copy_image(ColorImage::from_rgba_unmultiplied([image.width as usize, image.height as usize], bytemuck::cast_slice(&image.rgba))),
        Err(error) => app.error = Some(graphics(error)),
    }
}

fn stay_open() -> MenuConfig {
    MenuConfig::new().close_behavior(PopupCloseBehavior::CloseOnClickOutside)
}

fn preferences(ui: &mut Ui, app: &mut App) {
    theme::switches(ui);
    let settings = &mut app.settings;
    ui.weak("Theme");
    ui.horizontal(|ui| {
        for (dark, name) in [(None, "System"), (Some(false), "Light"), (Some(true), "Dark")] {
            ui.radio_value(&mut settings.dark, dark, name);
        }
    });
    ui.separator();
    ui.weak("Mouse");
    ui.radio_value(&mut settings.middle_rotates, false, "Left button rotates, middle button pans");
    ui.radio_value(&mut settings.middle_rotates, true, "Middle button rotates, left button pans");
    ui.checkbox(&mut settings.scroll_reversed, "Scroll the other way to zoom");
    ui.separator();
    ui.weak("STL files");
    if ui.checkbox(&mut settings.stl_edges, "Find edges and holes").on_hover_text("Shows sharp edges, and says whether the surface is closed. A large file takes a few seconds longer").changed() {
        app.find_edges();
    }
    ui.separator();
    ui.weak("Cache").on_hover_text("Converted models, so that they open at once the next time. They are copies of what is in your files");
    let size = *app.cache_size.get_or_insert_with(|| Cache::user().size());
    ui.horizontal(|ui| {
        ui.label(bytes(size));
        if ui.add_enabled(size > 0, Button::new("Clear cache")).clicked() {
            app.cache_size = Some(Cache::user().clear());
        }
    });
}

fn welcome(ui: &mut Ui, rect: Rect) -> Option<Ask> {
    let mut ask = None;
    Area::new(Key::unique("welcome")).constrain_to(rect).anchor(Align2::CENTER_CENTER, vec2(0., 0.)).show(ui.ctx(), |ui| {
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(PRODUCT).heading());
            ui.label("Drop a STEP or STL file here");
            ui.add_space(6.);
            if ui.add(filled(ui, "Open…")).clicked() {
                ask = Some(Ask::ChooseFile);
            }
        });
    });
    ask
}

/// What the file is missing, what went wrong, and how far loading is.
fn notes(ui: &mut Ui, app: &mut App, rect: Rect) {
    let (error, warnings, progress) = (app.error.clone(), app.warnings(), app.progress());
    let changed = app.loading.is_none() && app.document.as_ref().is_some_and(|d| d.changed);
    if error.is_none() && warnings.is_empty() && progress.is_none() && !changed {
        return;
    }
    Area::new(Key::unique("notes")).constrain_to(rect).anchor(Align2::LEFT_TOP, vec2(10., 10.)).show(ui.ctx(), |ui| {
        ui.set_max_width((rect.width() - 220.).max(160.));
        let boxed = |ui: &mut Ui, add: &mut dyn FnMut(&mut Ui)| _ = Frame::popup(ui.style()).show(ui, |ui| add(ui));
        if let Some(progress) = progress {
            boxed(ui, &mut |ui| _ = ui.label(&progress));
        }
        if changed {
            boxed(ui, &mut |ui| {
                ui.label("This file was saved again");
                if ui.add(filled(ui, "Reload")).on_hover_text("F5").clicked() {
                    app.reload();
                }
            });
        }
        if let Some(error) = error {
            let color = ui.visuals().error_fg_color;
            boxed(ui, &mut |ui| {
                ui.colored_label(color, &error);
                if ui.button("Close").clicked() {
                    app.error = None;
                }
            });
        }
        let color = ui.visuals().warn_fg_color;
        for warning in warnings {
            boxed(ui, &mut |ui| _ = ui.colored_label(color, &warning));
        }
    });
}

/// Each has an area of its own, because an area takes all clicks in its box, also beside what one sees of it.
fn view_buttons(ui: &mut Ui, app: &mut App, rect: Rect) {
    let mut top = 10.;
    let mut area = |name: &str, add: &mut dyn FnMut(&mut Ui)| {
        let shown = Area::new(Key::unique(name)).constrain_to(rect).anchor(Align2::RIGHT_TOP, vec2(-10., top)).show(ui.ctx(), add);
        top += shown.response.rect.height() + ui.spacing().item_spacing.y;
    };
    area("view buttons", &mut |ui| {
        Frame::popup(ui.style()).show(ui, |ui| {
            ui.horizontal(|ui| {
                let button = icons::button(ui, Icon::Cube, "Views", "", false);
                below(&button).show(|ui| views(ui, app));
                let section = ui.add_enabled_ui(app.document.is_some(), |ui| icons::button(ui, Icon::CutCube, "Section", "", app.section.is_some()));
                if section.inner.clicked() {
                    app.cut(if app.section.is_none() { app.new_section() } else { None });
                }
                let button = icons::button(ui, Icon::Eye, "Display", "", false);
                below(&button).show(|ui| display(ui, app));
            });
        });
    });
    if let Some(section) = app.section {
        area("section", &mut |ui| _ = Frame::popup(ui.style()).show(ui, |ui| section_panel(ui, app, section)));
    }
    if app.display.keep_cube {
        area("cube", &mut |ui| {
            if let Some(from) = cube::show(ui, app.camera.axes, app.display.up) {
                app.look(from);
            }
        });
    }
}

/// A menu that stays open, and does not touch the edge of the window.
fn below(button: &egui::Response) -> Popup<'_> {
    Popup::menu(button).align(RectAlign::BOTTOM_END).close_behavior(PopupCloseBehavior::CloseOnClickOutside)
}

fn views(ui: &mut Ui, app: &mut App) {
    if ui.add(Button::new("Home").shortcut_text("4")).clicked() {
        app.home();
    }
    if ui.add(Button::new("Fit").shortcut_text("F")).clicked() {
        app.fit();
    }
    ui.vertical_centered(|ui| {
        if let Some(from) = cube::show(ui, app.camera.axes, app.display.up) {
            app.look(from);
        }
    });
    theme::switches(ui);
    ui.checkbox(&mut app.display.keep_cube, "Keep cube");
}

fn section_panel(ui: &mut Ui, app: &mut App, section: Section) {
    let mut now = Some(section);
    let normal = section.normal();
    let unit = if app.display.inches { 25.4 } else { 1. };
    // About the picture: a pixel of movement and what can be seen of it.
    let pixel = app.camera.height / f64::from(app.place[3]) / unit;
    let decimals = (1. - pixel.log10()).clamp(2., 9.) as usize;
    ui.set_max_width(190.);
    Grid::new("section").num_columns(2).spacing([10., 4.]).show(ui, |ui| {
        let mut offset = section.offset / unit;
        // Adding 0 makes 0 of -0, which would be half a turn away.
        let mut around = (normal.y + 0.).atan2(normal.x + 0.).to_degrees();
        let mut up = normal.z.clamp(-1., 1.).asin().to_degrees(); // rounding can make it more than 1
        ui.weak("Offset");
        if ui.add(DragValue::new(&mut offset).speed(pixel).max_decimals(decimals).suffix(if app.display.inches { " in" } else { " mm" })).changed() {
            now = Section::new(normal, offset * unit).map(|s| s.with_ghost(section.ghost)).or(now);
        }
        ui.end_row();
        let angle = |ui: &mut Ui, name: &str, hint: &str, value: &mut f64| {
            ui.weak(name).on_hover_text(hint);
            let changed = ui.add(DragValue::new(value).speed(0.5).max_decimals(3).suffix("°")).on_hover_text(hint).changed();
            ui.end_row();
            changed
        };
        let turned = angle(ui, "Turn", "Around the Z axis. 0° looks along X, and 90° along Y", &mut around);
        if angle(ui, "Tilt", "Up from level. 90° looks along Z", &mut up) || turned {
            let ((sa, ca), (su, cu)) = (around.to_radians().sin_cos(), up.to_radians().sin_cos());
            now = Some(section.turned(DVec3::new(cu * ca, cu * sa, su), app.middle()));
        }
    });
    ui.horizontal(|ui| {
        for (name, axis) in ["X", "Y", "Z"].into_iter().zip(DVec3::AXES) {
            if ui.button(name).clicked() {
                now = app.across(axis);
            }
        }
        if ui.button("Flip").clicked() {
            now = Some(section.flipped());
        }
        if ui.button("Reset").clicked() {
            now = app.new_section();
        }
    });
    let aligning = app.tool == Tool::Align;
    if ui.add(Button::selectable(aligning, "Align to a face").frame_when_inactive(true)).clicked() {
        app.use_tool(if aligning { Tool::Select } else { Tool::Align });
    }
    if aligning {
        ui.weak("Click a flat face, or a round one to cut through its axis");
    }
    theme::switches(ui);
    let mut ghost = section.ghost;
    if ui.checkbox(&mut ghost, "Ghost").on_hover_text("Shows faintly what is cut away").changed() {
        now = Some(section.with_ghost(ghost));
    }
    if let Some(text) = app.document.as_ref().and_then(|d| section::left_open(d.scene.cuts().1.len())) {
        ui.colored_label(ui.visuals().warn_fg_color, text);
    }
    if let Some(problem) = &app.untraced {
        ui.colored_label(ui.visuals().warn_fg_color, format!("Not all of the cut can be measured: {problem}"));
    }
    if now != Some(section) {
        app.cut(now);
    }
}

fn display(ui: &mut Ui, app: &mut App) {
    theme::switches(ui);
    let transparent = "Shift+T changes between solid and transparent";
    ui.radio_value(&mut app.display.style, Style::Solid, "Solid").on_hover_text(transparent);
    ui.radio_value(&mut app.display.style, Style::Transparent, "Transparent").on_hover_text(transparent);
    ui.separator();
    let before = app.display.colors;
    ui.radio_value(&mut app.display.colors, Colors::Standard, "Standard");
    ui.radio_value(&mut app.display.colors, Colors::Parts, "Part colors");
    ui.radio_value(&mut app.display.colors, Colors::Realistic, "Realistic");
    if app.display.colors != before {
        app.refresh();
    }
    ui.separator();
    ui.checkbox(&mut app.display.edges, "Show edges");
    ui.checkbox(&mut app.display.floor, "Floor grid");
    ui.separator();
    ui.horizontal(|ui| {
        ui.label("Up axis");
        let mut up = app.display.up;
        ui.radio_value(&mut up, Up::Y, "Y");
        ui.radio_value(&mut up, Up::Z, "Z");
        app.set_up(up);
    });
    ui.horizontal(|ui| {
        ui.label("Units");
        ui.radio_value(&mut app.display.inches, true, "in");
        ui.radio_value(&mut app.display.inches, false, "mm");
    });
    ui.separator();
    let start = &mut app.settings.display;
    if ui.add_enabled(*start != app.display, Button::new("Always start like this")).clicked() {
        *start = app.display;
    }
    if ui.add_enabled(*start != Display::default(), Button::new("Start with the defaults")).clicked() {
        *start = Display::default();
    }
}

fn bottom(ui: &mut Ui, app: &mut App, rect: Rect) {
    const TOOLS: [(Tool, Icon, &str, &str); 3] = [(Tool::Select, Icon::Pointer, "Select", "Drag to rotate"), (Tool::Pan, Icon::Hand, "Pan", "Shift + drag"), (Tool::ZoomBox, Icon::Dashed, "Zoom to box", "")];
    Area::new(Key::unique("bottom")).constrain_to(rect).anchor(Align2::CENTER_BOTTOM, vec2(0., -12.)).show(ui.ctx(), |ui| {
        Frame::popup(ui.style()).show(ui, |ui| {
            ui.horizontal(|ui| {
                let now = TOOLS.iter().find(|t| t.0 == app.tool).unwrap_or(&TOOLS[0]);
                if icons::button(ui, now.1, now.2, now.3, app.tool == now.0).clicked() {
                    app.use_tool(now.0);
                }
                Popup::menu(&icons::button(ui, Icon::Up, "Other tools", "", false)).show(|ui| {
                    for (tool, icon, name, hint) in TOOLS {
                        if ui.add(Button::selectable(app.tool == tool, (icons::atom(icon), name)).shortcut_text(hint)).clicked() {
                            app.use_tool(tool);
                        }
                    }
                });
                let measuring = app.tool == Tool::Measure;
                if icons::button(ui, Icon::Ruler, "Measure", "M", measuring).clicked() {
                    app.use_tool(if measuring { Tool::Select } else { Tool::Measure });
                }
                ui.separator();
                for (inches, name) in [(true, "in"), (false, "mm")] {
                    let on = app.display.inches == inches;
                    // With a line around it like the tool in use. The fill alone is hard to see.
                    let button = Button::selectable(on, name);
                    if ui.add(if on { button.stroke(Stroke::new(1., app.theme.accent)) } else { button }).clicked() {
                        app.display.inches = inches;
                    }
                }
            });
        });
    });
}

/// In a corner, because the model is in the middle.
fn measured(ui: &mut Ui, app: &App, rect: Rect) {
    Area::new(Key::unique("measured")).constrain_to(rect).anchor(Align2::LEFT_BOTTOM, vec2(10., -12.)).show(ui.ctx(), |ui| {
        ui.set_max_width(200.);
        Frame::popup(ui.style()).show(ui, |ui| measurement(ui, app));
    });
}

fn measurement(ui: &mut Ui, app: &App) {
    let now = &app.measurement;
    let names: Vec<String> = now.items.iter().map(|i| if let Item::Point(..) = i { "a point".into() } else { i.to_string() }).collect();
    if !names.is_empty() {
        ui.strong(names.join(" to "));
    }
    let facts: Vec<(String, String)> = match (now.items.is_empty(), app.document.as_ref().and_then(|d| d.size())) {
        (true, Some(size)) => measure::sizes(size).iter().map(|v| (v.name.into(), app.value(v))).collect(),
        _ => now.values.iter().map(|v| (capital(v.name), app.value(v))).collect(),
    };
    table(ui, "measured", &facts.iter().map(|(name, value)| (name.as_str(), value.clone())).collect::<Vec<_>>());
    if now.busy() {
        ui.weak("Measuring the distance…");
    }
    if let Some(problem) = &now.problem {
        ui.colored_label(ui.visuals().warn_fg_color, problem);
    }
    ui.weak(match now.items.len() {
        0 => "Click a corner, center, edge or face. Shift + click for any point",
        1 => "Click something else for the distance and angle",
        _ => "Click to start again",
    });
}

fn capital(name: &str) -> String {
    let (first, rest) = name.split_at(1); // the names are ours, and in ASCII
    first.to_uppercase() + rest
}

/// Where a pixel of the picture is in the window.
fn place(app: &App, p: DVec2) -> egui::Pos2 {
    egui::pos2((p.x as f32 + app.place[0] as f32) / app.scale, (p.y as f32 + app.place[1] as f32) / app.scale)
}

fn pixel_of(app: &App, p: DVec3) -> DVec2 {
    app.camera.pixel(p, app.place[2], app.place[3])
}

/// How many pixels a line is away from this one, and its nearest point there.
fn beside(app: &App, line: &[DVec3], pixel: DVec2) -> Option<(f64, DVec3)> {
    let near = |pair: &[DVec3]| {
        let [a, b] = [pair[0], pair[1]].map(|p| pixel_of(app, p));
        let along = ((pixel - a).dot(b - a) / (b - a).length_squared().max(1e-12)).clamp(0., 1.);
        (a.lerp(b, along).distance(pixel), pair[0].lerp(pair[1], along))
    };
    line.windows(2).map(near).min_by(|a, b| a.0.total_cmp(&b.0))
}

/// What moves the section when it is dragged: the arrow, or a ring that turns it around this axis.
#[derive(Clone, Copy, PartialEq)]
enum Grip {
    Arrow,
    Ring(DVec3),
}

/// The lines to drag, equally large on the screen however near the model is. While a ring is held, it stays where it is.
fn grips(app: &App, section: &Section, held: Option<Grip>) -> [(Grip, Vec<DVec3>); 3] {
    let size = 76. * f64::from(app.scale) * app.camera.height / f64::from(app.place[3]);
    let (middle, normal) = (section.nearest(app.middle()), section.normal());
    let ring = |axis: DVec3| {
        let points = (0..=48).map(|i| middle + DQuat::from_axis_angle(axis, f64::from(i) / 48. * TAU) * normal * size * 0.7);
        (Grip::Ring(axis), points.collect())
    };
    let [a, b] = if let Some(Grip::Ring(axis)) = held { [axis, axis.cross(normal)] } else { section.axes() };
    [(Grip::Arrow, vec![middle, middle + normal * size]), ring(a), ring(b)]
}

/// The arrow comes first, because the rings cross it.
fn grip_at(app: &App, section: &Section, pixel: DVec2) -> Option<(Grip, DVec3)> {
    let near = |(grip, line): (Grip, Vec<DVec3>)| beside(app, &line, pixel).filter(|n| n.0 <= 7. * f64::from(app.scale)).map(|(_, point)| (grip, point));
    grips(app, section, None).into_iter().find_map(near)
}

fn grab(app: &App, start: DVec2) -> Option<Drag> {
    let from = app.section?;
    let (grip, point) = grip_at(app, &from, start)?;
    let arm = point - from.nearest(app.middle());
    // The way that the point goes, for a millimeter or a radian.
    let (way, turn) = match grip {
        Grip::Arrow => (from.normal(), None),
        Grip::Ring(axis) => (axis.cross(arm), Some(axis)),
    };
    let on_screen = pixel_of(app, point + way) - pixel_of(app, point);
    let whole = way.length() * f64::from(app.place[3]) / app.camera.height;
    // If it goes toward the viewer or away, up is forward.
    let by = if on_screen.length() > 0.2 * whole { on_screen / on_screen.length_squared() } else { DVec2::NEG_Y / whole };
    Some(Drag::Plane { from, start, by, turn })
}

/// How strongly to draw the edges of a body, from 0 to 1: the same as in shaders.hlsl. They would cover a body that is
/// only a few pixels across completely. Also 0 outside the window.
fn strength(app: &App, corners: &[DVec3]) -> f32 {
    let [_, _, width, height] = app.place.map(f64::from);
    let (mut low, mut high) = (DVec2::INFINITY, DVec2::NEG_INFINITY);
    corners.iter().map(|&p| pixel_of(app, p)).for_each(|p| (low, high) = (low.min(p), high.max(p)));
    if corners.is_empty() || high.min_element() < 0. || low.x > width || low.y > height {
        return 0.;
    }
    let size = corners[0].distance(corners[corners.len() - 1]) * height / app.camera.height;
    ((size - 8.) / 40.).clamp(0., 1.) as f32
}

/// The exact lines of the cut that can be seen, and how strongly. All of them if the cut faces the viewer, as nothing is
/// in front of it.
fn cut_lines(app: &App) -> impl Iterator<Item = (Id, Vec<DVec3>, f32)> {
    let faces_viewer = app.section.is_some_and(|s| s.normal().dot(app.camera.axes.z_axis) > 1e-6);
    let scene = app.document.as_ref().filter(|_| faces_viewer).map(|d| &d.scene);
    scene.into_iter().flat_map(|scene| {
        let shown = scene.outline.iter().filter(|(b, _)| !scene.show().hidden[**b as usize]);
        let strong = shown.map(|(&b, (_, lines))| (b, lines, strength(app, &scene.points(&[Id::Body(b)])))).filter(|b| b.2 > 0.);
        strong.flat_map(move |(b, lines, strength)| (0..lines.edges().len() as u32).map(move |e| (Id::Cut(b, e), scene.points(&[Id::Cut(b, e)]), strength)))
    })
}

/// Without points that are less than two pixels after the one before. Nobody would see them, and there can be a million.
fn on_screen(app: &App, line: &[DVec3]) -> Vec<egui::Pos2> {
    let mut last = DVec2::INFINITY;
    let kept = |(i, &p): (usize, &DVec3)| {
        let pixel = pixel_of(app, p);
        let keep = i + 1 == line.len() || pixel.distance(last) >= 2.;
        keep.then(|| {
            last = pixel;
            place(app, pixel)
        })
    };
    line.iter().enumerate().filter_map(kept).collect()
}

fn paint_section(ui: &Ui, app: &App, section: &Section, rect: Rect, held: Option<Grip>) {
    let painter = ui.painter().with_clip_rect(rect);
    let theme = theme::now(ui);
    // Not the bodies among them, which can be thousands.
    let chosen: Vec<Id> = app.document.iter().flat_map(|d| &d.scene.show().highlighted).filter(|id| matches!(id, Id::Cut(..))).copied().collect();
    let paint = |line: &[DVec3], stroke: Stroke| _ = painter.line(on_screen(app, line), stroke);
    for (id, line, strength) in cut_lines(app) {
        paint(&line, if chosen.contains(&id) { Stroke::new(3., theme.accent) } else { Stroke::new(1., theme.model_edge.gamma_multiply(strength)) });
    }
    for (grip, line) in grips(app, section, held).into_iter().rev() {
        let width = if held == Some(grip) { 3.5 } else { 2. };
        for stroke in [Stroke::new(width + 2., theme.panel.gamma_multiply(0.6)), Stroke::new(width, theme.accent)] {
            if let (Grip::Arrow, [from, to]) = (grip, [line[0], line[1]].map(|p| place(app, pixel_of(app, p)))) {
                painter.arrow(from, to - from, stroke);
                painter.circle_filled(from, stroke.width + 1., stroke.color);
            } else {
                paint(&line, stroke);
            }
        }
    }
}

/// Points, the distance between them, or the box around everything, over the picture of the model.
fn dimensions(ui: &Ui, app: &App, rect: Rect) {
    let Some(document) = &app.document else { return };
    let theme = theme::now(ui);
    let color = theme.accent;
    let painter = ui.painter().with_clip_rect(rect);
    let [_, _, width, height] = app.place;
    let place = |p: DVec2| place(app, p);
    let at = |p: DVec3| place(pixel_of(app, p));
    let dot = |p: DVec3| _ = painter.circle(at(p), 4., color, Stroke::new(1.5, theme.panel));
    let note = |middle: egui::Pos2, text: String| {
        let text = painter.layout_no_wrap(text, FontId::proportional(13.), theme.text);
        let around = Rect::from_center_size(middle, text.size() + vec2(12., 6.));
        // Beside the border instead of cut off.
        let around = around.translate((rect.min - around.min).max(egui::Vec2::ZERO)).translate((rect.max - around.max).min(egui::Vec2::ZERO));
        painter.rect(around, 4., theme.control, Stroke::new(1., color), egui::StrokeKind::Middle);
        painter.galley(around.min + vec2(6., 3.), text, theme.text);
    };
    let now = &app.measurement;
    if now.items.is_empty() {
        let Some((low, high, exact)) = document.size() else { return };
        let lines = box_lines(&app.camera, width, height, (low, high));
        for line in lines.iter().filter(|l| !l.behind) {
            painter.line_segment(line.ends.map(place), Stroke::new(1.5, color));
        }
        for (ends, (axis, size)) in lines.iter().filter_map(|l| Some((l.ends, l.size?))) {
            note(place((ends[0] + ends[1]) / 2.), format!("{} {}{}", ["X", "Y", "Z"][axis], if exact { "" } else { "about " }, app.length(size)));
        }
    }
    for item in &now.items {
        if let Ok(Some((p, _))) = measure::point(&document.model, &document.scene, *item) {
            dot(p);
        }
    }
    if let (Some([a, b]), Some(distance)) = (now.closest, now.values.first()) {
        painter.line_segment([at(a), at(b)], Stroke::new(2., color));
        dot(a);
        dot(b);
        // Not on top of a short line.
        let lift = if at(a).distance(at(b)) < 90. { vec2(0., -24.) } else { egui::Vec2::ZERO };
        note(at(a).lerp(at(b), 0.5) + lift, app.value(distance));
    }
}

#[derive(Clone, Copy)]
enum Drag {
    /// Around this point.
    Orbit(DVec3),
    Pan,
    /// From this pixel.
    Box(DVec2),
    /// The section as it was, from this pixel. Each pixel in the direction of `by` moves it by that many mm, or turns it
    /// by that many radians around an axis.
    Plane { from: Section, start: DVec2, by: DVec2, turn: Option<DVec3> },
}

fn canvas(ui: &mut Ui, app: &mut App, renderer: &mut Renderer, rect: Rect) {
    let scale = ui.ctx().pixels_per_point();
    let edge = |v: f32| (v * scale).round().max(0.) as u32;
    let (left, top) = (edge(rect.left()), edge(rect.top()));
    app.scale = scale;
    app.place = [left, top, edge(rect.right()).saturating_sub(left).max(1), edge(rect.bottom()).saturating_sub(top).max(1)];
    let [_, _, width, height] = app.place;
    let response = ui.interact(rect, Key::unique("model"), Sense::click_and_drag());
    if app.document.is_none() {
        return;
    }
    let memory = Key::unique("drag");
    let pointer = response.interact_pointer_pos().or(response.hover_pos()).map(|p| app.pixel(p.x, p.y));

    if response.drag_started() {
        let start = ui.input(|i| i.pointer.press_origin()).map_or(DVec2::ZERO, |p| app.pixel(p.x, p.y));
        let shift = ui.input(|i| i.modifiers.shift);
        let plain = response.drag_started_by(PointerButton::Primary) && !shift;
        let rotates = if app.settings.middle_rotates { response.drag_started_by(PointerButton::Middle) && !shift } else { plain };
        let drag = match if plain { app.tool } else { Tool::Select } {
            _ if plain && let Some(drag) = grab(app, start) => drag,
            Tool::ZoomBox => Drag::Box(start),
            Tool::Pan => Drag::Pan,
            _ if !rotates => Drag::Pan,
            Tool::Select | Tool::Measure | Tool::Align => Drag::Orbit(pick(app, renderer, start, 0).map_or_else(|| app.middle(), |p| p.point)),
        };
        ui.data_mut(|d| d.insert_temp(memory, drag));
    }
    let drag: Option<Drag> = ui.data(|d| d.get_temp(memory));
    if let (Some(drag), true) = (drag, response.dragged() || response.drag_stopped()) {
        let by = response.drag_delta();
        match drag {
            Drag::Orbit(about) if by != egui::Vec2::ZERO => {
                app.touched = true;
                app.camera.orbit(f64::from(-by.x) * 0.4, f64::from(by.y) * 0.4, about, app.display.up);
            }
            Drag::Pan if by != egui::Vec2::ZERO => {
                app.touched = true;
                app.camera.pan(DVec2::new(f64::from(by.x), f64::from(by.y)) * f64::from(scale), height);
            }
            Drag::Plane { from, start, by, turn } if app.section.is_some() => {
                let amount = (pointer.unwrap_or(start) - start).dot(by);
                let mut plane = from;
                match turn {
                    Some(axis) => plane = from.turned(DQuat::from_axis_angle(axis, amount) * from.normal(), app.middle()),
                    None => plane.offset += amount,
                }
                app.cut(Some(plane));
            }
            Drag::Box(start) => {
                let end = pointer.unwrap_or(start);
                let color = theme::now(ui).accent;
                ui.painter().rect(Rect::from_two_pos(place(app, start), place(app, end)), 0., color.gamma_multiply(0.12), Stroke::new(1., color), egui::StrokeKind::Middle);
                // Esc also ends the drag, but has put the tool away before.
                if response.drag_stopped() && app.tool == Tool::ZoomBox {
                    app.touched = true;
                    app.camera.zoom_box(start, end, width, height);
                    app.use_tool(Tool::Select);
                }
            }
            _ => {}
        }
    }
    if response.drag_stopped() {
        ui.data_mut(|d| d.remove::<Drag>(memory));
    }

    if let (Some(pixel), true) = (pointer, response.hovered()) {
        let (scroll, zoom) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
        let scroll = if app.settings.scroll_reversed { -scroll } else { scroll };
        if scroll != 0. || zoom != 1. {
            app.touched = true;
            app.camera.zoom_at((f64::from(-scroll) * 0.004).exp() / f64::from(zoom), pixel, width, height);
        }
    }
    if let (Some(pixel), true, Tool::Measure) = (pointer, response.clicked(), app.tool) {
        let item = snap(app, renderer, pixel, ui.input(|i| i.modifiers.shift));
        let before = Some(&app.measurement.items).filter(|items| items.len() == 1 && item.is_some());
        app.measure(before.into_iter().flatten().copied().chain(item).collect());
    } else if let (Some(pixel), true, Tool::Align) = (pointer, response.clicked(), app.tool) {
        if let Some(found) = pick(app, renderer, pixel, 0) {
            app.align(found.id);
        }
    } else if let (Some(pixel), true) = (pointer, response.clicked()) {
        let id = pick(app, renderer, pixel, (4. * scale) as u32).map(|p| p.id);
        match id {
            Some(id) if ui.input(|i| i.modifiers.command) => app.toggle(id),
            _ => app.select(id.into_iter().collect()),
        }
        if let Some(id) = id {
            app.show_in_tree(id);
        }
    }
    if let (Some(pixel), true) = (pointer, response.secondary_clicked()) {
        let id = pick(app, renderer, pixel, 0).map(|p| Id::Body(p.id.body()));
        if id.is_none_or(|id| !app.selection.iter().any(|s| s.body() == id.body())) {
            app.select(id.into_iter().collect());
        }
    }
    if let Some(section) = app.section {
        let held = match drag.filter(|_| response.dragged()) {
            Some(Drag::Plane { turn, .. }) => Some(turn.map_or(Grip::Arrow, Grip::Ring)),
            Some(_) => None,
            None => pointer.filter(|_| response.hovered()).and_then(|p| grip_at(app, &section, p)).map(|g| g.0),
        };
        if held.is_some() {
            ui.ctx().set_cursor_icon(if response.dragged() { CursorIcon::Grabbing } else { CursorIcon::Grab });
        }
        paint_section(ui, app, &section, rect, held);
    }
    if app.tool == Tool::Measure {
        dimensions(ui, app, rect);
    }
    response.context_menu(|ui| {
        body_menu(ui, app);
        if ui.add(Button::new("Fit").shortcut_text("F")).clicked() {
            app.fit();
        }
    });
}

fn pick(app: &mut App, renderer: &mut Renderer, pixel: DVec2, reach: u32) -> Option<Pick> {
    if reach > 0 {
        let near = cut_lines(app).filter_map(|(id, line, _)| Some((id, beside(app, &line, pixel)?)));
        if let Some((id, (_, point))) = near.filter(|(_, n)| n.0 <= f64::from(reach)).min_by(|a, b| a.1.0.total_cmp(&b.1.0)) {
            return Some(Pick { id, point });
        }
    }
    let view = app.view();
    let scene = &mut app.document.as_mut()?.scene;
    // An error here also shows up in the next picture, which knows what to do about it.
    let mut found = renderer.pick(scene, &view, pixel, reach).ok()??;
    // The numbers of faces and edges can still change until a body is finished.
    if scene.geometry(found.id.body()).is_none_or(|g| g.header.stage != FINE) {
        found.id = Id::Body(found.id.body());
    }
    // An STL is drawn as one face, but has none.
    if let (true, Id::Face(b, _)) = (app.document.as_ref()?.model.structure.mesh, found.id) {
        found.id = Id::Body(b);
    }
    Some(found)
}

/// What a click with the measuring tool means: a corner, a center, the middle of an edge, the edge or the face. Or the
/// very point under the pointer.
fn snap(app: &mut App, renderer: &mut Renderer, pixel: DVec2, exactly_there: bool) -> Option<Item> {
    let reach = f64::from(app.scale) * 7.;
    let found = pick(app, renderer, pixel, (4. * app.scale) as u32);
    if exactly_there {
        return found.map(|p| Item::Point(p.point, Basis::Sampled));
    }
    let view = app.view();
    let toward = view.camera.axes.z_axis;
    let pixels_per_mm = f64::from(view.height) / view.camera.height;
    let document = app.document.as_ref()?;
    let (scene, mesh) = (&document.scene, document.model.structure.mesh);
    // How much it counts, how far away it is, what it is, and a point that must be visible for it.
    let mut near: Vec<(u8, f64, Item, DVec3)> = Vec::new();
    let away = |p: DVec3| view.camera.pixel(p, view.width, view.height).distance(pixel);
    let kept = |p: DVec3| view.section.is_none_or(|s| s.above(p) * pixels_per_mm < 0.5);
    let edges: Vec<Id> = match found.map(|p| p.id) {
        Some(Id::Face(b, f)) => {
            let g = scene.geometry(b)?;
            let face = g.faces()[f as usize];
            g.face_edges()[face.first_edge as usize..][..face.edge_count as usize].iter().map(|&e| Id::Edge(b, e)).collect()
        }
        Some(id @ (Id::Edge(..) | Id::Cut(..))) => vec![id],
        Some(Id::Body(b)) if mesh => (0..scene.geometry(b)?.edges().len() as u32).map(|e| Id::Edge(b, e)).collect(),
        _ => Vec::new(),
    };
    for id in &edges {
        let at = |spot| measure::point(&document.model, scene, Item::Spot(*id, spot)).ok().flatten().map(|p| p.0);
        let (Some(start), Some(end)) = (at(Spot::Start), at(Spot::End)) else { continue };
        // The ends of a whole circle are nothing special, and on a short edge nothing else could be clicked.
        let (a, b) = (away(start), away(end));
        if [start, end].map(|p| view.camera.pixel(p, view.width, view.height)).windows(2).any(|p| p[0].distance(p[1]) < 4. * reach) {
            continue;
        }
        near.extend([(0, a, Item::Spot(*id, Spot::Start), start), (0, b, Item::Spot(*id, Spot::End), end)]);
        if edges.len() == 1 {
            near.extend(at(Spot::Middle).map(|p| (2, away(p), Item::Spot(*id, Spot::Middle), p)));
        }
    }
    // An STL has corners everywhere. The nearest one is meant, unless there is the corner of a sharp edge.
    if let (true, Some(found)) = (mesh, &found) {
        let (g, world) = (scene.geometry(found.id.body())?, scene.instances[found.id.body() as usize].world);
        let there = (world.inverse().transform_point3(found.point) - g.origin()).as_vec3();
        let near_enough = (3. * reach / pixels_per_mm / world.matrix3.x_axis.length()) as f32;
        // shortcut: looks at every corner, 3 ms for a million triangles. A grid, if that is ever felt
        let corners = g.positions().iter().map(|&p| Vec3::from(p)).filter(|p| p.distance_squared(there) <= near_enough * near_enough);
        let corners = corners.map(|p| world.transform_point3(g.origin() + p.as_dvec3())).map(|p| (3, away(p), Item::Point(p, Basis::Sampled), p));
        near.extend(corners.min_by(|a, b| a.1.total_cmp(&b.1)));
    }
    // The center of a hole is in the air, so it can belong to any circle that is in view.
    let bodies = (0..scene.instances.len() as u32).filter_map(|b| Some((b, scene.geometry(b)?, Id::Edge as fn(u32, u32) -> Id)));
    let cuts = scene.outline.iter().map(|(&b, (_, lines))| (b, lines, Id::Cut as fn(u32, u32) -> Id));
    for (b, g, id) in bodies.chain(cuts).filter(|g| !scene.show().hidden[g.0 as usize]) {
        let world = scene.instances[b as usize].world;
        for (e, edge) in (0..).zip(g.edges()) {
            if edge.kind == 2 && edge.radius * pixels_per_mm > 2. * reach {
                let center = away(world.transform_point3(edge.center.into()));
                if center <= reach && let Some(point) = scene.points(&[id(b, e)]).into_iter().find(|p| kept(*p)) {
                    near.push((1, center, Item::Spot(id(b, e), Spot::Center), point));
                }
            }
        }
    }
    near.retain(|n| n.1 <= reach && kept(n.3));
    // Centers of a stepped hole lie behind each other. The one in front is meant, whatever rounding makes of the others.
    let order = |n: &(u8, f64, Item, DVec3)| (n.0, n.1.round() as i64, Reverse((n.3.dot(toward) * pixels_per_mm) as i64));
    near.sort_by(|a, b| order(a).cmp(&order(b)).then(a.1.total_cmp(&b.1)));
    let mut seen = |p: DVec3| pick(app, renderer, view.camera.pixel(p, view.width, view.height), 2).is_none_or(|front| (front.point - p).dot(toward) * pixels_per_mm < 4.);
    let best = near.into_iter().take(8).find(|n| seen(n.3)).map(|n| n.2);
    // There is no distance to the whole of a mesh, so a click on it means that point.
    best.or(found.map(|p| if mesh && matches!(p.id, Id::Body(_)) { Item::Point(p.point, Basis::Sampled) } else { Item::Whole(p.id) }))
}

/// For everything that is selected.
fn body_menu(ui: &mut Ui, app: &mut App) {
    let (Some(document), false) = (&app.document, app.selection.is_empty()) else { return show_all(ui, app) };
    let hidden = &document.scene.show().hidden;
    let hidden = app.selection.iter().all(|id| hidden[id.body() as usize]);
    let bodies = |app: &App| app.selection.iter().map(|id| id.body()).collect::<Vec<_>>();
    if ui.button(if hidden { "Show" } else { "Hide" }).clicked() {
        app.set_hidden(bodies(app), !hidden);
    }
    if ui.button("Isolate").clicked() {
        app.isolate(bodies(app));
    }
    show_all(ui, app);
}

fn show_all(ui: &mut Ui, app: &mut App) {
    if ui.button("Show all").clicked() {
        app.show_all();
    }
}

fn side(ui: &mut Ui, app: &mut App) {
    let Some(document) = &app.document else {
        ui.add_space(8.);
        ui.weak("No file is open");
        return;
    };
    let file = &document.model.structure.file;
    let title = document.path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    ui.add_space(4.);
    ui.add(egui::Label::new(RichText::new(&title).strong()).truncate()).on_hover_text(document.path.display().to_string());
    CollapsingHeader::new("Metadata").show(ui, |ui| {
        let facts = [
            ("Size", bytes(document.bytes)),
            ("Name", file.name.clone()),
            ("Schema", file.schema.clone()),
            ("Description", file.description.clone()),
            ("Author", file.author.clone()),
            ("Organization", file.organization.clone()),
            ("System", file.system.clone()),
            ("Written by", file.preprocessor.clone()),
            ("Date", file.date.clone()),
            ("Units", file.unit.clone()),
        ];
        table(ui, "file", &facts);
    });
    let mesh = document.model.structure.mesh;
    let unit = file.unit.clone();
    if mesh {
        let mut chosen = unit.as_str();
        ui.horizontal(|ui| {
            ui.label("Unit").on_hover_text("An STL file does not say what its numbers mean");
            let shown = if unit.is_empty() { "mm (assumed)" } else { &unit };
            ComboBox::from_id_salt("unit").selected_text(shown).show_ui(ui, |ui| UNITS.iter().for_each(|(name, _)| _ = ui.selectable_value(&mut chosen, *name, *name)));
        });
        if chosen != unit {
            app.set_units(chosen);
        }
    }
    ui.separator();
    Panel::bottom("properties").resizable(true).default_size(250.).size_range(60.0..=(ui.available_height() * 0.55).max(60.)).show(ui, |ui| {
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| properties(ui, app));
    });
    CentralPanel::default().frame(Frame::NONE).show(ui, |ui| tree(ui, app));
}

fn bytes(n: u64) -> String {
    if n < 1 << 20 { format!("{} KB", n.div_ceil(1024)) } else { format!("{:.1} MB", n as f64 / f64::from(1 << 20)) }
}

/// Leaves out what is empty.
fn table(ui: &mut Ui, id: &str, facts: &[(&str, String)]) {
    Grid::new(id).num_columns(2).spacing([10., 3.]).show(ui, |ui| {
        for (name, value) in facts.iter().filter(|f| !f.1.trim().is_empty()) {
            ui.with_layout(Layout::left_to_right(Align::Min), |ui| ui.weak(*name));
            // Never as anything but plain text, because it comes from the file.
            ui.add(egui::Label::new(short(value)).wrap().selectable(true));
            ui.end_row();
        }
    });
}

fn tree(ui: &mut Ui, app: &mut App) {
    let Some(document) = &app.document else { return };
    let rows = document.rows();
    let show = document.scene.show();
    let all = ui.horizontal(|ui| {
        ui.label(format!("Bodies ({})", document.scene.instances.len()));
        show.hidden.contains(&true) && ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.small_button("Show all").clicked()).inner
    });
    let mut chosen: Vec<bool> = vec![false; show.hidden.len()];
    app.selection.iter().for_each(|id| chosen[id.body() as usize] = true);
    let mut area = ScrollArea::vertical().auto_shrink(false);
    ui.spacing_mut().item_spacing.y = 0.;
    if let Some(node) = app.reveal.take()
        && let Some(row) = rows.iter().position(|&r| r == node)
    {
        area = area.vertical_scroll_offset((row as f32 * ROW - ui.available_height() / 2.).max(0.));
    }
    enum Act {
        Fold(usize),
        Hide(std::ops::Range<u32>, bool),
        /// Together with what is selected already, if the first is true. Without these, if the second is.
        Select(std::ops::Range<u32>, bool, bool),
    }
    let mut act = None;
    let mut menu = None;
    area.show_rows(ui, ROW, rows.len(), |ui, visible| {
        for &node in &rows[visible] {
            let bodies = document.bodies(node);
            let range = bodies.start as usize..bodies.end as usize;
            let hidden = !range.is_empty() && show.hidden[range.clone()].iter().all(|h| *h);
            let selected = !range.is_empty() && chosen[range].iter().all(|c| *c);
            let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
            let name = name_of(&document.model.structure, node);
            response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, name));
            let visuals = ui.visuals();
            let color = if hidden && !selected { visuals.weak_text_color() } else { visuals.text_color() };
            if selected || response.hovered() {
                let fill = if selected { visuals.selection.bg_fill } else { visuals.widgets.hovered.weak_bg_fill.gamma_multiply(0.5) };
                ui.painter().rect_filled(rect, 3., fill);
            }
            theme::ring(ui, &response);
            let start = rect.left() + 4. + document.levels[node].min(20) as f32 * 14.;
            let icon = |x: f32| Rect::from_min_size(egui::pos2(x, rect.top()), vec2(18., ROW));
            let paint = |ui: &Ui, at: Rect, text: &str| _ = ui.painter().text(at.center(), Align2::CENTER_CENTER, text, FontId::proportional(10.), color);
            if document.ends[node] > node + 1 {
                let at = icon(start);
                let fold = ui.interact(at, response.id.with("fold"), Sense::click());
                if fold.clicked() {
                    act = Some(Act::Fold(node));
                }
                theme::ring(ui, &fold);
                paint(ui, at, if document.collapsed[node] { RIGHT } else { DOWN });
            }
            let eye = icon(rect.right() - 22.);
            let toggle = ui.interact(eye, response.id.with("eye"), Sense::click()).on_hover_text(if hidden { "Show" } else { "Hide" });
            if toggle.clicked() {
                act = Some(Act::Hide(bodies.clone(), !hidden));
            }
            theme::ring(ui, &toggle);
            if hidden || response.hovered() || toggle.hovered() || toggle.has_focus() {
                paint(ui, eye, if hidden { HIDDEN } else { SEEN });
            }
            let text = Rect::from_min_max(egui::pos2(start + 20., rect.top()), egui::pos2(eye.left(), rect.bottom()));
            let galley = egui::WidgetText::from(RichText::new(name).color(color)).into_galley(ui, Some(egui::TextWrapMode::Truncate), text.width(), egui::TextStyle::Body);
            ui.painter().galley(egui::pos2(text.left(), text.center().y - galley.size().y / 2.), galley, color);
            if response.clicked() {
                let more = ui.input(|i| i.modifiers.command);
                act = Some(Act::Select(bodies.clone(), more, more && selected));
            }
            if response.secondary_clicked() && !selected {
                act = Some(Act::Select(bodies, false, false));
            }
            if response.secondary_clicked() || response.context_menu_opened() {
                menu = Some(response);
            }
        }
    });
    if let Some(response) = menu {
        response.context_menu(|ui| body_menu(ui, app));
    }
    if all.inner {
        app.show_all();
    }
    match act {
        Some(Act::Fold(node)) => {
            let document = app.document.as_mut().expect("it was there above");
            document.collapsed[node] = !document.collapsed[node];
        }
        Some(Act::Hide(bodies, hidden)) => app.set_hidden(bodies, hidden),
        Some(Act::Select(bodies, more, less)) => {
            let mut ids = if more { app.selection.clone() } else { Vec::new() };
            ids.retain(|id| !bodies.contains(&id.body()));
            if !less {
                ids.extend(bodies.map(Id::Body));
            }
            app.select(ids);
        }
        None => {}
    }
}

fn properties(ui: &mut Ui, app: &App) {
    let Some(document) = &app.document else { return };
    ui.add_space(4.);
    let [id, ref more @ ..] = app.selection[..] else {
        ui.weak("Nothing is selected");
        return;
    };
    if !more.is_empty() {
        ui.strong(format!("{} selected", app.selection.len()));
        return;
    }
    let instance = &document.scene.instances[id.body() as usize];
    let part = &document.model.structure.bodies[instance.body];
    ui.strong(match id {
        Id::Body(_) => "Body",
        Id::Face(..) => "Face",
        Id::Edge(..) => "Edge",
        Id::Cut(..) => "Edge of the cut",
    });
    let mut facts = vec![("ID", id.to_string())];
    let geometry = document.scene.geometry(id.body());
    match (id, if let Id::Cut(b, _) = id { document.scene.outline.get(&b).map(|o| &o.1) } else { geometry }) {
        (Id::Face(_, f), Some(g)) => {
            let face = &g.faces()[f as usize];
            facts.push(("Kind", FACE_KINDS.get(face.kind as usize).unwrap_or(&"").to_string()));
            if face.flags & FACE_FAILED != 0 {
                facts.push(("Problem", "could not be displayed correctly".into()));
            }
        }
        (Id::Edge(_, e) | Id::Cut(_, e), Some(g)) => {
            let edge = &g.edges()[e as usize];
            facts.push(("Kind", EDGE_KINDS.get(edge.kind as usize).unwrap_or(&"").to_string()));
        }
        _ => {}
    }
    let values = if let Id::Body(_) = id { Vec::new() } else { measure::one(&document.model, &document.scene, Item::Whole(id)).unwrap_or_default() };
    let names: Vec<String> = values.iter().map(|v| capital(v.name)).collect();
    facts.extend(names.iter().zip(&values).map(|(name, v)| (name.as_str(), app.value(v))));
    if matches!(id, Id::Body(_))
        && let Some(size) = document.envelope(id.body())
    {
        facts.extend(measure::sizes(size).iter().map(|v| (v.name, app.value(v))));
        if document.model.structure.mesh {
            let found = &document.model.summary.defects;
            let area = measure::one(&document.model, &document.scene, Item::Whole(id)).ok().and_then(|v| v.into_iter().find(|v| v.name == "area"));
            facts.extend(area.map(|v| ("Area", app.value(&v))));
            facts.push(("Triangles", geometry.map_or(0, |g| g.triangles()).to_string()));
            facts.push(("Watertight", found.as_ref().map_or("not checked", |d| if d.closed() { "yes" } else { "no" }).to_string()));
            facts.extend(found.iter().map(|d| ("Pieces", d.pieces.to_string())));
        } else {
            facts.push(("Faces", geometry.map_or(0, |g| g.faces().len()).to_string()));
        }
    }
    table(ui, "selection", &facts);
    ui.add_space(6.);
    ui.strong("Part");
    let color = if instance.color != 0 { instance.color } else { part.color };
    let mut facts = vec![
        ("Name", name_of(&document.model.structure, instance.node).to_string()),
        ("Product", part.name.clone()),
        ("Part ID", part.part_id.clone()),
        ("Description", part.description.clone()),
        ("Material", part.material.clone()),
        ("Layers", part.layers.join(", ")),
        ("Color", if color == 0 { String::new() } else { skimview_core::shot::color(color) }),
    ];
    facts.extend(part.properties.iter().map(|(name, value)| (name.as_str(), value.clone())));
    table(ui, "part", &facts);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Document;
    use crate::app::tests::{opened, opened_mesh};
    use crate::window::Painter;
    use skimview_core::camera::Camera;
    use skimview_core::model::Node;
    use windows::Win32::Graphics::Direct3D11::D3D11_BIND_RENDER_TARGET;
    use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R8G8B8A8_UNORM;
    use egui::{Event, Pos2, Shape, pos2};
    use glam::dvec3;

    /// Uses the panels as a person does, but without a window.
    struct Person {
        app: App,
        renderer: Renderer,
        ctx: egui::Context,
        seen: Vec<(String, Pos2)>,
        painter: Painter,
        panels: Vec<egui::ClippedPrimitive>,
        size: (u32, u32),
        asked: Option<Ask>,
        /// What went to the clipboard last.
        copied: Option<egui::OutputCommand>,
        time: f64,
        held: Modifiers,
        /// When the panels want to be drawn again although nothing happens.
        again: std::time::Duration,
    }

    impl Person {
        fn new(model: &str) -> Self {
            Self::at(opened(model), (1000, 700), 1.)
        }

        fn at(app: App, size: (u32, u32), scale: f32) -> Self {
            let ctx = egui::Context::default();
            ctx.set_fonts(fonts(false).unwrap());
            style(&ctx);
            ctx.set_pixels_per_point(scale);
            let renderer = Renderer::new(true).unwrap();
            let painter = Painter::new(&renderer).unwrap();
            let mut this = Self { app, renderer, ctx, seen: Vec::new(), painter, panels: Vec::new(), size, asked: None, copied: None, time: 0., held: Modifiers::NONE, again: Default::default() };
            (0..3).for_each(|_| this.sees(Vec::new()));
            this
        }

        fn sees(&mut self, events: Vec<Event>) {
            self.time += 0.05;
            let space = vec2(self.size.0 as f32, self.size.1 as f32) / self.ctx.pixels_per_point();
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, space)), time: Some(self.time), events, ..Default::default() };
            let Self { app, renderer, asked, .. } = self;
            let mut output = self.ctx.run_ui(input, |ui| *asked = show(ui, app, renderer).or(*asked));
            self.copied = output.platform_output.commands.pop().or(self.copied.take());
            self.again = output.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
            self.painter.update(std::mem::take(&mut output.textures_delta));
            self.painter.behind = self.app.theme.viewport;
            self.app.follow();
            fn texts(shape: &Shape, out: &mut Vec<(String, Pos2)>) {
                match shape {
                    Shape::Text(t) => out.push((t.galley.text().to_string(), t.pos + t.galley.size() / 2.)),
                    Shape::Vec(all) => all.iter().for_each(|s| texts(s, out)),
                    _ => {}
                }
            }
            self.seen = icons::tests::SEEN.take();
            output.shapes.iter().for_each(|s| texts(&s.shape, &mut self.seen));
            self.panels = self.ctx.tessellate(output.shapes, output.pixels_per_point);
        }

        /// The whole window as it would be on the screen.
        fn photo(&mut self, name: &str) -> skimview_core::render::Image {
            (0..10).for_each(|_| self.sees(Vec::new())); // panels slide in, and a new box shows one frame later
            let view = self.app.view();
            let model = self.app.document.as_mut().map(|d| self.renderer.draw(&mut d.scene, &view).unwrap());
            let target = self.renderer.texture(self.size.0, self.size.1, 1, DXGI_FORMAT_R8G8B8A8_UNORM, D3D11_BIND_RENDER_TARGET.0 as u32).unwrap();
            let model = model.as_ref().map(|m| (m, self.app.place[0], self.app.place[1]));
            self.painter.paint(&self.renderer, &target, self.size, model, &self.panels, self.ctx.pixels_per_point()).unwrap();
            let image = self.renderer.photo(&target, self.size.0, self.size.1).unwrap();
            let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/visual");
            std::fs::create_dir_all(&folder).unwrap();
            let theme = if self.ctx.global_style().visuals.dark_mode { "dark" } else { "light" };
            std::fs::write(folder.join(format!("app-{name}-{theme}.png")), skimview_core::render::png(&image).unwrap()).unwrap();
            image
        }

        /// As the window does it after the panels.
        fn draws(&mut self) {
            let view = self.app.view();
            self.renderer.draw(&mut self.app.document.as_mut().unwrap().scene, &view).unwrap();
            self.app.trace();
        }

        /// What is written to the right of a name.
        fn value(&self, name: &str) -> (String, Pos2) {
            let name = self.find(name).unwrap_or_else(|| panic!("no {name} in {:?}", self.seen));
            let right = self.seen.iter().filter(|(_, at)| (at.y - name.y).abs() < 3. && at.x > name.x);
            right.min_by(|a, b| a.1.x.total_cmp(&b.1.x)).unwrap().clone()
        }

        fn types(&mut self, name: &str, text: &str) {
            self.click(self.value(name).1, PointerButton::Primary);
            self.sees(vec![Event::Text(text.into())]);
            self.key(K::Enter, Modifiers::NONE);
        }

        fn find(&self, text: &str) -> Option<Pos2> {
            self.seen.iter().find(|(t, _)| t == text).map(|t| t.1)
        }

        fn press(&mut self, pos: Pos2, button: PointerButton, pressed: bool) {
            self.sees(vec![Event::PointerMoved(pos), Event::PointerButton { pos, button, pressed, modifiers: self.held }]);
        }

        fn click(&mut self, pos: Pos2, button: PointerButton) {
            self.press(pos, button, true);
            self.press(pos, button, false);
            (0..2).for_each(|_| self.sees(Vec::new()));
        }

        fn choose(&mut self, text: &str) {
            let pos = self.find(text).unwrap_or_else(|| panic!("no {text} in {:?}", self.seen));
            self.click(pos, PointerButton::Primary);
        }

        fn drag(&mut self, from: Pos2, to: Pos2, button: PointerButton) {
            self.press(from, button, true);
            (1..=4).for_each(|i| self.sees(vec![Event::PointerMoved(from.lerp(to, i as f32 / 4.))]));
            self.press(to, button, false);
        }

        fn hold(&mut self, modifiers: Modifiers) {
            self.held = modifiers;
            self.sees(vec![Event::ModifiersChanged(modifiers)]);
        }

        fn key(&mut self, key: K, modifiers: Modifiers) {
            self.sees(vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }]);
            self.sees(Vec::new());
        }
    }

    const CENTER: Pos2 = pos2(635., 370.); // of the 3D view

    #[test]
    fn the_help_fits_the_smallest_window_and_enter_closes_it() {
        let mut me = Person::at(opened("block"), (480, 320), 1.);
        me.key(K::F1, Modifiers::NONE);
        me.sees(Vec::new());
        let close = me.find("Close").unwrap();
        assert!(close.y < 310., "{close}");
        me.key(K::Enter, Modifiers::NONE);
        assert_eq!(me.app.dialog, None);
    }

    #[test]
    fn everything_can_be_enlarged_with_the_keyboard() {
        let mut me = Person::new("block");
        let before = me.app.place;
        (0..5).for_each(|_| me.key(K::Plus, Modifiers::COMMAND));
        assert!((me.app.scale - 1.5).abs() < 1e-6 && me.app.place[0] > before[0], "{} {:?}", me.app.scale, me.app.place);
        let [left, top, width, height] = me.app.place.map(|v| v as f32);
        me.click(pos2(left + width / 2., top + height / 2.) / 1.5, PointerButton::Primary);
        assert_eq!(me.app.selection.len(), 1);
        me.photo("enlarged");
        me.key(K::Num0, Modifiers::COMMAND);
        assert_eq!(me.app.scale, 1.);
    }

    /// Drawing again and again would keep the processor busy and empty the battery.
    #[test]
    fn nothing_is_drawn_while_nothing_happens() {
        let still = |me: &mut Person, name: &str| {
            (0..20).for_each(|_| me.sees(Vec::new()));
            assert_eq!(me.again, std::time::Duration::MAX, "{name}: {:?}", me.ctx.repaint_causes());
        };
        let mut me = Person::at(App::new(Default::default(), Arc::new(|| ())), (1000, 700), 1.);
        still(&mut me, "empty");
        me.app = opened("nested_boxes");
        still(&mut me, "model");
        me.key(K::M, Modifiers::NONE);
        still(&mut me, "measuring");
        me.choose("Section");
        still(&mut me, "measuring a cut");
        me.key(K::M, Modifiers::NONE);
        still(&mut me, "cut");
        me.key(K::F1, Modifiers::NONE);
        still(&mut me, "help");
    }

    #[test]
    fn an_stl_has_a_unit_to_choose_and_no_faces() {
        let mut me = Person::at(opened_mesh("block", 1.), (1000, 700), 1.);
        me.click(CENTER, PointerButton::Primary);
        assert_eq!(me.app.selection, [Id::Body(0)]);
        assert!(me.find("Faces").is_none());
        assert_eq!([me.value("Watertight").0, me.value("Triangles").0, me.value("Area").0], ["not checked", "12", "about 2200 mm²"]);
        me.photo("stl");
        me.choose("mm (assumed)");
        me.choose("cm");
        assert_eq!(me.app.document.as_ref().unwrap().model.structure.file.unit, "cm");
        me.key(K::M, Modifiers::NONE);
        me.click(CENTER, PointerButton::Primary);
        assert!(matches!(me.app.measurement.items[..], [Item::Point(..)]), "{:?}", me.app.measurement.items);
        // Beside a corner, although nobody looked for edges.
        let corner = me.app.document.as_ref().unwrap().scene.points(&[Id::Body(0)]).into_iter().max_by(|a, b| a.dot(me.app.camera.axes.z_axis).total_cmp(&b.dot(me.app.camera.axes.z_axis))).unwrap();
        let [x, y] = pixel_of(&me.app, corner).to_array().map(|v| v as f32);
        me.click(pos2(x + me.app.place[0] as f32 - 3., y + me.app.place[1] as f32 + 3.), PointerButton::Primary);
        assert!(matches!(me.app.measurement.items[..], [_, Item::Point(p, _)] if p.distance(corner) < 1e-3), "{:?} and not {corner}", me.app.measurement.items);
        assert!(me.app.measurement.problem.is_none() && me.find("Distance").is_some(), "{:?}", me.seen);
        me.choose("Preferences");
        me.choose("Find edges and holes");
        me.photo("stl-edges");
    }

    #[test]
    fn preferences_are_kept_and_the_mouse_can_change() {
        let mut me = Person::new("block");
        let turned = |me: &mut Person, button| {
            let before = me.app.camera;
            me.drag(CENTER, CENTER + vec2(60., 0.), button);
            (before.axes != me.app.camera.axes, before.target != me.app.camera.target)
        };
        assert!(turned(&mut me, PointerButton::Primary).0 && !turned(&mut me, PointerButton::Middle).0);
        me.choose("Display");
        me.choose("Floor grid");
        me.choose("Always start like this");
        me.key(K::Escape, Modifiers::NONE);
        me.choose("Preferences");
        me.choose("Light");
        me.choose("Middle button rotates, left button pans");
        me.choose("Scroll the other way to zoom");
        assert!(me.find("Clear cache").is_some());
        me.photo("preferences");
        me.key(K::Escape, Modifiers::NONE);
        assert_eq!((turned(&mut me, PointerButton::Primary), turned(&mut me, PointerButton::Middle).0), ((false, true), true));
        let settings = me.app.settings.clone();
        assert!(settings.display.floor && settings.middle_rotates && settings.scroll_reversed && settings.dark == Some(false));
        assert!(App::new(settings, Arc::new(|| ())).display.floor);
    }

    #[test]
    fn the_file_menu() {
        let mut me = Person::new("nested_assembly_colors");
        me.choose("File");
        for name in ["Open…", "Open recent", "Previous file", "Next file", "Reload", "Export", "Show in Explorer", "Exit"] {
            assert!(me.find(name).is_some(), "no {name} in {:?}", me.seen);
        }
        me.choose("Show in Explorer");
        assert_eq!(me.asked.take(), Some(Ask::ShowInExplorer));
        for (name, wanted) in [("STL…", Ask::ExportStl(None)), ("PNG…", Ask::ExportPicture)] {
            me.choose("File");
            me.choose("Export");
            assert!(me.find("This body as STL…").is_none());
            me.choose(name);
            assert_eq!(me.asked.take(), Some(wanted));
        }
        assert!(!me.app.settings.recent.is_empty());
        me.choose("File");
        me.choose("Open recent");
        me.choose("Clear this list");
        assert!(me.app.settings.recent.is_empty());

        me.app.document.as_mut().unwrap().changed = true;
        (0..2).for_each(|_| me.sees(Vec::new())); // a new box shows one frame later
        me.choose("Reload");
        assert!(me.app.loading.is_some());
    }

    #[test]
    fn the_picture_goes_to_the_clipboard_unless_text_is_selected() {
        let mut me = Person::new("block");
        me.draws();
        me.sees(vec![Event::Copy]);
        me.sees(Vec::new());
        let [_, _, width, height] = me.app.place.map(|v| v as usize);
        assert!(matches!(&me.copied, Some(egui::OutputCommand::CopyImage(image)) if image.resolution() == [width, height] && image.pixels().iter().all(|p| p.a() == 255)));
        me.click(CENTER, PointerButton::Primary);
        let (_, at) = me.value("Area");
        me.drag(at - vec2(20., 0.), at + vec2(20., 0.), PointerButton::Primary);
        me.sees(vec![Event::Copy]);
        me.sees(Vec::new());
        assert!(matches!(&me.copied, Some(egui::OutputCommand::CopyText(text)) if !text.is_empty()), "{:?}", me.copied.is_some());
    }

    #[test]
    fn esc_in_a_field_or_on_a_button_only_leaves_that() {
        let mut me = Person::new("block");
        me.choose("Section");
        me.sees(Vec::new());
        me.click(me.value("Offset").1, PointerButton::Primary);
        me.sees(vec![Event::Text("3".into())]);
        me.key(K::Escape, Modifiers::NONE);
        assert!(me.asked.is_none() && me.app.section.is_some(), "it closed the window");
        me.key(K::Tab, Modifiers::NONE);
        assert!(me.ctx.egui_wants_keyboard_input());
        me.key(K::Escape, Modifiers::NONE);
        assert!(me.asked.is_none(), "it closed the window");
        me.key(K::Escape, Modifiers::NONE);
        assert_eq!(me.asked, Some(Ask::Exit));
    }

    #[test]
    fn help_is_in_front_and_esc_only_closes_that() {
        let mut me = Person::new("block");
        me.key(K::F1, Modifiers::NONE);
        assert!(me.find("Wheel").is_some(), "{:?}", me.seen);
        me.key(K::M, Modifiers::NONE);
        assert_eq!(me.app.tool, Tool::Select, "keys are for the dialog");
        me.key(K::Escape, Modifiers::NONE);
        assert!(me.app.dialog.is_none() && me.asked.is_none() && me.find("Wheel").is_none());
        me.choose("Help");
        me.choose("Connect an AI assistant…");
        me.choose("Copy");
        assert!(matches!(&me.copied, Some(egui::OutputCommand::CopyText(text)) if text.contains("skimviewer-ai")) && me.find("Copied").is_some());
        me.choose("Close");
        me.choose("Help");
        me.choose("Licenses");
        assert!(me.seen.iter().any(|(text, _)| text.contains("THIRD_PARTY_NOTICES.txt")), "{:?}", me.seen);
        me.choose("Close");
        me.choose("Help");
        me.choose("About SkimViewer");
        assert!(me.find(&format!("Version {}", env!("CARGO_PKG_VERSION"))).is_some());
    }

    #[test]
    fn click_drag_and_scroll_in_the_view() {
        let mut me = Person::new("block");
        me.click(CENTER, PointerButton::Primary);
        assert!(matches!(me.app.selection[..], [Id::Face(0, _)]), "{:?}", me.app.selection);
        assert!(me.find("Area").is_some(), "{:?}", me.seen);
        me.click(pos2(300., 60.), PointerButton::Primary);
        assert_eq!(me.app.selection, []);

        let before = me.app.camera;
        me.drag(CENTER, CENTER + vec2(80., 0.), PointerButton::Primary);
        let turned = me.app.camera;
        assert!(turned.axes.x_axis.distance(before.axes.x_axis) > 0.2 && me.app.touched);
        me.hold(Modifiers::SHIFT);
        me.drag(CENTER, CENTER + vec2(80., 0.), PointerButton::Primary);
        me.hold(Modifiers::NONE);
        assert_eq!(me.app.camera.axes, turned.axes);
        assert!(me.app.camera.target.distance(turned.target) > 1.);
        me.sees(vec![Event::PointerMoved(CENTER), Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: vec2(0., 3.), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Unknown, modifiers: Modifiers::NONE }]);
        (0..5).for_each(|_| me.sees(Vec::new()));
        assert!(me.app.camera.height < turned.height * 0.9, "{} and {}", me.app.camera.height, turned.height);
        me.key(K::F, Modifiers::NONE);
        assert!(!me.app.touched && (me.app.camera.height / turned.height - 1.).abs() < 0.2, "{} and {}", me.app.camera.height, turned.height);
    }

    /// Where a point of the model is in the window.
    fn at(me: &Person, p: DVec3) -> Pos2 {
        let [left, top, width, height] = me.app.place;
        let p = me.app.camera.pixel(p, width, height);
        pos2(p.x as f32 + left as f32, p.y as f32 + top as f32) / me.app.scale
    }

    #[test]
    fn measuring_by_clicks() {
        let mut me = Person::new("block"); // 10 x 20 x 30
        me.choose("Measure");
        assert!(me.find("X size").is_some() && me.find("X 10 mm").is_some() && me.find("Z 30 mm").is_some(), "{:?}", me.seen);
        // Two corners of the front, which is 10 wide and 30 high.
        me.app.look(Camera::named("front").unwrap());
        me.sees(Vec::new());
        let (low, high, _) = me.app.document.as_ref().unwrap().size().unwrap();
        me.click(at(&me, low) + vec2(3., -2.), PointerButton::Primary);
        assert!(matches!(me.app.measurement.items[..], [Item::Spot(_, Spot::Start | Spot::End)]), "{:?}", me.app.measurement.items);
        me.click(at(&me, high) + vec2(-3., 2.), PointerButton::Primary);
        assert_eq!(me.app.measurement.items.len(), 2);
        assert!((me.app.measurement.values[0].amount - 1000f64.sqrt()).abs() < 1e-9, "{:?}", me.app.measurement.values);
        assert!(me.find("31.623 mm").is_some() && me.find("Distance").is_some(), "{:?}", me.seen);
        me.choose("in");
        assert!(me.find("1.245 in").is_some(), "{:?}", me.seen);
        me.choose("mm");

        // A third click starts again. The middle of the front is the face, and near its side is the edge.
        me.click(at(&me, (low + high) / 2.), PointerButton::Primary);
        assert!(matches!(me.app.measurement.items[..], [Item::Whole(Id::Face(..))]), "{:?}", me.app.measurement.items);
        assert!(me.find("300 mm²").is_some(), "{:?}", me.seen);
        let side = dvec3(low.x, low.y, low.z + 8.);
        me.click(at(&me, side), PointerButton::Primary);
        assert!(matches!(me.app.measurement.items[..], [_, Item::Whole(Id::Edge(..))]), "{:?}", me.app.measurement.items);
        // This model has no exact shapes beside it, and must say so.
        for _ in 0..100 {
            me.app.receive();
            std::thread::sleep(std::time::Duration::from_millis(if me.app.measurement.busy() { 5 } else { 0 }));
        }
        assert!(me.app.measurement.problem.as_deref().unwrap().contains("exact shapes"), "{:?}", me.app.measurement.problem);
        me.click(at(&me, dvec3(low.x, low.y, (low.z + high.z) / 2.)), PointerButton::Primary);
        assert!(matches!(me.app.measurement.items[..], [Item::Spot(_, Spot::Middle)]), "{:?}", me.app.measurement.items);

        // Any point, which is not an exact one.
        me.hold(Modifiers::SHIFT);
        me.click(at(&me, dvec3(low.x + 3., low.y, low.z + 7.)), PointerButton::Primary);
        me.hold(Modifiers::NONE);
        assert!(matches!(me.app.measurement.items[..], [_, Item::Point(_, Basis::Sampled)]));
        assert!(me.seen.iter().any(|s| s.0.starts_with("about 8.5")), "{:?}", me.seen);

        me.click(pos2(300., 60.), PointerButton::Primary); // beside the model
        assert!(me.app.measurement.items.is_empty());
        me.key(K::Escape, Modifiers::NONE);
        assert_eq!((me.app.tool, me.asked), (Tool::Select, None));
        assert!(me.find("X size").is_none());
    }

    #[test]
    fn small_bodies_are_not_covered_by_the_lines_of_their_cut() {
        let mut me = Person::new("nested_boxes"); // 60 mm around the origin
        let corners = me.app.document.as_ref().unwrap().scene.points(&[Id::Body(0)]);
        assert!(corners[0].distance(corners[7]) > 100., "the first and the last are opposite: {corners:?}");
        assert_eq!(strength(&me.app, &corners), 1.);
        me.app.camera.height = 60. * 3f64.sqrt() * f64::from(me.app.place[3]) / 28.; // 28 pixels across
        assert!((strength(&me.app, &corners) - 0.5).abs() < 1e-3);
        me.app.camera.height *= 4.;
        assert_eq!(strength(&me.app, &corners), 0., "too small");
        me.app.home();
        me.sees(Vec::new());
        assert_eq!(strength(&me.app, &corners), 1.);
        me.app.camera.target += me.app.camera.axes.x_axis * 1000.;
        assert_eq!(strength(&me.app, &corners), 0., "outside the window");
    }

    #[test]
    fn lines_keep_their_shape_without_the_points_nobody_sees() {
        let me = Person::new("nested_boxes"); // 60 mm around the origin
        let circle: Vec<DVec3> = (0..=1000).map(|i| DQuat::from_rotation_z(f64::from(i) / 1000. * TAU) * dvec3(5., 0., 0.)).collect();
        let (all, some) = (circle.iter().map(|&p| at(&me, p)).collect::<Vec<_>>(), on_screen(&me.app, &circle));
        assert!(some.len() < 200 && some[0] == all[0] && some.last() == all.last(), "{} points", some.len());
        let near = |p: &Pos2| some.windows(2).map(|s| s[0].lerp(s[1], ((*p - s[0]).dot(s[1] - s[0]) / (s[1] - s[0]).length_sq().max(1e-9)).clamp(0., 1.)).distance(*p)).fold(f32::INFINITY, f32::min);
        assert!(all.iter().map(near).fold(0., f32::max) < 0.2, "in pixels");
        assert_eq!(on_screen(&me.app, &[DVec3::ZERO, DVec3::X * 1e-6]).len(), 2, "a short line is still a line");
    }

    #[test]
    fn nothing_invisible_is_in_the_way() {
        let mut me = Person::new("nested_boxes");
        me.app.display.keep_cube = true;
        me.choose("Section");
        for name in ["Views", "Turn", "Front"] {
            let camera = me.app.camera;
            let beside = me.find(name).unwrap() - vec2(60., 0.);
            me.drag(beside, beside - vec2(40., 0.), PointerButton::Primary);
            assert!(me.app.camera != camera, "left of {name}, at {beside}");
            me.app.look(camera);
            me.sees(Vec::new());
        }
    }

    #[test]
    fn a_section_is_moved_and_turned_by_its_handles() {
        let mut me = Person::new("nested_boxes"); // 60 mm around the origin
        let plane = |me: &Person| { let s = me.app.section.unwrap(); (s.normal(), s.offset) };
        me.choose("Section");
        assert_eq!(plane(&me), (DVec3::Z, 0.));
        assert!(me.app.section.unwrap().ghost && me.find("Offset").is_some(), "{:?}", me.seen);
        let handles = |me: &Person| grips(&me.app, &me.app.section.unwrap(), None).map(|(_, line)| line);

        // The arrow follows the pointer, whatever is behind it, and the camera stays.
        let camera = me.app.camera;
        let tip = at(&me, handles(&me)[0][1]);
        let goal = at(&me, handles(&me)[0][1] + DVec3::Z * 12.);
        me.drag(tip, goal, PointerButton::Primary);
        let (normal, offset) = plane(&me);
        assert!(normal == DVec3::Z && (offset - 12.).abs() < 0.2, "{offset}");
        assert!(me.app.camera == camera && me.app.selection.is_empty());
        // With every tool, as they are what is under the pointer.
        me.app.use_tool(Tool::Pan);
        me.drag(at(&me, handles(&me)[0][1]), at(&me, handles(&me)[0][1] - DVec3::Z * 12.), PointerButton::Primary);
        assert!(me.app.camera == camera && plane(&me).1.abs() < 0.4, "{:?}", plane(&me));
        me.app.use_tool(Tool::Select);
        me.app.cut(Section::new(DVec3::Z, offset));
        // Beside the handles, dragging turns the camera as always.
        me.drag(pos2(300., 60.), pos2(340., 60.), PointerButton::Primary);
        assert!(me.app.camera != camera && plane(&me) == (normal, offset));
        me.app.look(camera);
        me.sees(Vec::new());

        // A point of a ring follows the pointer too. The plane turns around its middle.
        for ring in [1, 2] {
            // 15 degrees, where the ring runs across the view and not toward the viewer.
            let line = &handles(&me)[ring];
            let across = |i: &usize| at(&me, line[*i]).distance(at(&me, line[*i + 2]));
            let i = (0..46).max_by(|a, b| across(a).total_cmp(&across(b))).unwrap();
            let (from, to) = (line[i], line[i + 2]);
            let (before, _) = plane(&me);
            me.drag(at(&me, from), at(&me, to), PointerButton::Primary);
            let (after, _) = plane(&me);
            let angle = before.angle_between(after).to_degrees();
            assert!((10. ..20.).contains(&angle), "ring {ring}: {angle}");
            let middle = dvec3(0., 0., offset);
            assert!(me.app.section.unwrap().above(middle).abs() < 1., "{:?}", plane(&me));
        }

        // An arrow that points at the viewer goes up and down with the mouse.
        me.app.look(Camera::named("front").unwrap());
        me.sees(Vec::new());
        me.choose("Y");
        assert_eq!(plane(&me), (DVec3::NEG_Y, 0.));
        me.drag(at(&me, DVec3::ZERO), at(&me, DVec3::Z * 9.), PointerButton::Primary);
        assert!((plane(&me).1 - 9.).abs() < 0.2, "{:?}", plane(&me));
        me.choose("Section");
        assert!(me.app.section.is_none() && me.find("Offset").is_none());
    }

    #[test]
    fn a_section_by_numbers_and_buttons() {
        let mut me = Person::new("nested_boxes");
        let plane = |me: &Person| { let s = me.app.section.unwrap(); (s.normal(), s.offset) };
        me.choose("Section");
        me.types("Offset", "12.5");
        assert_eq!(plane(&me), (DVec3::Z, 12.5));
        me.types("Offset", "nan");
        assert_eq!(plane(&me), (DVec3::Z, 12.5));
        me.types("Offset", "0");
        me.types("Tilt", "0");
        me.types("Turn", "90");
        assert_eq!(plane(&me), (DVec3::Y, 0.));
        me.choose("Flip");
        assert_eq!(plane(&me), (DVec3::NEG_Y, 0.));
        assert_eq!(me.value("Turn").0, "-90.0");
        me.choose("X");
        assert_eq!(plane(&me).0, DVec3::X, "the side toward the viewer goes");
        me.choose("in");
        me.types("Offset", "1");
        assert_eq!(plane(&me), (DVec3::X, 25.4));
        me.choose("Ghost");
        assert!(!me.app.section.unwrap().ghost && plane(&me).1 == 25.4);
        me.choose("Reset");
        assert_eq!((plane(&me), me.app.section.unwrap().ghost), ((DVec3::Z, 0.), false));
    }

    #[test]
    fn a_section_goes_where_a_face_is_clicked() {
        let mut me = Person::new("cylinder"); // radius 5, from z = 0 to 20
        me.app.look(Camera::named("front").unwrap());
        me.sees(Vec::new());
        me.choose("Section");
        me.app.cut(me.app.section.map(|s| s.turned(dvec3(0., 0., 1.), DVec3::ZERO)).map(|mut s| { s.offset = 15.; s }));
        me.choose("Align to a face");
        assert!(me.find("Click a flat face, or a round one to cut through its axis").is_some());
        me.click(at(&me, dvec3(2., 0., 5.)), PointerButton::Primary);
        let section = me.app.section.unwrap();
        assert!(section.normal().distance(DVec3::NEG_Y) < 1e-9 && section.offset.abs() < 1e-9, "{section:?}");
        assert_eq!((me.app.tool, me.app.selection.len()), (Tool::Select, 0));

        me.app.cut(None);
        me.app.look(Camera::named("top").unwrap());
        me.app.use_tool(Tool::Align);
        me.sees(Vec::new());
        me.click(at(&me, dvec3(2., 1., 20.)), PointerButton::Primary);
        let section = me.app.section.unwrap();
        assert!(section.normal() == DVec3::Z && (section.offset - 20.).abs() < 1e-9, "{section:?}");
        // The cut itself is no face.
        me.app.cut(Section::new(DVec3::Z, 7.));
        me.app.use_tool(Tool::Align);
        me.click(at(&me, dvec3(2., 1., 7.)), PointerButton::Primary);
        assert!(me.app.error.is_some() && me.app.section == Section::new(DVec3::Z, 7.));
        me.key(K::Escape, Modifiers::NONE);
        assert_eq!((me.app.tool, me.asked), (Tool::Select, None));
        // Without a section there is nothing to align, and the next click must not bring it back.
        me.choose("Align to a face");
        me.choose("Section");
        assert_eq!((me.app.section, me.app.tool), (None, Tool::Select));
    }

    /// From a click to the kernel and back, with a real file. Run by `just test-safety`.
    #[test]
    #[ignore = "needs the kernel"]
    fn the_kernel_measures_for_the_app() {
        let project = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        if skimview_core::load::Kernel::find().is_err() {
            // The app only looks beside itself, so this goes on in a copy that is there.
            let copy = project.join("target/app-test.exe");
            std::fs::copy(std::env::current_exe().unwrap(), &copy).unwrap();
            let done = std::process::Command::new(&copy).args(["--ignored", "the_kernel_measures_for_the_app"]).output().unwrap();
            std::fs::remove_file(&copy).unwrap();
            return assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stdout));
        }
        let mut me = Person::at(App::new(Default::default(), Arc::new(|| ())), (1000, 700), 1.);
        me.app.open(project.join("benchmarks/generated/trimmed_distance.step"));
        let until = |me: &mut Person, done: &dyn Fn(&App) -> bool| {
            let began = std::time::Instant::now();
            while !done(&me.app) {
                assert!(began.elapsed().as_secs() < 20 && me.app.error.is_none(), "{:?}", me.app.error);
                std::thread::sleep(std::time::Duration::from_millis(5));
                me.app.receive();
            }
        };
        until(&mut me, &|app| app.loading.is_none() && app.document.is_some());
        me.app.use_tool(Tool::Measure);
        me.app.measure(vec![Item::Whole(Id::Body(0)), Item::Whole(Id::Body(1))]);
        assert!(me.app.measurement.busy());
        until(&mut me, &|app| !app.measurement.busy());
        me.sees(Vec::new());
        assert_eq!(me.app.measurement.problem, None);
        assert!((me.app.measurement.values[0].amount - 5.).abs() < 1e-6 && me.find("5 mm").is_some(), "{:?}", me.seen);
        me.photo("measure-kernel");

        // The exact lines of a cut, from the kernel to the measurement.
        me.app.open(project.join("benchmarks/generated/cylinder.step")); // radius 5, from z = 0 to 20
        until(&mut me, &|app| app.loading.is_none() && app.document.as_ref().is_some_and(|d| d.path.ends_with("cylinder.step")));
        me.app.use_tool(Tool::Select);
        me.app.look(Camera::named("top").unwrap());
        me.sees(Vec::new());
        me.choose("Section");
        me.draws();
        let lines = |app: &App| app.document.as_ref().unwrap().scene.outline.len();
        until(&mut me, &|app| lines(app) == 1);
        me.sees(Vec::new());
        me.click(at(&me, dvec3(5., 0., 10.)), PointerButton::Primary);
        assert_eq!(me.app.selection, [Id::Cut(0, 0)]);
        assert!(me.find("Edge of the cut").is_some() && me.find("31.416 mm").is_some() && me.find("circle").is_some(), "{:?}", me.seen);
        me.app.use_tool(Tool::Measure);
        me.sees(Vec::new());
        me.click(at(&me, dvec3(0., 0., 10.)), PointerButton::Primary);
        assert_eq!(me.app.measurement.items, [Item::Spot(Id::Cut(0, 0), Spot::Center)], "the upper circle is cut away");
        me.click(at(&me, dvec3(5., 0., 10.)), PointerButton::Primary);
        me.photo("section-measure");
        // The same plane is not asked for twice, and another one takes everything along that belonged to the first.
        me.draws();
        assert!(lines(&me.app) == 1 && me.app.untraced.is_none());
        me.app.cut(me.app.section.map(|s| s.turned(dvec3(0., 0.6, 0.8), DVec3::ZERO)));
        assert_eq!((lines(&me.app), me.app.selection.len(), me.app.measurement.items.len()), (0, 0, 0));
        me.draws();
        until(&mut me, &|app| lines(app) == 1);

        // Equal copies are asked for once, and what was hidden gets its lines when it is shown.
        me.app.open(project.join("benchmarks/generated/nested_assembly_colors.step"));
        until(&mut me, &|app| app.loading.is_none() && app.document.as_ref().is_some_and(|d| d.path.ends_with("nested_assembly_colors.step")));
        me.app.use_tool(Tool::Select);
        me.app.cut(me.app.across(DVec3::Z));
        me.draws();
        let cuts = |app: &App| app.document.as_ref().unwrap().scene.cuts().0;
        let Id::Body(first) = cuts(&me.app)[0] else { panic!() };
        me.app.set_hidden(first..first + 1, true);
        me.draws();
        let count = cuts(&me.app).len();
        assert!(count > 0);
        until(&mut me, &|app| lines(app) == count);
        me.app.set_hidden(first..first + 1, false);
        me.draws();
        until(&mut me, &|app| lines(app) == count + 1);
        let section = me.app.section.unwrap();
        for (body, lines) in cut_lines(&me.app).map(|(id, points, _)| (id.body(), points)).collect::<Vec<_>>() {
            assert!(lines.iter().all(|p| section.above(*p).abs() < 1e-4), "b{}: {lines:?}", body + 1);
        }
    }

    #[test]
    fn the_center_of_a_circle_can_be_clicked_if_the_circle_is_in_view() {
        let mut me = Person::new("cylinder"); // radius 5, height 20
        me.key(K::M, Modifiers::NONE);
        me.app.look(Camera::named("top").unwrap());
        me.sees(Vec::new());
        let (low, high, _) = me.app.document.as_ref().unwrap().size().unwrap();
        let top = dvec3((low.x + high.x) / 2., (low.y + high.y) / 2., high.z);
        me.click(at(&me, top), PointerButton::Primary);
        let document = me.app.document.as_ref().unwrap();
        let [item @ Item::Spot(_, Spot::Center)] = me.app.measurement.items[..] else { panic!("{:?}", me.app.measurement.items) };
        let point = measure::point(&document.model, &document.scene, item).unwrap().unwrap().0;
        assert!(point.distance(top) < 1e-9, "the lower circle is hidden: {point}");
        // Seen from the side, a circle is a line, and its middle is on the edge of the picture.
        me.app.look(Camera::named("front").unwrap());
        me.app.measure(Vec::new());
        me.sees(Vec::new());
        me.click(at(&me, (low + high) / 2.), PointerButton::Primary);
        assert!(me.find("Diameter").is_some() && me.find("10 mm").is_some(), "{:?}", me.seen);
    }

    /// The circles of a shaft with a step, seen from the top. The lower ones have the lower numbers.
    #[test]
    fn of_centers_behind_each_other_the_first_one_is_meant() {
        let mut me = Person::new("cylinder"); // radius 5, from z = 0 to 20
        let document = me.app.document.as_mut().unwrap();
        let place = |scale: f64, z: f64| Node { body: 0, transform: Some([scale, 0., 0., 0., 0., scale, 0., 0., 0., 0., scale, z]), ..Default::default() };
        document.model.structure.nodes = vec![place(1., 0.), place(0.5, 20.)];
        let model = document.model.clone();
        me.app.document = Some(Document::new("step.step".into(), model));
        me.key(K::M, Modifiers::NONE);
        me.app.look(Camera::named("top").unwrap());
        me.sees(Vec::new());
        me.click(at(&me, DVec3::ZERO), PointerButton::Primary);
        let document = me.app.document.as_ref().unwrap();
        let point = measure::point(&document.model, &document.scene, me.app.measurement.items[0]).unwrap().unwrap().0;
        assert!(point.distance(dvec3(0., 0., 30.)) < 1e-9, "{point}");
    }

    /// Look at these in target/visual after a change of the panels.
    #[test]
    #[ignore = "a second long: part of just test-visual"]
    fn photos_of_the_window() {
        [false, true].into_iter().for_each(photos_in);
    }

    fn photos_in(dark: bool) {
        let person = |app, size, scale| {
            let me = Person::at(app, size, scale);
            theme::choose(&me.ctx, Some(dark));
            me
        };
        let mut me = person(opened("nested_assembly_colors"), (1500, 950), 1.5);
        let image = me.photo("start");
        // At 150 % the sidebar ends in the middle of a pixel, and nothing darker may shine through there.
        let row = &image.rgba[(700 * 1500 + 380) * 4..][..50 * 4];
        assert!(dark || row.iter().all(|c| *c > 0xc0), "{row:?}");
        (0..8).for_each(|_| me.key(K::Tab, Modifiers::NONE));
        me.photo("focus");
        me.key(K::Escape, Modifiers::NONE);
        me.choose("bracket 1");
        me.photo("selected");
        me.click(me.find("pin right").unwrap(), PointerButton::Secondary);
        me.photo("tree-menu");
        me.key(K::Escape, Modifiers::NONE);
        for menu in ["Display", "Views", "Other tools", "File", "Preferences", "Help", "Metadata"] {
            me.choose(menu);
            me.photo(&format!("menu-{menu}"));
            me.key(K::Escape, Modifiers::NONE);
        }
        for (name, dialog) in [("keys", Dialog::Keys), ("assistant", Dialog::Assistant { copied: false }), ("about", Dialog::About)] {
            me.app.dialog = Some(dialog);
            me.photo(&format!("help-{name}"));
        }
        me.app.dialog = None;
        me.app.tool = Tool::ZoomBox;
        me.sees(Vec::new());
        me.press(pos2(480., 90.), PointerButton::Primary, true);
        me.sees(vec![Event::PointerMoved(pos2(600., 200.))]);
        me.sees(vec![Event::PointerMoved(pos2(700., 330.))]);
        me.photo("zoom-box");
        me.press(pos2(700., 330.), PointerButton::Primary, false);
        me.photo("zoomed");
        me.app.fit();
        (me.app.display.colors, me.app.display.floor, me.app.display.keep_cube, me.app.sidebar) = (Colors::Realistic, true, true, false);
        me.app.refresh();
        me.photo("realistic");
        (me.app.display.colors, me.app.display.style) = (Colors::Parts, Style::Transparent);
        me.app.refresh();
        me.photo("transparent");
        (me.app.display.style, me.app.display.colors, me.app.display.floor, me.app.sidebar) = (Style::Solid, Colors::Standard, false, true);
        me.app.use_tool(Tool::Measure);
        me.photo("measure-nothing");
        let holes = measure::faces(&me.app.document.as_ref().unwrap().scene, measure::Filter { kind: Some("cylinder"), ..Default::default() });
        me.app.measure(vec![Item::Whole(holes[0].0)]);
        me.photo("measure-one");
        me.app.measure(vec![Item::Whole(holes[0].0), Item::Whole(holes[holes.len() - 1].0)]);
        me.photo("measure-two");
        let ends = [(holes[0].0, 0), (holes[holes.len() - 1].0, 1)].map(|(id, e)| Item::Spot(Id::Edge(id.body(), e), Spot::Start));
        me.app.measure(ends.to_vec());
        me.photo("measure-points");
        me.app.use_tool(Tool::Select);
        me.app.fit();
        me.sees(Vec::new());
        me.choose("Section");
        me.photo("section");
        me.app.cut(Section::new([1., -1., 0.5], 3.).map(|s| s.with_ghost(true)));
        me.app.use_tool(Tool::Align);
        me.photo("section-turned");
        me.app.use_tool(Tool::Select);
        me.app.cut(None);
        me.app.error = Some("The file is damaged: it ends too early.".into());
        me.app.document.as_mut().unwrap().failed_faces = 3;
        me.app.document.as_mut().unwrap().changed = true;
        me.photo("notes");

        person(App::new(Default::default(), std::sync::Arc::new(|| ())), (1000, 700), 1.).photo("welcome");
        let mut me = person(opened("cylinder"), (700, 460), 1.);
        me.click(pos2(500., 180.), PointerButton::Primary);
        me.photo("small");
        person(opened("cylinder"), (1400, 920), 2.).photo("sharp");
        // A dark, a white and a teal part, which could each disappear in front of something.
        let mut me = person(opened("nested_assembly_colors"), (1200, 760), 1.25);
        for (instance, color) in me.app.document.as_mut().unwrap().scene.instances.iter_mut().zip([0xff25_2220, 0xffff_ffff, 0xff80_8000].into_iter().cycle()) {
            instance.color = color;
        }
        me.photo("parts");
    }

    #[test]
    fn an_unfinished_body_is_only_selected_as_a_whole() {
        let mut app = opened("block");
        let mut coarse = app.document.as_ref().unwrap().model.geometry[0].clone().unwrap();
        coarse.header.stage = 1;
        let document = app.document.as_mut().unwrap();
        document.scene = skimview_core::render::Scene::new(&document.model.structure);
        document.scene.add(coarse);
        let mut me = Person::at(app, (1000, 700), 1.);
        me.click(CENTER, PointerButton::Primary);
        assert_eq!(me.app.selection, [Id::Body(0)]);
    }

    #[test]
    fn a_name_of_megabytes_is_cut() {
        let mut app = opened("block");
        app.document.as_mut().unwrap().model.structure.nodes[0].name = "ü".repeat(5_000_000);
        let began = std::time::Instant::now();
        let mut me = Person::at(app, (1000, 700), 1.);
        me.app.select(vec![Id::Body(0)]);
        me.sees(Vec::new());
        assert!(began.elapsed().as_secs_f64() < 2., "{:?}", began.elapsed());
    }

    #[test]
    fn menus_the_tree_and_keys() {
        let mut me = Person::new("nested_assembly_colors");
        let hidden = |me: &Person| me.app.document.as_ref().unwrap().scene.show().hidden.iter().filter(|h| **h).count();
        me.choose("pin left");
        assert_eq!(me.app.selection.len(), 1);
        me.click(me.find("pin right").unwrap(), PointerButton::Secondary);
        me.choose("Hide");
        assert_eq!(hidden(&me), 1);
        me.choose("Show all");
        assert_eq!(hidden(&me), 0);

        // Ctrl adds a row and takes it away again.
        me.hold(Modifiers::COMMAND);
        me.choose("straight");
        assert_eq!(me.app.selection.len(), 3);
        me.choose("straight");
        assert_eq!(me.app.selection.len(), 0);
        me.hold(Modifiers::NONE);
        // In the picture, the menu is for all that is selected if the click hits part of it.
        me.choose("straight");
        me.app.camera = Camera::named("top").unwrap();
        me.app.fit();
        me.sees(Vec::new());
        let first = me.app.document.as_ref().unwrap().scene.points(&[Id::Body(0)]);
        let middle = first.iter().sum::<DVec3>() / first.len() as f64;
        let at = me.app.camera.pixel(middle, me.app.place[2], me.app.place[3]);
        let at = pos2(at.x as f32 + me.app.place[0] as f32, at.y as f32 + me.app.place[1] as f32);
        me.click(at, PointerButton::Secondary);
        me.choose("Hide");
        assert_eq!(hidden(&me), 3);
        me.app.show_all();

        me.choose("Display");
        me.choose("Transparent");
        assert_eq!(me.app.display.style, Style::Transparent);
        me.key(K::Escape, Modifiers::NONE);
        assert!(me.asked.is_none() && me.find("Transparent").is_none(), "Esc only closes the menu");
        me.key(K::T, Modifiers::SHIFT);
        assert_eq!(me.app.display.style, Style::Solid);
        me.app.tool = Tool::ZoomBox;
        let before = me.app.camera;
        me.press(CENTER, PointerButton::Primary, true);
        me.sees(vec![Event::PointerMoved(CENTER + vec2(60., 60.))]);
        me.key(K::Escape, Modifiers::NONE);
        me.press(CENTER, PointerButton::Primary, false);
        assert_eq!(me.app.camera, before);
        assert_eq!((me.app.tool, me.asked), (Tool::Select, None));
        me.key(K::Escape, Modifiers::NONE);
        assert_eq!(me.asked, Some(Ask::Exit));
    }
}
