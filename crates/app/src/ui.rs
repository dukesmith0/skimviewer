//! Panels, menus, tree and mouse.

use crate::app::{App, Document, Tool, name_of, one_line};
use crate::cube;
use crate::dialogs::{self, Dialog, filled};
use crate::handles::{self, Solid};
use crate::icons::{self, Icon};
use crate::registration::{Opens, TYPES};
use crate::settings::{Display, MOST_FRAMES};
use crate::theme;
use crate::update;
use egui::containers::menu::{MenuButton, MenuConfig, SubMenuButton, menu_style};
use egui::containers::scroll_area::{DragScroll, ScrollBarVisibility, ScrollSource};
use egui::{Align, Align2, Area, Button, CentralPanel, CollapsingHeader, ColorImage, ComboBox, CursorIcon, DragValue, FontId, Frame, Grid, Id as Key, Key as K, Label, LayerId, Layout, Margin, MenuBar, Modifiers, Order, Panel, PointerButton, Popup, PopupCloseBehavior, PopupKind, Rangef, Rect, RectAlign, RichText, ScrollArea, Sense, SetOpenCommand, Shape, Slider, SliderClamping, Stroke, TextEdit, Ui, UiBuilder, vec2};
use glam::{DQuat, DVec2, DVec3, Vec3};
use skimview_core::PRODUCT;
use skimview_core::annotate::box_lines;
use skimview_core::cache::Cache;
use skimview_core::camera::Up;
use skimview_core::measure::{self, Basis, Item, Size, Spot};
use skimview_core::model::{EDGE_KINDS, FACE_FAILED, FACE_KINDS, FINE, Geometry, Id, UNITS};
use skimview_core::render::{Colors, Pick, Renderer, Show, Style, View};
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
    /// The page with the newest version.
    Download,
    /// Which program opens a type of files.
    ChooseInWindows,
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

/// What egui is told while the mouse is on something to turn. The window shows a pointer of its own then.
pub const TURNING: CursorIcon = CursorIcon::Alias;

pub fn style(ctx: &egui::Context) {
    theme::apply(ctx);
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = vec2(6., 4.);
        style.spacing.button_padding = vec2(8., 4.);
        style.spacing.menu_margin = Margin::same(6);
        // egui puts the bar on top of what is there, which cannot be clicked then.
        style.spacing.scroll.floating_allocated_width = style.spacing.scroll.bar_width + 2.;
        style.interaction.selectable_labels = false;
        style.animation_time = 0.; // everything is there at once
        for (text, size) in [(egui::TextStyle::Body, 13.), (egui::TextStyle::Button, 13.), (egui::TextStyle::Small, 11.), (egui::TextStyle::Heading, 18.), (egui::TextStyle::Monospace, 13.)] {
            style.text_styles.insert(text, FontId::proportional(size));
        }
    });
}

pub fn show(ui: &mut Ui, app: &mut App, renderer: &mut Renderer) -> Option<Ask> {
    app.theme = theme::now(ui);
    app.glide(ui.input(|i| i.time));
    let mut ask = keys(ui, app, renderer);
    Panel::top("menu").show(ui, |ui| ask = menu(ui, app, renderer).or(ask));
    if !app.tabs.is_empty() && !app.settings.library {
        Panel::top("tabs").show(ui, |ui| ask = tabs(ui, app).or(ask));
    }
    let mut sidebar = app.sidebar;
    Panel::left("sidebar").default_size(270.).size_range(180.0..=600.).show_collapsible(ui, &mut sidebar, |ui| side(ui, app));
    app.sidebar = sidebar;
    CentralPanel::default().frame(Frame::NONE).show(ui, |ui| {
        let rect = ui.max_rect();
        canvas(ui, app, renderer, rect);
        frame_rate(ui, app, rect);
        if app.document.is_none() && app.loading.is_none() {
            ask = welcome(ui, rect).or(ask);
        }
        notes(ui, app, rect);
        view_buttons(ui, app, rect);
        bottom(ui, app, rect);
        if app.tool == Tool::Measure && app.document.is_some() {
            measured(ui, app, rect);
        }
        let (download, room) = update::show(ui, app, rect);
        ask = download.or(ask);
        toast(ui, app, rect, room);
    });
    dialogs::show(ui, app);
    app.focused = ui.ctx().egui_wants_keyboard_input();
    if app.gliding.is_some() {
        ui.ctx().request_repaint();
    }
    ask
}

fn keys(ui: &Ui, app: &mut App, renderer: &mut Renderer) -> Option<Ask> {
    let ctx = ui.ctx();
    let pressed = |modifiers: Modifiers, key: K| ctx.input_mut(|i| i.consume_key(modifiers, key));
    // Whatever has the keyboard. Nothing else uses this key.
    if pressed(Modifiers::COMMAND | Modifiers::SHIFT, K::C) {
        copy_picture(ui, app, renderer);
    }
    if app.dialog.is_some() || ctx.egui_wants_keyboard_input() {
        return None;
    }
    if pressed(Modifiers::COMMAND, K::O) {
        return Some(Ask::ChooseFile);
    }
    // egui itself closes an open menu, and has already left the field or button that the keyboard was on.
    if !Popup::is_any_open(ctx) && !app.focused && pressed(Modifiers::NONE, K::Escape) {
        match app.tool {
            _ if app.sidebar && app.document.as_ref().is_some_and(Document::searched) => app.search.clear(),
            Tool::Select if app.tabs.len() > 1 => app.close(app.tab),
            Tool::Select => return Some(Ask::Exit),
            _ => app.use_tool(Tool::Select),
        }
    }
    if pressed(Modifiers::NONE, K::M) {
        app.use_tool(if app.tool == Tool::Measure { Tool::Select } else { Tool::Measure });
    }
    // Before those without Shift, because egui takes them for the same.
    for (key, right, higher) in [(K::ArrowLeft, -1, 0), (K::ArrowRight, 1, 0), (K::ArrowUp, 0, 1), (K::ArrowDown, 0, -1)] {
        if pressed(Modifiers::SHIFT, key) {
            app.step(right, higher);
        }
    }
    for (key, step) in [(K::ArrowLeft, -1), (K::ArrowRight, 1)] {
        if pressed(Modifiers::COMMAND, key) {
            app.go_beside(step);
        }
    }
    if pressed(Modifiers::COMMAND, K::W) && !app.settings.library {
        app.close(app.tab);
    }
    if pressed(Modifiers::NONE, K::F1) {
        app.dialog = Some(Dialog::Keys);
    }
    if pressed(Modifiers::NONE, K::F5) {
        app.reload();
    }
    if ctx.input(|i| i.pointer.any_pressed()) {
        ctx.data_mut(|d| d.remove::<Chosen>(chosen()));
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

fn menu(ui: &mut Ui, app: &mut App, renderer: &mut Renderer) -> Option<Ask> {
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
        let below = ui.ctx().content_rect().bottom() - ui.min_rect().bottom() - 24.; // a small window does not have room for all
        let shown = MenuButton::new("Preferences").config(stay_open()).ui(ui, |ui| ScrollArea::vertical().max_height(below).min_scrolled_height(below).show(ui, |ui| preferences(ui, app)).inner).1;
        if let Some(shown) = shown {
            ask = ask.take().or(shown.inner);
        } else {
            (app.cache_size, app.registered) = (None, None); // looked at again the next time
        }
        ui.menu_button("Help", |ui| {
            for (name, key, dialog) in [("Mouse and keyboard", "F1", Dialog::Keys), ("Connect an AI assistant…", "", Dialog::Assistant { copied: false }), ("Licenses", "", Dialog::Licenses), ("About SkimViewer", "", Dialog::About)] {
                if ui.add(Button::new(name).shortcut_text(key)).clicked() {
                    app.dialog = Some(dialog);
                }
            }
            if ui.button("Check for updates").clicked() {
                app.look_for_updates(true);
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

/// One for each open file. They can be dragged, and closed with their X or the middle mouse button.
fn tabs(ui: &mut Ui, app: &mut App) -> Option<Ask> {
    const GAP: f32 = 2.;
    let theme = theme::now(ui);
    let (mut go, mut close, mut to, mut more) = (None, None, None, false);
    ui.spacing_mut().item_spacing.x = GAP;
    ui.horizontal(|ui| {
        let room = ui.available_width() - 30.; // for the plus
        let width = (room / app.tabs.len() as f32 - GAP).clamp(90., 200.);
        let strip = |ui: &mut Ui| {
            for (i, tab) in app.tabs.iter().enumerate() {
                let (rect, _) = ui.allocate_exact_size(vec2(width, 26.), Sense::hover());
                let name = tab.path.file_name().unwrap_or_default().to_string_lossy();
                let response = ui.interact(rect, Key::unique(("tab", tab.number)), Sense::click_and_drag()).on_hover_text(tab.path.display().to_string());
                let here = i == app.tab;
                ui.painter().rect_filled(rect, 4., if here { theme.selected() } else if response.hovered() { theme.border } else { theme.control });
                theme::ring(ui, &response);
                let mut inside = ui.new_child(UiBuilder::new().max_rect(rect.shrink2(vec2(8., 0.))).layout(Layout::right_to_left(Align::Center)));
                if icons::button(&mut inside, Icon::Close, &format!("Close {name}"), "", false).clicked() || response.middle_clicked() {
                    close = Some(i);
                }
                inside.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(Label::new(&*name).truncate().selectable(false)));
                if response.clicked() {
                    go = Some(i);
                }
                if let (true, Some(at)) = (response.dragged_by(PointerButton::Primary), response.interact_pointer_pos()) {
                    let steps = ((at.x - rect.center().x) / (width + GAP)).round() as isize;
                    to = Some((i, i.saturating_add_signed(steps).min(app.tabs.len() - 1)));
                }
                let last = Key::unique("last tab");
                if here && ui.data(|d| d.get_temp(last)) != Some(tab.number) {
                    ui.data_mut(|d| d.insert_temp(last, tab.number));
                    response.scroll_to_me(None);
                }
            }
        };
        // The wheel scrolls. A bar would lie on the tabs, or need a line of its own.
        ui.style_mut().always_scroll_the_only_direction = true;
        ScrollArea::horizontal().max_width(room).scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden).show(ui, |ui| ui.horizontal(strip));
        more = icons::button(ui, Icon::Plus, "Open more files", "Ctrl+O", false).clicked();
    });
    match (to, close, go) {
        (Some((from, to)), ..) if from != to => app.move_tab(from, to),
        (_, Some(tab), _) => app.close(tab),
        (.., Some(tab)) => app.go(tab),
        _ => {}
    }
    more.then_some(Ask::ChooseFile)
}

fn file(ui: &mut Ui, app: &mut App, renderer: &mut Renderer) -> Option<Ask> {
    let mut ask = None;
    if ui.add(Button::new("Open…").shortcut_text("Ctrl+O")).clicked() {
        ask = Some(Ask::ChooseFile);
    }
    ui.add_enabled_ui(!app.settings.recent.is_empty(), |ui| {
        ui.menu_button("Open recent", |ui| {
            for path in app.settings.recent.clone() {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                if ui.button(name).on_hover_text(path.display().to_string()).clicked() {
                    app.open(vec![path]);
                }
            }
            ui.separator();
            if ui.button("Clear this list").clicked() {
                app.settings.clear_recent();
            }
        });
    });
    ui.separator();
    let library = app.settings.library;
    if library && app.beside.is_none() {
        app.beside = Some([-1, 1].map(|step| app.neighbour(step).is_some()));
    }
    let there = app.beside.filter(|_| library).unwrap_or([!library && app.tabs.len() > 1; 2]);
    let names = if library { ["Previous file", "Next file"] } else { ["Previous tab", "Next tab"] };
    for (((name, there), key), step) in names.into_iter().zip(there).zip(["Ctrl+←", "Ctrl+→"]).zip([-1, 1]) {
        if ui.add_enabled(there, Button::new(name).shortcut_text(key)).clicked() {
            app.go_beside(step);
        }
    }
    if !library && ui.add_enabled(!app.tabs.is_empty(), Button::new("Close tab").shortcut_text("Ctrl+W")).clicked() {
        app.close(app.tab);
    }
    ui.separator();
    let shown = app.document.as_ref().is_some_and(|d| !d.too_large);
    if ui.add_enabled(!app.tabs.is_empty(), Button::new("Reload").shortcut_text("F5")).clicked() {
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
    if ui.add_enabled(shown, Button::new("Copy picture").shortcut_text("Ctrl+Shift+C")).clicked() {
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

/// As large as the 3D view, and only the model unless the preferences say otherwise. What is selected or under the mouse
/// is about the window, so it does not show.
fn copy_picture(ui: &Ui, app: &mut App, renderer: &mut Renderer) {
    let (view, background) = (app.view(), app.settings.copy_background);
    let Some(document) = app.document.as_mut().filter(|d| !d.too_large) else { return };
    let (scene, plain) = (&mut document.scene, View { hovered: None, ..view });
    let show = scene.show().clone();
    scene.set_show(Show { highlighted: Vec::new(), ..show.clone() });
    let picture = if background { renderer.draw(scene, &plain).and_then(|_| renderer.image()) } else { renderer.cut_out(scene, &plain) };
    scene.set_show(show);
    // The window shows what was drawn last.
    match picture.and_then(|image| renderer.draw(scene, &view).map(|_| image)) {
        Ok(image) => {
            ui.ctx().copy_image(ColorImage::new([image.width as usize, image.height as usize], bytemuck::cast_slice(&image.rgba).to_vec()));
            app.toast = Some((if background { "Copied view" } else { "Copied view (transparent)" }.into(), ui.input(|i| i.time) + 1.5));
        }
        Err(error) => app.error = Some(graphics(error)),
    }
}

/// Says for a moment what has been done, this far above the bottom.
fn toast(ui: &Ui, app: &mut App, rect: Rect, room: f32) {
    if let Some(text) = app.say.take() {
        app.toast = Some((text, ui.input(|i| i.time) + 5.));
    }
    let Some((text, until)) = &app.toast else { return };
    let left = until - ui.input(|i| i.time);
    let shown = left > 0. && Area::new(Key::unique("toast")).constrain_to(rect).anchor(Align2::RIGHT_BOTTOM, vec2(-10., -12. - room)).show(ui.ctx(), |ui| {
        let line = |ui: &mut Ui| {
            ui.label(text);
            !icons::button(ui, Icon::Close, "Close this", "", false).clicked()
        };
        Frame::popup(ui.style()).show(ui, |ui| ui.horizontal(line).inner).inner
    }).inner;
    if shown {
        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(left));
    } else {
        app.toast = None;
    }
}

/// How many pictures a second the last movement had. Nothing is drawn while nothing changes, so it stays then.
fn frame_rate(ui: &Ui, app: &mut App, rect: Rect) {
    if !app.settings.show_frames {
        return;
    }
    let now = ui.input(|i| i.time);
    if app.frames.last().is_some_and(|last| now - last > 0.25) {
        app.frames.clear();
    }
    app.frames.push(now);
    if let [first, .., _] = app.frames[..]
        && now - first >= 0.5
    {
        app.rate = Some((app.frames.len() - 1) as f64 / (now - first));
        app.frames = vec![now];
    }
    let text = app.rate.map_or("– fps".into(), |rate| format!("{rate:.0} fps"));
    ui.painter().text(rect.left_top() + vec2(10., 6.), Align2::LEFT_TOP, text, FontId::proportional(11.), theme::now(ui).text_muted);
}

fn stay_open() -> MenuConfig {
    MenuConfig::new().close_behavior(PopupCloseBehavior::CloseOnClickOutside)
}

fn preferences(ui: &mut Ui, app: &mut App) -> Option<Ask> {
    theme::switches(ui);
    ui.weak("Files");
    ui.horizontal(|ui| {
        let mut library = app.settings.library;
        ui.radio_value(&mut library, false, "Tabs").on_hover_text("Every file has a tab, all in one window. Ctrl + arrows go from tab to tab");
        ui.radio_value(&mut library, true, "Library").on_hover_text("One file at a time. Ctrl + arrows go through its folder");
        if library != app.settings.library {
            app.use_library(library);
            if app.dialog.is_some() {
                ui.close(); // the question is behind the menu otherwise
            }
        }
    });
    ui.separator();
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
    ui.weak("Changing the view");
    ui.horizontal(|ui| {
        ui.radio_value(&mut settings.snap, false, "Glide").on_hover_text("The camera moves there, faster and then slower");
        ui.radio_value(&mut settings.snap, true, "Snap").on_hover_text("The other view is there at once");
    });
    ui.separator();
    ui.horizontal(|ui| {
        let mut most = settings.frames();
        ui.label("Frames a second, at most");
        let hint = format!("{} to {}. Fewer save power. No more are shown than the screen can show", MOST_FRAMES.start(), MOST_FRAMES.end());
        if ui.add(DragValue::new(&mut most).range(MOST_FRAMES)).on_hover_text(hint).changed() {
            settings.most_frames = Some(most);
        }
    });
    ui.checkbox(&mut settings.show_frames, "Show them in the view").on_hover_text("How many frames a second the last movement had, at the top left");
    ui.separator();
    ui.weak("Copy picture");
    ui.horizontal(|ui| {
        ui.radio_value(&mut settings.copy_background, false, "Only the model").on_hover_text("A PNG as large as the view, with nothing behind the model");
        ui.radio_value(&mut settings.copy_background, true, "With the background").on_hover_text("A PNG as large as the view, with its color and the floor grid");
    });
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
    ui.separator();
    ui.horizontal(|ui| {
        const WHAT: &str = "This asks GitHub, which sees your IP address, as every website does, and nothing about you or your files.";
        ui.checkbox(&mut app.settings.check_for_updates, "Automatically check for updates").on_hover_text(format!("Each time SkimViewer starts. {WHAT} While this is off, SkimViewer stays offline until you click the button beside it"));
        if ui.button("Check for updates").on_hover_text(format!("Once, now. {WHAT}")).clicked() {
            app.look_for_updates(true);
            ui.close(); // the answer may be behind the menu
        }
    });
    ui.separator();
    SubMenuButton::new("File types and Explorer").config(stay_open()).ui(ui, |ui| in_windows(ui, app)).1.and_then(|menu| menu.inner)
}

/// The same choices as in the installer.
fn in_windows(ui: &mut Ui, app: &mut App) -> Option<Ask> {
    let registration = &app.registration;
    let (now, others) = app.registered.get_or_insert_with(|| {
        let now = registration.now();
        (now, TYPES.iter().zip(now.types).filter(|(t, on)| *on && registration.opens(t.0) != Opens::Us).map(|(t, _)| t.0).collect())
    });
    let mut to = *now;
    ui.horizontal(|ui| {
        ui.label("Default program for");
        for (on, kind) in to.types.iter_mut().zip(TYPES) {
            ui.checkbox(on, kind.0);
        }
    });
    let choose = format!("Choose SkimViewer for {}…", others.join(", "));
    let ask = (!others.is_empty() && ui.button(choose).on_hover_text("Windows has another program for them, and only you can change that. This opens Windows Settings").clicked()).then_some(Ask::ChooseInWindows);
    ui.checkbox(&mut to.thumbnails, "Pictures of models in Explorer").on_hover_text("Explorer may show its old pictures for a while");
    ui.checkbox(&mut to.command, "The command skimview").on_hover_text("For terminals and scripts. A terminal that is open now has to be started again");
    if to != *now {
        app.error = registration.change(to).err();
        let registration = registration.clone();
        std::thread::spawn(move || registration.tell()); // may take a while
        app.registered = None;
    }
    ask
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
    Area::new(Key::unique("notes")).constrain_to(rect).anchor(Align2::LEFT_TOP, vec2(10., 24.)).show(ui.ctx(), |ui| {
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
    let gap = ui.spacing().item_spacing.y;
    let area = |name: &str, top: f32, add: &mut dyn FnMut(&mut Ui)| {
        let shown = Area::new(Key::unique(name)).constrain_to(rect).anchor(Align2::RIGHT_TOP, vec2(-10., top - rect.top())).show(ui.ctx(), add);
        shown.response.rect
    };
    let [looking, showing] = ["views", "display"].map(|name| Popup::is_id_open(ui.ctx(), Key::unique(name)));
    let cutting = app.section_box && app.document.is_some() && !looking && !showing;
    let mut buttons = Vec::new();
    let bar = area("view buttons", rect.top() + 10., &mut |ui| {
        Frame::popup(ui.style()).show(ui, |ui| {
            ui.horizontal(|ui| {
                buttons.push(icons::button(ui, Icon::Cube, "Views", "", looking));
                let section = ui.add_enabled_ui(app.document.is_some(), |ui| icons::button(ui, Icon::CutCube, "Section", "", cutting || app.section.is_some()));
                if section.inner.clicked() {
                    app.section_box = !cutting;
                    Popup::close_all(ui.ctx());
                }
                buttons.push(icons::button(ui, Icon::Eye, "Display", "", showing));
            });
        });
    });
    // Each in a box of its own below the bar. The section's comes back when the others are closed.
    let below = |name: &str, button: &egui::Response| {
        // Not as a menu of the bar's own layer: there egui shows no names under the mouse while a menu is open.
        let layer = LayerId::new(Order::Middle, Key::unique(("menu", name)));
        let menu = Popup::new(Key::unique(name), ui.ctx().clone(), bar, layer).kind(PopupKind::Menu).style(menu_style).anchor_widget(button.id);
        let menu = menu.layout(Layout::top_down_justified(Align::Min)).align(RectAlign::BOTTOM_END).gap(gap);
        menu.open_memory(button.clicked().then_some(SetOpenCommand::Toggle)).close_behavior(PopupCloseBehavior::CloseOnClickOutside)
    };
    let views = below("views", &buttons[0]).show(|ui| views(ui, app)).map(|shown| shown.response.rect);
    let display = below("display", &buttons[1]).show(|ui| display(ui, app)).map(|shown| shown.response.rect);
    let opened = views.or(display).or_else(|| {
        let open = app.section_box && app.document.is_some();
        open.then(|| area("section", bar.bottom() + gap, &mut |ui| _ = Frame::popup(ui.style()).show(ui, |ui| section_panel(ui, app))))
    });
    if app.display.keep_cube && views.is_none() {
        area("cube", opened.unwrap_or(bar).bottom() + gap, &mut |ui| {
            if let Some(from) = cube::show(ui, app.camera.axes, app.display.up) {
                app.look(from);
            }
        });
    }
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

fn section_panel(ui: &mut Ui, app: &mut App) {
    ui.set_max_width(190.);
    ui.scope(|ui| {
        theme::switches(ui);
        let mut on = app.section.is_some();
        if ui.checkbox(&mut on, "Section view").changed() {
            app.show_section(on);
        }
    });
    ui.separator();
    // While it is off, everything is there but gray, as it will be.
    if let Some(section) = app.section.or(app.put_away.map(|p| p.0)).or_else(|| app.new_section()) {
        ui.add_enabled_ui(app.section.is_some(), |ui| section_settings(ui, app, section));
    }
}

fn section_settings(ui: &mut Ui, app: &mut App, section: Section) {
    let (mut now, mut middle) = (Some(section), false);
    let normal = section.normal();
    let unit = if app.display.inches { 25.4 } else { 1. };
    // About the picture: a pixel of movement and what can be seen of it.
    let pixel = app.camera.height / f64::from(app.place[3]) / unit;
    let decimals = (1. - pixel.log10()).clamp(2., 9.) as usize;
    let grid = |name| Grid::new(name).num_columns(2).min_col_width(40.).spacing([10., 4.]);
    let mut offset = section.offset / unit;
    let mut moved = grid("offset").show(ui, |ui| {
        ui.weak("Offset");
        ui.add(DragValue::new(&mut offset).speed(pixel).max_decimals(decimals).suffix(if app.display.inches { " in" } else { " mm" })).changed()
    }).inner;
    if let Some((low, high)) = app.document.as_ref().and_then(Document::extent) {
        // From one end of the model to the other.
        let (middle, half) = (((low + high) / 2.).dot(normal) / unit, ((high - low) / 2.).dot(normal.abs()) / unit);
        ui.spacing_mut().slider_width = ui.available_width();
        moved |= ui.add(Slider::new(&mut offset, middle - half..=middle + half).show_value(false).clamping(SliderClamping::Never)).on_hover_text("From one end of the model to the other").changed();
    }
    if moved {
        now = Section::new(normal, offset * unit).map(|s| s.with(section.look)).or(now);
    }
    grid("angles").show(ui, |ui| {
        // Adding 0 makes 0 of -0, which would be half a turn away.
        let mut around = (normal.y + 0.).atan2(normal.x + 0.).to_degrees();
        let mut up = normal.z.clamp(-1., 1.).asin().to_degrees(); // rounding can make it more than 1
        let angle = |ui: &mut Ui, name: &str, hint: &str, value: &mut f64| {
            ui.weak(name).on_hover_text(hint);
            let changed = ui.add(DragValue::new(value).speed(0.5).max_decimals(3).suffix("°")).on_hover_text(hint).changed();
            ui.end_row();
            changed
        };
        let turned = angle(ui, "Turn", "Around the Z axis. 0° looks along X, and 90° along Y", &mut around);
        if angle(ui, "Tilt", "Up from level. 90° looks along Z", &mut up) || turned {
            let ((sa, ca), (su, cu)) = (around.to_radians().sin_cos(), up.to_radians().sin_cos());
            now = Some(section.turned(DVec3::new(cu * ca, cu * sa, su), app.hub));
        }
    });
    ui.horizontal(|ui| {
        for (name, axis) in ["X", "Y", "Z"].into_iter().zip(DVec3::AXES) {
            if ui.button(name).clicked() {
                (now, middle) = (app.across(axis), true);
            }
        }
        if ui.button("Flip").clicked() {
            now = Some(section.flipped());
        }
        if ui.button("Reset").clicked() {
            (now, middle) = (app.new_section(), true);
        }
    });
    if ui.add(Button::new("Look straight at the cut").frame_when_inactive(true)).clicked() {
        app.look(app.camera.from_direction(section.normal(), app.display.up));
    }
    let aligning = app.tool == Tool::Align;
    if ui.add(Button::selectable(aligning, "Align to a face").frame_when_inactive(true)).clicked() {
        app.use_tool(if aligning { Tool::Select } else { Tool::Align });
    }
    if aligning {
        ui.weak("Click a flat face, or a round one to cut through its axis");
    }
    theme::switches(ui);
    let mut look = section.look;
    ui.checkbox(&mut look.only, "Only the cut").on_hover_text("Shows the cut faces and their lines, and nothing else");
    ui.checkbox(&mut look.contrast, "Contrast").on_hover_text("All cut faces in one color that stands out from the bodies");
    ui.add_enabled_ui(!look.only, |ui| ui.checkbox(&mut look.ghost, "Ghost").on_hover_text("Shows faintly what is cut away"));
    if look != section.look {
        now = Some(section.with(look));
    }
    let settings = &mut app.settings;
    for (hidden, name, hint) in [(&mut settings.no_arrow, "Move handle", "The arrow, which moves the plane"), (&mut settings.no_rings, "Rotate handles", "The two rings, which turn the plane around the dot")] {
        let mut shown = !*hidden;
        if ui.checkbox(&mut shown, name).on_hover_text(hint).changed() {
            *hidden = !shown;
        }
    }
    if let Some(text) = app.document.as_ref().and_then(|d| section::left_open(d.scene.cuts().1.len())) {
        ui.colored_label(ui.visuals().warn_fg_color, text);
    }
    if let Some(problem) = &app.untraced {
        ui.colored_label(ui.visuals().warn_fg_color, format!("Not all of the cut can be measured: {problem}"));
    }
    if middle {
        app.hub = app.middle();
    }
    if middle || now != Some(section) {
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
        _ => {
            let sides = app.sizes().into_iter().map(|s| s.value).filter(|v| now.values.iter().all(|w| w.name != v.name));
            now.values.iter().copied().chain(sides).map(|v| (capital(v.name), app.value(&v))).collect()
        }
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

/// How many mm a point on the screen is. The handles stay equally large however near the model is.
fn point_size(app: &App) -> f64 {
    f64::from(app.scale) * app.camera.height / f64::from(app.place[3])
}

/// The lines in the middle of what can be dragged. While a ring is held, it stays where it is.
fn grips(app: &App, section: &Section, held: Option<Grip>) -> [(Grip, Vec<DVec3>); 3] {
    let (middle, point, normal) = (app.hub, point_size(app), section.normal());
    let ring = |axis: DVec3| {
        let points = (0..=48).map(|i| middle + DQuat::from_axis_angle(axis, f64::from(i) / 48. * TAU) * normal * handles::RADIUS * point);
        (Grip::Ring(axis), points.collect())
    };
    let [a, b] = if let Some(Grip::Ring(axis)) = held { [axis, axis.cross(normal)] } else { section.axes() };
    [(Grip::Arrow, vec![middle, middle + normal * handles::LENGTH * point]), ring(a), ring(b)]
}

fn shown(app: &App, grip: Grip) -> bool {
    if grip == Grip::Arrow { !app.settings.no_arrow } else { !app.settings.no_rings }
}

/// The arrow comes first, because the rings cross it.
fn grip_at(app: &App, section: &Section, pixel: DVec2) -> Option<(Grip, DVec3)> {
    let near = |(grip, line): (Grip, Vec<DVec3>)| beside(app, &line, pixel).filter(|n| n.0 <= 8. * f64::from(app.scale)).map(|(_, point)| (grip, point));
    grips(app, section, None).into_iter().filter(|g| shown(app, g.0)).find_map(near)
}

fn grab(app: &App, start: DVec2) -> Option<Drag> {
    let from = app.section?;
    let (grip, point) = grip_at(app, &from, start)?;
    let arm = point - app.hub;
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

/// Whether the cut faces the viewer, or nothing hides it.
fn cut_in_view(app: &App) -> bool {
    app.section.is_some_and(|s| s.look.only || s.normal().dot(app.camera.axes.z_axis) > 1e-6)
}

/// The exact lines of the cut near a pixel. If the cut faces the viewer, nothing is in front of it.
fn cut_lines(app: &App, pixel: DVec2, reach: f64) -> impl Iterator<Item = (Id, Vec<DVec3>)> {
    let scene = app.document.as_ref().filter(|_| cut_in_view(app)).map(|d| &d.scene);
    scene.into_iter().flat_map(move |scene| {
        // First the boxes around the bodies, because an assembly can have thousands of lines.
        let near = move |id: u32| {
            let (low, high) = scene.points(&[Id::Body(id)]).into_iter().map(|p| pixel_of(app, p)).fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(l, h), p| (l.min(p), h.max(p)));
            pixel.cmpge(low - reach).all() && pixel.cmple(high + reach).all() && low.distance(high) > 8.
        };
        let shown = scene.outline.iter().filter(move |(id, _)| !scene.show().hidden[**id as usize] && near(**id));
        shown.flat_map(move |(&id, (_, lines))| (0..lines.edges().len() as u32).map(move |e| (Id::Cut(id, e), scene.points(&[Id::Cut(id, e)]))))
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

/// The corners of a piece of the plane that is a little larger than the model.
fn sheet(app: &App, section: &Section) -> Option<[DVec3; 4]> {
    let (low, high) = app.document.as_ref()?.extent()?;
    let (middle, half) = (section.nearest((low + high) / 2.), (high - low) / 2.);
    let [a, b] = section.axes().map(|axis| axis * (half.dot(axis.abs()) + 0.05 * half.length()));
    Some([middle - a - b, middle + a - b, middle + a + b, middle - a + b])
}

fn paint_section(ui: &Ui, app: &App, section: &Section, rect: Rect, held: Option<Grip>) {
    let painter = ui.painter().with_clip_rect(rect);
    let theme = theme::now(ui);
    if let Some(corners) = sheet(app, section) {
        let corners = corners.map(|p| place(app, pixel_of(app, p))).to_vec();
        // shortcut: painted over the model, so from behind it is fainter instead of hidden. The renderer, if that confuses anyone
        let color = theme.accent.gamma_multiply(if section.normal().dot(app.camera.axes.z_axis) < 0. { 0.4 } else { 1. });
        painter.add(Shape::convex_polygon(corners, color.gamma_multiply(0.07), Stroke::new(1.5, color.gamma_multiply(0.7))));
    }
    // Not the bodies among them, which can be thousands.
    let chosen: Vec<Id> = app.document.iter().flat_map(|d| &d.scene.show().highlighted).filter(|id| matches!(id, Id::Cut(..) | Id::CutFace(..))).copied().collect();
    // Tinted like any other face, but here, because the renderer fills a whole body's cut at once.
    // Not so much that the hatching is lost.
    let tint = theme.accent.gamma_multiply(0.45);
    let darker = theme.accent.lerp_to_gamma(theme.model_edge, 0.3).gamma_multiply(0.6);
    let faces = chosen.iter().map(|id| (*id, darker)).chain(app.hovered.filter(|id| !chosen.contains(id)).map(|id| (id, tint)));
    for (id, color) in faces.filter(|(id, _)| matches!(id, Id::CutFace(..)) && cut_in_view(app)) {
        let Some(scene) = app.document.as_ref().map(|d| &d.scene).filter(|s| !s.show().hidden[id.body() as usize]) else { continue };
        let mut mesh = egui::Mesh::default();
        scene.points(&[id]).into_iter().for_each(|p| mesh.colored_vertex(place(app, pixel_of(app, p)), color));
        mesh.indices = (0..mesh.vertices.len() as u32).collect();
        painter.add(mesh);
    }
    // The renderer has drawn them all, but does not know which are meant.
    if let Some(scene) = app.document.as_ref().map(|d| &d.scene).filter(|_| cut_in_view(app)) {
        for id in chosen.iter().copied().chain(app.hovered).filter(|id| matches!(id, Id::Cut(..)) && !scene.show().hidden[id.body() as usize]) {
            painter.line(on_screen(app, &scene.points(&[id])), Stroke::new(3., theme.accent));
        }
    }
    let (middle, point) = (app.hub, point_size(app));
    let mut solids: Vec<Solid> = Vec::new();
    for (grip, _) in grips(app, section, held).into_iter().filter(|g| shown(app, g.0)) {
        let thick = if held == Some(grip) { 1.6 } else { 1. };
        solids.push(match grip {
            Grip::Arrow => Solid::arrow(middle, section.normal(), point, thick),
            Grip::Ring(axis) => Solid::ring(middle, axis, point, thick),
        });
    }
    if app.settings.no_arrow && !solids.is_empty() {
        solids.push(Solid::ball(middle, point));
    }
    let solids: Vec<(Solid, egui::Color32)> = solids.into_iter().map(|solid| (solid, theme.accent)).collect();
    painter.add(handles::mesh(&solids, app.camera.axes, |p| place(app, pixel_of(app, p)), 1. / app.scale, theme.panel.gamma_multiply(0.6)));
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
        let text = painter.layout_no_wrap(text, FontId::proportional(13.), theme.panel);
        let around = Rect::from_center_size(middle, text.size() + vec2(12., 6.));
        // Beside the border instead of cut off.
        let around = around.translate((rect.min - around.min).max(egui::Vec2::ZERO)).translate((rect.max - around.max).min(egui::Vec2::ZERO));
        painter.rect(around, 8., color, Stroke::new(1.5, theme.panel), egui::StrokeKind::Outside);
        painter.galley(around.min + vec2(6., 3.), text, theme.panel);
    };
    if let Some(Ok(Some((p, _)))) = app.aimed.map(|item| measure::point(&document.model, &document.scene, item)) {
        painter.circle(at(p), 6., theme.panel.gamma_multiply(0.6), Stroke::new(2., color));
    }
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
    for Size { ends, aside, value } in app.sizes() {
        // Beside a face, as in a drawing. An edge is thick already, and only needs its number.
        let gap = aside * (16. * f64::from(app.scale) * now.height / f64::from(height));
        let [a, b] = ends.map(|end| at(end + gap));
        let (out, along) = ((a - at(ends[0])).normalized() * 24., (b - a).normalized());
        if value.name != "length" || aside != DVec3::ZERO {
            let tick = vec2(-along.y, along.x) * 5.;
            for stroke in [Stroke::new(5., theme.panel), Stroke::new(2., color)] {
                let more = along * (stroke.width - 2.) / 2.; // the light border goes all the way around
                for [from, to] in [[a - more, b + more], [a - tick, a + tick], [b - tick, b + tick]] {
                    painter.line_segment([from, to], stroke);
                }
            }
        }
        let sign = match value.name { "diameter" => "Ø", "radius" => "R", _ => "" };
        let about = if value.basis == Basis::Exact { "" } else { "about " };
        let lift = if a.distance(b) < 90. { if out == egui::Vec2::ZERO { vec2(0., -24.) } else { out } } else { egui::Vec2::ZERO };
        note(a.lerp(b, 0.5) + lift, format!("{about}{sign}{}", app.length(value.amount)));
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
            Tool::Select | Tool::Measure | Tool::Align => Drag::Orbit(turning_point(app, renderer, start)),
        };
        ui.data_mut(|d| d.insert_temp(memory, drag));
    }
    let drag: Option<Drag> = ui.data(|d| d.get_temp(memory));
    if let (Some(drag), true) = (drag, response.dragged() || response.drag_stopped()) {
        let by = response.drag_delta();
        match drag {
            Drag::Orbit(about) if by != egui::Vec2::ZERO => {
                app.steer();
                app.camera.orbit(f64::from(-by.x) * 0.4, f64::from(by.y) * 0.4, about, app.display.up);
            }
            Drag::Pan if by != egui::Vec2::ZERO => {
                app.steer();
                app.camera.pan(DVec2::new(f64::from(by.x), f64::from(by.y)) * f64::from(scale), height);
            }
            Drag::Plane { from, start, by, turn } if app.section.is_some() => {
                let amount = (pointer.unwrap_or(start) - start).dot(by);
                let mut plane = from;
                match turn {
                    Some(axis) => plane = from.turned(DQuat::from_axis_angle(axis, amount) * from.normal(), app.hub),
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
                    app.steer();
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

    let mut zooming = false;
    if let (Some(pixel), true) = (pointer, response.hovered()) {
        let (scroll, zoom) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
        let scroll = if app.settings.scroll_reversed { -scroll } else { scroll };
        zooming = scroll != 0. || zoom != 1.;
        if zooming {
            app.steer();
            app.camera.zoom_at((f64::from(-scroll) * 0.004).exp() / f64::from(zoom), pixel, width, height);
        }
    }
    if response.clicked() {
        app.aim = None; // looked for again, because more of the file may have arrived
    }
    let moving = drag.is_some() || response.dragged() || app.gliding.is_some() || matches!(app.tool, Tool::Pan | Tool::ZoomBox);
    // An STL file is a single body, which would always be lit. While measuring there is a ring.
    let single = app.tool != Tool::Measure && app.document.as_ref().is_some_and(|d| d.model.structure.mesh);
    let mut looking = response.hovered() && !moving && !single;
    // Not while zooming, and in a huge file only when the mouse rests, so that it never stutters.
    if looking && (zooming || app.slow && ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO)) {
        looking = false;
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
    }
    aim(app, renderer, pointer.filter(|_| response.clicked() || looking), ui.input(|i| i.modifiers.shift));
    if let (Some(_), true, Tool::Measure) = (pointer, response.clicked(), app.tool) {
        let item = app.aimed;
        let before = Some(&app.measurement.items).filter(|items| items.len() == 1 && item.is_some());
        app.measure(before.into_iter().flatten().copied().chain(item).collect());
    } else if let (Some(_), true, Tool::Align) = (pointer, response.clicked(), app.tool) {
        if let Some(id) = app.aimed.and_then(Item::id) {
            app.align(id);
        }
    } else if let (Some(_), true) = (pointer, response.clicked()) {
        let id = app.aimed.and_then(Item::id);
        match id {
            Some(id) if ui.input(|i| i.modifiers.command) => app.toggle(id),
            Some(id) if app.selection == [id] => app.select(vec![Id::Body(id.body())]),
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
        if let Some(grip) = held {
            (app.hovered, app.aimed) = (None, None); // only one thing lights up
            ui.ctx().set_cursor_icon(if grip == Grip::Arrow { CursorIcon::Move } else { TURNING });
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

/// Finds what a click on this pixel would take, and lights it up. Only looks again when something has moved.
fn aim(app: &mut App, renderer: &mut Renderer, pointer: Option<DVec2>, shift: bool) {
    let now = pointer.map(|pixel| (pixel, app.camera, app.tool, shift, app.section));
    if now.is_some() && now == app.aim {
        return;
    }
    (app.aim, app.aimed, app.hovered) = (now, None, None);
    let Some(pixel) = pointer else { return };
    let began = std::time::Instant::now();
    let measuring = app.tool == Tool::Measure;
    let found = pick(app, renderer, pixel, if app.tool == Tool::Align { 0 } else { (4. * app.scale) as u32 });
    let id = found.map(|p| p.id);
    app.aimed = if measuring { snap(app, renderer, pixel, found, shift) } else { id.map(Item::Whole) };
    let mesh = app.document.as_ref().is_some_and(|d| d.model.structure.mesh);
    app.hovered = app.aimed.and_then(Item::id).or(id).filter(|id| !(mesh && matches!(id, Id::Body(_))));
    app.slow = began.elapsed().as_millis() >= 10;
}

/// What the camera turns around: the point under the mouse. Where there is none, between the parts, it is as deep as what is
/// nearest on the screen. Far from everything it is the middle of the model.
fn turning_point(app: &mut App, renderer: &mut Renderer, pixel: DVec2) -> DVec3 {
    let view = app.view();
    let near = app.document.as_mut().and_then(|d| renderer.depth_near(&mut d.scene, &view, pixel, view.height / 4).ok()?);
    near.unwrap_or_else(|| app.middle())
}

fn pick(app: &mut App, renderer: &mut Renderer, pixel: DVec2, reach: u32) -> Option<Pick> {
    if reach > 0 {
        let near = cut_lines(app, pixel, f64::from(reach)).filter_map(|(id, line)| Some((id, beside(app, &line, pixel)?)));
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
/// very point under the pointer, where `found` is.
fn snap(app: &mut App, renderer: &mut Renderer, pixel: DVec2, found: Option<Pick>, exactly_there: bool) -> Option<Item> {
    let reach = f64::from(app.scale) * 7.;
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
    let around = |g: &Geometry, f: u32, id: &dyn Fn(u32) -> Id| {
        let face = g.faces()[f as usize];
        g.face_edges()[face.first_edge as usize..][..face.edge_count as usize].iter().map(|&e| id(e)).collect()
    };
    let edges: Vec<Id> = match found.map(|p| p.id) {
        Some(Id::Face(b, f)) => around(scene.geometry(b)?, f, &|e| Id::Edge(b, e)),
        Some(Id::CutFace(b, f)) => around(&scene.outline.get(&b)?.1, f, &|e| Id::Cut(b, e)),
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
    let bodies = (0..scene.instances.len() as u32).filter(|_| view.section.is_none_or(|s| !s.look.only)).filter_map(|b| Some((b, scene.geometry(b)?, Id::Edge as fn(u32, u32) -> Id)));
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
    if app.document.is_none() {
        ui.take_available_width(); // or it would lose the width that somebody gave it, whenever a file loads
        ui.add_space(8.);
        if app.tabs.is_empty() {
            ui.weak("No file is open");
        }
        return;
    }
    // At the bottom and always in view, as large as it needs to be, but never more than half.
    let most = ui.available_height() * 0.45;
    Panel::bottom("properties").resizable(false).show(ui, |ui| {
        ScrollArea::vertical().auto_shrink([false, true]).min_scrolled_height(most).max_height(most).show(ui, |ui| properties(ui, app));
    });
    let scroll = ScrollArea::vertical().auto_shrink(false).animated(false);
    CentralPanel::default().frame(Frame::NONE).show(ui, |ui| scroll.show(ui, |ui| contents(ui, app)));
}

/// The file and its bodies, which scroll together.
fn contents(ui: &mut Ui, app: &mut App) {
    let Some(document) = &app.document else { return };
    let file = &document.model.structure.file;
    let title = document.path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    ui.add_space(4.);
    ui.add(egui::Label::new(RichText::new(&title).strong()).truncate()).on_hover_text(document.path.display().to_string());
    CollapsingHeader::new("Metadata").show(ui, |ui| {
        let facts = [
            ("Size", bytes(document.bytes)),
            ("Name", file.name.clone()),
            ("STEP version", file.protocol()),
            ("Schema", file.schema.clone()),
            ("Description", file.description.clone()),
            ("Author", file.author.clone()),
            ("Organization", file.organization.clone()),
            ("System", file.system.clone()),
            ("Written by", file.preprocessor.clone()),
            ("Date", file.date.clone()),
            ("Units", file.unit.clone()),
            ("Security", file.security()),
            ("Approval", file.approval()),
            ("Revision", file.revision()),
            ("Design date", file.design_date()),
            ("Accuracy", file.accuracy()),
        ];
        table(ui, "metadata", &facts);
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
    tree(ui, app);
}

fn bytes(n: u64) -> String {
    if n < 1 << 20 { format!("{} KB", n.div_ceil(1024)) } else { format!("{:.1} MB", n as f64 / f64::from(1 << 20)) }
}

/// The row of a table that Ctrl+C copies, and its value.
type Chosen = (Key, String);

fn chosen() -> Key {
    Key::unique("chosen value")
}

/// What is too long for its place can be scrolled sideways, with Shift + wheel or the bar below it. `rows` gets the left and right
/// end of what is in view and how far it is scrolled, and says how wide it is with everything in it.
fn sideways(ui: &mut Ui, salt: &str, rows: impl FnOnce(&mut Ui, Rangef, f32) -> f32) {
    // Dragging is left to what scrolls up and down around it.
    let wheel_and_bar = ScrollSource { drag: DragScroll::Never, ..Default::default() };
    let place = ui.available_rect_before_wrap().min;
    // egui moves a bar that is below the view into it, where it would cover what is above these rows.
    let bar = if place.y + 2. * ROW < ui.clip_rect().bottom() { ScrollBarVisibility::VisibleWhenNeeded } else { ScrollBarVisibility::AlwaysHidden };
    ScrollArea::horizontal().id_salt(salt).auto_shrink([false, true]).animated(false).scroll_source(wheel_and_bar).scroll_bar_visibility(bar).show_viewport(ui, |ui, view| {
        let left = ui.max_rect().left();
        let wide = rows(ui, Rangef::new(place.x, place.x + view.width()), view.left());
        ui.expand_to_include_x(left + wide);
    });
}

/// Leaves out what is empty. What is too long ends with "…", shows all of it under the mouse, and can be scrolled. A click selects a value.
fn table(ui: &mut Ui, salt: &str, facts: &[(&str, String)]) {
    let facts: Vec<_> = facts.iter().filter(|f| !f.1.trim().is_empty()).collect();
    let font = egui::TextStyle::Body.resolve(ui.style());
    let wide = |name: &str| ui.painter().layout_no_wrap(one_line(name), font.clone(), theme::now(ui).text).size().x;
    let names = facts.iter().map(|f| wide(f.0)).fold(0., f32::max).min(ui.available_width() * 0.45);
    let values = facts.iter().map(|f| wide(&f.1)).fold(0., f32::max);
    sideways(ui, salt, |ui, view, scrolled| {
        ui.spacing_mut().item_spacing.y = 0.;
        for (i, (name, value)) in facts.into_iter().enumerate() {
            let (space, response) = ui.allocate_exact_size(vec2(view.span(), ROW), Sense::hover());
            let row = Rect::from_x_y_ranges(view, space.y_range());
            // Not to be reached with Tab, as there can be dozens.
            let response = ui.interact(row, response.id.with("row"), Sense::CLICK);
            let this = (response.id, value.clone());
            let on = ui.data(|d| d.get_temp::<Chosen>(chosen())).is_some_and(|chosen| chosen == this);
            // Here, so that only what is on the screen is copied. A part of a text, selected by dragging, is copied by egui.
            if on && !ui.ctx().egui_wants_keyboard_input() && ui.input(|i| i.events.contains(&egui::Event::Copy)) {
                ui.copy_text(value.clone());
            }
            if on || i % 2 == 0 {
                let theme = theme::now(ui);
                ui.painter().rect_filled(row, 0., if on { theme.selected() } else { theme.stripe() });
            }
            let row = row.shrink2(vec2(6., 0.));
            let (left, right) = row.split_left_right_at_x(row.left() + names);
            let mut cell = |rect: Rect, scrolled: f32, label: egui::Label| {
                let mut ui = ui.new_child(UiBuilder::new().max_rect(rect.with_min_x(rect.left() - scrolled)).layout(Layout::left_to_right(Align::Center)));
                ui.shrink_clip_rect(rect);
                ui.add(if scrolled > 0. { label.extend() } else { label.truncate() })
            };
            let name = RichText::new(*name);
            cell(left, 0., egui::Label::new(if on { name } else { name.weak() }));
            // Never as anything but plain text, because it comes from the file.
            let text = cell(right.with_min_x(right.left() + 10.), scrolled, egui::Label::new(one_line(value)).selectable(true));
            // Clicking twice, or with Shift, selects a part of the text.
            if [response, text].iter().any(|r| r.clicked() && !r.double_clicked() && !r.triple_clicked()) && !ui.input(|i| i.modifiers.shift) {
                ui.data_mut(|d| d.insert_temp(chosen(), this));
            }
        }
        names + values + 24. // with the margins
    });
}

fn tree(ui: &mut Ui, app: &mut App) {
    let Some(document) = &mut app.document else { return };
    let (mut all, mut fold) = (false, None);
    ui.horizontal(|ui| {
        ui.label(format!("Bodies ({})", document.scene.instances.len()));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if document.folds() {
                for (icon, name, collapsed) in [(Icon::Collapse, "Collapse all", true), (Icon::Expand, "Expand all", false)] {
                    if icons::button(ui, icon, name, "", false).clicked() {
                        fold = Some(collapsed);
                    }
                }
            }
            all = document.scene.show().hidden.contains(&true) && ui.small_button("Show all").clicked();
        });
    });
    let many = document.scene.instances.len() > 10;
    if many {
        // Each tab has a field of its own, or Ctrl+Z would bring back the text of another one.
        let id = Key::unique(("search", app.tabs.get(app.tab).map(|t| t.number)));
        let field = ui.add(TextEdit::singleline(&mut app.search).id(id).hint_text("Search bodies").desired_width(f32::INFINITY).char_limit(1000));
        // egui has already left the field.
        if field.lost_focus() && ui.input(|i| i.key_pressed(K::Escape)) {
            app.search.clear();
        }
        app.new_texts |= field.changed() && !app.search.is_ascii();
    }
    document.search(if many { &app.search } else { "" });
    let document = &*document;
    let rows = document.rows();
    let show = document.scene.show();
    if rows.is_empty() && document.searched() {
        ui.weak("No body has this name");
    }
    let mut chosen: Vec<bool> = vec![false; show.hidden.len()];
    app.selection.iter().for_each(|id| chosen[id.body() as usize] = true);
    let reveal = app.reveal.take();
    enum Act {
        Fold(usize),
        Hide(std::ops::Range<u32>, bool),
        /// Together with what is selected already, if the first is true. Without these, if the second is.
        Select(std::ops::Range<u32>, bool, bool),
        Zoom(std::ops::Range<u32>),
    }
    let mut act = None;
    let mut menu = None;
    ui.spacing_mut().item_spacing.y = 0.;
    let view = ui.clip_rect();
    sideways(ui, "bodies", |ui, across, scrolled| {
        // Only the rows that are in view are drawn, because there can be thousands.
        let (whole, _) = ui.allocate_exact_size(vec2(across.span(), rows.len() as f32 * ROW), Sense::hover());
        let row = |i: usize| Rect::from_min_size(egui::pos2(across.min, whole.top() + i as f32 * ROW), vec2(across.span(), ROW));
        if let Some(node) = reveal
            && let Some(i) = rows.iter().position(|&r| r == node)
            && !(view.top()..=view.bottom() - ROW).contains(&row(i).top())
        {
            ui.scroll_to_rect(row(i), Some(Align::Center));
        }
        let line = |y: f32| (((y - whole.top()) / ROW).max(0.) as usize).min(rows.len());
        let visible = line(view.top())..(line(view.bottom()) + 1).min(rows.len());
        let mut widest = 0f32;
        for i in visible {
            let node = rows[i];
            let bodies = document.bodies(node);
            let range = bodies.start as usize..bodies.end as usize;
            let hidden = !range.is_empty() && show.hidden[range.clone()].iter().all(|h| *h);
            let selected = !range.is_empty() && chosen[range].iter().all(|c| *c);
            let rect = row(i);
            let response = ui.interact(rect, Key::unique(("row", node)), Sense::click());
            let name = name_of(&document.model.structure, node);
            response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, name));
            let visuals = ui.visuals();
            let color = if hidden && !selected { visuals.weak_text_color() } else { visuals.text_color() };
            if selected || response.hovered() {
                let fill = if selected { visuals.selection.bg_fill } else { visuals.widgets.hovered.weak_bg_fill.gamma_multiply(0.5) };
                ui.painter().rect_filled(rect, 3., fill);
            }
            theme::ring(ui, &response);
            let start = rect.left() - scrolled + 4. + document.levels[node].min(20) as f32 * 14.;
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
            let galley = |how| egui::WidgetText::from(RichText::new(one_line(name)).color(color)).into_galley(ui, Some(how), text.width(), egui::TextStyle::Body);
            let mut written = galley(egui::TextWrapMode::Extend);
            widest = widest.max(text.left() + written.size().x + rect.right() - text.right() - (rect.left() - scrolled));
            if scrolled <= 0. && written.size().x > text.width() {
                written = galley(egui::TextWrapMode::Truncate); // "…" shows that there is more
            }
            ui.painter().with_clip_rect(ui.clip_rect().intersect(rect.with_max_x(eye.left()))).galley(egui::pos2(text.left(), text.center().y - written.size().y / 2.), written, color);
            if response.double_clicked() {
                act = Some(Act::Zoom(bodies.clone()));
            } else if response.clicked() {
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
        widest
    });
    if let Some(response) = menu {
        response.context_menu(|ui| body_menu(ui, app));
    }
    if all {
        app.show_all();
    }
    if let (Some(collapsed), Some(document)) = (fold, &mut app.document) {
        document.fold_all(collapsed);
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
        Some(Act::Zoom(bodies)) => {
            app.select(bodies.map(Id::Body).collect());
            app.zoom_to_selection();
        }
        None => {}
    }
}

fn properties(ui: &mut Ui, app: &mut App) {
    app.weigh();
    let app = &*app;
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
        Id::CutFace(..) => "Face of the cut",
    });
    let mut facts = vec![("ID", id.to_string())];
    let geometry = document.scene.geometry(id.body());
    match (id, if let Id::Cut(b, _) | Id::CutFace(b, _) = id { document.scene.outline.get(&b).map(|o| &o.1) } else { geometry }) {
        (Id::Face(_, f) | Id::CutFace(_, f), Some(g)) => {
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
            facts.extend(app.volume_and_mass(id.body()));
            facts.push(("Triangles", geometry.map_or(0, |g| g.triangles()).to_string()));
            facts.extend(found.iter().flat_map(|d| [("Watertight", if d.closed() { "yes" } else { "no" }.into()), ("Pieces", d.pieces.to_string())]));
        } else {
            facts.extend(app.volume_and_mass(id.body()));
            facts.push(("Faces", geometry.map_or(0, |g| g.faces().len()).to_string()));
        }
    }
    table(ui, "selected", &facts);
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
    use crate::update::{Notice, fetch, tests::stand_in};
    use skimview_core::update::{BLOCKED, IN_USE};
    use crate::app::tests::{beside, no_updater, opened, opened_and_known, opened_mesh, opened_tree, opened_with_a_hole, opening, unanswered, until};
    use crate::registration::{Switches, tests::Corner};
    use skimview_core::section::Look;
    use crate::window::Painter;
    use skimview_core::camera::{Camera, extent};
    use skimview_core::mass::Mass;
    use skimview_core::model::{Node, Stated};
    use windows::Win32::Graphics::Direct3D11::D3D11_BIND_RENDER_TARGET;
    use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R8G8B8A8_UNORM;
    use egui::{Event, Pos2, pos2};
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
        pointer: CursorIcon,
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
            let mut this = Self { app, renderer, ctx, seen: Vec::new(), painter, panels: Vec::new(), size, asked: None, copied: None, time: 0., held: Modifiers::NONE, pointer: CursorIcon::Default, again: Default::default() };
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
            self.pointer = output.platform_output.cursor_icon;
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

        /// Switches the section on or off, with its settings open.
        fn cuts(&mut self) {
            if self.find("Section view").is_none() {
                self.choose("Section");
            }
            self.choose("Section view");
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
        me.cuts();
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
        assert!(me.find("Watertight").is_none(), "nobody has looked, and the volume may already say that it has holes");
        assert_eq!([me.value("Triangles").0, me.value("Area").0], ["12", "about 2200 mm²"]);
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
    fn the_volume_and_the_mass_of_a_body_come_when_they_are_ready() {
        let steel = |s: &mut skimview_core::model::Structure| s.bodies[0].properties.push(("Density".into(), "7850 kg m^-3".into()));
        let (app, folder) = opened_and_known("block", &[[6000.; 2]], steel);
        let mut me = Person::at(app, (1000, 700), 1.);
        me.click(CENTER, PointerButton::Primary);
        assert!(matches!(me.app.selection[..], [Id::Face(..)]) && me.find("Volume").is_none(), "{:?}", me.seen);

        // Everything else goes on while the kernel takes its time.
        let answer = unanswered(&mut me.app);
        me.click(CENTER, PointerButton::Primary);
        assert_eq!((&me.app.selection[..], me.value("Volume").0.as_str(), me.find("Mass")), (&[Id::Body(0)][..], "being worked out…", None));
        let before = me.app.camera;
        me.drag(CENTER, CENTER + vec2(60., 0.), PointerButton::Primary);
        assert_ne!(me.app.camera, before);
        assert_eq!(me.value("Volume").0, "being worked out…");
        let solid = skimview_core::mass::Solid { volume: 6000., center: DVec3::ZERO };
        answer.set(vec![Mass { area: Ok(2200.), solid: Ok(solid), basis: Basis::Exact }]).unwrap();
        me.sees(Vec::new());
        assert_eq!([me.value("Volume").0, me.value("Mass").0], ["6000 mm³", "0.0471 kg"]);
        me.photo("volume");
        me.click(me.value("Mass").1, PointerButton::Primary);
        assert_eq!(me.copies_text().as_deref(), Some("0.0471 kg"));
        me.click(me.value("Volume").1, PointerButton::Primary);
        assert_eq!(me.copies_text().as_deref(), Some("6000 mm³"));
        me.app.display.inches = true;
        me.sees(Vec::new());
        assert_eq!([me.value("Volume").0, me.value("Mass").0], ["0.3661 in³", "0.0471 kg"]);

        // The same without help: selecting the body is all that somebody does.
        let mut me = Person::at(opened_and_known("block", &[[6000.; 2]], |_| ()).0, (1000, 700), 1.);
        (0..2).for_each(|_| me.click(CENTER, PointerButton::Primary));
        waits(&mut me);
        assert_eq!((me.value("Volume").0.as_str(), me.find("Mass")), ("6000 mm³", None));
        std::fs::remove_dir_all(folder).unwrap();
        let mut me = Person::at(opened_with_a_hole(), (1000, 700), 1.);
        me.click(CENTER, PointerButton::Primary);
        waits(&mut me);
        assert_eq!((me.value("Volume").0.as_str(), me.find("Mass")), ("its surface has holes", None));
    }

    fn waits(me: &mut Person) {
        let began = std::time::Instant::now();
        while me.value("Volume").0 == "being worked out…" {
            assert!(began.elapsed().as_secs() < 20, "it never came");
            std::thread::yield_now();
            me.sees(Vec::new());
        }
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
        assert!(me.app.display.floor);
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
        assert!(!settings.display.floor && settings.middle_rotates && settings.scroll_reversed && settings.dark == Some(false));
        assert!(!App::new(settings, Arc::new(|| ())).display.floor);
    }

    #[test]
    fn the_end_of_the_preferences_can_be_reached_in_a_small_window() {
        let mut me = Person::at(opened("block"), (700, 460), 1.);
        me.choose("Preferences");
        assert!(me.find("File types and Explorer").is_none());
        let inside = me.find("Theme").unwrap();
        me.sees(vec![Event::PointerMoved(inside), Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0., -2000.), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Unknown, modifiers: Modifiers::NONE }]);
        (0..20).for_each(|_| me.sees(Vec::new()));
        assert!(me.find("File types and Explorer").is_some_and(|at| at.y < 460.), "{:?}", me.seen);
    }

    #[test]
    fn what_the_installer_asks_can_change_later() {
        let corner = Corner::new("preferences");
        corner.another_program_opens(".stl");
        let mut me = Person::new("block");
        me.app.registration = corner.0.clone();
        me.choose("Preferences");
        assert!(me.find("Tabs").is_some() && me.find("Clear cache").is_some(), "all of it is in view");
        me.choose("File types and Explorer");
        me.choose("Pictures of models in Explorer");
        me.choose("The command skimview");
        me.choose(".step");
        let all = Switches { types: [true, false, false], thumbnails: true, command: true };
        assert_eq!(corner.0.now(), all);
        assert!(me.find("Choose SkimViewer for .stl…").is_none(), "nobody asked for it");
        me.choose(".stl");
        assert!(corner.0.now().types[2] && me.find("Choose SkimViewer for .stl…").is_some());
        me.photo("preferences-windows");
        me.choose(".stl");
        me.choose("The command skimview");
        assert_eq!(corner.0.now(), Switches { command: false, ..all });
        assert!(me.app.error.is_none());
    }

    #[test]
    fn a_newer_version_is_offered_until_somebody_does_not_want_that() {
        const NEWER: &str = "SkimViewer 99.10.0 is available";
        let mut me = Person::new("block");
        no_updater(&mut me.app);
        let tell = |me: &mut Person, check, installed| {
            (me.app.settings.check_for_updates, me.app.notice, me.asked) = (check, Some(Notice::Newer { version: [99, 10, 0], installed, never: false }), None);
            (0..2).for_each(|_| me.sees(Vec::new()));
            assert!(me.find(NEWER).is_some_and(|at| at.x > 650. && at.y > 500.), "{:?}", me.seen);
        };
        // A portable copy has no installer, so it gets the page.
        for (installed, button, asked) in [(true, "Later", None), (true, "Update", None), (false, "Later", None), (false, "Download", Some(Ask::Download))] {
            for never in [false, true] {
                tell(&mut me, true, installed);
                assert!(me.find("Do you want to update now?").is_some() == installed && me.find("Do you want to download it now?").is_some() != installed);
                assert!(me.find("Update").is_some() == installed && me.find("Download").is_some() != installed);
                if never {
                    me.choose("Don't ask again");
                    assert!(me.find(NEWER).is_some());
                }
                me.choose(button);
                assert_eq!((me.find(NEWER), me.app.settings.check_for_updates, me.asked), (None, !never, asked), "{button}");
                assert_eq!(me.seen.iter().any(|(text, _)| text.contains("skimview-update.exe does not start")), button == "Update", "only that button starts the other program");
            }
        }
        // Whoever has switched it off is not asked for that.
        tell(&mut me, false, true);
        assert!(me.find("Don't ask again").is_none());
        // It is not in the way: the model can still be used, and nothing is drawn while it waits.
        me.click(CENTER, PointerButton::Primary);
        assert!(me.app.selection.len() == 1 && me.find(NEWER).is_some());
        me.app.settings.check_for_updates = true;
        me.photo("updates-newer");
        assert_eq!(me.again, std::time::Duration::MAX, "{:?}", me.ctx.repaint_causes());
        tell(&mut me, true, false);
        me.photo("updates-newer-portable");
    }

    #[test]
    fn a_download_can_be_cancelled_until_the_window_closes() {
        let mut me = Person::new("block");
        no_updater(&mut me.app);
        me.app.notice = Some(Notice::Fetching([99, 10, 0], fetch(&mut stand_in("set /p word="), || ()).unwrap()));
        me.photo("updates-fetching");
        assert!(me.find("Downloading SkimViewer 99.10.0…").is_some() && me.find("Don't ask again").is_none(), "{:?}", me.seen);
        me.choose("Cancel");
        assert!(me.app.notice.is_none() && me.asked.is_none() && me.find("Downloading SkimViewer 99.10.0…").is_none());
        me.app.notice = Some(Notice::Closing);
        me.sees(Vec::new());
        assert_eq!(me.asked, Some(Ask::Exit));
    }

    #[test]
    fn without_an_update_it_says_why_and_offers_the_page() {
        let mut me = Person::new("block");
        for (button, asked) in [("Close", None), ("Download", Some(Ask::Download))] {
            me.app.notice = Some(Notice::Failed(BLOCKED));
            me.photo("updates-failed");
            let why = "SkimViewer was not updated, because Windows did not let the installer start.";
            assert!(me.seen.iter().any(|(text, _)| text.replace('\n', " ") == why), "{:?}", me.seen);
            me.choose(button);
            assert_eq!((me.app.notice.is_none(), me.asked), (true, asked));
        }
    }

    #[test]
    fn no_box_about_updates_covers_the_toolbar() {
        let mut me = Person::at(opened("block"), (1920, 1200), 2.); // a window at the first start
        me.app.settings.check_for_updates = true;
        let fetching = Notice::Fetching([99, 10, 0], fetch(&mut stand_in("set /p word="), || ()).unwrap());
        let newer = [true, false].map(|installed| Notice::Newer { version: [99, 10, 0], installed, never: false });
        for notice in newer.into_iter().chain([fetching, Notice::Failed(BLOCKED), Notice::Failed(IN_USE)]) {
            me.app.notice = Some(notice);
            (0..2).for_each(|_| me.sees(Vec::new()));
            let [shown, toolbar] = ["updates", "bottom"].map(|name| me.ctx.memory(|m| m.area_rect(Key::unique(name))).unwrap());
            assert!(shown.left() > toolbar.right(), "{shown} {toolbar} {:?}", me.seen);
        }
    }

    #[test]
    fn a_button_looks_for_a_new_version_at_any_time() {
        let mut me = Person::new("block");
        no_updater(&mut me.app);
        for menu in ["Help", "Preferences"] {
            me.choose(menu);
            me.choose("Check for updates");
            assert!(me.find("Asking GitHub…").is_some() && me.app.asking.is_some(), "{:?}", me.seen);
            assert!(me.find("Mouse and keyboard").is_none() && me.find("Clear cache").is_none(), "the answer comes where the menu was");
            (me.app.asking, me.app.toast) = (None, None);
        }
        let answer = |me: &mut Person, answer| {
            let (sender, answers) = std::sync::mpsc::channel();
            sender.send(answer).unwrap();
            me.app.asking = Some((answers, true));
            me.app.receive();
            (0..2).for_each(|_| me.sees(Vec::new()));
        };
        answer(&mut me, Ok(None));
        assert!(me.find("There is no newer version").is_some() && me.find("Asking GitHub…").is_none(), "{:?}", me.seen);
        answer(&mut me, Ok(Some(([99, 10, 0], true))));
        assert!(me.find("There is no newer version").is_none() && me.find("SkimViewer 99.10.0 is available").is_some(), "{:?}", me.seen);
        // What else there is to say does not hide it.
        me.copies_picture();
        me.sees(Vec::new());
        let [toast, button] = ["Copied view (transparent)", "Update"].map(|text| me.find(text).unwrap());
        assert!(toast.y < button.y - 40., "{toast} {button}");
        assert!(!me.app.settings.check_for_updates, "looking once switches nothing on");
    }

    #[test]
    fn looking_at_every_start_is_switched_in_the_preferences() {
        let mut me = Person::new("block");
        no_updater(&mut me.app);
        me.app.look_at_start();
        for on in [true, false] {
            me.choose("Preferences");
            assert!(me.find("Tabs").is_some() && me.find("File types and Explorer").is_some(), "all of it is in view");
            let [checkbox, button] = ["Automatically check for updates", "Check for updates"].map(|text| me.find(text).unwrap());
            assert!((checkbox.y - button.y).abs() < 3. && button.x > checkbox.x, "beside each other");
            me.choose("Automatically check for updates");
            assert!(me.app.settings.check_for_updates == on && me.app.asking.is_none(), "it counts from the next start on");
            me.app.look_at_start();
            assert!(me.app.asking.is_none());
            me.key(K::Escape, Modifiers::NONE);
        }
    }

    #[test]
    fn the_file_menu() {
        let mut me = Person::new("nested_assembly_colors");
        me.choose("File");
        for name in ["Open…", "Open recent", "Previous tab", "Next tab", "Close tab", "Reload", "Export", "Show in Explorer", "Exit"] {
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

    impl Person {
        fn copies_text(&mut self) -> Option<String> {
            self.copied = None;
            self.sees(vec![Event::Copy]);
            self.sees(Vec::new());
            self.copied.take().map(|c| if let egui::OutputCommand::CopyText(text) = c { text } else { panic!("not a text") })
        }

        fn copies_picture(&mut self) -> Arc<ColorImage> {
            self.copied = None;
            self.key(K::C, Modifiers::COMMAND | Modifiers::CTRL | Modifiers::SHIFT);
            let Some(egui::OutputCommand::CopyImage(image)) = self.copied.take() else { panic!("no picture") };
            assert_eq!(image.resolution(), [self.app.place[2] as usize, self.app.place[3] as usize]);
            image.into()
        }
    }

    #[test]
    fn a_click_on_a_value_selects_it_to_be_copied() {
        let mut me = Person::new("block");
        me.click(CENTER, PointerButton::Primary);
        assert_eq!(me.copies_text(), None);
        let (area, at) = me.value("Area");
        me.click(at, PointerButton::Primary);
        assert_eq!(me.copies_text(), Some(area.clone()));
        // Also beside the letters, and on the name.
        for at in [at + vec2(60., 0.), me.find("Kind").unwrap()] {
            me.click(at, PointerButton::Primary);
            let copied = me.copies_text();
            assert_eq!(copied, Some(if at.y == me.find("Kind").unwrap().y { me.value("Kind").0 } else { area.clone() }));
        }
        // All of it, although the sidebar shows less.
        me.choose("Metadata");
        let system = me.app.document.as_ref().unwrap().model.structure.file.system.clone();
        me.click(me.value("System").1, PointerButton::Primary);
        assert_eq!(me.copies_text(), Some(system));
        me.click(CENTER, PointerButton::Primary);
        assert_eq!(me.copies_text(), None, "a click elsewhere ends it");
        // Another file has other values. The second click on the face has selected the body.
        me.click(me.value("X size").1, PointerButton::Primary);
        assert!(me.copies_text().is_some());
        let before = std::mem::replace(&mut me.app, opened("cylinder"));
        me.sees(Vec::new());
        assert_eq!(me.copies_text(), None, "it is no longer on the screen");
        me.app = before;
        (0..2).for_each(|_| me.sees(Vec::new())); // the table finds its height
        // A part of it, by dragging.
        let (size, at) = me.value("X size");
        me.drag(at - vec2(8., 0.), at + vec2(8., 0.), PointerButton::Primary);
        assert!(me.copies_text().is_some_and(|part| size.contains(&part) && part.len() < size.len()));
    }

    #[test]
    fn the_picture_can_be_copied_whatever_has_the_keyboard() {
        let mut me = Person::new("block");
        me.app.display.floor = true;
        me.draws();
        let before = me.renderer.image().unwrap().rgba;
        let plain = me.copies_picture();
        assert_eq!(me.renderer.image().unwrap().rgba, before, "the window shows something else");
        let [width, height] = plain.resolution();
        let clear = plain.pixels().iter().filter(|p| p.a() == 0).count();
        let solid = plain.pixels().iter().filter(|p| p.a() == 255).count();
        assert!(clear > width * height / 4 && solid > width * height / 10 && plain.pixels()[0].a() == 0, "{clear} clear and {solid} solid of {width} x {height}");
        assert!(clear + solid > width * height * 98 / 100, "the grid is in it");

        // What is selected and what is under the mouse belong to the window, not to the part.
        me.click(CENTER, PointerButton::Primary);
        assert!(!me.app.selection.is_empty() && me.app.hovered.is_some());
        assert!(me.copies_picture() == plain, "the selection is in it");
        assert!(!me.app.selection.is_empty() && !me.app.document.as_ref().unwrap().scene.show().highlighted.is_empty());
        me.click(me.value("Area").1, PointerButton::Primary);
        assert!(me.copies_picture() == plain, "not with text selected");
        me.key(K::F1, Modifiers::NONE);
        assert!(me.copies_picture() == plain, "not while a dialog is open");
        me.key(K::Escape, Modifiers::NONE);
        me.choose("Views");
        assert!(me.copies_picture() == plain, "not while a menu is open");
    }

    #[test]
    fn the_background_can_be_copied_too() {
        let mut me = Person::new("block");
        me.app.display.floor = true;
        me.choose("Preferences");
        me.choose("With the background");
        me.key(K::Escape, Modifiers::NONE);
        let whole = me.copies_picture();
        assert!(whole.pixels().iter().all(|p| p.a() == 255) && whole.pixels()[0] == me.app.theme.viewport);
        me.app.display.floor = false;
        assert!(me.copies_picture() != whole, "the grid is missing");
        me.cuts();
        me.sees(Vec::new());
        me.click(me.value("Offset").1, PointerButton::Primary);
        assert!(me.ctx.egui_wants_keyboard_input());
        me.copies_picture();
        me.copied = None;
        me.key(K::Escape, Modifiers::NONE);
        me.choose("File");
        me.choose("Copy picture");
        assert!(matches!(me.copied, Some(egui::OutputCommand::CopyImage(_))));
    }

    #[test]
    fn a_second_click_selects_the_body() {
        let mut me = Person::new("block");
        me.click(CENTER, PointerButton::Primary);
        let [face @ Id::Face(body, _)] = me.app.selection[..] else { panic!("{:?}", me.app.selection) };
        for expected in [Id::Body(body), face, Id::Body(body)] {
            me.click(CENTER, PointerButton::Primary);
            assert_eq!(me.app.selection, [expected]);
        }
        me.choose("Measure");
        me.click(CENTER, PointerButton::Primary);
        assert!(!me.app.measurement.items.iter().any(|item| matches!(item, Item::Whole(Id::Body(_)))));
    }

    #[test]
    fn every_icon_says_its_name_under_the_mouse() {
        let mut me = Person::new("nested_assembly_colors");
        let mut missing = Vec::new();
        for opened in ["", "Section", "Views", "Display"] {
            if !opened.is_empty() {
                me.choose(opened);
            }
            for name in ["Views", "Section", "Display", "Select", "Other tools", "Measure", "Hide sidebar", "Expand all", "Collapse all"] {
                let Some(at) = me.find(name) else { panic!("no {name}") };
                me.sees(vec![Event::PointerMoved(pos2(600., 5.))]); // away from everything
                me.sees(vec![Event::PointerMoved(at)]);
                me.time += 1.; // names only show after a moment
                (0..3).for_each(|_| me.sees(Vec::new()));
                if me.seen.iter().filter(|(text, _)| text.starts_with(name)).count() < 2 {
                    missing.push(format!("{name} after {opened:?}"));
                }
            }
        }
        assert!(missing.is_empty(), "{missing:?}");
    }

    #[test]
    fn what_the_buttons_open_is_in_a_box_of_its_own_below_them() {
        let mut me = Person::new("block");
        me.app.display.keep_cube = true;
        for (button, name) in [("Views", "views"), ("Section", "section"), ("Display", "display")] {
            me.choose(button);
            me.sees(Vec::new());
            let area = |name: &str| me.ctx.memory(|m| m.area_rect(Key::unique(name)));
            let [bar, opened] = ["view buttons", name].map(|name| area(name).unwrap_or_else(|| panic!("no {name}")));
            assert_eq!([opened.right() - bar.right(), opened.top() - bar.bottom()].map(f32::round), [0., 4.], "{button}: {opened:?} below {bar:?}");
            // The cube that stays in view goes out of the way, or is the one in the box.
            if name != "views" {
                assert_eq!((area("cube").unwrap().top() - opened.bottom()).round(), 4., "{button}");
            }
            me.choose(button);
            me.sees(Vec::new());
        }
    }

    #[test]
    fn the_tree_can_be_opened_and_closed_at_once() {
        let mut me = Person::new("nested_assembly_colors");
        let rows = |me: &Person| me.app.document.as_ref().unwrap().rows().len();
        let all = rows(&me);
        me.choose("Collapse all");
        let few = rows(&me);
        assert!(few > 1 && few < all, "{few} of {all}");
        me.choose("Expand all");
        assert_eq!(rows(&me), all);
        assert!(Person::new("block").find("Expand all").is_none(), "there is nothing to expand");
    }

    /// The names of the bodies and groups in the list, from top to bottom.
    fn listed(me: &Person) -> Vec<String> {
        let document = me.app.document.as_ref().unwrap();
        let names = document.rows().into_iter().map(|node| one_line(name_of(&document.model.structure, node)));
        names.filter(|name| me.find(name).is_some()).collect()
    }

    #[test]
    fn bodies_are_searched_by_name() {
        assert!(Person::at(opened_tree(10), (1000, 700), 1.).find("Search bodies").is_none(), "so few need no search");
        let mut me = Person::at(opened_tree(11), (1000, 700), 1.);
        me.app.document.as_mut().unwrap().fold_all(true);
        me.sees(Vec::new());
        assert_eq!(listed(&me), ["Machine", "Frame", "Wheels"]);
        me.app.touched = false;
        let (camera, display) = (me.app.camera, me.app.display);
        me.choose("Search bodies");
        me.key(K::Tab, Modifiers::NONE);
        me.key(K::Tab, Modifiers::SHIFT);
        for (key, text) in [(K::F, "\u{e4}"), (K::Num4, "r"), (K::M, "m"), (K::T, "E")] {
            me.sees(vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: if key == K::T { Modifiers::SHIFT } else { Modifiers::NONE } }, Event::Text(text.into())]);
        }
        // Already in the picture with the last letter, and nothing has to happen for it.
        assert_eq!(listed(&me), ["Machine", "Frame", "\u{c4}rmel", "Hex BOLT", "Stra\u{df}e Links"]);
        assert!(me.app.camera == camera && !me.app.touched && me.app.display == display && me.app.tool == Tool::Select, "a letter was a shortcut");

        // A group does what its row says, with all that is in it.
        me.choose("\u{c4}rmel");
        assert_eq!(me.app.selection, [Id::Body(0), Id::Body(1)]);
        // A click on the model selects also what the list leaves out, and nothing moves.
        me.app.select(vec![Id::Body(5)]);
        me.app.show_in_tree(Id::Body(5));
        me.sees(Vec::new());
        assert_eq!((listed(&me).len(), me.app.search.as_str()), (5, "\u{e4}rmE"));

        // The keyboard is somewhere else now. Esc empties the field before it leaves the tool, and that before it closes the window.
        me.app.use_tool(Tool::Measure);
        me.key(K::Escape, Modifiers::NONE);
        assert_eq!((me.app.search.as_str(), me.app.tool, me.asked), ("", Tool::Measure, None));
        assert_eq!(listed(&me), ["Machine", "Frame", "Wheels"], "folded as before");
        me.choose("Search bodies");
        me.sees(vec![Event::Text("x7".into())]);
        assert!(listed(&me).is_empty() && me.find("No body has this name").is_some(), "{:?}", me.seen);
        me.key(K::Escape, Modifiers::NONE);
        assert_eq!((me.app.search.as_str(), me.app.tool, me.asked), ("", Tool::Measure, None), "with the keyboard in the field");
        assert_eq!(listed(&me), ["Machine", "Frame", "Wheels"]);
        me.key(K::Escape, Modifiers::NONE);
        assert_eq!((me.app.tool, me.asked), (Tool::Select, None));
        // What nobody can see is not in the way.
        me.app.search = "x7".into();
        me.sees(Vec::new());
        me.app.sidebar = false;
        me.sees(Vec::new());
        me.key(K::Escape, Modifiers::NONE);
        assert_eq!(me.asked, Some(Ask::Exit));
    }

    #[test]
    fn typing_goes_on_while_the_file_arrives() {
        let mut me = Person::at(opened_tree(11), (1000, 700), 1.);
        let model = me.app.document.as_ref().unwrap().model.clone();
        me.choose("Search bodies");
        me.sees(vec![Event::Text("b".into())]);
        // Somebody has saved the file again.
        let file = opening(&mut me.app, "tree");
        file.send(Ok(skimview_core::load::Event::Structure(model.structure.clone()))).unwrap();
        until(&mut me.app, |a| !a.document.as_ref().unwrap().complete);
        me.sees(vec![Event::Text("o".into())]);
        assert_eq!(listed(&me).len(), 4);
        file.send(Ok(skimview_core::load::Event::Body(model.geometry[0].clone().unwrap()))).unwrap();
        until(&mut me.app, |a| a.document.as_ref().unwrap().finished() == 1);
        me.sees(vec![Event::Text("l".into())]);
        file.send(Err(Ok(model))).unwrap();
        until(&mut me.app, |a| a.loading.is_none());
        me.sees(vec![Event::Text("t".into())]);
        assert_eq!((me.app.search.as_str(), listed(&me).len()), ("bolt", 4));
        assert!(me.ctx.egui_wants_keyboard_input());
    }

    #[test]
    fn each_tab_has_a_search_of_its_own() {
        let mut me = Person::at(opened_tree(11), (1000, 700), 1.);
        me.choose("Search bodies");
        me.sees(vec![Event::Text("bolt".into())]);
        beside(&mut me.app, "block");
        me.sees(Vec::new());
        assert!(me.find("Search bodies").is_none() && me.app.search.is_empty());
        // The keyboard was in a field that is not there any more.
        me.app.touched = true;
        me.key(K::F, Modifiers::NONE);
        assert!(!me.app.touched, "the key was lost");
        me.app.go(0);
        me.sees(Vec::new());
        assert_eq!((me.app.search.as_str(), listed(&me).len()), ("bolt", 4));
    }

    #[test]
    fn tabs_by_mouse_and_keyboard() {
        let ctrl = Modifiers::COMMAND | Modifiers::CTRL;
        let mut me = Person::new("block");
        for name in ["cylinder", "torus", "cone"] {
            beside(&mut me.app, name);
        }
        me.sees(Vec::new());
        let shown = |me: &Person| me.app.document.as_ref().unwrap().path.to_str().unwrap().to_string();
        let order = |me: &Person| me.app.tabs.iter().map(|t| t.path.to_str().unwrap()).collect::<Vec<_>>().join(" ");
        let at = |me: &Person, name: &str| me.seen.iter().find(|(text, at)| text == name && at.y < 70.).unwrap().1; // not in the tree
        for (key, held, wanted) in [(K::ArrowRight, Modifiers::NONE, "cone"), (K::ArrowRight, ctrl, "block"), (K::ArrowRight, ctrl, "cylinder"), (K::ArrowLeft, ctrl, "block"), (K::ArrowLeft, ctrl, "cone")] {
            me.key(key, held);
            assert_eq!(shown(&me), wanted, "after {key:?}");
        }
        me.click(at(&me, "torus"), PointerButton::Primary);
        assert_eq!((shown(&me).as_str(), order(&me).as_str()), ("torus", "block cylinder torus cone"));
        let (from, to) = (at(&me, "cone"), at(&me, "block"));
        me.drag(from, to, PointerButton::Primary);
        assert_eq!((shown(&me).as_str(), order(&me).as_str()), ("torus", "cone block cylinder torus"));
        me.sees(Vec::new());
        me.click(at(&me, "block"), PointerButton::Middle);
        me.sees(Vec::new());
        me.click(me.find("Close cylinder").unwrap(), PointerButton::Primary);
        assert_eq!((shown(&me).as_str(), order(&me).as_str()), ("torus", "cone torus"));
        me.sees(Vec::new());
        me.choose("Open more files");
        assert_eq!(me.asked.take(), Some(Ask::ChooseFile));
        me.key(K::Escape, Modifiers::NONE);
        assert_eq!((me.asked, order(&me).as_str(), shown(&me).as_str()), (None, "cone", "cone"), "Esc closes the tab, if there is another one");
        me.key(K::Escape, Modifiers::NONE);
        assert_eq!(me.asked.take(), Some(Ask::Exit));
        me.key(K::W, ctrl);
        assert!(me.app.tabs.is_empty() && me.asked.is_none());
        me.sees(Vec::new());
        assert!(me.find("Drop a STEP or STL file here").is_some());
    }

    #[test]
    fn library_mode_asks_before_it_closes_tabs() {
        let mut me = Person::new("block");
        for name in ["cylinder", "torus", "cone"] {
            beside(&mut me.app, name);
        }
        me.app.go(1);
        me.app.cut(me.app.new_section());
        let (section, model) = (me.app.section, me.app.place);
        let library = |me: &mut Person| {
            me.choose("Preferences");
            me.choose("Library");
        };
        library(&mut me);
        assert!(!me.app.settings.library && me.app.tabs.len() == 4, "it only asks");
        assert!(me.seen.iter().any(|(text, _)| text.contains("closes the other 3 tabs")), "{:?}", me.seen);
        me.choose("Cancel");
        assert!(!me.app.settings.library && me.app.tabs.len() == 4 && me.app.dialog.is_none());
        library(&mut me);
        me.key(K::Enter, Modifiers::NONE);
        assert!(!me.app.settings.library && me.app.tabs.len() == 4 && me.app.dialog.is_none(), "Enter closes no tabs by accident");
        library(&mut me);
        me.choose("Close the other tabs");
        let shown = |me: &Person| me.app.document.as_ref().unwrap().path.to_str().unwrap().to_string();
        assert_eq!((me.app.settings.library, me.app.tabs.len(), me.app.tab, shown(&me).as_str(), me.app.section), (true, 1, 0, "cylinder", section), "the one that is shown stays, as it is");
        me.sees(Vec::new());
        assert!(me.app.dialog.is_none() && me.app.place[1] < model[1] && me.find("Open more files").is_none(), "the strip is still there");
        me.choose("File");
        assert!(me.find("Next file").is_some() && me.find("Next tab").is_none() && me.find("Close tab").is_none(), "{:?}", me.seen);
        me.key(K::Escape, Modifiers::NONE);
        me.key(K::W, Modifiers::COMMAND | Modifiers::CTRL);
        assert_eq!(me.app.tabs.len(), 1);
        // Back, and with a single tab there is nothing to ask.
        me.choose("Preferences");
        me.choose("Tabs");
        assert!(!me.app.settings.library && me.find("Open more files").is_some());
        me.choose("Library");
        assert!(me.app.settings.library && me.app.dialog.is_none());
        me.key(K::Escape, Modifiers::NONE);
        me.app.open(vec!["a.step".into(), "b.step".into()]);
        (0..2).for_each(|_| me.sees(Vec::new())); // a new box shows one frame later
        assert!(me.app.tabs.len() == 1 && me.seen.iter().any(|(text, _)| text.starts_with("Only the first file")), "{:?}", me.seen);
    }

    /// As many as anybody wants. They get narrower, and then the strip scrolls to the one that is shown.
    #[test]
    fn the_shown_tab_is_always_in_view() {
        let mut me = Person::new("block");
        let model = me.app.place;
        (0..40).for_each(|i| _ = me.app.add_tab(format!("file {i}.stl").into()));
        for step in [-1, 1, 20] {
            me.app.go_beside(step);
            (0..20).for_each(|_| me.sees(Vec::new())); // it slides there
            let name = me.app.tabs[me.app.tab].path.to_string_lossy().into_owned();
            let seen = me.seen.iter().find(|(text, at)| *text == name && at.y < 70.);
            assert!(seen.is_some_and(|(_, at)| at.x > 0. && at.x < 960.), "{name} is at {seen:?}");
        }
        // Nothing has moved: the sidebar is as wide as before, and the strip as high as with one tab. The plus is on the same line.
        let tab = |me: &Person| me.seen.iter().find(|(text, at)| text.starts_with("file") && at.y < 70. && at.x > 300.).unwrap().clone();
        let (name, before) = tab(&me);
        assert_eq!(me.app.place, model);
        assert!((me.find("Open more files").unwrap().y - before.y).abs() < 1., "{:?} and {before:?}", me.find("Open more files"));
        // The wheel goes through them.
        me.sees(vec![Event::PointerMoved(before), Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0., -40.), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Unknown, modifiers: Modifiers::NONE }]);
        (0..20).for_each(|_| me.sees(Vec::new()));
        let after = me.seen.iter().find(|(text, at)| *text == name && at.y < 70.).unwrap().1;
        assert!(after.x < before.x - 20., "{before:?} and {after:?}");
    }

    #[test]
    fn esc_in_a_field_or_on_a_button_only_leaves_that() {
        let mut me = Person::new("block");
        me.cuts();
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
    fn a_menu_closes_when_something_else_is_clicked() {
        let mut me = Person::new("block");
        me.choose("Views");
        me.cuts();
        assert!(me.find("Home").is_none() && me.app.section.is_some(), "Section leaves Views open");
        me.choose("Views");
        me.choose("Display");
        assert!(me.find("Home").is_none() && me.find("Floor grid").is_some(), "Display leaves Views open");
        me.choose("Measure");
        assert!(me.find("Floor grid").is_none() && me.app.tool == Tool::Measure, "Measure leaves Display open");
    }

    #[test]
    fn no_window_covers_another() {
        let mut me = Person::new("block");
        me.cuts();
        assert!(me.find("Offset").is_some());
        for (menu, inside) in [("Views", "Home"), ("Display", "Floor grid")] {
            me.choose(menu);
            assert!(me.find(inside).is_some() && me.find("Offset").is_none() && me.app.section.is_some(), "{menu} covers the section's window");
            me.choose(menu);
            me.sees(Vec::new());
            assert!(me.find(inside).is_none() && me.find("Offset").is_some(), "{:?}", me.seen);
        }
    }

    #[test]
    fn shift_and_an_arrow_go_to_the_next_view() {
        let mut me = Person::new("block");
        me.app.look(Camera::named("front").unwrap());
        me.sees(Vec::new());
        for (key, around, elevation) in [(K::ArrowRight, 45., 0.), (K::ArrowUp, 45., 35.264_389_682_754_654), (K::ArrowUp, 0., 90.), (K::ArrowDown, 0., 45.), (K::ArrowLeft, 315., 35.264_389_682_754_654)] {
            me.key(key, Modifiers::SHIFT);
            assert!(me.app.camera.axes.abs_diff_eq(Camera::angles(around, elevation).axes, 1e-9), "{key:?} did not go to {around} {elevation}");
            assert!(me.app.loading.is_none(), "that is for the arrows without Shift");
        }
    }

    #[test]
    fn the_camera_glides_or_snaps() {
        let mut me = Person::new("block");
        me.app.look(Camera::named("front").unwrap());
        me.sees(Vec::new());
        me.key(K::ArrowRight, Modifiers::SHIFT);
        let snapped = me.app.camera;
        me.key(K::ArrowLeft, Modifiers::SHIFT);
        me.choose("Preferences");
        me.choose("Glide");
        me.key(K::Escape, Modifiers::NONE);
        let around = |me: &Person| me.app.camera.direction().0;
        let mut angles = vec![around(&me)];
        me.sees(vec![Event::Key { key: K::ArrowRight, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::SHIFT }]);
        for _ in 0..12 {
            assert!(me.app.gliding.is_none() || me.again == std::time::Duration::ZERO, "it stops on the way");
            me.sees(Vec::new());
            angles.push(around(&me));
        }
        let steps: Vec<f64> = angles.windows(2).map(|a| a[1] - a[0]).filter(|step| *step > 0.).collect();
        let (first, last, most) = (steps[0], steps[steps.len() - 1], steps.iter().copied().fold(0., f64::max));
        assert!(steps.len() >= 6 && most > 2. * first && most > 2. * last, "it does not get faster and slower: {steps:?}");
        assert!(me.app.camera == snapped && me.app.gliding.is_none(), "it ends elsewhere: {:?} {snapped:?}", me.app.camera);
        // Two at once add up, and moving the mouse takes over.
        me.key(K::ArrowRight, Modifiers::SHIFT);
        me.key(K::ArrowRight, Modifiers::SHIFT);
        (0..12).for_each(|_| me.sees(Vec::new()));
        assert!((around(&me) - 135.).abs() < 1e-9, "{}", around(&me));
        // Fitting on the way does not stop it half way.
        me.key(K::ArrowLeft, Modifiers::SHIFT);
        me.key(K::F, Modifiers::NONE);
        (0..12).for_each(|_| me.sees(Vec::new()));
        assert!((around(&me) - 90.).abs() < 1e-9, "{}", around(&me));
        me.key(K::Num4, Modifiers::NONE);
        me.drag(CENTER, CENTER + vec2(60., 0.), PointerButton::Primary);
        let there = me.app.camera;
        (0..12).for_each(|_| me.sees(Vec::new()));
        assert!(me.app.camera == there && me.app.gliding.is_none());
    }

    /// With the metadata open there was no room for the bodies, and no way to get there.
    #[test]
    fn the_whole_sidebar_scrolls() {
        let mut me = Person::at(opened("nested_assembly_colors"), (1000, 420), 1.);
        me.choose("Metadata");
        let before = me.find("Metadata").unwrap();
        let last = |me: &Person| me.seen.iter().filter(|(text, _)| text == "pin right").count();
        assert_eq!(last(&me), 0, "there would be nothing to scroll for");
        for _ in 0..20 {
            me.sees(vec![Event::PointerMoved(before), Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0., -40.), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Unknown, modifiers: Modifiers::NONE }]);
        }
        assert!(last(&me) > 0 && me.find("Metadata").is_none(), "{:?}", me.seen);
        // What is selected can always be seen, and a click on the model brings its row into view.
        assert!(me.find("Nothing is selected").is_some());
        me.app.show_in_tree(Id::Body(0));
        (0..2).for_each(|_| me.sees(Vec::new()));
        assert!(me.find("straight").is_some() || me.find("bracket 1").is_some(), "{:?}", me.seen);
    }

    /// The names of the bodies and the values of the metadata each by themselves. Everything else stays where it is.
    #[test]
    fn long_names_scroll_sideways() {
        let mut app = opened("nested_assembly_colors");
        let structure = &mut app.document.as_mut().unwrap().model.structure;
        let (name, author) = ("a very long name of a part ".repeat(6), "a very long name of a person ".repeat(6));
        structure.nodes.last_mut().unwrap().name = name.clone();
        structure.file.author = author.clone();
        let mut me = Person::at(app, (1000, 900), 1.);
        me.choose("Metadata");
        let place = |me: &Person, text: &str| me.find(text).unwrap_or_else(|| panic!("no {text} in {:?}", me.seen));
        let wheel = |me: &mut Person, at: Pos2, delta: egui::Vec2, held: Modifiers| {
            me.hold(held);
            me.sees(vec![Event::PointerMoved(at), Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta, phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Unknown, modifiers: held }]);
            (0..20).for_each(|_| me.sees(Vec::new()));
            me.hold(Modifiers::NONE);
        };
        let still = ["Metadata", "Author", "Schema", "Collapse all", "Bodies (4)"];
        let count = me.app.document.as_ref().unwrap().scene.instances.len();
        let still = still.map(|text| if text.starts_with("Bodies") { format!("Bodies ({count})") } else { text.into() });
        let before = still.clone().map(|text| place(&me, &text));
        for (text, other) in [(&name, &author), (&author, &name)] {
            let (start, beside) = (place(&me, text), place(&me, other));
            let row = pos2(200., start.y);
            wheel(&mut me, row, vec2(-30., 0.), Modifiers::NONE);
            let first = place(&me, text);
            wheel(&mut me, row, vec2(0., -30.), Modifiers::SHIFT);
            let second = place(&me, text);
            assert!((first.x - second.x - 30.).abs() < 1., "with Shift, the wheel does the same: {first} {second}");
            wheel(&mut me, row, vec2(-3600., 0.), Modifiers::NONE);
            let font = egui::TextStyle::Body.resolve(&me.ctx.global_style());
            let half = me.ctx.fonts_mut(|f| f.layout_no_wrap(text.clone(), font, egui::Color32::PLACEHOLDER).size().x) / 2.;
            let end = place(&me, text).x + half;
            assert!((200. ..270.).contains(&end), "the end of the name is at {end}");
            assert_eq!((place(&me, other), still.clone().map(|text| place(&me, &text))), (beside, before), "only this one moves");
            wheel(&mut me, row, vec2(3600., 0.), Modifiers::NONE);
            assert_eq!(place(&me, text), start);
        }
    }

    #[test]
    fn a_double_click_in_the_list_zooms_in_on_the_body() {
        let mut me = Person::new("nested_assembly_colors");
        me.sees(Vec::new());
        let at = me.find("pin right").unwrap(); // later also in the table of what is selected
        let twice = |me: &mut Person| {
            for down in [true, false, true, false] {
                me.press(at, PointerButton::Primary, down);
            }
            (0..15).for_each(|_| me.sees(Vec::new()));
        };
        /// How much of the 3D view the selection takes, in the direction where it is larger.
        fn share(me: &Person) -> f64 {
            let [_, _, width, height] = me.app.place;
            let points = me.app.document.as_ref().unwrap().scene.points(&me.app.selection);
            let (low, high) = extent(points.into_iter().map(|p| me.app.camera.pixel(p, width, height).extend(0.))).unwrap();
            assert!(low.min_element() >= 0. && high.x <= f64::from(width) && high.y <= f64::from(height), "it is cut off: {low} {high}");
            ((high.x - low.x) / f64::from(width)).max((high.y - low.y) / f64::from(height))
        }
        let whole = me.app.camera;
        me.click(at, PointerButton::Primary);
        assert!(me.app.camera == whole && me.app.selection.len() == 1 && share(&me) < 0.6, "one click only selects: {}", share(&me));
        (0..10).for_each(|_| me.sees(Vec::new()));
        twice(&mut me);
        assert_eq!((me.app.selection.len(), me.app.camera.axes), (1, whole.axes));
        assert!(share(&me) > 0.7 && me.app.camera.height < whole.height, "{}", share(&me));
        me.key(K::F, Modifiers::NONE);
        (0..15).for_each(|_| me.sees(Vec::new()));
        assert_eq!(me.app.camera, whole);
        // At once, if that is preferred.
        me.app.settings.snap = true;
        twice(&mut me);
        assert!(share(&me) > 0.7 && me.app.gliding.is_none());
    }

    /// It lay on top of the right half of "Collapse all".
    #[test]
    fn the_scroll_bar_covers_nothing() {
        let mut app = opened("nested_assembly_colors");
        // Too wide as well. That bar belongs to the list, which starts below what is in view here.
        app.document.as_mut().unwrap().model.structure.nodes.iter_mut().for_each(|n| n.name = "a very long name of a part ".repeat(6));
        let mut me = Person::at(app, (1000, 464), 1.);
        me.choose("Metadata");
        let rows = |me: &Person| me.app.document.as_ref().unwrap().rows().len();
        let all = rows(&me);
        let button = me.find("Collapse all").unwrap();
        for at in [button + vec2(-9., 0.), button, button + vec2(9., 0.), button + vec2(0., 8.)] {
            // It grows when the mouse is there.
            (0..3).for_each(|_| me.sees(vec![Event::PointerMoved(at)]));
            me.click(at, PointerButton::Primary);
            assert!(rows(&me) < all, "a click at {at}, the button is at {button}");
            me.app.document.as_mut().unwrap().fold_all(false);
            me.sees(Vec::new());
        }
    }

    #[test]
    fn the_metadata_says_whether_a_file_is_secret_and_approved() {
        let mut app = opened("block");
        let file = &mut app.document.as_mut().unwrap().model.structure.file;
        file.stated = [("security classification", "confidential"), ("approval", "not_yet_approved"), ("revision", "D"), ("creation date", "2008-01-30"), ("modeling accuracy", "0.005 mm")]
            .map(|(name, value)| Stated { name: name.into(), value: value.into(), ..Default::default() }).into();
        let mut me = Person::at(app, (1000, 900), 1.);
        me.choose("Metadata");
        for (name, value) in [("Security", "confidential"), ("Approval", "not yet approved"), ("Revision", "D"), ("Design date", "2008-01-30"), ("Accuracy", "0.005 mm")] {
            assert_eq!(me.value(name).0, value);
        }
        // Without them, there are no empty rows.
        me.app.document.as_mut().unwrap().model.structure.file.stated.clear();
        me.sees(Vec::new());
        assert!(me.find("Security").is_none() && me.find("Accuracy").is_none() && me.find("Units").is_some());
    }

    #[test]
    fn a_name_with_a_line_break_stays_on_one_line() {
        let mut app = opened("block");
        let structure = &mut app.document.as_mut().unwrap().model.structure;
        structure.nodes.iter_mut().for_each(|n| n.name = "Plate\nLeft".into());
        structure.file.author = "one\ntwo".into();
        let mut me = Person::at(app, (1000, 700), 1.);
        me.choose("Metadata");
        assert!(me.find("Plate Left").is_some() && me.find("one two").is_some(), "{:?}", me.seen);
    }

    #[test]
    fn long_metadata_stays_on_one_line() {
        let mut app = opened("block");
        let file = &mut app.document.as_mut().unwrap().model.structure.file;
        (file.name, file.author) = ("a name that is far too long for the narrow sidebar of this window ".repeat(4), "somebody".into());
        let mut me = Person::at(app, (1000, 700), 1.);
        me.choose("Metadata");
        assert!((me.find("Author").unwrap().y - me.find("Schema").unwrap().y).abs() < 60., "{:?}", me.seen);
        assert!((me.find("STEP version").unwrap().y - me.find("Name").unwrap().y).abs() < 30., "{:?}", me.seen);
    }

    #[test]
    fn what_a_click_would_take_lights_up() {
        let mut me = Person::new("block");
        let (low, high) = extent(me.app.document.as_ref().unwrap().scene.points(&[])).unwrap();
        let hover = |me: &mut Person, p: Pos2| (0..2).for_each(|_| me.sees(vec![Event::PointerMoved(p)]));
        let front = dvec3((low.x + high.x) / 2., low.y, (low.z + high.z) / 2.);
        let (middle, side, corner) = (at(&me, front), at(&me, dvec3(low.x, low.y, low.z + 8.)), at(&me, dvec3(low.x, low.y, low.z)));
        hover(&mut me, middle);
        assert!(matches!(me.app.hovered, Some(Id::Face(..))) && me.app.view().hovered == me.app.hovered, "{:?}", me.app.hovered);
        hover(&mut me, side);
        assert!(matches!(me.app.hovered, Some(Id::Edge(..))), "{:?}", me.app.hovered);
        assert_eq!(me.app.selection, [], "only a click selects");
        hover(&mut me, pos2(300., 60.));
        assert_eq!(me.app.hovered, None, "beside the model");
        // Not while the model is turned.
        me.press(middle, PointerButton::Primary, true);
        hover(&mut me, middle + vec2(20., 0.));
        assert_eq!(me.app.hovered, None);
        me.press(middle + vec2(20., 0.), PointerButton::Primary, false);
        me.app.home();
        me.sees(Vec::new());

        me.key(K::M, Modifiers::NONE);
        for (spot, wanted) in [(middle, "a face"), (side, "an edge"), (corner, "a corner")] {
            hover(&mut me, spot);
            let (hovered, aimed) = (me.app.hovered, me.app.aimed);
            me.click(spot, PointerButton::Primary);
            assert_eq!(me.app.measurement.items.last().copied(), aimed, "a click takes something else than {wanted}");
            assert!(matches!((wanted, hovered, aimed), ("a face", Some(Id::Face(..)), _) | ("an edge", Some(Id::Edge(..)), _) | ("a corner", _, Some(Item::Spot(..)))), "{wanted}: {hovered:?} {aimed:?}");
            me.app.measure(Vec::new());
        }
        me.hold(Modifiers::SHIFT);
        hover(&mut me, middle);
        assert!(matches!((me.app.hovered, me.app.aimed), (Some(Id::Face(..)), Some(Item::Point(..)))), "{:?}", me.app.aimed);

        // After zooming, by itself.
        me.sees(vec![Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0., 8.), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Unknown, modifiers: Modifiers::NONE }]);
        assert!(me.app.aimed.is_none() && me.again <= std::time::Duration::from_millis(60), "{:?}", me.again);
        for _ in 0..30 {
            me.sees(Vec::new());
        }
        assert!(me.app.aimed.is_some());

        // As in a file with a million triangles: only when the mouse rests, and then by itself.
        me.app.slow = true;
        me.sees(vec![Event::PointerMoved(middle + vec2(3., 0.))]);
        assert!(me.app.aimed.is_none() && me.again <= std::time::Duration::from_millis(60), "{:?}", me.again);
        me.sees(Vec::new());
        assert!(me.app.aimed.is_some());
    }

    #[test]
    fn the_section_shows_its_plane_and_can_be_looked_at_straight() {
        let mut me = Person::new("nested_boxes");
        me.cuts();
        me.sees(Vec::new());
        for (turn, tilt) in [("30", "40"), ("0", "90"), ("200", "0"), ("0", "-90")] {
            me.types("Tilt", tilt);
            me.types("Turn", turn);
            me.choose("Look straight at the cut");
            let (section, axes) = (me.app.section.unwrap(), me.app.camera.axes);
            assert!(section.normal().distance(axes.z_axis) < 1e-9 && axes.y_axis.z > -1e-9, "{turn} {tilt}: {axes}");
            // The plane reaches past the model on all sides.
            let sheet = sheet(&me.app, &section).unwrap();
            assert!(sheet.iter().all(|p| section.above(*p).abs() < 1e-9));
            let (left, right) = (sheet[1] - sheet[0], sheet[3] - sheet[0]);
            for p in me.app.document.as_ref().unwrap().scene.points(&[]) {
                let p = p - sheet[0];
                assert!((0. ..left.length_squared()).contains(&p.dot(left)) && (0. ..right.length_squared()).contains(&p.dot(right)), "{turn} {tilt}: {p}");
            }
        }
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

    /// Beside what is measured, and the same numbers in the table.
    #[test]
    fn sizes_are_written_on_the_model() {
        let written = |me: &Person, text: &str| me.seen.iter().any(|(t, at)| t == text && at.x > me.app.place[0] as f32 + 215.); // not in the table
        let mut me = Person::new("block"); // 10 x 20 x 30 mm around the origin
        me.choose("Measure");
        me.app.look(Camera::named("right").unwrap());
        me.sees(Vec::new());
        me.click(CENTER, PointerButton::Primary);
        me.sees(Vec::new());
        assert!(written(&me, "30 mm") && written(&me, "20 mm") && !written(&me, "10 mm"), "{:?}", me.seen);
        assert_eq!((me.value("Length").0.as_str(), me.value("Width").0.as_str()), ("30 mm", "20 mm"));
        let edge = at(&me, DVec3::new(5., 10., 5.));
        me.key(K::Escape, Modifiers::NONE);
        me.choose("Measure");
        me.click(edge, PointerButton::Primary);
        me.sees(Vec::new());
        assert!(written(&me, "30 mm") && !written(&me, "20 mm"), "{:?} {:?}", me.app.measurement.items, me.seen);
        me.app.display.inches = true;
        me.sees(Vec::new());
        assert!(written(&me, "1.1811 in"), "{:?}", me.seen);

        let mut me = Person::new("cylinder"); // radius 5, from z = 0 to 20
        me.choose("Measure");
        me.app.look(Camera::named("front").unwrap());
        me.sees(Vec::new());
        me.click(CENTER, PointerButton::Primary);
        me.sees(Vec::new());
        assert!(written(&me, "Ø10 mm"), "{:?}", me.seen);
        me.app.measure(vec![Item::Whole(Id::Face(0, 0)), Item::Whole(Id::Face(0, 1))]);
        assert!(me.app.sizes().is_empty(), "two things have a distance");
    }

    /// The owner saw the line across a circle turn with the camera.
    /// Measures what is in the middle of this view, and looks from somewhere else.
    fn sizes_stay(model: &str, view: &str, count: usize) -> Person {
        let mut me = Person::new(model);
        me.app.settings.snap = true; // the way there takes many pictures
        me.choose("Measure");
        me.app.look(Camera::named(view).unwrap());
        me.sees(Vec::new());
        me.click(CENTER, PointerButton::Primary);
        let placed = me.app.sizes();
        assert_eq!(placed.len(), count, "{model} from the {view}");
        for other in ["iso", "back", "bottom", "left", view] {
            me.app.look(Camera::named(other).unwrap());
            me.sees(Vec::new());
            me.app.measure(me.app.measurement.items.clone()); // as when more of the file arrives
            assert_eq!(me.app.sizes(), placed, "{model} from the {view} and then from {other}");
        }
        me
    }

    #[test]
    fn a_diameter_stays_where_it_is_when_the_camera_moves() {
        sizes_stay("cylinder", "front", 1);
        sizes_stay("cylinder", "top", 1);
    }

    #[test]
    fn the_sides_of_a_face_stay_where_they_are_when_the_camera_moves() {
        let mut me = sizes_stay("block", "right", 2);
        me.sees(Vec::new());
        // The lines beside it stay in the model as well when somebody zooms.
        let label = |me: &Person| me.seen.iter().find(|(t, at)| t == "20 mm" && at.x > me.app.place[0] as f32 + 215.).unwrap().1 - at(me, DVec3::ZERO);
        let before = label(&me);
        me.app.camera.height *= 1.5;
        me.sees(Vec::new());
        assert!((label(&me) * 1.5 - before).length() < 1.5, "{before} and then {}", label(&me));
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
    fn the_frame_limit_takes_any_number_that_makes_sense() {
        let mut me = Person::new("block");
        me.choose("Preferences");
        assert_eq!((me.value("Frames a second, at most").0.as_str(), me.app.settings.frames()), ("60", 60));
        for (typed, meant) in [("144", 144), ("5", 10), ("500", 240), ("x", 240), ("10", 10)] {
            me.types("Frames a second, at most", typed);
            assert_eq!(me.app.settings.frames(), meant, "{typed}");
        }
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
        me.cuts();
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
        me.cuts();
        assert_eq!(plane(&me), (DVec3::Z, 0.));
        assert!(me.app.section.unwrap().look.ghost && me.find("Offset").is_some(), "{:?}", me.seen);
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
        me.cuts();
        assert!(me.app.section.is_none());
    }

    #[test]
    fn the_section_stays_when_its_settings_are_closed() {
        let mut me = Person::new("nested_boxes");
        me.choose("Section");
        assert!(me.app.section.is_none() && me.find("Offset").is_some(), "opening the settings cuts nothing");
        me.choose("Flip");
        assert!(me.app.section.is_none(), "it does nothing while the section is off");
        me.choose("Section view");
        me.types("Offset", "12");
        let set = me.app.section;
        assert_eq!(set.unwrap().offset, 12.);
        me.choose("Section");
        assert!(me.app.section == set && me.find("Offset").is_none(), "{:?}", me.app.section);
        // Another menu does not open them again.
        me.choose("Views");
        me.choose("Views");
        assert!(me.find("Offset").is_none());
        me.choose("Section");
        me.choose("Section view");
        assert!(me.app.section.is_none() && me.value("Offset").0 == "12.0", "{:?}", me.seen);
        me.choose("Section view");
        assert_eq!(me.app.section, set, "it comes back as it was");
    }

    #[test]
    fn each_handle_can_be_switched_off() {
        let mut me = Person::new("nested_boxes");
        me.cuts();
        let points = |me: &Person| { let g = grips(&me.app, &me.app.section.unwrap(), None); [g[0].1[1], g[1].1[8]].map(|p| at(me, p)) };
        let hover = |me: &mut Person| points(me).map(|p| {
            (0..2).for_each(|_| me.sees(vec![Event::PointerMoved(p)]));
            me.pointer
        });
        assert_eq!(hover(&mut me), [CursorIcon::Move, TURNING]);
        me.choose("Move handle");
        assert!(me.app.settings.no_arrow && hover(&mut me) == [CursorIcon::Default, TURNING], "{:?}", hover(&mut me));
        me.choose("Rotate handles");
        assert_eq!(hover(&mut me), [CursorIcon::Default; 2]);
        let before = me.app.section;
        let [_, ring] = points(&me);
        me.drag(ring, ring + vec2(30., 0.), PointerButton::Primary);
        assert_eq!(me.app.section, before);
        me.choose("Move handle");
        assert_eq!(hover(&mut me), [CursorIcon::Move, CursorIcon::Default]);
    }

    #[test]
    fn copying_the_view_says_so_for_a_moment() {
        let mut me = Person::new("block");
        me.copies_picture();
        assert!(me.find("Copied view (transparent)").is_some_and(|at| at.x > 750. && at.y > 600.), "{:?}", me.seen);
        me.time += 1.;
        me.sees(Vec::new());
        assert!(me.find("Copied view (transparent)").is_some() && me.again < std::time::Duration::from_secs(1));
        me.time += 0.6;
        me.sees(Vec::new());
        assert!(me.find("Copied view (transparent)").is_none() && me.app.toast.is_none());
        me.app.settings.copy_background = true;
        me.copies_picture();
        assert!(me.find("Copied view").is_some());
        me.choose("Close this");
        assert!(me.find("Copied view").is_none());
    }

    #[test]
    fn the_frame_rate_is_that_of_the_last_movement() {
        let mut me = Person::new("block");
        me.sees(Vec::new());
        assert!(!me.seen.iter().any(|(text, _)| text.ends_with(" fps")), "only for those who ask for it");
        me.choose("Preferences");
        me.choose("Show them in the view");
        me.key(K::Escape, Modifiers::NONE);
        me.time += 10.;
        (0..15).for_each(|_| me.sees(Vec::new())); // every 50 ms
        assert!(me.find("20 fps").is_some_and(|at| at.x < 330. && at.y - (me.app.place[1] as f32) < 20.), "not in the corner: {:?}", me.seen);
        me.time += 100.;
        me.sees(Vec::new());
        assert!(me.find("20 fps").is_some(), "a pause is not slow");
    }

    /// The dot in the middle of the handles. It wandered over the plane while that turned, when the plane was not in the
    /// middle of the model.
    #[test]
    fn the_plane_turns_around_its_dot() {
        let mut me = Person::new("nested_boxes");
        me.app.cut(me.app.new_section());
        me.sees(Vec::new());
        let dot = |me: &Person| grips(&me.app, &me.app.section.unwrap(), None)[0].1[0];
        let mut plane = me.app.section.unwrap();
        plane.offset = 17.;
        me.app.cut(Some(plane));
        me.sees(Vec::new());
        let start = dot(&me);
        for ring in [1, 2, 1] {
            let (grip, line) = grips(&me.app, &me.app.section.unwrap(), None)[ring].clone();
            let across = |i: &usize| at(&me, line[*i]).distance(at(&me, line[*i + 3]));
            let free = |i: &usize| grip_at(&me.app, &me.app.section.unwrap(), pixel_of(&me.app, line[*i])).is_some_and(|g| g.0 == grip);
            let i = (0..45).filter(free).max_by(|a, b| across(a).total_cmp(&across(b))).unwrap();
            let before = me.app.section.unwrap().normal();
            me.drag(at(&me, line[i]), at(&me, line[i + 3]), PointerButton::Primary);
            assert!(me.app.section.unwrap().normal().angle_between(before) > 0.2, "ring {ring} turned nothing");
            assert!(dot(&me).distance(start) < 1e-6, "ring {ring}: from {start} to {}", dot(&me));
        }
    }

    /// Also between the parts, where there is nothing right under it.
    #[test]
    fn the_model_turns_around_what_is_under_the_mouse() {
        let mut me = Person::new("nested_assembly_colors");
        let turn = |me: &mut Person, start: Pos2| {
            let camera = me.app.camera;
            let pixel = me.app.pixel(start.x, start.y);
            let through = camera.point(pixel, me.app.place[2], me.app.place[3]);
            let under = pick(&mut me.app, &mut me.renderer, pixel, 0).map(|p| p.point);
            me.drag(start, start + vec2(70., 25.), PointerButton::Primary);
            let turned = me.app.camera;
            me.app.look(camera);
            // What stays where it is on the screen, on the line of sight through that pixel.
            let stays = |p: DVec3| turned.pixel(p, me.app.place[2], me.app.place[3]).distance(pixel);
            let nearest = (-20000..20000).map(|i| through + camera.axes.z_axis * f64::from(i) * 0.01).map(stays).fold(f64::MAX, f64::min);
            (under.map(stays), nearest)
        };
        let on_a_pin = {
            let scene = &me.app.document.as_ref().unwrap().scene;
            let (low, high) = extent(scene.points(&[Id::Body(1)])).unwrap();
            at(&me, (low + high) / 2.)
        };
        let (found, _) = turn(&mut me, on_a_pin);
        assert!(found.is_some_and(|away| away < 0.5), "{found:?} pixels away");
        let (nothing, nearest) = turn(&mut me, on_a_pin + vec2(40., -20.));
        assert!(nothing.is_none() && nearest < 1., "beside the pin: {nearest} pixels away, on {nothing:?}");
    }

    #[test]
    fn a_section_by_numbers_and_buttons() {
        let mut me = Person::new("nested_boxes");
        let plane = |me: &Person| { let s = me.app.section.unwrap(); (s.normal(), s.offset) };
        me.cuts();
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
        assert!(!me.app.section.unwrap().look.ghost && plane(&me).1 == 25.4);
        me.choose("Reset");
        assert_eq!((plane(&me), me.app.section.unwrap().look.ghost), ((DVec3::Z, 0.), false));
    }

    #[test]
    fn the_offset_has_a_slider_from_end_to_end() {
        let mut me = Person::new("nested_boxes"); // 60 mm around the origin
        let offset = |me: &Person| me.app.section.unwrap().offset;
        me.cuts();
        me.sees(Vec::new());
        // It is below the number, as wide as the box.
        let under = me.value("Offset").1 + vec2(0., 24.);
        let slider = |me: &mut Person, x: f32| {
            me.click(pos2(x, under.y), PointerButton::Primary);
            offset(me)
        };
        let (left, right) = (me.find("X").unwrap().x, me.find("Flip").unwrap().x);
        let (low, high) = (slider(&mut me, left), slider(&mut me, right));
        assert!(-30. < low && low < 0. && 0. < high && high < 30., "{low} and {high}");
        me.drag(pos2(right, under.y), pos2(1100., under.y), PointerButton::Primary);
        assert!((offset(&me) - 30.).abs() < 1e-9, "its end is the end of the model: {}", offset(&me));
        me.types("Offset", "45");
        me.sees(Vec::new());
        assert_eq!(offset(&me), 45., "a number may go further, and the slider leaves it alone");
    }

    #[test]
    fn a_look_of_the_cut_stays_wherever_the_plane_goes() {
        let mut me = Person::new("nested_boxes");
        me.cuts();
        let camera = me.app.camera;
        assert!(me.app.hovered.is_none());
        me.choose("Only the cut");
        me.choose("Contrast");
        let wanted = Look { ghost: true, only: true, contrast: true };
        assert_eq!(me.app.section.unwrap().look, wanted);
        me.choose("Ghost");
        assert_eq!(me.app.section.unwrap().look, wanted, "nothing is left that could be a ghost");
        for button in ["Flip", "X", "Reset"] {
            me.choose(button);
            assert_eq!(me.app.section.unwrap().look, wanted, "{button}");
        }
        me.types("Offset", "12");
        me.app.show_section(false);
        me.app.show_section(true);
        assert_eq!((me.app.section.unwrap().look, me.app.section.unwrap().offset), (wanted, 12.));
        assert_eq!(me.app.camera, camera);
    }

    #[test]
    fn a_section_goes_where_a_face_is_clicked() {
        let mut me = Person::new("cylinder"); // radius 5, from z = 0 to 20
        me.app.look(Camera::named("front").unwrap());
        me.sees(Vec::new());
        me.cuts();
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
        me.cuts();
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
        me.app.settings.snap = true;
        me.app.open(vec![project.join("benchmarks/generated/trimmed_distance.step")]);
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

        // The volume of a body.
        let expected: serde_json::Value = serde_json::from_slice(&std::fs::read(project.join("benchmarks/generated/expected.json")).unwrap()).unwrap();
        let volumes = |me: &mut Person, name: &str| {
            me.app.open(vec![project.join("benchmarks/generated").join(name)]);
            until(me, &|app| app.loading.is_none() && app.document.as_ref().is_some_and(|d| d.path.ends_with(name)));
            me.app.use_tool(Tool::Select);
            // Or it would only read what the last run of this test has left in the cache.
            let exact = me.app.document.as_ref().unwrap().model.exact.clone().unwrap();
            let _ = std::fs::remove_file(exact.with_extension(skimview_core::cache::MASS));
            let mut sum = 0.;
            for body in 0..me.app.document.as_ref().unwrap().scene.instances.len() as u32 {
                me.app.select(vec![Id::Body(body)]);
                if body == 0 {
                    me.app.weigh();
                    assert_eq!(me.app.volume_and_mass(0), [("Volume", "being worked out…".to_string())], "the window waited for the kernel");
                }
                (0..2).for_each(|_| me.sees(Vec::new())); // the panel finds its height
                waits(me);
                let volume = me.value("Volume").0;
                sum += volume.strip_suffix(" mm³").unwrap().parse::<f64>().unwrap_or_else(|_| panic!("{volume}"));
            }
            let want = expected[name]["volume_mm3"].as_f64().unwrap();
            assert!((sum / want - 1.).abs() < 1e-5, "{name}: {sum} instead of {want}");
        };
        volumes(&mut me, "nested_assembly_colors.step"); // two parts, placed six times
        volumes(&mut me, "cylinder.step");

        // The exact lines of a cut, from the kernel to the measurement. Radius 5, from z = 0 to 20.
        me.app.select(Vec::new());
        me.app.look(Camera::named("top").unwrap());
        me.sees(Vec::new());
        me.cuts();
        me.draws();
        let lines = |app: &App| app.document.as_ref().unwrap().scene.outline.len();
        until(&mut me, &|app| lines(app) == 1);
        me.app.section_box = false; // it covers the right side of the circle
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
        // Its face too: what lights up is what a click takes, and it can be measured to the bottom.
        me.app.use_tool(Tool::Select);
        me.app.measure(Vec::new());
        let inside = at(&me, dvec3(-2.5, 1., 10.));
        me.sees(vec![Event::PointerMoved(inside)]);
        me.sees(Vec::new());
        assert_eq!((me.app.hovered, me.app.view().hovered), (Some(Id::CutFace(0, 0)), None), "the model is not drawn again for it");
        me.photo("section-hover-face");
        me.click(inside, PointerButton::Primary);
        assert_eq!(me.app.selection, [Id::CutFace(0, 0)]);
        assert!(me.find("Face of the cut").is_some() && me.find("78.54 mm\u{b2}").is_some() && me.find("plane").is_some(), "{:?}", me.seen);
        me.photo("section-face");
        me.app.use_tool(Tool::Measure);
        me.sees(Vec::new());
        me.click(inside, PointerButton::Primary);
        assert_eq!(me.app.measurement.items, [Item::Whole(Id::CutFace(0, 0))]);
        let bottom = me.app.document.as_ref().unwrap().scene.geometry(0).unwrap().faces().iter().position(|f| f.kind == 1 && f.origin[2] == 0.).unwrap();
        me.app.measure(vec![Item::Whole(Id::CutFace(0, 0)), Item::Whole(Id::Face(0, bottom as u32))]);
        until(&mut me, &|app| !app.measurement.busy());
        assert!(me.app.measurement.problem.is_none() && me.app.measurement.values.iter().any(|v| v.name == "distance" && (v.amount - 10.).abs() < 1e-9), "{:?}", me.app.measurement.values);
        me.app.use_tool(Tool::Select);
        me.app.select(vec![Id::CutFace(0, 0)]);
        me.app.measure(vec![Item::Whole(Id::CutFace(0, 0))]);
        // The same plane is not asked for twice, and another one takes everything along that belonged to the first.
        me.draws();
        assert!(lines(&me.app) == 1 && me.app.untraced.is_none());
        me.app.cut(me.app.section.map(|s| s.turned(dvec3(0., 0.6, 0.8), DVec3::ZERO)));
        assert_eq!((lines(&me.app), me.app.selection.len(), me.app.measurement.items.len()), (0, 0, 0));
        me.draws();
        until(&mut me, &|app| lines(app) == 1);

        // Equal copies are asked for once, and what was hidden gets its lines when it is shown.
        me.app.open(vec![project.join("benchmarks/generated/nested_assembly_colors.step")]);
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
        let scene = &me.app.document.as_ref().unwrap().scene;
        for (&body, (_, lines)) in &scene.outline {
            let points = scene.points(&(0..lines.edges().len() as u32).map(|e| Id::Cut(body, e)).collect::<Vec<_>>());
            assert!(!points.is_empty() && points.iter().all(|p| section.above(*p).abs() < 1e-4), "b{}: {points:?}", body + 1);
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

    /// How long the parts of a frame take, on the graphics card, as large as a whole screen. See docs/BENCHMARKS.md.
    #[test]
    #[ignore = "timing: only with one or more files in SKIMVIEW_FRAMES, with ; between them, the kernel and a quiet computer"]
    fn frames() {
        use windows::Win32::Graphics::Direct3D11::{D3D11_QUERY_DESC, D3D11_QUERY_EVENT};
        let Some(file) = std::env::var_os("SKIMVIEW_FRAMES") else { return };
        let mut me = Person::at(App::new(Default::default(), Arc::new(|| ())), (2560, 1500), 1.5);
        me.renderer = Renderer::new(false).unwrap();
        me.painter = Painter::new(&me.renderer).unwrap();
        me.ctx = egui::Context::default(); // so that the new painter gets the letters
        me.ctx.set_fonts(fonts(false).unwrap());
        style(&me.ctx);
        me.ctx.set_pixels_per_point(1.5);
        me.app.settings.snap = true;
        me.app.open(std::env::split_paths(&file).collect());
        let until = |me: &mut Person, done: &dyn Fn(&App) -> bool| {
            let began = std::time::Instant::now();
            while !done(&me.app) {
                assert!(began.elapsed().as_secs() < 60 && me.app.error.is_none(), "{:?}", me.app.error);
                std::thread::sleep(std::time::Duration::from_millis(5));
                me.app.receive();
            }
        };
        until(&mut me, &|app| app.loading.is_none() && app.document.is_some());
        (0..3).for_each(|_| me.sees(Vec::new()));
        let target = me.renderer.texture(me.size.0, me.size.1, 1, DXGI_FORMAT_R8G8B8A8_UNORM, D3D11_BIND_RENDER_TARGET.0 as u32).unwrap();
        let mut query = None;
        // SAFETY: the description and the place for the query outlive the call.
        unsafe { me.renderer.device.CreateQuery(&D3D11_QUERY_DESC { Query: D3D11_QUERY_EVENT, MiscFlags: 0 }, Some(&mut query)) }.unwrap();
        let query = query.unwrap();
        let pace = std::time::Duration::from_secs_f64(1. / std::env::var("SKIMVIEW_PACE").map_or(60., |p| p.parse().unwrap()));
        println!("{:<34}{:>9}{:>9}{:>9}{:>9}{:>9}   ms, the middle one of 40, and the longest", "", "panels", "draw", "card", "all", "longest");
        let time = |me: &mut Person, name: &str, step: &dyn Fn(&mut Person, usize) -> Vec<Event>| {
            let mut times: Vec<[f64; 4]> = Vec::new();
            let mut next = std::time::Instant::now();
            for i in 0..43 {
                // As often as the screen shows a picture. Without a rest the card would run faster than it ever does in the app.
                while std::time::Instant::now() < next {
                    std::thread::sleep(std::time::Duration::from_micros(300));
                }
                next = std::time::Instant::now() + pace;
                let events = step(me, i);
                let began = std::time::Instant::now();
                me.sees(events);
                let panels = began.elapsed();
                let view = me.app.view();
                let picture = me.renderer.draw(&mut me.app.document.as_mut().unwrap().scene, &view).unwrap();
                me.painter.paint(&me.renderer, &target, me.size, Some((&picture, me.app.place[0], me.app.place[1])), &me.panels, 1.5).unwrap();
                let drawn = began.elapsed();
                // SAFETY: the query belongs to this device, and without data it only says whether the card is done.
                unsafe {
                    me.renderer.context.End(&query);
                    let mut done = windows::core::BOOL(0);
                    while !done.as_bool() {
                        me.renderer.context.GetData(&query, Some((&raw mut done).cast()), 4, 0).unwrap();
                    }
                }
                let all = began.elapsed();
                times.push([panels, drawn - panels, all - drawn, all].map(|t| t.as_secs_f64() * 1000.));
            }
            times.drain(..3); // the first ones make buffers
            let middle = |i: usize| { let mut one: Vec<f64> = times.iter().map(|t| t[i]).collect(); one.sort_by(f64::total_cmp); (one[20], one[39]) };
            println!("{name:<34}{:>9.1}{:>9.1}{:>9.1}{:>9.1}{:>9.1}", middle(0).0, middle(1).0, middle(2).0, middle(3).0, middle(3).1);
        };
        let turn = |me: &mut Person, _: usize| { let (about, up) = (me.app.middle(), me.app.display.up); me.app.steer(); me.app.camera.orbit(2., 0.3, about, up); Vec::new() };
        let there = |me: &Person, i: usize| { let [x, y, w, h] = me.app.place.map(|v| v as f32 / 1.5); vec![Event::PointerMoved(pos2(x + w * (0.4 + 0.004 * i as f32), y + h * 0.5))] };
        // In, and out again.
        let zoom = |me: &mut Person, i: usize| {
            let delta = vec2(0., if (i / 11).is_multiple_of(2) { 40. } else { -40. });
            let mut events = there(me, 25);
            events.push(Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta, phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Unknown, modifiers: Modifiers::NONE });
            events
        };
        for _ in 1..me.app.tabs.len() {
            me.app.go_beside(1);
            until(&mut me, &|app| app.loading.is_none() && app.document.is_some());
        }
        time(&mut me, "to the next tab", &|me, _| { me.app.go_beside(1); Vec::new() });
        time(&mut me, "turning", &turn);
        time(&mut me, "zooming", &zoom);
        time(&mut me, "the mouse moves", &|me, i| there(me, i));
        me.sees(vec![Event::PointerGone]);
        let section = me.app.across(DVec3::Y).unwrap();
        me.app.cut(Some(section));
        me.sees(Vec::new());
        me.draws();
        until(&mut me, &|app| app.traced_all());
        let lines: usize = me.app.document.as_ref().unwrap().scene.outline.values().map(|(_, g)| g.edges().len()).sum();
        let cut = me.app.document.as_ref().unwrap().scene.cuts().0.len();
        println!("{cut} bodies cut, {lines} exact lines");
        time(&mut me, "section: turning", &turn);
        time(&mut me, "section: zooming", &zoom);
        time(&mut me, "section: the mouse moves", &|me, i| there(me, i));
        me.sees(vec![Event::PointerGone]);
        me.app.cut(Some(section.with(Look::default())));
        time(&mut me, "section without ghost: turning", &turn);
        let size = me.app.document.as_ref().unwrap().extent().map(|(low, high)| (high - low).y).unwrap();
        for (name, ghost) in [("section: moving it", true), ("section without ghost: moving it", false)] {
            time(&mut me, name, &|me, i| {
                let mut moved = section.with(Look { ghost, ..Default::default() });
                moved.offset += size * 0.002 * i as f64;
                me.app.cut(Some(moved));
                Vec::new()
            });
        }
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
        for button in ["Views", "Section", "Display"] {
            me.choose(button);
            me.sees(vec![Event::PointerMoved(me.find("Views").unwrap())]); // its name shows below it
            me.photo(&format!("opened-{button}"));
            me.choose(button);
        }
        (me.app.display.colors, me.app.display.style) = (Colors::Parts, Style::Transparent);
        me.app.refresh();
        me.photo("transparent");
        me.app.select(vec![Id::Body(0)]);
        me.photo("transparent-selected");
        me.app.select(vec![]);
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
        me.cuts();
        me.photo("section");
        me.sees(vec![Event::PointerMoved(at(&me, grips(&me.app, &me.app.section.unwrap(), None)[1].1[8]))]);
        me.photo("section-ring");
        me.sees(vec![Event::PointerMoved(at(&me, grips(&me.app, &me.app.section.unwrap(), None)[0].1[1]))]);
        me.photo("section-arrow");
        me.sees(vec![Event::PointerMoved(pos2(5., 5.))]);
        me.choose("Look straight at the cut");
        me.photo("section-straight");
        me.app.look(Camera::angles(20., -30.));
        me.photo("section-behind");
        me.app.home();
        me.app.cut(Section::new([1., -1., 0.5], 3.).map(|s| s.with(Look { ghost: true, ..Default::default() })));
        me.app.use_tool(Tool::Align);
        me.photo("section-turned");
        me.app.use_tool(Tool::Select);
        me.app.cut(None);
        me.app.error = Some("The file is damaged: it ends too early.".into());
        me.app.document.as_mut().unwrap().failed_faces = 3;
        me.app.document.as_mut().unwrap().changed = true;
        me.photo("notes");

        // What lights up under the mouse: a face, an edge, and a corner to measure.
        let mut me = person(opened("block"), (1000, 700), 1.);
        me.click(CENTER, PointerButton::Primary);
        me.click(me.value("Area").1, PointerButton::Primary);
        me.photo("value");
        me.app.select(Vec::new());
        me.choose("Metadata");
        let (low, high) = extent(me.app.document.as_ref().unwrap().scene.points(&[])).unwrap();
        for (name, tool, p) in [("face", Tool::Select, dvec3(low.x + 3., low.y, 0.)), ("edge", Tool::Select, dvec3(low.x, low.y, low.z + 8.)), ("corner", Tool::Measure, dvec3(low.x, low.y, high.z))] {
            me.app.use_tool(tool);
            let spot = at(&me, p);
            me.sees(vec![Event::PointerMoved(spot)]);
            me.photo(&format!("hover-{name}"));
        }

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
        for (scale, size) in [(1., (1000, 700)), (2., (2000, 1400))] {
            let mut me = person(opened_tree(30), size, scale);
            me.photo(&format!("search-empty-{scale}"));
            me.choose("Search bodies");
            for (name, text) in [("found", "bolt"), ("nothing", "s")] {
                me.sees(vec![Event::Text(text.into())]);
                me.photo(&format!("search-{name}-{scale}"));
            }
            me.key(K::Escape, Modifiers::NONE);
            me.drag(pos2(270., 400.), pos2(180., 400.), PointerButton::Primary);
            me.photo(&format!("search-narrow-{scale}"));
        }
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
