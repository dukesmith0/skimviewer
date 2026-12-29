//! One model at a time, and one function for each thing that can be asked about it. The command line and the MCP server
//! both call these, so that they give the same answers.

use crate::folders::Folders;
use crate::request::{self, Check, Diff, FOUR, Find, Inspect, Measure, NO_DIRECTION, NO_RADIUS, Render, hex};
use serde_json::{Value, json};
use skimview_core::camera::{Camera, VIEWS};
use skimview_core::check::{self, Limit};
use skimview_core::diff::{self, Side};
use skimview_core::features::{self, Bend, Feature};
use skimview_core::inspect::{FEATURES, Matter};
use skimview_core::load::Kernel;
use skimview_core::mass::{self, Mass};
use skimview_core::measure::{self, FACE_FIELDS, Filter, Item};
use skimview_core::model::{FACE_KINDS, Id, Model};
use skimview_core::render::{BACKGROUND, Image, Renderer, Scene, Style};
use skimview_core::reply::{LONGEST_METADATA, only, ranges, several, shorten, shorten_to};
use skimview_core::section::{Section, closed};
use skimview_core::shot::{self, Labels, Shot};
use skimview_core::{cut, inspect, load, stl};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub const USUAL_LIST: usize = 20;
/// For an assistant. Everything returned costs it attention.
const LONGEST_LIST: usize = 100;
const LARGEST_PICTURE: u32 = 2048;
/// Digits after the point.
const FINE: usize = 6;

/// Whether somebody still waits for the answer.
pub type Wanted<'a> = &'a dyn Fn() -> bool;

/// What stays ready between questions.
#[derive(Default)]
pub struct Desk {
    /// Where an assistant may read. `None` for people at the command line, who may open what they like.
    folders: Option<Folders>,
    renderer: Option<Renderer>,
    open: Option<Open>,
}

struct Open {
    path: PathBuf,
    changed: (Option<SystemTime>, u64),
    hash: String,
    model: Model,
    scene: Scene,
    /// Once somebody has asked. They take longer than the rest.
    masses: Option<Vec<Mass>>,
    features: Option<Vec<Vec<Feature>>>,
}

impl Open {
    fn read(path: PathBuf, load: impl FnOnce(&Path) -> Result<Model, String>) -> Result<Self, String> {
        let changed = changed(&path)?;
        let (hash, model) = std::thread::scope(|scope| {
            let hash = scope.spawn(|| load::hash(&path));
            let model = load(&path);
            (hash.join().expect("no panic"), model)
        });
        let (model, hash) = (model?, hash.map_err(|e| format!("cannot read {}: {e}", path.display()))?);
        if self::changed(&path)? != changed {
            return Err(format!("{} was changed while it was read. Ask again", path.display()));
        }
        let scene = Scene::of(&model);
        Ok(Self { path, changed, hash, model, scene, masses: None, features: None })
    }

    fn weigh(&mut self, wanted: Wanted) -> Result<(), String> {
        if self.masses.is_none() {
            let masses = mass::or_why(&Kernel::find, &self.path, &self.model, wanted);
            if !wanted() {
                return Err("cancelled".into());
            }
            self.masses = Some(masses);
        }
        Ok(())
    }

    fn name_features(&mut self) {
        self.features.get_or_insert_with(|| features::of(&self.model));
    }

    fn matter(&self, density: Option<f64>) -> Matter<'_> {
        Matter { masses: self.masses.as_deref().unwrap_or_default(), features: self.features.as_deref().unwrap_or_default(), density }
    }

    /// Adds what every answer has to say.
    fn reply(&self, mut facts: Value) -> Value {
        shorten(&mut facts, FINE);
        self.stamp(facts)
    }

    fn stamp(&self, mut facts: Value) -> Value {
        (facts["schema"], facts["hash"], facts["units"]) = (shot::SCHEMA.into(), self.hash.as_str().into(), self.model.structure.units().into());
        let failed = shot::failed_faces(&self.model, &self.scene);
        if !failed.is_empty() {
            facts["failed_faces"] = json!({ "count": failed.len(), "ids": ranges(&failed) });
        }
        let warnings = self.model.warnings();
        if !warnings.is_empty() {
            facts["warnings"] = json!(warnings);
        }
        facts
    }
}

fn possible(density: Option<f64>) -> Result<(), String> {
    if density.is_some_and(|d| !d.is_finite() || d <= 0.) { Err("The density is in kg/m³ and must be above 0".into()) } else { Ok(()) }
}

/// Differs after a file was written.
fn changed(path: &Path) -> Result<(Option<SystemTime>, u64), String> {
    path.metadata().map(|m| (m.modified().ok(), m.len())).map_err(|e| format!("cannot open {}: {e}", path.display()))
}

fn start() -> Result<Renderer, String> {
    Renderer::new(std::env::var_os("SKIMVIEW_SOFTWARE").is_some()).map_err(shot::graphics)
}

impl Desk {
    pub fn for_assistant(folders: Folders) -> Self {
        Self { folders: Some(folders), ..Self::default() }
    }

    /// Makes `file` the current model, unless it is already and has not changed.
    fn open(&mut self, file: &Path, units: Option<&str>, stl_edges: bool, wanted: Wanted) -> Result<&mut Open, String> {
        if !wanted() {
            return Err("cancelled".into()); // while it waited for its turn
        }
        let path = self.folders.as_ref().map_or_else(|| Ok(file.to_path_buf()), |folders| folders.find(file))?;
        if self.open.as_ref().is_none_or(|open| open.path != path || Ok(open.changed) != changed(&path)) {
            self.open = None; // two large models may not fit in memory
            self.open = Some(Open::read(path, |path| load::open(path, false, &mut |_| wanted()))?);
        }
        let open = self.open.as_mut().expect("just opened");
        if stl_edges && open.model.structure.mesh && open.model.summary.defects.is_none() {
            open.model.find_edges()?;
            open.scene.add(open.model.geometry[0].clone().expect("a mesh is one body"));
        }
        open.model.structure.set_units(units)?;
        if open.model.structure.mesh {
            open.scene.place(&open.model.structure);
        }
        Ok(open)
    }

    pub fn inspect(&mut self, ask: &Inspect, wanted: Wanted) -> Result<Value, String> {
        possible(ask.density)?;
        let fields = known(ask.fields.as_deref(), ask.expand.as_deref().map_or(&[], inspect::fields))?;
        let range = self.range(ask.from, ask.limit);
        let open = self.open(&ask.file, ask.units.as_deref(), true, wanted)?;
        open.weigh(wanted)?;
        if ask.expand.as_deref().is_none_or(|group| group == "features") {
            open.name_features();
        }
        let matter = open.matter(ask.density);
        let mut facts = match &ask.expand {
            None => inspect::summary(&open.model, &open.scene, &matter),
            Some(group) => {
                let facts = inspect::group(&open.model, &open.scene, &matter, group, range.clone())?;
                // A list of long texts ends before its limit.
                let given = facts["list"].as_array().map_or(0, Vec::len);
                pick(rest(facts, range.start..range.start + given)?, fields)
            }
        };
        if matches!(ask.expand.as_deref(), Some("file" | "metadata")) {
            shorten_to(&mut facts, FINE, LONGEST_METADATA);
            return Ok(open.stamp(facts));
        }
        Ok(open.reply(facts))
    }

    pub fn find(&mut self, ask: &Find, wanted: Wanted) -> Result<Value, String> {
        let body = ask.body.as_deref().map(body).transpose()?;
        let kind = ask.r#type.as_deref();
        if kind.is_some_and(|k| !FACE_KINDS.contains(&k)) {
            return Err(format!("The type is one of {}", FACE_KINDS.join(", ")));
        }
        if ask.edge.is_some() && ask.next_to.is_none() || ask.feature.is_some() && (kind.is_some() || ask.radius.is_some() || ask.next_to.is_some()) {
            return Err("edge needs next_to, and feature only goes together with body".into());
        }
        if ask.feature.as_deref().is_some_and(|f| !FEATURES.contains(&f)) {
            return Err(format!("The feature is one of {}", FEATURES.join(", ")));
        }
        if ask.radius.is_some_and(|r| r.is_nan() || r <= 0.) {
            return Err(NO_RADIUS.into());
        }
        let bend = |name: &str| [Bend::Convex, Bend::Concave, Bend::Tangent, Bend::Unknown].into_iter().find(|b| b.name() == name).ok_or_else(|| format!("The edge is one of {}", Bend::NAMES.join(", ")));
        let bend = ask.edge.as_deref().map(bend).transpose()?;
        let face: Option<Id> = ask.next_to.as_deref().map(str::parse).transpose()?;
        if face.is_some_and(|f| body.is_some_and(|b| b != f.body())) {
            return Err("The faces next to that one belong to its own body".into());
        }
        let fields = known(ask.fields.as_deref(), if ask.feature.is_some() { inspect::fields("features") } else { FACE_FIELDS })?;
        let range = self.range(ask.from, ask.limit);
        let open = self.open(&ask.file, None, false, wanted)?;
        if ask.feature.is_some() {
            open.name_features();
        }
        let filter = Filter { body, kind, radius: ask.radius };
        let facts = match (&ask.feature, face) {
            (Some(name), _) => inspect::features(&open.model, &open.scene, &open.matter(None), body, Some(name), range.clone())?,
            (None, Some(face)) => measure::neighbors(&open.model, &open.scene, face, bend, filter, range.clone())?,
            (None, None) => measure::list(&open.model, &open.scene, filter, range.clone())?,
        };
        Ok(open.reply(pick(rest(facts, range)?, fields)))
    }

    pub fn measure(&mut self, ask: &Measure, wanted: Wanted) -> Result<Value, String> {
        let items = [Some(&ask.item), ask.to.as_ref()].into_iter().flatten().map(|i| i.parse()).collect::<Result<Vec<Item>, _>>()?;
        let open = self.open(&ask.file, ask.units.as_deref(), measure::about_edges(&items), wanted)?;
        let mut facts = measure::report(&open.path, &open.model, &open.scene, &items, wanted)?;
        if let [Item::Whole(Id::Body(b))] = items[..] {
            open.weigh(wanted)?;
            for (name, value) in inspect::solid(&open.model, &open.scene, &open.matter(None), b as usize).as_object().into_iter().flatten() {
                match name.as_str() {
                    "basis" if facts["basis"] == *value => {}
                    "basis" => facts["volume_basis"] = value.clone(),
                    _ => facts[name] = value.clone(),
                }
            }
            // Without a volume there is no center of mass, and only its box says where it is.
            if facts.get("center_of_mass").is_none() {
                facts["middle"] = json!(open.scene.envelope(b).map(|(low, high, _)| ((low + high) / 2.).to_array()));
            }
        }
        Ok(open.reply(facts))
    }

    pub fn section(&mut self, ask: &request::Section, wanted: Wanted) -> Result<Value, String> {
        let [x, y, z, offset] = ask.plane;
        let plane = Section::new([x, y, z], offset).ok_or(NO_DIRECTION)?;
        let only = ask.body.as_deref().map(body).transpose()?;
        let range = self.range(ask.from, ask.limit);
        let open = self.open(&ask.file, ask.units.as_deref(), false, wanted)?;
        // An open one has no inside, and is found much faster.
        if open.model.structure.mesh && open.scene.geometry(0).is_some_and(closed) {
            open.weigh(wanted)?;
        }
        let exact = || Ok((Kernel::find()?, load::exact(&open.path, open.model.exact.as_deref(), &mut |_| wanted())?));
        let facts = cut::report(&exact, &open.model, &open.scene, open.matter(None).masses, &plane, only, range.clone(), wanted)?;
        Ok(open.reply(rest(facts, range)?))
    }

    pub fn diff(&mut self, ask: &Diff, wanted: Wanted) -> Result<Value, String> {
        let range = self.range(ask.from, ask.limit);
        let mut read = |file: &Path| {
            let open = self.open(file, ask.units.as_deref(), false, wanted)?;
            open.weigh(wanted)?;
            open.name_features();
            Ok::<_, String>(self.open.take().expect("just opened"))
        };
        let (old, new) = (read(&ask.old)?, read(&ask.new)?);
        let side = |open: &Open| diff::report(&Side { model: &old.model, scene: &old.scene, matter: old.matter(None) }, &Side { model: &open.model, scene: &open.scene, matter: open.matter(None) }, range.clone());
        let mut facts = new.reply(rest(side(&new)?, range)?);
        let before = old.reply(json!({}));
        for name in ["hash", "failed_faces", "warnings"] {
            if let Some(value) = before.get(name) {
                facts[format!("old_{name}")] = value.clone();
            }
        }
        self.open = Some(new); // the next question is about this one
        Ok(facts)
    }

    pub fn check(&mut self, ask: &Check, wanted: Wanted) -> Result<Value, String> {
        possible(ask.density)?;
        if ask.to.is_some() && ask.item.is_none() {
            return Err("to needs item".into());
        }
        let items = [&ask.item, &ask.to].into_iter().flatten().map(|i| i.parse()).collect::<Result<Vec<Item>, _>>()?;
        let open = self.open(&ask.file, ask.units.as_deref(), measure::about_edges(&items), wanted)?;
        // Of a face and an edge, the area and the length are known without it.
        if check::about_matter(&ask.value) && matches!(items[..], [] | [Item::Whole(Id::Body(_))]) {
            open.weigh(wanted)?;
        }
        let limit = Limit { value: &ask.value, min: ask.min, max: ask.max };
        Ok(open.reply(check::check(&open.path, &open.model, &open.scene, &open.matter(ask.density), &items, &limit, wanted)?))
    }

    pub fn render(&mut self, ask: &Render, wanted: Wanted) -> Result<(Image, Value), String> {
        let shot = shot(ask)?;
        if self.folders.is_some() && shot.width.max(shot.height) > LARGEST_PICTURE {
            return Err(format!("A picture has at most {LARGEST_PICTURE} pixels on a side. To see more, fill it with fit or zoom"));
        }
        // Starting the graphics device takes about as long as reading a cached model.
        let (renderer, open) = std::thread::scope(|scope| {
            let renderer = self.renderer.is_none().then(|| scope.spawn(start));
            let open = self.open(&ask.file, ask.units.as_deref(), ask.stl_edges, wanted).map(|_| ());
            (renderer.map(|r| r.join().expect("no panic")), open)
        });
        open?;
        if let Some(renderer) = renderer {
            self.renderer = Some(renderer?);
        }
        let open = self.open.as_mut().expect("opened above");
        let draw = if ask.view.as_deref() == Some(FOUR) { shot::sheet } else { shot::take };
        let mut drawn = draw(self.renderer.as_mut().expect("started above"), &open.model, &mut open.scene, &shot);
        if drawn.is_err() && self.renderer.as_ref().is_some_and(Renderer::lost) {
            // The graphics driver was updated or restarted. Everything it held is gone.
            self.renderer = None;
            open.scene = Scene::of(&open.model);
            drawn = draw(self.renderer.insert(start()?), &open.model, &mut open.scene, &shot);
        }
        let (image, facts) = drawn?;
        Ok((image, open.reply(facts)))
    }

    /// As a binary STL file. Without what the file hides, unless `only` names it.
    pub fn export(&mut self, file: &Path, units: Option<&str>, only: Option<&str>, coarse: bool) -> Result<(Vec<u8>, Value), String> {
        let only = only.map(body).transpose()?;
        if coarse {
            self.open = Some(Open::read(file.into(), load::coarse)?);
        }
        let open = self.open(file, units, false, &|| true)?;
        only.map_or(Ok(()), |b| shot::check(&open.model, &open.scene, Id::Body(b)))?;
        let bodies: Vec<u32> = only.map_or_else(|| open.scene.visible().collect(), |b| vec![b]);
        if bodies.is_empty() {
            return Err("Every body is hidden, so there is nothing to export. The file itself hides them all. Use --body for the one you want.".into());
        }
        let bytes = stl::write(&open.model, &bodies)?;
        let facts = open.reply(json!({ "triangles": stl::count(&bytes), "hidden_in_file": ranges(&shot::hidden_in_file(&open.scene)) }));
        Ok((bytes, facts))
    }

    fn range(&self, from: Option<usize>, limit: Option<usize>) -> Range<usize> {
        let first = from.unwrap_or(1).max(1) - 1;
        let limit = limit.unwrap_or(USUAL_LIST).max(1);
        first..first.saturating_add(if self.folders.is_some() { limit.min(LONGEST_LIST) } else { limit })
    }
}

/// Says how much of a list was left out. `facts` has its whole length as "count".
fn rest(mut facts: Value, range: Range<usize>) -> Result<Value, String> {
    let Some(count) = facts["count"].as_u64().map(|n| n as usize) else { return Ok(facts) };
    if range.start > 0 && range.start >= count {
        return Err(format!("There are only {count}, so there is no number {}", range.start + 1));
    }
    if range.end < count {
        facts["omitted"] = json!({ "count": count - range.len(), "next_from": range.end + 1 });
    }
    Ok(facts)
}

/// The fields that somebody asked for, if this list can have them.
fn known<'a>(asked: Option<&'a [String]>, list: &[&str]) -> Result<Option<Vec<&'a str>>, String> {
    let Some(asked) = asked.filter(|names| !names.is_empty()) else { return Ok(None) };
    if list.is_empty() {
        return Err("fields only goes with expand, and there with parts, bodies, features, radii or metadata".into());
    }
    let names: Vec<_> = asked.iter().flat_map(|text| text.split(',')).map(str::trim).collect();
    match names.iter().find(|name| !list.contains(name)) {
        Some(name) => Err(format!("There is no field {name}. Use {}", list.join(", "))),
        None => Ok(Some(names)),
    }
}

fn pick(mut facts: Value, fields: Option<Vec<&str>>) -> Value {
    if let Some(names) = fields {
        only(&mut facts, &names);
    }
    facts
}

fn ids(list: &[String]) -> Result<Vec<Id>, String> {
    list.iter().flat_map(|text| text.split(',')).map(|text| several(text.trim())).collect::<Result<Vec<_>, _>>().map(|ids| ids.concat())
}

fn body(text: &str) -> Result<u32, String> {
    match text.parse()? {
        Id::Body(b) => Ok(b),
        id => Err(format!("{id} is not a body. Bodies look like b3")),
    }
}

fn shot(ask: &Render) -> Result<Shot, String> {
    let (camera, framed) = match (&ask.view, &ask.camera) {
        (Some(_), Some(_)) => return Err("Use either a view or a camera".into()),
        (view, None) => {
            let view = view.as_deref().filter(|v| *v != FOUR).unwrap_or("iso");
            let views = || VIEWS.map(|v| v.0).join(", ");
            (Camera::named(view).ok_or_else(|| format!("No view {view}. Use {} or {FOUR}", views()))?, false)
        }
        (None, Some(numbers)) => {
            let ([azimuth, elevation], all) = numbers.settings()?;
            all.map_or((Camera::angles(azimuth, elevation), false), |all| (Camera::from_settings(all), true))
        }
    };
    let zoom = ask.zoom.unwrap_or(1.);
    if !(0.01..=1000.).contains(&zoom) {
        return Err("The zoom goes from 0.01 to 1000".into());
    }
    if framed && !ask.fit.is_empty() {
        return Err("Use either fit, or a camera with six numbers, which says already what to show".into());
    }
    let section = ask.section.map(|[x, y, z, offset]| Section::new([x, y, z], offset).ok_or(NO_DIRECTION));
    let [width, height] = ask.size.unwrap_or([Shot::default().width; 2]);
    Ok(Shot {
        camera,
        framed,
        fit: ids(&ask.fit)?,
        zoom,
        width,
        height,
        style: match ask.style.as_deref() {
            None | Some("solid") => Style::Solid,
            Some("transparent") => Style::Transparent,
            Some(_) => return Err("The style is solid or transparent".into()),
        },
        hide: ids(&ask.hide)?,
        isolate: ids(&ask.isolate)?,
        highlight: ids(&ask.highlight)?,
        labels: ask.labels.as_deref().map_or(Some(Labels::None), Labels::named).ok_or("Labels are none, bodies or faces")?,
        envelope: ask.envelope,
        section: section.transpose()?,
        stl_edges: ask.stl_edges,
        background: ask.background.as_deref().map_or(Ok(BACKGROUND), hex)?,
        title: "",
    })
}
