//! The window. Everything slow happens on other threads, and nothing happens at all while nothing changes.
#![windows_subsystem = "windows"]

mod app;
mod cube;
mod dialogs;
mod handles;
mod handover;
mod icons;
mod registration;
mod settings;
mod theme;
mod ui;
mod update;
mod window;

use app::App;
use egui::ViewportId;
use registration::{Registration, Switches};
use settings::{Saved, Settings};
use skimview_core::PRODUCT;
use skimview_core::load::Kernel;
use skimview_core::model::Id;
use skimview_core::render::{Renderer, View, png};
use skimview_core::update::{FAILED, UPDATED, folder, under_way};
use skimview_core::{shot, stl, writable};
use std::ffi::OsString;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use ui::Ask;
use window::Screen;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{PCWSTR, w};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::{StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::platform::windows::{IconExtWindows, WindowAttributesExtWindows};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{CustomCursor, Icon, Theme, Window, WindowId};

/// From other threads.
type Make = Box<dyn FnOnce() -> Result<Vec<u8>, String> + Send>;

/// Files, and whom to tell that they are open. Whoever brought them waits for that, and opens them in a window of its own if
/// this is dropped.
type Handed = (Vec<PathBuf>, Sender<()>);

enum Happened {
    /// `App::receive` has something to do.
    Arrived,
    Chosen(Vec<PathBuf>),
    /// Somebody has started the app again, for these files.
    Handed(Handed),
    /// Where to export to, and what that makes. Taken before the question, because another file may arrive meanwhile.
    Target(PathBuf, Make),
    /// A question without an answer.
    Nowhere,
}

struct Main {
    app: App,
    saved: Saved,
    proxy: EventLoopProxy<Happened>,
    /// Started before the window, because it takes as long.
    renderer: Option<JoinHandle<windows::core::Result<Renderer>>>,
    open: Option<Open>,
    /// The dialog is there.
    choosing: bool,
    /// To open with the next picture. Files that are dropped together come one by one.
    files: Vec<PathBuf>,
    handed: Option<Handed>,
    /// Before this there is no other picture, because of the limit in the settings.
    next: Option<Instant>,
    /// From then on it takes no more files from others.
    closing: Arc<AtomicBool>,
}

/// When the picture after one that is drawn now may come. Counted from when this one was due, as nobody comes exactly on time.
fn after(due: Option<Instant>, now: Instant, frames: u32) -> Instant {
    let pause = Duration::from_secs(1) / frames;
    due.map(|due| due + pause).filter(|next| *next > now).unwrap_or(now + pause)
}

/// Exists while the window does.
struct Open {
    window: Window,
    /// `None` only while it is being replaced.
    screen: Option<Screen>,
    input: egui_winit::State,
    /// What the picture shows, to not draw it again when only a panel changes.
    drawn: Option<View>,
    title: String,
    wide_fonts: bool,
    /// The theme that the title bar was given.
    dark: Option<bool>,
    /// The mouse pointer for turning something, and for which scale it was made.
    turning: Option<(f32, CustomCursor)>,
}

/// For the installers: switches on what is named, and off what is not. Only the exit code says whether it worked.
fn register(names: &[PathBuf]) -> i32 {
    let registration = Registration::here();
    let done = Switches::named(names.iter().map(|name| name.as_os_str())).and_then(|to| registration.change(to));
    registration.tell();
    i32::from(done.is_err())
}

fn main() {
    let mut files: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    if let [first, names @ ..] = &files[..]
        && first.as_os_str() == "--register"
    {
        std::process::exit(register(names));
    }
    // From skimview-update.exe: there was an update, or why there was none.
    let updated = match &files[..] {
        [first] if first.as_os_str() == UPDATED => Some(None),
        [first, why] if first.as_os_str() == FAILED => Some(Some(why.to_string_lossy().into_owned())),
        _ => None,
    };
    if updated.is_some() {
        files.clear();
    }
    let settings = Settings::load();
    let door = handover::name();
    let given = || !settings.library && !files.is_empty() && handover::give(&door, &files);
    if given() {
        return;
    }
    let updates = folder();
    if updated.is_none() && under_way(&updates) {
        return update::tell(&updates);
    }
    skimview_core::mark_as_in_use();
    let pipe = handover::claim(&door);
    if pipe.is_none() && given() {
        return; // another one that started at the same time was faster
    }
    let renderer = std::thread::spawn(|| Renderer::new(std::env::var_os("SKIMVIEW_SOFTWARE").is_some()));
    let events = EventLoop::with_user_event().build().unwrap_or_else(|e| fail(e));
    let proxy = events.create_proxy();
    let wake = proxy.clone();
    let mut app = App::new(settings.clone(), Arc::new(move || _ = wake.send_event(Happened::Arrived)));
    let window = proxy.clone();
    let closing = Arc::new(AtomicBool::new(false));
    if let Some(pipe) = pipe {
        handover::listen(pipe, closing.clone(), move |files| {
            let (opened, answer) = channel();
            window.send_event(Happened::Handed((files, opened))).is_ok() && answer.recv().is_ok()
        });
    }
    if updated.is_some() || settings.reopen.is_some() {
        // Without a kernel, what the update has put aside may be all that is left of the old version.
        let whole = Kernel::find().is_ok();
        app.after_update(updated.flatten().as_deref(), whole);
        if whole {
            std::thread::spawn(move || update::clean(&updates));
        }
    }
    app.open(files);
    let mut main = Main { app, saved: Saved::new(settings), proxy, renderer: Some(renderer), open: None, choosing: false, files: Vec::new(), handed: None, next: None, closing };
    events.run_app(&mut main).unwrap_or_else(|e| fail(e));
}

/// There is no window to say it in.
fn fail(error: impl std::fmt::Display) -> ! {
    rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title(PRODUCT).set_description(error.to_string()).show();
    std::process::exit(1)
}

fn handle(window: &Window) -> HWND {
    match window.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => HWND(h.hwnd.get() as _),
        _ => fail("The window cannot be used"),
    }
}

impl Main {
    fn create(&mut self, events: &ActiveEventLoop) -> Open {
        let settings = &self.app.settings;
        let mut look = Window::default_attributes().with_title(PRODUCT).with_min_inner_size(LogicalSize::new(480, 320));
        if let Some(screen) = events.primary_monitor() {
            // Each size of the icon is drawn on its own. Asking for the right one keeps Windows from shrinking another.
            let icon = |points: f64| Icon::from_resource(1, Some(LogicalSize::new(points, points).to_physical(screen.scale_factor()))).ok();
            look = look.with_window_icon(icon(16.)).with_taskbar_icon(icon(32.));
            let size = screen.size();
            look = look.with_inner_size(PhysicalSize::new(size.width * 3 / 4, size.height * 3 / 4));
        }
        if let Some([left, top, width, height]) = settings.window {
            // The screen it was on may be gone.
            let on_screen = events.available_monitors().any(|m| {
                let (at, size) = (m.position(), m.size());
                (at.x..at.x + size.width as i32 - 100).contains(&(left + 50)) && (at.y..at.y + size.height as i32 - 50).contains(&(top + 10))
            });
            if on_screen {
                look = look.with_position(PhysicalPosition::new(left, top)).with_inner_size(PhysicalSize::new(width.max(1) as u32, height.max(1) as u32));
            }
        }
        let window = events.create_window(look.with_maximized(settings.maximized)).unwrap_or_else(|e| fail(e));
        let ctx = egui::Context::default();
        ctx.set_fonts(ui::fonts(false).unwrap_or_else(|e| fail(e)));
        ui::style(&ctx);
        theme::choose(&ctx, settings.dark);
        let input = egui_winit::State::new(ctx, ViewportId::ROOT, &window, Some(window.scale_factor() as f32), window.theme(), Some(8192));
        let renderer = self.renderer.take().map(|r| r.join().expect("creating a device does not panic")).unwrap_or_else(|| Renderer::new(false));
        let size = window.inner_size();
        let screen = renderer.and_then(|r| Screen::new(r, handle(&window), size.into())).unwrap_or_else(|e| fail(e));
        let open = Open { window, screen: Some(screen), input, drawn: None, title: String::new(), wide_fonts: false, dark: settings.dark, turning: None };
        open.title_bar();
        open
    }

    fn frame(&mut self, events: &ActiveEventLoop) {
        let Some(open) = &mut self.open else { return };
        let app = &mut self.app;
        let size: (u32, u32) = open.window.inner_size().into();
        if size.0 == 0 || size.1 == 0 {
            return; // minimized
        }
        self.next = Some(after(self.next, Instant::now(), app.settings.frames()));
        app.open(std::mem::take(&mut self.files));
        app.receive();
        open.letters(app);
        let mut screen = open.screen.take().expect("put back below");
        let input = open.input.take_egui_input(&open.window);
        let mut ask = None;
        let ctx = open.input.egui_ctx().clone();
        let output = ctx.run_ui(input, |ui| ask = ui::show(ui, app, &mut screen.renderer).or(ask));
        let turning = output.platform_output.cursor_icon == ui::TURNING;
        open.input.handle_platform_output(&open.window, output.platform_output);
        if turning {
            open.turning_pointer(events);
        }

        if open.dark != app.settings.dark {
            open.dark = app.settings.dark;
            theme::choose(&ctx, open.dark);
            open.title_bar();
            open.window.request_redraw();
        }
        app.follow();
        let view = app.view();
        let panels = ctx.tessellate(output.shapes, output.pixels_per_point);
        screen.painter.update(output.textures_delta);
        screen.painter.behind = app.theme.viewport;
        let mut drawn = Ok(());
        let picture = match &mut app.document {
            Some(document) if !document.too_large => {
                if document.scene.changed() || open.drawn != Some(view) {
                    drawn = screen.renderer.draw(&mut document.scene, &view).map(drop);
                    document.too_large = drawn.is_err();
                }
                open.drawn = Some(view);
                screen.renderer.picture().filter(|_| drawn.is_ok())
            }
            _ => None,
        };
        // The panels come in any case, to say what went wrong.
        let shown = screen.present(size, picture.as_ref().map(|p| (p, app.place[0], app.place[1])), &panels, output.pixels_per_point);
        let good = drawn.is_ok();
        if !good {
            open.window.request_redraw();
        }
        if let Err(error) = drawn.and(shown) {
            open.drawn = None;
            if screen.renderer.lost() {
                screen = screen.again(handle(&open.window)).unwrap_or_else(|e| fail(e));
                app.document.iter_mut().for_each(|d| d.too_large = false);
                open.window.request_redraw();
            } else {
                app.error = Some(format!("The graphics card cannot show this: {}", error.message()));
            }
        }
        open.screen = Some(screen);
        if good && !ctx.input(|i| i.pointer.any_down()) {
            app.trace();
        }
        open.name(app);

        match output.viewport_output.get(&ViewportId::ROOT).map_or(Duration::MAX, |v| v.repaint_delay) {
            Duration::ZERO => open.window.request_redraw(),
            delay => events.set_control_flow(Instant::now().checked_add(delay).map_or(ControlFlow::Wait, ControlFlow::WaitUntil)),
        }
        match ask {
            Some(Ask::Exit) => events.exit(),
            Some(Ask::ChooseFile) => self.choose_file(),
            Some(Ask::ShowInExplorer) => self.show_in_explorer(),
            // Which program opens a type is up to the person. Windows lets no program change it.
            Some(Ask::ChooseInWindows) => self.hand_to_windows(w!("ms-settings:defaultapps?registeredAppUser=SkimViewer"), "Windows Settings did not open. Look there under Apps, Default apps, SkimViewer"),
            Some(Ask::Download) => self.hand_to_windows(w!("https://github.com/dukesmith0/skimviewer/releases/latest"), "The browser did not open. The new version is at github.com/dukesmith0/skimviewer/releases/latest"),
            Some(what) => self.choose_target(what),
            None => {}
        }
        if good && self.app.loading.is_none() {
            self.app.look_at_start();
        }
    }

    /// Where the window is. Minimized, it keeps what it was before.
    fn note_place(&mut self) {
        let Some(open) = self.open.as_ref().filter(|open| open.window.is_minimized() != Some(true)) else { return };
        let settings = &mut self.app.settings;
        settings.maximized = open.window.is_maximized();
        if let (false, Ok(at)) = (settings.maximized, open.window.outer_position()) {
            let size = open.window.inner_size();
            settings.window = Some([at.x, at.y, size.width as i32, size.height as i32]);
        }
    }

    /// Opens a page with whatever program Windows has for it.
    fn hand_to_windows(&mut self, page: PCWSTR, failed: &str) {
        // SAFETY: the texts end in a zero, and the call keeps nothing.
        let answer = unsafe { ShellExecuteW(None, w!("open"), page, None, None, SW_SHOWNORMAL) };
        if answer.0 as usize <= 32 {
            self.app.error = Some(failed.into());
        }
    }

    fn show_in_explorer(&mut self) {
        let Some(path) = self.app.document.as_ref().and_then(|d| std::path::absolute(&d.path).ok()) else { return };
        let explorer = PathBuf::from(std::env::var_os("WINDIR").unwrap_or("C:\\Windows".into())).join("explorer.exe");
        // Not as a normal argument, because Explorer wants the quotes after the comma. A name in Windows cannot contain any.
        let mut what = OsString::from("/select,\"");
        what.push(path);
        what.push("\"");
        if let Err(error) = Command::new(explorer).raw_arg(what).spawn() {
            self.app.error = Some(format!("Explorer does not start: {error}"));
        }
    }

    /// On its own thread, so that a model keeps loading behind the dialog.
    fn choose_file(&mut self) {
        let (Some(open), false) = (&self.open, std::mem::replace(&mut self.choosing, true)) else { return };
        let dialog = rfd::FileDialog::new().set_parent(&open.window).add_filter("CAD models", &app::EXTENSIONS);
        let proxy = self.proxy.clone();
        let library = self.app.settings.library;
        std::thread::spawn(move || proxy.send_event(Happened::Chosen(if library { dialog.pick_file().into_iter().collect() } else { dialog.pick_files().unwrap_or_default() })));
    }

    fn choose_target(&mut self, what: Ask) {
        let (Some(open), Some(document), false) = (&self.open, &self.app.document, self.choosing) else { return };
        self.app.left_out = 0;
        let (ending, part, make): (_, _, Make) = if let Ask::ExportStl(body) = what {
            let (bodies, left_out) = match document.to_export(body) {
                Ok(chosen) => chosen,
                Err(problem) => return self.app.error = Some(problem),
            };
            self.app.left_out = left_out;
            let model = document.model.clone(); // shares its triangles
            (stl::EXTENSION, body.map_or(String::new(), |b| format!(" {}", Id::Body(b))), Box::new(move || stl::write(&model, &bodies)))
        } else {
            match open.screen.as_ref().expect("only away during a picture").renderer.image() {
                Ok(image) => ("png", String::new(), Box::new(move || png(&image).map_err(|e| e.to_string()))),
                Err(error) => return self.app.error = Some(shot::graphics(error)),
            }
        };
        self.choosing = true;
        let name = format!("{}{part}.{ending}", document.path.file_stem().unwrap_or_default().to_string_lossy());
        let dialog = rfd::FileDialog::new().set_parent(&open.window).add_filter(ending.to_uppercase(), &[ending]).set_file_name(name);
        let (proxy, source) = (self.proxy.clone(), document.path.clone());
        std::thread::spawn(move || {
            proxy.send_event(match dialog.save_file() {
                Some(path) => Happened::Target(path.clone(), Box::new(move || writable(&path, ending, &source).and_then(|()| make()))),
                None => Happened::Nowhere,
            })
        });
    }

    /// Opens what somebody has handed over, and says so. Windows asks for a picture only when no other message is left, so a
    /// click on X from before the files came has been seen. What egui has not seen yet comes first as well: it could close the
    /// window, or the tab on the screen.
    fn take(&mut self, events: &ActiveEventLoop) {
        let seen = self.open.as_ref().is_some_and(|open| open.input.egui_input().events.is_empty());
        let Some((files, opened)) = self.handed.take_if(|_| seen && !events.exiting()) else { return };
        self.app.settings.library = false; // files are only handed over with tabs, so another window has switched to them
        self.app.open(files);
        let _ = opened.send(());
        // More may follow at once, and a picture for each of 100 files would hold up the others.
        let now = Instant::now();
        self.next = self.next.filter(|next| *next > now).or(Some(now + Duration::from_millis(10)));
        self.redraw();
    }

    fn redraw(&self) {
        if let Some(open) = &self.open {
            open.window.request_redraw();
        }
    }
}

impl Open {
    /// In place of the one that egui has just set.
    fn turning_pointer(&mut self, events: &ActiveEventLoop) {
        let scale = self.window.scale_factor() as f32;
        if self.turning.as_ref().is_none_or(|t| t.0 != scale) {
            let (rgba, size) = icons::turning(scale);
            self.turning = CustomCursor::from_rgba(rgba, size, size, size / 2, size / 2).ok().map(|cursor| (scale, events.create_custom_cursor(cursor)));
        }
        if let Some((_, cursor)) = &self.turning {
            self.window.set_cursor(cursor.clone());
        }
    }

    fn title_bar(&self) {
        self.window.set_theme(self.dark.map(|dark| if dark { Theme::Dark } else { Theme::Light }));
    }

    /// Shows the name of the file. After the picture, so that benchmarks/app.py knows when that is there.
    fn name(&mut self, app: &App) {
        let file = app.document.as_ref().map(|d| d.path.file_name().unwrap_or_default().to_string_lossy());
        let title = file.map_or(PRODUCT.into(), |name| format!("{name} - {PRODUCT}"));
        if title != self.title {
            self.window.set_title(&title);
            self.title = title;
        }
    }

    /// Makes sure that there are letters for everything that the panels can show.
    fn letters(&mut self, app: &mut App) {
        if self.wide_fonts || !std::mem::take(&mut app.new_texts) {
            return;
        }
        let wide = |text: &str| text.chars().any(|c| c >= '\u{2e80}');
        let paths = app.settings.recent.iter().chain(app.tabs.iter().map(|t| &t.path));
        let in_file = app.document.iter().flat_map(|d| app::texts(&d.model.structure));
        if paths.map(|p| p.to_string_lossy()).any(|t| wide(&t)) || in_file.into_iter().any(|t| wide(t)) || app.error.as_deref().is_some_and(wide) || wide(&app.search) {
            self.wide_fonts = true;
            if let Ok(fonts) = ui::fonts(true) {
                self.input.egui_ctx().set_fonts(fonts);
            }
        }
    }
}

impl ApplicationHandler<Happened> for Main {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.open.is_none() {
            self.open = Some(self.create(events));
            self.frame(events);
        }
    }

    fn new_events(&mut self, events: &ActiveEventLoop, cause: StartCause) {
        if let StartCause::ResumeTimeReached { .. } = cause {
            events.set_control_flow(ControlFlow::Wait);
            self.redraw();
        }
    }

    fn user_event(&mut self, _: &ActiveEventLoop, event: Happened) {
        if let Happened::Handed(handed) = event {
            self.handed = Some(handed);
            if let Some(open) = &self.open {
                open.window.set_minimized(false);
                open.window.focus_window();
            }
            return self.redraw(); // and there they are opened
        }
        self.next = None; // what has arrived is shown at once
        self.choosing &= matches!(event, Happened::Arrived);
        match event {
            Happened::Chosen(files) => self.files.extend(files),
            Happened::Target(path, make) => self.app.save(path, make),
            _ => {}
        }
        self.redraw();
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(open) = &mut self.open else { return };
        if matches!(event, WindowEvent::Focused(true) | WindowEvent::CursorEntered { .. }) {
            self.app.look_for_changes();
        }
        match &event {
            WindowEvent::Focused(false) => {
                self.note_place();
                self.saved.save_changes(&mut self.app.settings);
            }
            WindowEvent::CloseRequested => return events.exit(),
            WindowEvent::RedrawRequested => {
                self.take(events);
                // A mouse can ask a thousand times a second. It is all seen in the next picture.
                if let Some(next) = self.next.filter(|next| Instant::now() < *next) {
                    return events.set_control_flow(ControlFlow::WaitUntil(next));
                }
                self.frame(events);
                return self.take(events);
            }
            // While its border is dragged, Windows leaves no time for waiting.
            WindowEvent::Resized(_) => self.next = None,
            WindowEvent::DroppedFile(file) => {
                self.files.push(file.clone());
                open.window.request_redraw();
                return;
            }
            // winit does not remember what `set_theme` was given, and goes back to the theme of Windows whenever a setting changes there.
            WindowEvent::ThemeChanged(_) | WindowEvent::Focused(true) if open.dark.is_some() => open.title_bar(),
            _ => {}
        }
        let Some(open) = &mut self.open else { return };
        if open.input.on_window_event(&open.window, &event).repaint || matches!(event, WindowEvent::Resized(_)) {
            open.window.request_redraw();
        }
    }

    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        self.note_place();
        self.saved.look(&mut self.app.settings, Instant::now());
        // A picture that is wanted later is asked for again by the one that comes with this.
        if let Some(due) = self.saved.due.filter(|due| !matches!(events.control_flow(), ControlFlow::WaitUntil(at) if at <= *due)) {
            events.set_control_flow(ControlFlow::WaitUntil(due));
        }
    }

    fn exiting(&mut self, _: &ActiveEventLoop) {
        self.closing.store(true, Ordering::Relaxed);
        self.handed = None;
        self.app.finish_saving();
        if self.open.is_some() {
            self.note_place();
            self.saved.save(&mut self.app.settings);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::LibraryLoader::{FindResourceW, LoadResource, LockResource, SizeofResource};

    #[test]
    fn no_more_frames_than_allowed_and_no_fewer() {
        let start = Instant::now();
        let at = |ms: f64| start + Duration::from_secs_f64(ms / 1000.);
        let close = |a: Instant, b: Instant| (a.max(b) - a.min(b)).as_secs_f64() < 1e-6;
        // Each comes half a millisecond late, and still there are 50 in a second.
        let mut next = after(None, start, 50);
        for i in 1..=50 {
            assert!(close(next, at(20. * f64::from(i))), "frame {i}");
            next = after(Some(next), next + Duration::from_micros(500), 50);
        }
        // After a pause they do not all come at once.
        assert!(close(after(Some(at(20.)), at(500.), 50), at(520.)));
    }

    /// Every size as it was drawn, because the small ones are not just smaller.
    #[test]
    fn the_program_has_all_sizes_of_its_icon() {
        // SAFETY: looks into this program, which stays loaded. The numbers stand for names, as Windows wants it.
        let inside: Vec<&[u8]> = (1..=9)
            .map(|number| unsafe {
                let found = FindResourceW(None, PCWSTR(number as *const u16), PCWSTR(3 as *const u16)); // 3 is one image of an icon
                let bytes = LockResource(LoadResource(None, found).unwrap());
                std::slice::from_raw_parts(bytes.cast(), SizeofResource(None, found) as usize)
            })
            .collect();
        let icon = include_bytes!("../../../assets/skimviewer-icons/windows/skimviewer.ico");
        let number = |at: usize| u32::from_le_bytes(icon[at..at + 4].try_into().unwrap()) as usize;
        assert_eq!(icon[4], 9);
        for entry in (0..9).map(|i| 6 + 16 * i) {
            assert!(inside.contains(&&icon[number(entry + 12)..][..number(entry + 8)]), "{} pixels", icon[entry]);
        }
    }
}
