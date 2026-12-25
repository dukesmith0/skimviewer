//! What is open and how it is shown. Nothing here draws, so the fast tests cover it.

use crate::dialogs::Dialog;
use crate::settings::{Display, Settings};
use crate::theme::{self, Theme};
use glam::{DMat3, DVec2, DVec3};
use skimview_core::section::Section;
use skimview_core::annotate::{millimeters, number};
use skimview_core::camera::{Camera, Up, extent};
use skimview_core::load::{self, Event, Kernel};
use skimview_core::measure::{self, Basis, Item, Kind, Two, Value};
use skimview_core::model::{FINE, Geometry, Id, Model, Structure};
use skimview_core::render::{Floor, Scene, Show, View};
use skimview_core::{save, shot, stl};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::SystemTime;
use windows::Win32::UI::Shell::StrCmpLogicalW;
use windows::core::HSTRING;

pub const EXTENSIONS: [&str; 3] = ["step", "stp", stl::EXTENSION];

/// Size and time of a file. Different ones mean that somebody has saved it again.
type Stamp = (u64, SystemTime);

fn stamp(path: &Path) -> Option<Stamp> {
    let about = std::fs::metadata(path).ok()?;
    Some((about.len(), about.modified().ok()?))
}

/// From the thread that reads a file.
enum Message {
    /// Before reading, so that nothing that is saved meanwhile is missed.
    Stamp(Option<Stamp>),
    Event(Event),
    Done(Result<Model, String>),
}

/// A file that is being read. Dropping this stops the work.
pub struct Loading {
    pub path: PathBuf,
    messages: Receiver<Message>,
    /// Its first part has arrived and is shown.
    arrived: bool,
    stamp: Option<Stamp>,
}

pub struct Document {
    pub path: PathBuf,
    pub bytes: u64,
    pub model: Model,
    pub scene: Scene,
    pub collapsed: Vec<bool>,
    /// For each part: how deep it is in the tree, and the first one after it that is not inside it.
    pub levels: Vec<usize>,
    pub ends: Vec<usize>,
    pub failed_faces: usize,
    /// Everything has arrived. If not, and nothing is loading any more, some of it is missing.
    pub complete: bool,
    stamp: Option<Stamp>,
    /// Somebody has saved the file again.
    pub changed: bool,
    /// It took the place of an earlier version of the same file, and with it the camera.
    again: bool,
    /// The graphics card has no room for it. Trying again for every picture would only freeze the window.
    pub too_large: bool,
    /// Goes up when bodies arrive, or are shown or hidden.
    revision: u32,
    extent: Memo<u32, Option<(DVec3, DVec3)>>,
    envelope: Memo<(u32, u32), Option<Envelope>>,
    size: Memo<u32, Option<Envelope>>,
}

/// Lowest and highest corner, and whether they are exact.
type Envelope = (DVec3, DVec3, bool);

/// Remembers the last answer until the question changes, because panels are drawn from new for every picture.
struct Memo<K, V>(RefCell<Option<(K, V)>>);

impl<K: PartialEq, V: Clone> Memo<K, V> {
    fn get(&self, key: K, work: impl FnOnce() -> V) -> V {
        let mut last = self.0.borrow_mut();
        match &*last {
            Some((k, v)) if *k == key => v.clone(),
            _ => last.insert((key, work())).1.clone(),
        }
    }
}

impl Document {
    pub fn new(path: PathBuf, model: Model) -> Self {
        let nodes = &model.structure.nodes;
        let mut levels: Vec<usize> = Vec::with_capacity(nodes.len());
        let mut ends: Vec<usize> = (1..=nodes.len()).collect();
        for node in nodes {
            levels.push(usize::try_from(node.parent).map_or(0, |p| levels[p] + 1));
        }
        for (i, node) in nodes.iter().enumerate().rev() {
            if let Ok(parent) = usize::try_from(node.parent) {
                ends[parent] = ends[parent].max(ends[i]);
            }
        }
        let scene = Scene::of(&model);
        let bytes = std::fs::metadata(&path).map_or(0, |m| m.len());
        let (extent, envelope, size) = (Memo(RefCell::default()), Memo(RefCell::default()), Memo(RefCell::default()));
        let complete = model.check_complete().is_ok();
        let mut this = Self { path, bytes, collapsed: vec![false; nodes.len()], levels, ends, failed_faces: 0, complete, stamp: None, changed: false, again: false, too_large: false, revision: 0, extent, envelope, size, model, scene };
        this.count_failed();
        this
    }

    fn count_failed(&mut self) {
        self.failed_faces = shot::failed_faces(&self.model, &self.scene).len();
    }

    /// The parts that the tree shows now, from top to bottom.
    pub fn rows(&self) -> Vec<usize> {
        let mut rows = Vec::new();
        let mut i = 0;
        while i < self.ends.len() {
            rows.push(i);
            i = if self.collapsed[i] { self.ends[i] } else { i + 1 };
        }
        rows
    }

    /// Whether there is anything to fold below the top of the tree.
    pub fn folds(&self) -> bool {
        (usize::from(self.single_top())..self.ends.len()).any(|i| self.ends[i] > i + 1)
    }

    /// A single assembly at the top always stays open, or nothing would be left to see.
    pub fn fold_all(&mut self, collapsed: bool) {
        self.collapsed.fill(collapsed);
        if self.single_top() {
            self.collapsed[0] = false;
        }
    }

    fn single_top(&self) -> bool {
        self.ends.first() == Some(&self.ends.len())
    }

    /// Every body at or below this part of the tree.
    pub fn bodies(&self, node: usize) -> Range<u32> {
        let first = |node: usize| self.scene.instances.partition_point(|i| i.node < node) as u32;
        first(node)..first(self.ends[node])
    }

    pub fn finished(&self) -> usize {
        self.model.geometry.iter().flatten().filter(|g| g.header.stage == FINE).count()
    }

    /// Around all that is shown.
    pub fn extent(&self) -> Option<(DVec3, DVec3)> {
        self.extent.get(self.revision, || extent(self.scene.points(&[])))
    }

    pub fn envelope(&self, body: u32) -> Option<Envelope> {
        self.envelope.get((self.revision, body), || self.scene.envelope(body))
    }

    /// The box around all that is shown. Before everything is there, it would only be the size of some of it.
    pub fn size(&self) -> Option<Envelope> {
        if self.complete { self.size.get(self.revision, || shot::shown_envelope(&self.scene)) } else { None }
    }

    /// The largest side, if the file is an STL that is smaller than 1 and nobody has said yet what that means.
    fn tiny(&self) -> Option<f64> {
        let unknown = self.model.structure.units() != "mm";
        self.size().filter(|_| unknown).map(|(low, high, _)| (high - low).max_element()).filter(|size| *size < 1.)
    }

    fn change(&mut self, edit: impl FnOnce(&mut Show)) {
        let mut show = self.scene.show().clone();
        edit(&mut show);
        self.revision += u32::from(show.hidden != self.scene.show().hidden);
        self.scene.set_show(show);
    }
}

/// What dragging with the left button does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tool {
    #[default]
    Select,
    Pan,
    ZoomBox,
    /// Clicks choose what to measure. Dragging rotates.
    Measure,
    /// The next click on a face puts the section there. Dragging rotates.
    Align,
}

/// What the measuring tool has found out about one or two items.
#[derive(Default)]
pub struct Measurement {
    pub items: Vec<Item>,
    pub values: Vec<Value>,
    pub problem: Option<String>,
    /// The nearest points of two items.
    pub closest: Option<[DVec3; 2]>,
    waiting: Option<Waiting>,
}

/// For the kernel. Dropping this stops it.
struct Waiting {
    answer: Receiver<Result<[DVec3; 2], String>>,
    basis: Basis,
    _wanted: Arc<()>,
}

impl Measurement {
    pub fn busy(&self) -> bool {
        self.waiting.is_some()
    }

    fn found(&mut self, points: [DVec3; 2], basis: Basis) {
        self.values.insert(0, measure::apart(points, basis));
        self.closest = Some(points);
    }
}

/// The exact lines of a cut, with the bodies that they are for, and the plane in their own coordinates.
type Lines = (Vec<u32>, Section, Geometry);

/// Lines on their way from the kernel. Dropping this stops it.
struct Tracing {
    lines: Receiver<Result<Lines, String>>,
    _wanted: Arc<()>,
}

/// How long the camera takes to another view, in seconds.
const GLIDE: f64 = 0.35;

/// The camera on its way to another view, and since when.
pub struct Glide {
    from: Camera,
    to: Camera,
    began: Option<f64>,
}

pub struct App {
    pub document: Option<Document>,
    pub loading: Option<Loading>,
    pub error: Option<String>,
    pub camera: Camera,
    pub gliding: Option<Glide>,
    /// The user has moved the camera. Until then it follows the model.
    pub touched: bool,
    /// What the camera was last fitted to.
    fitted: Option<(u32, [u32; 4], f32, DMat3)>,
    /// The last file that was asked for, also if it could not be opened.
    last: Option<PathBuf>,
    /// There may be texts in letters that have not been needed before.
    pub new_texts: bool,
    /// Where the 3D view is in the window: left, top, width and height in pixels.
    pub place: [u32; 4],
    /// Pixels per point.
    pub scale: f32,
    pub display: Display,
    /// The one on the screen.
    pub theme: &'static Theme,
    pub tool: Tool,
    pub measurement: Measurement,
    pub section: Option<Section>,
    /// The point of the plane that it turns around, where its handles are.
    pub hub: DVec3,
    /// The section while it is switched off, and its hub.
    pub put_away: Option<(Section, DVec3)>,
    /// Its settings are open.
    pub section_box: bool,
    tracing: Option<Tracing>,
    /// What was shown when the lines of the cut were last asked for. None after the plane has moved.
    traced: Option<u32>,
    /// Why there are no exact lines.
    pub untraced: Option<String>,
    pub selection: Vec<Id>,
    /// What a click would take now, and what lights up to show it.
    pub aimed: Option<Item>,
    pub hovered: Option<Id>,
    /// What that depends on: the pixel, and whether Shift is down. None after the model has changed.
    pub aim: Option<(DVec2, Camera, Tool, bool, Option<Section>)>,
    /// Finding that out took longer than one picture may.
    pub slow: bool,
    /// Scroll the tree to this part.
    pub reveal: Option<usize>,
    pub sidebar: bool,
    pub settings: Settings,
    /// In bytes. Only known while the preferences are open.
    pub cache_size: Option<u64>,
    /// The files before and after this one. Only known while the menu is open.
    pub beside: Option<[Option<PathBuf>; 2]>,
    pub dialog: Option<Dialog>,
    /// The keyboard was on a field or a button in the last picture.
    pub focused: bool,
    /// Something that has just been done, and until when to say so.
    pub toast: Option<(&'static str, f64)>,
    /// When the last pictures were drawn, without a pause in between, and how many a second that was.
    pub frames: Vec<f64>,
    pub rate: Option<f64>,
    /// The lines of the licenses. Only there while they are shown.
    pub notices: Option<Vec<String>>,
    /// The answer to whether the file has changed.
    looking: Option<Receiver<bool>>,
    /// A file that is being written, and how that went.
    saving: Option<(PathBuf, Receiver<Result<(), String>>)>,
    /// Makes the window call `receive`, from any thread.
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl App {
    pub fn new(settings: Settings, wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        Self {
            document: None,
            loading: None,
            error: None,
            camera: home(settings.display.up),
            gliding: None,
            touched: false,
            fitted: None,
            last: None,
            new_texts: true,
            place: [0, 0, 1, 1],
            scale: 1.,
            display: settings.display,
            theme: &theme::DARK,
            tool: Tool::Select,
            measurement: Measurement::default(),
            section: None,
            hub: DVec3::ZERO,
            put_away: None,
            section_box: false,
            tracing: None,
            traced: None,
            untraced: None,
            selection: Vec::new(),
            aimed: None,
            hovered: None,
            aim: None,
            slow: false,
            reveal: None,
            sidebar: true,
            settings,
            cache_size: None,
            beside: None,
            dialog: None,
            focused: false,
            toast: None,
            frames: Vec::new(),
            rate: None,
            notices: None,
            looking: None,
            saving: None,
            wake,
        }
    }

    /// What is open stays on screen until the first part of the new file is there.
    pub fn open(&mut self, path: PathBuf) {
        let file = path.clone();
        self.start(path, move |on| load::open(&file, true, on));
    }

    /// Reads the file again. What was looked at stays in view.
    pub fn reload(&mut self) {
        if let Some(path) = self.last.clone() {
            self.open(path);
        }
    }

    /// Has somebody saved the file again? On another thread, because a network drive that is gone takes half a minute to
    /// say so.
    pub fn look_for_changes(&mut self) {
        let Some((path, Some(before))) = self.document.as_ref().map(|d| (d.path.clone(), d.stamp)) else { return };
        if self.looking.is_some() {
            return;
        }
        let ((sender, answer), wake) = (channel(), self.wake.clone());
        std::thread::spawn(move || {
            let _ = sender.send(stamp(&path).is_some_and(|now| now != before));
            wake();
        });
        self.looking = Some(answer);
    }

    /// Of an STL file, if that is wanted and has not happened yet.
    pub fn find_edges(&mut self) {
        let Some(document) = self.document.as_ref().filter(|d| self.settings.stl_edges && d.complete && d.model.structure.mesh && d.model.summary.defects.is_none()) else { return };
        if self.loading.is_some() {
            return; // another file is on its way, or this has started already
        }
        let mut model = document.model.clone();
        self.start(document.path.clone(), move |on| {
            model.find_edges()?;
            on(Event::Body(model.geometry[0].clone().expect("a mesh is one body")));
            Ok(model)
        });
        self.loading.as_mut().expect("just started").arrived = true;
    }

    fn start(&mut self, path: PathBuf, read: impl FnOnce(&mut dyn FnMut(Event) -> bool) -> Result<Model, String> + Send + 'static) {
        let (sender, messages) = channel();
        let (wake, file) = (self.wake.clone(), path.clone());
        std::thread::spawn(move || {
            let _ = sender.send(Message::Stamp(stamp(&file)));
            let result = read(&mut |event| {
                let news = !matches!(event, Event::Waiting);
                let wanted = sender.send(Message::Event(event)).is_ok();
                if news {
                    wake();
                }
                wanted
            });
            let _ = sender.send(Message::Done(result));
            wake();
        });
        if let (Some(Loading { arrived: true, .. }), Some(document)) = (&self.loading, &mut self.document) {
            document.count_failed(); // it stays on screen as far as it got
            document.complete |= document.model.check_complete().is_ok(); // an STL that was still being sorted
        }
        self.error = None;
        self.new_texts = true;
        self.last = Some(path.clone());
        self.loading = Some(Loading { path, messages, arrived: false, stamp: None });
    }

    pub fn saving(&self) -> bool {
        self.saving.is_some()
    }

    /// Before the program ends, or the file would be missing without a word.
    pub fn finish_saving(&self) {
        if let Some((_, done)) = &self.saving {
            let _ = done.recv();
        }
    }

    /// Makes a file and writes it, on another thread.
    pub fn save(&mut self, path: PathBuf, make: impl FnOnce() -> Result<Vec<u8>, String> + Send + 'static) {
        let (sender, done) = channel();
        let (wake, target) = (self.wake.clone(), path.clone());
        std::thread::spawn(move || {
            let _ = sender.send(make().and_then(|bytes| save(&target, &bytes)));
            wake();
        });
        self.saving = Some((path, done));
    }

    /// Takes in what has arrived since the last time.
    pub fn receive(&mut self) {
        if let Some(result) = self.saving.as_ref().and_then(|(_, done)| done.try_recv().ok()) {
            self.saving = None;
            if let Err(problem) = result {
                self.error = Some(problem);
            }
        }
        let answer = self.measurement.waiting.as_ref().and_then(|w| Some((w.answer.try_recv().ok()?, w.basis)));
        if let Some((answer, basis)) = answer {
            self.measurement.waiting = None;
            match answer {
                Ok(points) => self.measurement.found(points, basis),
                Err(problem) => self.measurement.problem = Some(problem),
            }
        }
        if let (Some(tracing), Some(document)) = (&self.tracing, &mut self.document) {
            for lines in tracing.lines.try_iter() {
                match lines {
                    Ok((bodies, plane, lines)) => {
                        document.scene.outline.extend(bodies.into_iter().map(|b| (b, (plane, lines.clone()))));
                        self.aim = None; // there is more to click now
                    }
                    Err(problem) => self.untraced = Some(problem),
                }
            }
        }
        if let Some(changed) = self.looking.as_ref().and_then(|answer| answer.try_recv().ok()) {
            self.looking = None;
            self.document.iter_mut().for_each(|d| d.changed = changed);
        }
        let Some(loading) = &self.loading else { return };
        let messages: Vec<Message> = loading.messages.try_iter().collect();
        for message in messages {
            let Some(loading) = &mut self.loading else { return };
            let (path, arrived, stamp) = (loading.path.clone(), loading.arrived, loading.stamp);
            match message {
                Message::Stamp(stamp) => loading.stamp = stamp,
                Message::Event(Event::Waiting) => {}
                Message::Event(Event::Structure(structure)) => {
                    loading.arrived = true;
                    self.show(path, Model::new(structure), stamp);
                }
                Message::Event(Event::Body(geometry)) => {
                    self.aim = None;
                    if let Some(document) = &mut self.document {
                        document.scene.add(geometry.clone());
                        document.revision += 1;
                        let body = geometry.header.body as usize;
                        document.model.geometry[body] = Some(geometry);
                    }
                }
                Message::Done(Ok(model)) => {
                    self.loading = None;
                    self.aim = None;
                    match &mut self.document {
                        Some(document) if arrived => {
                            // Somebody may have chosen a unit in the meantime.
                            let structure = std::mem::take(&mut document.model.structure);
                            document.model = Model { structure, ..model };
                            document.complete = true;
                            document.count_failed();
                            let items = std::mem::take(&mut self.measurement.items);
                            self.measure(items); // some of it may have been missing
                        }
                        _ => self.show(path, model, stamp),
                    }
                    self.find_edges();
                }
                Message::Done(Err(error)) => {
                    self.loading = None;
                    self.error = Some(error);
                    self.new_texts = true;
                    if let (true, Some(document)) = (arrived, &mut self.document) {
                        document.count_failed();
                    }
                }
            }
        }
    }

    fn show(&mut self, path: PathBuf, mut model: Model, stamp: Option<Stamp>) {
        self.settings.opened(&path);
        let (section, hub) = (self.section, self.hub);
        self.cut(None);
        let before = self.document.take().filter(|d| d.path == path);
        if let Some(before) = &before {
            // Somebody said what the numbers in this STL file mean, and that is still so. A STEP file says it itself.
            if model.structure.mesh {
                let _ = model.structure.set_units(Some(&before.model.structure.file.unit).filter(|u| !u.is_empty()).map(String::as_str));
            }
        } else {
            self.camera = home(self.display.up);
            (self.touched, self.gliding) = (false, None);
        }
        let again = before.is_some();
        self.document = Some(Document { stamp, again, ..Document::new(path, model) });
        self.selection.clear();
        self.measurement = Measurement::default();
        self.reveal = None;
        (self.aim, self.aimed, self.hovered) = (None, None, None);
        self.looking = None;
        self.fitted = None;
        if again {
            self.cut(section);
            self.hub = hub;
        } else {
            self.put_away = None;
        }
        self.new_texts = true;
        self.refresh();
    }

    /// "Loading 34 of 91 bodies"
    pub fn progress(&self) -> Option<String> {
        if let Some((path, _)) = &self.saving {
            return Some(format!("Saving {}", path.file_name().unwrap_or_default().to_string_lossy()));
        }
        let loading = self.loading.as_ref()?;
        let name = loading.path.file_name().unwrap_or_default().to_string_lossy();
        Some(match &self.document {
            Some(d) if loading.arrived && d.complete => "Looking for edges and holes".into(),
            Some(d) if loading.arrived => format!("Loading {} of {} bodies", d.finished(), d.model.geometry.len()),
            _ => format!("Opening {name}"),
        })
    }

    /// What people must know about this file. Always on screen.
    pub fn warnings(&self) -> Vec<String> {
        let Some(document) = &self.document else { return Vec::new() };
        let mut out = document.model.warnings();
        if let Some(size) = document.tiny() {
            out.push(format!("This is only {} large. If the file is in meters or inches, choose that in the sidebar", self.length(size)));
        }
        if !document.complete && !self.loading.as_ref().is_some_and(|l| l.arrived) {
            out.push(format!("Not everything was loaded: {} of {} bodies are here", document.finished(), document.model.geometry.len()));
        }
        match document.failed_faces {
            0 => {}
            1 => out.push("1 face could not be displayed".into()),
            n => out.push(format!("{n} faces could not be displayed")),
        }
        out
    }

    /// The file before or after the last one in its folder, in the order that Explorer shows them.
    pub fn neighbour(&self, step: isize) -> Option<PathBuf> {
        let open = std::path::absolute(self.last.as_ref()?).ok()?;
        let mut names: Vec<_> = std::fs::read_dir(open.parent()?).ok()?.flatten().map(|e| e.file_name()).filter(|name| readable(Path::new(name))).collect();
        names.sort_by(|a, b| {
            // SAFETY: both strings end in a zero and outlive the call.
            unsafe { StrCmpLogicalW(&HSTRING::from(a.as_os_str()), &HSTRING::from(b.as_os_str())) }.cmp(&0)
        });
        let now = names.iter().position(|name| name.eq_ignore_ascii_case(open.file_name().unwrap_or_default()))?;
        names.get(now.checked_add_signed(step)?).map(|name| open.with_file_name(name))
    }

    pub fn select(&mut self, ids: Vec<Id>) {
        self.selection = ids;
        self.refresh();
    }

    /// Adds it, or takes it away if it is there already.
    pub fn toggle(&mut self, id: Id) {
        match self.selection.iter().position(|&s| s == id) {
            Some(i) => _ = self.selection.remove(i),
            None => self.selection.push(id),
        }
        self.refresh();
    }

    pub fn use_tool(&mut self, tool: Tool) {
        self.tool = tool;
        self.measure(Vec::new());
    }

    /// Replaces what was measured before.
    pub fn measure(&mut self, items: Vec<Item>) {
        self.measurement = Measurement { items, ..Default::default() };
        self.measurement.problem = self.work_out().err();
        self.refresh();
    }

    fn work_out(&mut self) -> Result<(), String> {
        let (Some(document), now) = (&self.document, &mut self.measurement) else { return Ok(()) };
        let (model, scene) = (&document.model, &document.scene);
        let (a, b) = match now.items[..] {
            [item] => return measure::one(model, scene, item).map(|values| now.values = values),
            [a, b] => (a, b),
            _ => return Ok(()),
        };
        let Two { closest, basis, values } = measure::two(model, scene, a, b)?;
        now.values = values;
        if let Some(points) = closest {
            now.found(points, basis);
            return Ok(());
        }
        if !document.complete {
            return Err(if self.loading.is_some() { "The distance comes when the file is loaded" } else { "The file was not read to the end, so this distance cannot be measured" }.into());
        }
        let question = measure::question(model, scene, a, b)?;
        let (path, exact, wake) = (document.path.clone(), model.exact.clone(), self.wake.clone());
        let (sender, answer) = channel();
        let wanted = Arc::new(());
        let still = Arc::downgrade(&wanted);
        std::thread::spawn(move || {
            let still = || still.strong_count() > 0;
            let exact = load::exact(&path, exact.as_deref(), &mut |_| still());
            let _ = sender.send(exact.and_then(|exact| measure::ask(&Kernel::find()?, &exact, &question, &mut || still())));
            wake();
        });
        now.waiting = Some(Waiting { answer, basis, _wanted: wanted });
        Ok(())
    }

    /// Through the middle of what is shown, across the axis that points most toward the viewer.
    pub fn new_section(&self) -> Option<Section> {
        let toward = self.camera.axes.z_axis;
        // To six digits, because in the usual view from a corner all three are the same.
        let most = |axis: &DVec3| (axis.dot(toward).abs() * 1e6).round() as i64;
        self.across(DVec3::AXES.into_iter().max_by_key(most)?)
    }

    /// Like that, but across this axis.
    pub fn across(&self, axis: DVec3) -> Option<Section> {
        let toward = if axis.dot(self.camera.axes.z_axis) < 0. { -axis } else { axis };
        let ghost = self.section.is_none_or(|s| s.ghost);
        Section::at(toward, self.middle()).map(|s| s.with_ghost(ghost))
    }

    /// Moves the plane, or takes it away. The lines of the old cut are gone then, and everything that needs them.
    pub fn cut(&mut self, section: Option<Section>) {
        let plane = |s: Option<Section>| s.map(|s| (s.normal(), s.offset));
        let moved = plane(section) != plane(self.section);
        if self.section.is_none() {
            self.hub = self.middle();
        }
        self.hub = section.map_or(self.hub, |s| s.nearest(self.hub));
        self.section = section;
        if section.is_none() && self.tool == Tool::Align {
            self.use_tool(Tool::Select);
        }
        if !moved {
            return;
        }
        (self.tracing, self.traced, self.untraced) = (None, None, None);
        self.document.iter_mut().for_each(|d| d.scene.outline.clear());
        let stays = |id: &Id| !matches!(id, Id::Cut(..) | Id::CutFace(..));
        if !self.selection.iter().all(stays) {
            self.selection.retain(stays);
            self.refresh();
        }
        let items = &self.measurement.items;
        if !items.iter().filter_map(|i| i.id()).all(|id| stays(&id)) {
            self.measure(items.iter().copied().filter(|i| i.id().is_none_or(|id| stays(&id))).collect());
        }
    }

    /// Switches it on or off. It comes back as it was.
    pub fn show_section(&mut self, on: bool) {
        if on {
            let before = self.put_away.take();
            self.cut(before.map(|b| b.0).or_else(|| self.new_section()));
            self.hub = before.map_or(self.hub, |b| b.1);
        } else {
            self.put_away = self.section.map(|s| (s, self.hub));
            self.cut(None);
        }
    }

    /// Asks the kernel for the exact lines and faces of the cut, once for each plane and again for bodies that are shown later.
    /// Call this after drawing, because the picture knows which bodies are cut.
    pub fn trace(&mut self) {
        let (Some(section), Some(document)) = (self.section, &self.document) else { return };
        if !document.complete || self.traced == Some(document.revision) {
            return;
        }
        (self.traced, self.untraced) = (Some(document.revision), None);
        if document.model.structure.mesh {
            self.untraced = Some("an STL file has no exact shapes".into());
            return;
        }
        let mut cuts: Vec<(usize, Section)> = Vec::new();
        let mut bodies: Vec<Vec<u32>> = Vec::new();
        let mut known = HashMap::new(); // most of a thousand screws are cut in the same way
        for id in document.scene.cuts().0.iter().map(|id| id.body()).filter(|b| !document.scene.outline.contains_key(b)) {
            let instance = &document.scene.instances[id as usize];
            let plane = section.seen_from(&instance.world);
            let number = *known.entry((instance.body, plane.to_string())).or_insert_with(|| {
                cuts.push((instance.body, plane));
                bodies.push(Vec::new());
                cuts.len() - 1
            });
            bodies[number].push(id);
        }
        if cuts.is_empty() {
            return;
        }
        let (path, exact, wake) = (document.path.clone(), document.model.exact.clone(), self.wake.clone());
        let (sender, lines) = channel();
        let wanted = Arc::new(());
        let still = Arc::downgrade(&wanted);
        std::thread::spawn(move || {
            let still = || still.strong_count() > 0;
            let mut take = |found: Option<(usize, Geometry)>| {
                if let Some((i, lines)) = found {
                    let _ = sender.send(Ok((std::mem::take(&mut bodies[i]), cuts[i].1, lines)));
                    wake();
                }
                still()
            };
            let exact = load::exact(&path, exact.as_deref(), &mut |_| still());
            if let Err(problem) = exact.and_then(|exact| load::outlines(&Kernel::find()?, &exact, &cuts, &mut take)) {
                let _ = sender.send(Err(problem));
                wake();
            }
        });
        self.tracing = Some(Tracing { lines, _wanted: wanted });
    }

    /// For tests: the kernel has sent all lines of the cut, or there are none.
    #[cfg(test)]
    pub fn traced_all(&self) -> bool {
        let traced = |d: &Document| d.scene.cuts().0.iter().all(|id| d.scene.outline.contains_key(&id.body()));
        self.untraced.is_some() || self.document.as_ref().is_some_and(traced)
    }

    /// Says what the numbers in an STL file mean. Everything has another size then.
    pub fn set_units(&mut self, name: &str) {
        let Some(document) = &mut self.document else { return };
        if let Err(problem) = document.model.structure.set_units(Some(name)) {
            self.error = Some(problem);
            return;
        }
        document.scene.place(&document.model.structure);
        document.revision += 1;
        self.cut(None);
        self.put_away = None;
        self.measure(Vec::new());
        self.home();
        self.camera = self.gliding.take().map_or(self.camera, |way| way.to); // everything has another size
    }

    /// Puts the section on this face, or through its axis.
    pub fn align(&mut self, id: Id) {
        let Some(document) = &self.document else { return };
        match measure::along(&document.model, &document.scene, id, self.camera.axes.z_axis) {
            Ok(plane) => {
                self.hub = self.middle();
                self.cut(Some(plane.with_ghost(self.section.is_none_or(|s| s.ghost))));
                self.use_tool(Tool::Select);
            }
            Err(problem) => self.error = Some(problem),
        }
    }

    /// Shows the part of the tree that this belongs to.
    pub fn show_in_tree(&mut self, id: Id) {
        let Some(document) = &mut self.document else { return };
        let node = document.scene.instances[id.body() as usize].node;
        let mut above = node;
        while let Ok(parent) = usize::try_from(document.model.structure.nodes[above].parent) {
            document.collapsed[parent] = false;
            above = parent;
        }
        self.reveal = Some(node);
    }

    pub fn set_hidden(&mut self, bodies: impl IntoIterator<Item = u32>, hidden: bool) {
        self.change_hidden(|all| bodies.into_iter().for_each(|b| all[b as usize] = hidden));
    }

    pub fn isolate(&mut self, bodies: impl IntoIterator<Item = u32>) {
        self.change_hidden(|all| {
            all.fill(true);
            bodies.into_iter().for_each(|b| all[b as usize] = false);
        });
    }

    pub fn show_all(&mut self) {
        self.change_hidden(|all| all.fill(false));
    }

    fn change_hidden(&mut self, edit: impl FnOnce(&mut Vec<bool>)) {
        self.touched = true; // the rest should stay where it is
        self.aim = None;
        if let Some(document) = &mut self.document {
            document.change(|show| edit(&mut show.hidden));
        }
    }

    /// Call this after changing the selection or the colors.
    pub fn refresh(&mut self) {
        if let Some(document) = &mut self.document {
            let measured = || self.measurement.items.iter().filter_map(|item| if let Item::Whole(id) = item { Some(*id) } else { None });
            document.change(|show| {
                show.highlighted = if self.tool == Tool::Measure { measured().collect() } else { self.selection.clone() };
                show.colors = self.display.colors;
            });
        }
    }

    /// Looks from another direction, at everything that is shown.
    pub fn look(&mut self, from: Camera) {
        self.fit();
        *self.gliding.as_mut().map_or(&mut self.camera, |way| &mut way.to) = from;
    }

    /// Goes on to the next view of the cube, also while the camera is still on its way to one.
    pub fn step(&mut self, right: i32, higher: i32) {
        let now = self.gliding.as_ref().map_or(self.camera, |way| way.to);
        self.look(now.step(right, higher, self.display.up));
    }

    /// Moves the camera on its way to another view. The time is in seconds.
    pub fn glide(&mut self, now: f64) {
        let Some(way) = &mut self.gliding else { return };
        let part = (now - *way.began.get_or_insert(now)) / GLIDE;
        if part < 1. {
            self.camera = way.from.toward(&way.to, part * part * (3. - 2. * part)); // faster and faster, then slower and slower
        } else {
            (self.camera, self.gliding) = (way.to, None);
        }
    }

    /// The user moves the camera now.
    pub fn steer(&mut self) {
        (self.touched, self.gliding) = (true, None);
    }

    pub fn home(&mut self) {
        self.look(home(self.display.up));
    }

    pub fn fit(&mut self) {
        self.touched = false;
        self.fitted = None;
        // In the direction that it is turning to, if it is on its way.
        let to = self.gliding.as_ref().map_or(self.camera, |way| way.to);
        self.gliding = (!self.settings.snap).then_some(Glide { from: self.camera, to, began: None });
    }

    pub fn set_up(&mut self, up: Up) {
        if up != self.display.up {
            self.display.up = up;
            self.home();
        }
    }

    /// Keeps everything in the picture, unless the user has moved the camera.
    pub fn follow(&mut self) {
        let Some(document) = &self.document else { return };
        // Moving around before there is anything to see would leave the camera far too close.
        self.touched &= document.again || document.model.geometry.iter().any(Option::is_some);
        let camera = self.gliding.as_mut().map_or(&mut self.camera, |way| &mut way.to);
        let now = Some((document.revision, self.place, self.scale, camera.axes));
        if !self.touched && self.fitted != now {
            self.fitted = now;
            let [width, height] = [self.place[2], self.place[3]].map(f64::from);
            // The bar at the bottom should not cover the model, and it looks best in the middle.
            let free = (height - 2. * BAR * f64::from(self.scale)).max(height / 2.);
            camera.fit(document.scene.points(&[]), width / free);
            camera.height *= height / free;
        }
    }

    /// The middle of what is shown.
    pub fn middle(&self) -> DVec3 {
        let around = self.document.as_ref().and_then(Document::extent);
        around.map_or(self.camera.target, |(low, high)| (low + high) / 2.)
    }

    pub fn pixel(&self, x: f32, y: f32) -> DVec2 {
        DVec2::new(f64::from(x * self.scale) - f64::from(self.place[0]), f64::from(y * self.scale) - f64::from(self.place[1]))
    }

    pub fn view(&self) -> View {
        let [_, _, width, height] = self.place;
        let floor = self.document.as_ref().filter(|_| self.display.floor).and_then(|d| floor(d.extent()?, self.display.up));
        let edges = self.display.edges && (self.settings.stl_edges || self.document.as_ref().is_none_or(|d| !d.model.structure.mesh));
        let hovered = self.hovered.filter(|id| !matches!(id, Id::Cut(..) | Id::CutFace(..))); // the panels light those up
        View { camera: self.camera, width, height, style: self.display.style, edges, palette: self.theme.palette(), scale: self.scale, floor, section: self.section, hovered, outline: false }
    }

    pub fn length(&self, mm: f64) -> String {
        if self.display.inches { format!("{} in", number(mm / 25.4, 4)) } else { millimeters(mm) }
    }

    pub fn value(&self, value: &Value) -> String {
        let amount = match value.kind {
            Kind::Length => self.length(value.amount),
            Kind::Area => self.area(value.amount),
            Kind::Angle => format!("{}°", number(value.amount, 3)),
        };
        match value.basis {
            Basis::Exact => amount,
            Basis::Fitted => format!("{amount} (recognized)"),
            Basis::Sampled => format!("about {amount}"),
        }
    }

    pub fn area(&self, mm2: f64) -> String {
        if self.display.inches { format!("{} in²", number(mm2 / 25.4 / 25.4, 4)) } else { format!("{} mm²", number(mm2, 3)) }
    }
}


/// What the bar at the bottom needs, in points.
const BAR: f64 = 54.;

fn home(up: Up) -> Camera {
    Camera::named("iso").expect("a view with that name").with_up(up)
}

pub fn readable(path: &Path) -> bool {
    path.extension().is_some_and(|x| EXTENSIONS.iter().any(|e| x.eq_ignore_ascii_case(e)))
}

fn floor((low, high): (DVec3, DVec3), up: Up) -> Option<Floor> {
    let size = low.distance(high);
    if size <= 0. {
        return None;
    }
    // 1, 2 or 5 times a power of ten, about ten to the model.
    let power = 10f64.powf((size / 10.).log10().floor());
    let cell = [5., 2., 1.].into_iter().map(|n| n * power).find(|&c| c <= size / 10.).unwrap_or(power);
    let middle = (low + high) / 2.;
    // On a line, so that the lines are at round numbers.
    let line = |v: f64| (v / cell).round() * cell;
    Some(match up {
        Up::Z => Floor { middle: DVec3::new(line(middle.x), line(middle.y), low.z), cell: [DVec3::X * cell, DVec3::Y * cell], reach: size * 1.5 / cell },
        Up::Y => Floor { middle: DVec3::new(line(middle.x), low.y, line(middle.z)), cell: [DVec3::Z * cell, DVec3::X * cell], reach: size * 1.5 / cell },
    })
}

/// A name for people, also if the file has none.
pub fn name_of(structure: &Structure, node: usize) -> &str {
    let node = &structure.nodes[node];
    let part = usize::try_from(node.body).map_or("", |b| structure.bodies[b].name.as_str());
    short([node.name.as_str(), part].into_iter().find(|n| !n.trim().is_empty()).unwrap_or("(no name)"))
}

/// Laying out a text of megabytes, which a file may well contain, would take minutes.
pub fn short(text: &str) -> &str {
    text.char_indices().nth(1000).map_or(text, |(end, _)| &text[..end])
}

/// Every text of the file that the panels can show.
pub fn texts(structure: &Structure) -> impl Iterator<Item = &String> {
    let file = &structure.file;
    let properties = structure.bodies.iter().flat_map(|b| b.properties.iter().flat_map(|(name, value)| [name, value]));
    let parts = structure.bodies.iter().flat_map(|b| [&b.name, &b.part_id, &b.description, &b.material].into_iter().chain(&b.layers));
    [&file.name, &file.description, &file.author, &file.organization, &file.system, &file.preprocessor].into_iter().chain(structure.nodes.iter().map(|n| &n.name)).chain(parts).chain(properties)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::sync::mpsc::Sender;
    use std::time::{Duration, Instant};

    fn model(name: &str) -> Model {
        let path = format!("{}/../core/tests/fixtures/{name}.skim", env!("CARGO_MANIFEST_DIR"));
        load::open(path.as_ref(), false, &mut |_| true).unwrap()
    }

    fn app() -> App {
        App { place: [0, 0, 640, 480], ..App::new(Settings::default(), Arc::new(|| ())) }
    }

    /// Opens a file whose events the test sends itself.
    fn opening(app: &mut App, name: &str) -> Sender<Result<Event, Result<Model, String>>> {
        let (sender, events) = channel();
        app.start(name.into(), move |on| {
            for event in events {
                match event {
                    Ok(event) => {
                        if !on(event) {
                            break;
                        }
                    }
                    Err(result) => return result,
                }
            }
            Err("stopped".into())
        });
        sender
    }

    fn until(app: &mut App, done: impl Fn(&App) -> bool) {
        let began = Instant::now();
        while !done(app) {
            assert!(began.elapsed() < Duration::from_secs(5), "nothing arrived");
            app.receive();
            std::thread::yield_now();
        }
        app.follow();
    }

    pub fn opened(name: &str) -> App {
        opened_as(model(name), name)
    }

    /// The same model as an STL file, enlarged this many times.
    pub fn opened_mesh(name: &str, scale: f64) -> App {
        let mut model = model(name);
        for node in &mut model.structure.nodes {
            node.transform = Some(std::array::from_fn(|i| if i % 5 == 0 { scale } else { 0. }));
        }
        let mesh = stl::read(&stl::write(&model, None).unwrap()).unwrap();
        let mut model = Model::new(mesh.structure(name));
        model.geometry[0] = Some(mesh.body().unwrap());
        opened_as(model, name)
    }

    fn opened_as(model: Model, name: &str) -> App {
        let mut app = app();
        app.settings.snap = true;
        opening(&mut app, name).send(Err(Ok(model))).unwrap();
        until(&mut app, |a| a.document.is_some());
        app
    }

    #[test]
    fn an_stl_is_in_mm_until_somebody_says_otherwise() {
        let mut app = opened_mesh("block", 1.);
        let size = |app: &App| app.document.as_ref().unwrap().size().map(|(low, high, exact)| ((high - low).round().to_array(), exact)).unwrap();
        assert_eq!((size(&app), app.warnings()), (([10., 20., 30.], false), vec![]));
        app.cut(app.new_section());
        app.set_units("in");
        assert_eq!((size(&app), app.section), (([254., 508., 762.], false), None));
        // Nor does one come back that was switched off, which would now be far away from the model.
        app.cut(Section::at(DVec3::Z, DVec3::Z * 300.));
        app.show_section(false);
        app.set_units("mm");
        assert_eq!(size(&app).0, [10., 20., 30.]);
        app.show_section(true);
        assert_eq!(app.section, app.across(app.section.unwrap().normal()), "through the middle again");

        let mut tiny = opened_mesh("block", 0.01);
        assert!(tiny.warnings()[0].starts_with("This is only 0.3 mm large"), "{:?}", tiny.warnings());
        tiny.set_units("mm");
        assert_eq!(tiny.warnings(), [""; 0], "that is an answer too");
        assert_eq!(opened("tiny").warnings(), [""; 0], "a STEP file has a unit");
    }

    #[test]
    fn edges_of_an_stl_are_only_looked_for_on_request() {
        let mut app = opened_mesh("block", 1.);
        let edges = |a: &App| a.document.as_ref().unwrap().scene.geometry(0).unwrap().edges().len();
        assert!(app.loading.is_none() && edges(&app) == 0 && !app.view().edges);
        app.settings.stl_edges = true;
        app.find_edges();
        assert_eq!(app.progress().as_deref(), Some("Looking for edges and holes"));
        app.set_units("cm"); // must not be lost
        app.follow();
        let camera = app.camera;
        until(&mut app, |a| a.loading.is_none());
        assert!(edges(&app) == 12 && app.view().edges && app.camera == camera);
        let model = &app.document.as_ref().unwrap().model;
        assert_eq!((model.structure.file.unit.as_str(), model.summary.defects.as_ref().map(|d| d.closed())), ("cm", Some(true)));
        app.find_edges();
        assert!(app.loading.is_none(), "once is enough");
        app.settings.stl_edges = false;
        assert!(!app.view().edges);

        // The next file, with the option on from the start.
        let mut app = app_with_edges();
        let mesh = opened_mesh("block", 1.).document.unwrap().model;
        opening(&mut app, "next").send(Err(Ok(mesh))).unwrap();
        until(&mut app, |a| a.document.is_some() && a.loading.is_none());
        assert_eq!(edges(&app), 12);
    }

    fn app_with_edges() -> App {
        let mut app = app();
        app.settings.stl_edges = true;
        app
    }

    #[test]
    fn a_file_is_written_beside_the_work() {
        let folder = std::env::temp_dir().join(format!("skimview saving {}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let mut app = opened("block");
        let model = app.document.as_ref().unwrap().model.clone();
        app.save(folder.join("a.stl"), move || stl::write(&model, None));
        assert_eq!(app.progress().as_deref(), Some("Saving a.stl"));
        until(&mut app, |a| a.progress().is_none());
        assert!(app.error.is_none() && stl::read(&std::fs::read(folder.join("a.stl")).unwrap()).is_ok());
        app.save(folder.join("slow.stl"), || {
            std::thread::sleep(std::time::Duration::from_millis(30));
            Ok(vec![1])
        });
        app.finish_saving();
        assert!(folder.join("slow.stl").is_file());
        app.save(folder.join("no/such/folder.stl"), || Ok(vec![1]));
        until(&mut app, |a| a.progress().is_none());
        assert!(app.error.as_ref().unwrap().contains("cannot write"));
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// Somebody works on a part, and saves it again and again.
    #[test]
    fn a_file_that_was_saved_again_is_noticed_and_keeps_the_view() {
        let folder = std::env::temp_dir().join(format!("skimview reload {}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("part.stl");
        let save = |scale: f64| std::fs::write(&file, stl::write(&opened_mesh("block", scale).document.unwrap().model, None).unwrap()).unwrap();
        let size = |a: &App| a.document.as_ref().unwrap().size().map(|(low, high, _)| (high - low).round().to_array()).unwrap();
        let looks = |app: &mut App| {
            app.look_for_changes();
            until(app, |a| a.looking.is_none());
            app.document.as_ref().unwrap().changed
        };
        save(1.);
        let mut app = app();
        app.open(file.clone());
        until(&mut app, |a| a.document.is_some() && a.loading.is_none());
        assert!(!looks(&mut app), "nothing has happened yet");
        app.set_units("cm");
        app.follow();
        app.cut(app.new_section());
        app.camera.orbit(30., 10., DVec3::ZERO, Up::Z);
        app.touched = true;
        app.select(vec![Id::Body(0)]);
        let (camera, section) = (app.camera, app.section);

        save(2.);
        std::fs::File::options().write(true).open(&file).unwrap().set_modified(SystemTime::now() + Duration::from_secs(5)).unwrap();
        assert!(looks(&mut app));
        assert_eq!(size(&app), [100., 200., 300.], "only when asked");
        app.reload();
        until(&mut app, |a| a.loading.is_none());
        assert_eq!((size(&app), app.camera, app.section), ([200., 400., 600.], camera, section));
        assert!(app.touched && app.selection.is_empty() && !looks(&mut app));

        // A file that is gone cannot be opened again, and what is there stays.
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(!looks(&mut app));
        app.reload();
        until(&mut app, |a| a.loading.is_none());
        assert!(app.error.take().is_some() && size(&app) == [200., 400., 600.]);

        // Body by body, the camera must not move either. Another file starts from the beginning.
        let block = model("block");
        for (name, stays) in [("a", false), ("a", true), ("b", false)] {
            let sender = opening(&mut app, name);
            sender.send(Ok(Event::Structure(block.structure.clone()))).unwrap();
            until(&mut app, |a| a.loading.as_ref().unwrap().arrived);
            assert_eq!(app.camera.axes == camera.axes, stays, "{name}");
            (app.camera, app.touched) = (camera, true);
            sender.send(Ok(Event::Body(block.geometry[0].clone().unwrap()))).unwrap();
            sender.send(Err(Ok(block.clone()))).unwrap();
            until(&mut app, |a| a.loading.is_none());
            app.camera = camera;
        }
    }

    #[test]
    fn a_cut_through_an_stl_does_not_need_the_kernel() {
        let mut app = opened_mesh("block", 1.);
        app.cut(app.new_section());
        app.trace();
        assert!(app.tracing.is_none() && app.untraced.is_some());
    }

    #[test]
    fn arriving_bodies_move_the_camera_until_it_is_touched() {
        let (mut app, model) = (app(), model("nested_assembly_colors"));
        let bodies: Vec<_> = model.geometry.iter().flatten().cloned().collect();
        let events = opening(&mut app, "a.step");
        let count = |n: usize| move |a: &App| a.document.as_ref().is_some_and(|d| d.finished() == n);
        events.send(Ok(Event::Structure(model.structure.clone()))).unwrap();
        until(&mut app, count(0));
        assert_eq!(app.progress().unwrap(), format!("Loading 0 of {} bodies", bodies.len()));
        app.touched = true; // too early to count
        app.follow();
        let empty = app.camera;
        events.send(Ok(Event::Body(bodies[0].clone()))).unwrap();
        until(&mut app, count(1));
        assert_ne!(app.camera, empty);
        assert_eq!(app.warnings(), [""; 0]);
        app.touched = true;
        let mine = app.camera;
        events.send(Ok(Event::Body(bodies[1].clone()))).unwrap();
        until(&mut app, count(2));
        assert_eq!(app.camera, mine);
        events.send(Err(Ok(model))).unwrap();
        until(&mut app, |a| a.loading.is_none());
        assert_eq!(app.camera, mine);
        assert!(app.document.unwrap().model.summary.envelope.is_some());
    }

    #[test]
    fn nothing_of_an_earlier_file_arrives_after_a_new_one_is_opened() {
        let (mut app, model) = (app(), model("nested_assembly_colors"));
        let first = opening(&mut app, "first.step");
        first.send(Ok(Event::Structure(model.structure.clone()))).unwrap();
        until(&mut app, |a| a.document.is_some());
        let second = opening(&mut app, "second.step");
        // What was shown stays until the new file has something to show.
        assert_eq!(app.document.as_ref().unwrap().path, Path::new("first.step"));
        // The thread that reads the first file is told to stop at its next event.
        let began = Instant::now();
        while first.send(Ok(Event::Waiting)).is_ok() {
            assert!(began.elapsed() < Duration::from_secs(5), "the first file is still being read");
        }
        second.send(Err(Err("no good".into()))).unwrap();
        until(&mut app, |a| a.error.is_some());
        assert_eq!((app.error.as_deref(), app.loading.is_none()), (Some("no good"), true));
        assert_eq!(app.document.as_ref().unwrap().path, Path::new("first.step"));
        // What is left of the first file must not look finished.
        assert_eq!(app.warnings(), ["Not everything was loaded: 0 of 2 bodies are here"]);
    }

    #[test]
    fn an_stl_that_was_left_while_it_was_sorted_is_complete() {
        let (mut app, model) = (app(), opened_mesh("block", 1.).document.unwrap().model);
        let events = opening(&mut app, "a.stl");
        events.send(Ok(Event::Structure(model.structure.clone()))).unwrap();
        events.send(Ok(Event::Body(model.geometry[0].clone().unwrap()))).unwrap();
        until(&mut app, |a| a.document.as_ref().is_some_and(|d| d.finished() == 1));
        opening(&mut app, "b.stl").send(Err(Err("no good".into()))).unwrap();
        until(&mut app, |a| a.error.is_some());
        assert_eq!(app.warnings(), [""; 0]);
    }

    #[test]
    fn a_kernel_that_stops_halfway_leaves_a_warning() {
        let (mut app, model) = (app(), model("nested_assembly_colors"));
        let events = opening(&mut app, "a.step");
        events.send(Ok(Event::Structure(model.structure.clone()))).unwrap();
        events.send(Ok(Event::Body(model.geometry[0].clone().unwrap()))).unwrap();
        events.send(Err(Err("crashed".into()))).unwrap();
        until(&mut app, |a| a.error.is_some());
        app.error = None; // closed by the user
        assert_eq!(app.warnings(), ["Not everything was loaded: 1 of 2 bodies are here"]);
        assert_eq!(opened("nested_assembly_colors").warnings(), [""; 0]);
    }

    #[test]
    fn the_lines_of_a_cut_are_gone_when_it_moves() {
        let mut app = opened("block");
        app.cut(app.new_section());
        app.select(vec![Id::Cut(0, 0), Id::Body(0)]);
        app.cut(app.section.map(|s| s.with_ghost(false)));
        assert_eq!(app.selection.len(), 2, "the plane is where it was");
        app.cut(app.section.map(Section::flipped));
        assert_eq!(app.selection, [Id::Body(0)]);
        opening(&mut app, "cylinder").send(Err(Ok(model("cylinder")))).unwrap();
        until(&mut app, |a| a.loading.is_none());
        assert!(app.section.is_none(), "another file starts whole");
    }

    #[test]
    fn hide_isolate_and_show_all() {
        let mut app = opened("nested_assembly_colors");
        let hidden = |a: &App| a.document.as_ref().unwrap().scene.show().hidden.clone();
        let count = hidden(&app).len() as u32;
        assert!(count > 2);
        app.set_hidden(0..1, true);
        assert_eq!(hidden(&app).iter().filter(|h| **h).count(), 1);
        app.isolate(1..2);
        assert_eq!(hidden(&app).iter().position(|h| !h), Some(1));
        assert_eq!(hidden(&app).iter().filter(|h| !**h).count(), 1);
        app.show_all();
        assert!(hidden(&app).iter().all(|h| !h));
        let before = app.camera;
        app.follow();
        assert_eq!(app.camera, before);
    }

    #[test]
    fn the_tree_folds_and_knows_the_bodies_below_each_part() {
        let mut app = opened("nested_assembly_colors");
        let document = app.document.as_mut().unwrap();
        let (nodes, bodies) = (document.model.structure.nodes.len(), document.scene.instances.len() as u32);
        assert_eq!(document.rows(), (0..nodes).collect::<Vec<_>>());
        assert_eq!(document.bodies(0), 0..bodies);
        let inner = (1..nodes).find(|&n| document.bodies(n).len() > 1).expect("an assembly in the assembly");
        document.collapsed[inner] = true;
        assert_eq!(document.rows().len(), nodes - (document.ends[inner] - inner - 1));
        let below = document.bodies(inner).start;
        app.show_in_tree(Id::Face(below, 0));
        let document = app.document.as_ref().unwrap();
        assert!(!document.collapsed[inner]);
        assert_eq!(app.reveal, Some(document.scene.instances[below as usize].node));
    }

    #[test]
    fn next_and_previous_file_in_the_order_of_explorer() {
        let folder = std::env::temp_dir().join(format!("skimviewer-next-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        for name in ["part10.step", "part2.STP", "Part1.step", "notes.txt", "part3.stl.bak"] {
            std::fs::write(folder.join(name), "").unwrap();
        }
        let mut app = app();
        assert_eq!(app.neighbour(1), None);
        let mut from = |name: &str, step| {
            let _ = opening(&mut app, folder.join(name).to_str().unwrap()).send(Err(Err("damaged".into())));
            until(&mut app, |a| a.loading.is_none());
            app.neighbour(step).map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        };
        let found = [from("Part1.step", 1), from("part2.STP", 1), from("part10.step", 1), from("part10.step", -1), from("part1.step", -1), from("gone.step", 1)];
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(found, [Some("part2.STP".into()), Some("part10.step".into()), None, Some("part2.STP".into()), None, None]);
    }

    #[test]
    fn numbers_in_both_units() {
        let mut app = app();
        assert_eq!((app.length(25.4), app.area(645.16)), ("25.4 mm".into(), "645.16 mm²".into()));
        app.display.inches = true;
        assert_eq!((app.length(25.4), app.length(1.5875), app.area(645.16)), ("1 in".into(), "0.0625 in".into(), "1 in²".into()));
    }

    #[test]
    fn the_floor_has_round_cells_under_the_model() {
        let app = opened("block"); // 10 x 20 x 30 mm around the origin
        let around = app.document.as_ref().unwrap().extent().unwrap();
        let f = floor(around, Up::Z).unwrap();
        assert_eq!((f.middle, f.cell[0].length()), (DVec3::new(0., 0., -15.), 2.));
        let f = floor(around, Up::Y).unwrap();
        assert!((f.middle.y + 10.).abs() < 1e-9 && f.cell[0].cross(f.cell[1]).y > 0.);
    }
}
