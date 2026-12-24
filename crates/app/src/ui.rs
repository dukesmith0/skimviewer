//! Panels, menus, tree and mouse.

use crate::app::{App, EXTENSIONS, Tool, name_of, short};
use crate::cube;
use egui::containers::menu::{MenuButton, MenuConfig};
use egui::{Align, Align2, Area, Button, CentralPanel, Color32, CollapsingHeader, FontId, Frame, Grid, Id as Key, Key as K, Layout, Margin, MenuBar, Modifiers, Panel, PointerButton, Popup, PopupCloseBehavior, Rect, RichText, ScrollArea, Sense, Stroke, Ui, vec2};
use glam::{DVec2, DVec3};
use skimview_core::PRODUCT;
use skimview_core::annotate::box_lines;
use skimview_core::camera::Up;
use skimview_core::measure::{self, Basis, Item, Spot};
use skimview_core::model::{EDGE_KINDS, FACE_FAILED, FACE_KINDS, FINE, Id};
use skimview_core::render::{Colors, Renderer, Style};
use std::cmp::Reverse;
use std::sync::Arc;

/// What only the window can do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ask {
    ChooseFile,
    Exit,
}

// From "Segoe MDL2 Assets", which every Windows has.
const RIGHT: &str = "\u{e76c}";
const DOWN: &str = "\u{e70d}";
const UP: &str = "\u{e70e}";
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
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = vec2(6., 4.);
        style.spacing.button_padding = vec2(8., 4.);
        style.spacing.menu_margin = Margin::same(6);
        style.interaction.selectable_labels = false;
        style.animation_time = 0.; // everything is there at once
        for (text, size) in [(egui::TextStyle::Body, 13.), (egui::TextStyle::Button, 13.), (egui::TextStyle::Small, 11.), (egui::TextStyle::Heading, 18.), (egui::TextStyle::Monospace, 13.)] {
            style.text_styles.insert(text, FontId::proportional(size));
        }
        let v = &mut style.visuals;
        v.panel_fill = Color32::from_rgb(27, 28, 31);
        v.window_fill = Color32::from_rgb(36, 37, 41);
        v.window_stroke = Stroke::new(1., Color32::from_rgb(56, 58, 64));
        v.window_shadow = egui::Shadow { offset: [0, 2], blur: 8, spread: 0, color: Color32::from_black_alpha(80) };
        v.popup_shadow = v.window_shadow;
        v.widgets.noninteractive.fg_stroke.color = Color32::from_gray(200);
        v.widgets.noninteractive.bg_stroke.color = Color32::from_rgb(46, 48, 53);
        v.widgets.inactive.fg_stroke.color = Color32::from_gray(215);
        v.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
        // The same orange that marks what is selected in the model.
        v.selection.bg_fill = Color32::from_rgb(150, 82, 20);
        v.selection.stroke = Stroke::new(1., Color32::WHITE);
        v.warn_fg_color = Color32::from_rgb(255, 184, 77);
        v.error_fg_color = Color32::from_rgb(255, 120, 110);
    });
}

pub fn show(ui: &mut Ui, app: &mut App, renderer: &mut Renderer) -> Option<Ask> {
    let mut ask = keys(ui, app);
    Panel::top("menu").show(ui, |ui| ask = menu(ui, app).or(ask));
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
    ask
}

fn keys(ui: &Ui, app: &mut App) -> Option<Ask> {
    let ctx = ui.ctx();
    if ctx.egui_wants_keyboard_input() {
        return None;
    }
    let pressed = |modifiers: Modifiers, key: K| ctx.input_mut(|i| i.consume_key(modifiers, key));
    if pressed(Modifiers::COMMAND, K::O) {
        return Some(Ask::ChooseFile);
    }
    // egui itself closes an open menu.
    if !Popup::is_any_open(ctx) && pressed(Modifiers::NONE, K::Escape) {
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
    if pressed(Modifiers::NONE, K::Num4) {
        app.home();
    }
    if pressed(Modifiers::NONE, K::F) {
        app.fit();
    }
    if pressed(Modifiers::SHIFT, K::T) {
        app.style = if app.style == Style::Solid { Style::Transparent } else { Style::Solid };
    }
    None
}

fn menu(ui: &mut Ui, app: &mut App) -> Option<Ask> {
    let mut ask = None;
    MenuBar::new().ui(ui, |ui| {
        ui.menu_button("File", |ui| {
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
                });
            });
            ui.separator();
            if ui.button("Exit").clicked() {
                ask = Some(Ask::Exit);
            }
        });
        if ui.button(if app.sidebar { "Hide sidebar" } else { "Show sidebar" }).clicked() {
            app.sidebar = !app.sidebar;
        }
    });
    ask
}

fn welcome(ui: &mut Ui, rect: Rect) -> Option<Ask> {
    let mut ask = None;
    Area::new(Key::unique("welcome")).constrain_to(rect).anchor(Align2::CENTER_CENTER, vec2(0., 0.)).show(ui.ctx(), |ui| {
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(PRODUCT).heading());
            ui.label(format!("Drop a {} file here", EXTENSIONS[0].to_uppercase()));
            ui.add_space(6.);
            if ui.add(Button::new("Open…").fill(ui.visuals().widgets.hovered.weak_bg_fill)).clicked() {
                ask = Some(Ask::ChooseFile);
            }
        });
    });
    ask
}

/// What the file is missing, what went wrong, and how far loading is.
fn notes(ui: &mut Ui, app: &mut App, rect: Rect) {
    let (error, warnings, progress) = (app.error.clone(), app.warnings(), app.progress());
    if error.is_none() && warnings.is_empty() && progress.is_none() {
        return;
    }
    Area::new(Key::unique("notes")).constrain_to(rect).anchor(Align2::LEFT_TOP, vec2(10., 10.)).show(ui.ctx(), |ui| {
        ui.set_max_width((rect.width() - 220.).max(160.));
        let boxed = |ui: &mut Ui, add: &mut dyn FnMut(&mut Ui)| _ = Frame::popup(ui.style()).show(ui, |ui| add(ui));
        if let Some(progress) = progress {
            boxed(ui, &mut |ui| _ = ui.label(&progress));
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

fn view_buttons(ui: &mut Ui, app: &mut App, rect: Rect) {
    let stay_open = || MenuConfig::new().close_behavior(PopupCloseBehavior::CloseOnClickOutside);
    Area::new(Key::unique("view buttons")).constrain_to(rect).anchor(Align2::RIGHT_TOP, vec2(-10., 10.)).show(ui.ctx(), |ui| {
        ui.with_layout(Layout::top_down(Align::Max), |ui| {
            Frame::popup(ui.style()).show(ui, |ui| {
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    MenuButton::new("Display").config(stay_open()).ui(ui, |ui| display(ui, app));
                    MenuButton::new("Views").config(stay_open()).ui(ui, |ui| views(ui, app));
                });
            });
            if app.keep_cube
                && let Some(from) = cube::show(ui, app.camera.axes, app.up)
            {
                app.look(from);
            }
        });
    });
}

fn views(ui: &mut Ui, app: &mut App) {
    if ui.add(Button::new("Home").shortcut_text("4")).clicked() {
        app.home();
    }
    if ui.add(Button::new("Fit").shortcut_text("F")).clicked() {
        app.fit();
    }
    ui.vertical_centered(|ui| {
        if let Some(from) = cube::show(ui, app.camera.axes, app.up) {
            app.look(from);
        }
    });
    ui.checkbox(&mut app.keep_cube, "Keep cube");
}

fn display(ui: &mut Ui, app: &mut App) {
    let transparent = "Shift+T changes between solid and transparent";
    ui.radio_value(&mut app.style, Style::Solid, "Solid").on_hover_text(transparent);
    ui.radio_value(&mut app.style, Style::Transparent, "Transparent").on_hover_text(transparent);
    ui.separator();
    let before = app.colors;
    ui.radio_value(&mut app.colors, Colors::Standard, "Standard");
    ui.radio_value(&mut app.colors, Colors::Parts, "Part colors");
    ui.radio_value(&mut app.colors, Colors::Realistic, "Realistic");
    if app.colors != before {
        app.refresh();
    }
    ui.separator();
    ui.checkbox(&mut app.edges, "Show edges");
    ui.checkbox(&mut app.floor, "Floor grid");
    ui.separator();
    ui.horizontal(|ui| {
        ui.label("Up axis");
        let mut up = app.up;
        ui.radio_value(&mut up, Up::Y, "Y");
        ui.radio_value(&mut up, Up::Z, "Z");
        app.set_up(up);
    });
    ui.horizontal(|ui| {
        ui.label("Units");
        ui.radio_value(&mut app.inches, true, "in");
        ui.radio_value(&mut app.inches, false, "mm");
    });
}

fn bottom(ui: &mut Ui, app: &mut App, rect: Rect) {
    const TOOLS: [(Tool, &str, &str); 3] = [(Tool::Select, "Select", "Drag to rotate"), (Tool::Pan, "Pan", "Shift + drag"), (Tool::ZoomBox, "Zoom to box", "")];
    Area::new(Key::unique("bottom")).constrain_to(rect).anchor(Align2::CENTER_BOTTOM, vec2(0., -12.)).show(ui.ctx(), |ui| {
        Frame::popup(ui.style()).show(ui, |ui| {
            ui.horizontal(|ui| {
                let now = TOOLS.iter().find(|t| t.0 == app.tool).unwrap_or(&TOOLS[0]);
                ui.menu_button(format!("{}  {UP}", now.1), |ui| {
                    for (tool, name, hint) in TOOLS {
                        if ui.add(Button::selectable(app.tool == tool, name).shortcut_text(hint)).clicked() {
                            app.use_tool(tool);
                        }
                    }
                });
                let measuring = app.tool == Tool::Measure;
                if ui.add(Button::selectable(measuring, "Measure")).on_hover_text("M").clicked() {
                    app.use_tool(if measuring { Tool::Select } else { Tool::Measure });
                }
                ui.separator();
                ui.selectable_value(&mut app.inches, true, "in");
                ui.selectable_value(&mut app.inches, false, "mm");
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

/// Points, the distance between them, or the box around everything, over the picture of the model.
fn dimensions(ui: &Ui, app: &App, rect: Rect) {
    let Some(document) = &app.document else { return };
    let color = ui.visuals().warn_fg_color;
    let painter = ui.painter().with_clip_rect(rect);
    let [left, top, width, height] = app.place;
    let place = |p: DVec2| egui::pos2((p.x as f32 + left as f32) / app.scale, (p.y as f32 + top as f32) / app.scale);
    let at = |p: DVec3| place(app.camera.pixel(p, width, height));
    let dot = |p: DVec3| _ = painter.circle(at(p), 4., color, Stroke::new(1.5, Color32::BLACK));
    let note = |middle: egui::Pos2, text: String| {
        let text = painter.layout_no_wrap(text, FontId::proportional(13.), Color32::WHITE);
        let around = Rect::from_center_size(middle, text.size() + vec2(12., 6.));
        // Beside the border instead of cut off.
        let around = around.translate((rect.min - around.min).max(egui::Vec2::ZERO)).translate((rect.max - around.max).min(egui::Vec2::ZERO));
        painter.rect(around, 4., ui.visuals().window_fill, Stroke::new(1., color), egui::StrokeKind::Middle);
        painter.galley(around.min + vec2(6., 3.), text, Color32::WHITE);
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
        let tool = if response.drag_started_by(PointerButton::Primary) && !ui.input(|i| i.modifiers.shift) { app.tool } else { Tool::Pan };
        let drag = match tool {
            Tool::Pan => Drag::Pan,
            Tool::ZoomBox => Drag::Box(start),
            Tool::Select | Tool::Measure => Drag::Orbit(pick(app, renderer, start, 0).map_or_else(|| app.middle(), |p| p.point)),
        };
        ui.data_mut(|d| d.insert_temp(memory, drag));
    }
    let drag: Option<Drag> = ui.data(|d| d.get_temp(memory));
    if let (Some(drag), true) = (drag, response.dragged() || response.drag_stopped()) {
        let by = response.drag_delta();
        match drag {
            Drag::Orbit(about) if by != egui::Vec2::ZERO => {
                app.touched = true;
                app.camera.orbit(f64::from(-by.x) * 0.4, f64::from(by.y) * 0.4, about, app.up);
            }
            Drag::Pan if by != egui::Vec2::ZERO => {
                app.touched = true;
                app.camera.pan(DVec2::new(f64::from(by.x), f64::from(by.y)) * f64::from(scale), height);
            }
            Drag::Box(start) => {
                let end = pointer.unwrap_or(start);
                let point = |p: DVec2| egui::pos2((p.x as f32 + left as f32) / scale, (p.y as f32 + top as f32) / scale);
                let color = ui.visuals().warn_fg_color;
                ui.painter().rect(Rect::from_two_pos(point(start), point(end)), 0., color.gamma_multiply(0.12), Stroke::new(1., color), egui::StrokeKind::Middle);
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
        if scroll != 0. || zoom != 1. {
            app.touched = true;
            app.camera.zoom_at((f64::from(-scroll) * 0.004).exp() / f64::from(zoom), pixel, width, height);
        }
    }
    if let (Some(pixel), true, Tool::Measure) = (pointer, response.clicked(), app.tool) {
        let item = snap(app, renderer, pixel, ui.input(|i| i.modifiers.shift));
        let before = Some(&app.measurement.items).filter(|items| items.len() == 1 && item.is_some());
        app.measure(before.into_iter().flatten().copied().chain(item).collect());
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

fn pick(app: &mut App, renderer: &mut Renderer, pixel: DVec2, reach: u32) -> Option<skimview_core::render::Pick> {
    let view = app.view();
    let scene = &mut app.document.as_mut()?.scene;
    // An error here also shows up in the next picture, which knows what to do about it.
    let mut found = renderer.pick(scene, &view, pixel, reach).ok()??;
    // The numbers of faces and edges can still change until a body is finished.
    if scene.geometry(found.id.body()).is_none_or(|g| g.header.stage != FINE) {
        found.id = Id::Body(found.id.body());
    }
    Some(found)
}

/// What a click with the measuring tool means: a corner, a center, the middle of an edge, the edge or the face. Or the
/// very point under the pointer.
fn snap(app: &mut App, renderer: &mut Renderer, pixel: DVec2, exactly_there: bool) -> Option<Item> {
    let reach = f64::from(app.scale) * 7.;
    let found = pick(app, renderer, pixel, (4. * app.scale) as u32);
    if exactly_there {
        return found.map(|p| Item::Point(p.point, Basis::Fitted));
    }
    let view = app.view();
    let toward = view.camera.axes.z_axis;
    let pixels_per_mm = f64::from(view.height) / view.camera.height;
    let document = app.document.as_ref()?;
    let scene = &document.scene;
    // How much it counts, how far away it is, what it is, and a point that must be visible for it.
    let mut near: Vec<(u8, f64, Item, DVec3)> = Vec::new();
    let away = |p: DVec3| view.camera.pixel(p, view.width, view.height).distance(pixel);
    let edges: Vec<Id> = match found.map(|p| p.id) {
        Some(Id::Face(b, f)) => {
            let g = scene.geometry(b)?;
            let face = g.faces()[f as usize];
            g.face_edges()[face.first_edge as usize..][..face.edge_count as usize].iter().map(|&e| Id::Edge(b, e)).collect()
        }
        Some(id @ Id::Edge(..)) => vec![id],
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
    // The center of a hole is in the air, so it can belong to any circle that is in view.
    for (b, instance) in (0..).zip(&scene.instances).filter(|(b, _)| !scene.show().hidden[*b as usize]) {
        for (e, edge) in (0..).zip(scene.geometry(b).into_iter().flat_map(|g| g.edges())) {
            if edge.kind == 2 && edge.radius * pixels_per_mm > 2. * reach {
                let center = instance.world.transform_point3(edge.center.into());
                if away(center) <= reach {
                    near.push((1, away(center), Item::Spot(Id::Edge(b, e), Spot::Center), instance.world.transform_point3(edge.start.into())));
                }
            }
        }
    }
    near.retain(|n| n.1 <= reach);
    // Centers of a stepped hole lie behind each other. The one in front is meant, whatever rounding makes of the others.
    let order = |n: &(u8, f64, Item, DVec3)| (n.0, n.1.round() as i64, Reverse((n.3.dot(toward) * pixels_per_mm) as i64));
    near.sort_by(|a, b| order(a).cmp(&order(b)).then(a.1.total_cmp(&b.1)));
    let mut seen = |p: DVec3| pick(app, renderer, view.camera.pixel(p, view.width, view.height), 2).is_none_or(|front| (front.point - p).dot(toward) * pixels_per_mm < 4.);
    let best = near.into_iter().take(8).find(|n| seen(n.3)).map(|n| n.2);
    best.or(found.map(|p| Item::Whole(p.id)))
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
            let color = if selected { Color32::WHITE } else if hidden { visuals.weak_text_color() } else { visuals.text_color() };
            if selected || response.hovered() {
                let fill = if selected { visuals.selection.bg_fill } else { visuals.widgets.hovered.weak_bg_fill.gamma_multiply(0.5) };
                ui.painter().rect_filled(rect, 3., fill);
            }
            let start = rect.left() + 4. + document.levels[node].min(20) as f32 * 14.;
            let icon = |x: f32| Rect::from_min_size(egui::pos2(x, rect.top()), vec2(18., ROW));
            let paint = |ui: &Ui, at: Rect, text: &str| _ = ui.painter().text(at.center(), Align2::CENTER_CENTER, text, FontId::proportional(10.), color);
            if document.ends[node] > node + 1 {
                let at = icon(start);
                if ui.interact(at, response.id.with("fold"), Sense::click()).clicked() {
                    act = Some(Act::Fold(node));
                }
                paint(ui, at, if document.collapsed[node] { RIGHT } else { DOWN });
            }
            let eye = icon(rect.right() - 22.);
            let toggle = ui.interact(eye, response.id.with("eye"), Sense::click()).on_hover_text(if hidden { "Show" } else { "Hide" });
            if toggle.clicked() {
                act = Some(Act::Hide(bodies.clone(), !hidden));
            }
            if hidden || response.hovered() || toggle.hovered() {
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
    match (id, geometry) {
        (Id::Face(_, f), Some(g)) => {
            let face = &g.faces()[f as usize];
            facts.push(("Kind", FACE_KINDS.get(face.kind as usize).unwrap_or(&"").to_string()));
            if face.flags & FACE_FAILED != 0 {
                facts.push(("Problem", "could not be displayed correctly".into()));
            }
        }
        (Id::Edge(_, e), Some(g)) => {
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
        facts.push(("Faces", geometry.map_or(0, |g| g.faces().len()).to_string()));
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
    use crate::app::tests::opened;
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
            let mut this = Self { app, renderer, ctx, seen: Vec::new(), painter, panels: Vec::new(), size, asked: None, time: 0., held: Modifiers::NONE, again: Default::default() };
            (0..3).for_each(|_| this.sees(Vec::new()));
            this
        }

        fn sees(&mut self, events: Vec<Event>) {
            self.time += 0.05;
            let space = vec2(self.size.0 as f32, self.size.1 as f32) / self.ctx.pixels_per_point();
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, space)), time: Some(self.time), events, ..Default::default() };
            let Self { app, renderer, asked, .. } = self;
            let mut output = self.ctx.run_ui(input, |ui| *asked = show(ui, app, renderer).or(*asked));
            self.again = output.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
            self.painter.update(std::mem::take(&mut output.textures_delta));
            self.app.follow();
            fn texts(shape: &Shape, out: &mut Vec<(String, Pos2)>) {
                match shape {
                    Shape::Text(t) => out.push((t.galley.text().to_string(), t.pos + t.galley.size() / 2.)),
                    Shape::Vec(all) => all.iter().for_each(|s| texts(s, out)),
                    _ => {}
                }
            }
            self.seen.clear();
            output.shapes.iter().for_each(|s| texts(&s.shape, &mut self.seen));
            self.panels = self.ctx.tessellate(output.shapes, output.pixels_per_point);
        }

        /// The whole window as it would be on the screen.
        fn photo(&mut self, name: &str) {
            (0..10).for_each(|_| self.sees(Vec::new())); // panels slide in, and a new box shows one frame later
            let view = self.app.view();
            let model = self.app.document.as_mut().map(|d| self.renderer.draw(&mut d.scene, &view).unwrap());
            let target = self.renderer.texture(self.size.0, self.size.1, 1, DXGI_FORMAT_R8G8B8A8_UNORM, D3D11_BIND_RENDER_TARGET.0 as u32).unwrap();
            let model = model.as_ref().map(|m| (m, self.app.place[0], self.app.place[1]));
            self.painter.paint(&self.renderer, &target, self.size, model, &self.panels, self.ctx.pixels_per_point()).unwrap();
            let image = self.renderer.photo(&target, self.size.0, self.size.1).unwrap();
            let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/visual");
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join(format!("app-{name}.png")), skimview_core::render::png(&image).unwrap()).unwrap();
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

    /// Drawing again and again would keep the processor busy and empty the battery.
    #[test]
    fn nothing_is_drawn_while_nothing_happens() {
        let mut empty = Person::at(App::new(Default::default(), Arc::new(|| ())), (1000, 700), 1.);
        let mut model = Person::new("nested_boxes");
        let mut measuring = Person::new("nested_boxes");
        measuring.key(K::M, Modifiers::NONE);
        for (name, me) in [("empty", &mut empty), ("model", &mut model), ("measuring", &mut measuring)] {
            (0..20).for_each(|_| me.sees(Vec::new()));
            assert_eq!(me.again, std::time::Duration::MAX, "{name}: {:?}", me.ctx.repaint_causes());
        }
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
        assert!(matches!(me.app.measurement.items[..], [_, Item::Point(_, Basis::Fitted)]));
        assert!(me.seen.iter().any(|s| s.0.starts_with("about 8.5")), "{:?}", me.seen);

        me.click(pos2(300., 60.), PointerButton::Primary); // beside the model
        assert!(me.app.measurement.items.is_empty());
        me.key(K::Escape, Modifiers::NONE);
        assert_eq!((me.app.tool, me.asked), (Tool::Select, None));
        assert!(me.find("X size").is_none());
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
        let mut me = Person::at(opened("nested_assembly_colors"), (1500, 950), 1.5);
        me.photo("start");
        me.choose("bracket 1");
        me.photo("selected");
        me.click(me.find("pin right").unwrap(), PointerButton::Secondary);
        me.photo("tree-menu");
        me.key(K::Escape, Modifiers::NONE);
        for menu in ["Display", "Views", "File", "Metadata"] {
            me.choose(menu);
            me.photo(&format!("menu-{menu}"));
            me.key(K::Escape, Modifiers::NONE);
        }
        me.app.tool = Tool::ZoomBox;
        me.press(pos2(480., 90.), PointerButton::Primary, true);
        me.sees(vec![Event::PointerMoved(pos2(600., 200.))]);
        me.sees(vec![Event::PointerMoved(pos2(700., 330.))]);
        me.photo("zoom-box");
        me.press(pos2(700., 330.), PointerButton::Primary, false);
        me.photo("zoomed");
        me.app.fit();
        (me.app.colors, me.app.floor, me.app.keep_cube, me.app.sidebar) = (Colors::Realistic, true, true, false);
        me.app.refresh();
        me.photo("realistic");
        (me.app.colors, me.app.style) = (Colors::Parts, Style::Transparent);
        me.app.refresh();
        me.photo("transparent");
        (me.app.style, me.app.colors, me.app.floor, me.app.sidebar) = (Style::Solid, Colors::Standard, false, true);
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
        me.app.error = Some("The file is damaged: it ends too early.".into());
        me.app.document.as_mut().unwrap().failed_faces = 3;
        me.photo("notes");

        Person::at(App::new(Default::default(), std::sync::Arc::new(|| ())), (1000, 700), 1.).photo("welcome");
        let mut me = Person::at(opened("cylinder"), (700, 460), 1.);
        me.click(pos2(500., 180.), PointerButton::Primary);
        me.photo("small");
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
        assert_eq!(me.app.style, Style::Transparent);
        me.key(K::Escape, Modifiers::NONE);
        assert!(me.asked.is_none() && me.find("Transparent").is_none(), "Esc only closes the menu");
        me.key(K::T, Modifiers::SHIFT);
        assert_eq!(me.app.style, Style::Solid);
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
