//! One picture, asked for by the command line or by an AI, and the facts that go with it.

use crate::camera::{Camera, extent};
use crate::model::{FACE_FAILED, Id, Model};
use crate::render::{Image, Renderer, Scene, Show, Style, View};
use serde_json::{Value, json};

/// The version of everything written as JSON. Raise it when a field changes meaning or goes away.
pub const SCHEMA: u32 = 1;

#[derive(Clone, Debug)]
pub struct Shot {
    pub camera: Camera,
    /// What to fill the picture with. Empty: everything that is shown.
    pub fit: Vec<Id>,
    pub width: u32,
    pub height: u32,
    pub style: Style,
    pub hide: Vec<Id>,
    /// Shows only these. Empty: everything.
    pub isolate: Vec<Id>,
    pub highlight: Vec<Id>,
}

impl Default for Shot {
    fn default() -> Self {
        Self {
            camera: Camera::named("iso").expect("a known view"),
            fit: Vec::new(),
            width: 1024,
            height: 1024,
            style: Style::Solid,
            hide: Vec::new(),
            isolate: Vec::new(),
            highlight: Vec::new(),
        }
    }
}

pub const SMALLEST: u32 = 16;
pub const LARGEST: u32 = 8192;

/// Says which IDs exist when this one does not.
pub fn check(model: &Model, scene: &Scene, id: Id) -> Result<(), String> {
    let bodies = scene.instances.len();
    let Some(instance) = scene.instances.get(id.body() as usize) else {
        return Err(format!("No body b{}. This file has {}.", id.body() + 1, range("b", bodies)));
    };
    let Some(geometry) = &model.geometry[instance.body] else { return Ok(()) };
    let (letter, number, count) = match id {
        Id::Body(_) => return Ok(()),
        Id::Face(_, n) => ("f", n, geometry.faces().len()),
        Id::Edge(_, n) => ("e", n, geometry.edges().len()),
    };
    if (number as usize) < count {
        return Ok(());
    }
    Err(format!("No {id}. Body b{} has {}.", id.body() + 1, range(letter, count)))
}

fn range(letter: &str, count: usize) -> String {
    match count {
        0 => "none".to_string(),
        1 => format!("only {letter}1"),
        _ => format!("{letter}1 to {letter}{count}"),
    }
}

/// Every face that could not be turned into triangles.
pub fn failed_faces(model: &Model, scene: &Scene) -> Vec<Id> {
    let mut out = Vec::new();
    for (b, instance) in scene.instances.iter().enumerate() {
        let faces = model.geometry[instance.body].iter().flat_map(|g| g.faces()).enumerate();
        out.extend(faces.filter(|(_, f)| f.flags & FACE_FAILED != 0).map(|(f, _)| Id::Face(b as u32, f as u32)));
    }
    out
}

pub fn names(ids: &[Id]) -> Vec<String> {
    ids.iter().map(Id::to_string).collect()
}

pub fn graphics(e: windows::core::Error) -> String {
    format!("the graphics device failed: {}", e.message())
}

/// Draws one picture. With `details`, also says what can be seen in it, which takes a little longer.
pub fn take(renderer: &mut Renderer, model: &Model, scene: &mut Scene, shot: &Shot, details: bool) -> Result<(Image, Value), String> {
    for (name, value) in [("width", shot.width), ("height", shot.height)] {
        if !(SMALLEST..=LARGEST).contains(&value) {
            return Err(format!("The {name} must be from {SMALLEST} to {LARGEST} pixels, not {value}."));
        }
    }
    for &id in [&shot.fit, &shot.hide, &shot.isolate, &shot.highlight].into_iter().flatten() {
        check(model, scene, id)?;
    }
    if let Some(id) = shot.hide.iter().chain(&shot.isolate).find(|id| !matches!(id, Id::Body(_))) {
        return Err(format!("Only whole bodies can be hidden or isolated, so use b{} instead of {id}.", id.body() + 1));
    }

    let mut hidden: Vec<bool> = scene.instances.iter().map(|i| i.hidden).collect();
    let hidden_in_file: Vec<Id> = (0..).map(Id::Body).zip(&hidden).filter(|(_, h)| **h).map(|(id, _)| id).collect();
    if !shot.isolate.is_empty() {
        hidden.fill(true);
        shot.isolate.iter().for_each(|id| hidden[id.body() as usize] = false);
    }
    shot.hide.iter().for_each(|id| hidden[id.body() as usize] = true);
    if hidden.iter().all(|&h| h) {
        let hint = if hidden_in_file.len() == hidden.len() { " The file itself hides them all. Isolate the ones you want to see." } else { "" };
        return Err(format!("Every body is hidden, so there is nothing to draw.{hint}"));
    }
    if let Some(id) = shot.fit.iter().find(|&&id| scene.points(&[id]).is_empty()) {
        let hint = if matches!(id, Id::Body(_)) { String::new() } else { format!(" Use b{} instead.", id.body() + 1) };
        return Err(format!("{id} has no shape that can be displayed, so there is nothing to zoom in on.{hint}"));
    }
    scene.set_show(Show { hidden, highlighted: shot.highlight.clone(), ..Default::default() });

    let mut camera = shot.camera;
    camera.fit(scene.points(&shot.fit), f64::from(shot.width) / f64::from(shot.height));
    let view = View { camera, width: shot.width, height: shot.height, style: shot.style, edges: true, background: [1.; 3], scale: 1. };
    let large = shot.width * shot.height > 4096 * 4096; // gigabytes, on the graphics card
    let failed = |e| if large { format!("{}. Try a smaller picture", graphics(e)) } else { graphics(e) };
    renderer.draw(scene, &view).map_err(failed)?;
    let image = renderer.image().map_err(failed)?;
    if large {
        renderer.forget_picture();
    }

    let (azimuth, elevation) = camera.direction();
    let failed_faces = failed_faces(model, scene);
    let mut facts = json!({
        "schema": SCHEMA,
        "units": "mm",
        "width": shot.width,
        "height": shot.height,
        "camera": {
            "azimuth_degrees": tidy(azimuth),
            "elevation_degrees": tidy(elevation),
            "target": camera.target.to_array(),
            "picture_height": camera.height,
        },
        "failed_faces": names(&failed_faces),
        "missing_parts": model.structure.missing_parts,
        "hidden_in_file": names(&hidden_in_file),
    });
    if details {
        let mut seen = vec![false; scene.instances.len()];
        if shot.style == Style::Transparent {
            // One can see through everything, so whatever is inside the picture is visible.
            for (i, seen) in seen.iter_mut().enumerate().filter(|(i, _)| !scene.show().hidden[*i]) {
                let on_screen = scene.points(&[Id::Body(i as u32)]).into_iter().map(|p| camera.axes.transpose() * (p - camera.target));
                let (half, aspect) = (camera.height / 2., view.aspect());
                *seen = extent(on_screen).is_some_and(|(low, high)| low.x < half * aspect && high.x > -half * aspect && low.y < half && high.y > -half);
            }
        } else {
            renderer.ids(scene, &view).map_err(failed)?.iter().flatten().for_each(|(body, _)| seen[body as usize] = true);
        }
        let seen: Vec<Id> = (0..).map(Id::Body).zip(seen).filter(|(_, s)| *s).map(|(id, _)| id).collect();
        facts["visible"] = json!(names(&seen));
    }
    Ok((image, facts))
}

fn tidy(degrees: f64) -> f64 {
    (degrees * 1e6).round() / 1e6
}

/// Everything known about a file, apart from its geometry.
pub fn info(model: &Model, scene: &Scene) -> Value {
    let structure = &model.structure;
    let path = |mut node: usize| {
        let mut names = vec![structure.nodes[node].name.as_str()];
        while let Ok(parent) = usize::try_from(structure.nodes[node].parent) {
            names.push(&structure.nodes[parent].name);
            node = parent;
        }
        names.reverse();
        names
    };
    let bodies: Vec<Value> = scene
        .instances
        .iter()
        .enumerate()
        .map(|(b, instance)| {
            let part = &structure.bodies[instance.body];
            let geometry = model.geometry[instance.body].as_ref();
            let id = Id::Body(b as u32);
            json!({
                "id": id.to_string(),
                "name": structure.nodes[instance.node].name,
                "path": path(instance.node),
                "shape": instance.body + 1,
                "faces": geometry.map_or(0, |g| g.faces().len()),
                "edges": geometry.map_or(0, |g| g.edges().len()),
                "triangles": geometry.map_or(0, |g| g.triangles()),
                "color": (instance.color != 0).then(|| color(instance.color)),
                "hidden_in_file": instance.hidden,
                "envelope": scene.envelope(b as u32).map(|(low, high, exact)| envelope([low.to_array(), high.to_array()], exact)),
                "part": part.name,
                "part_id": part.part_id,
                "description": part.description,
                "material": part.material,
                "layers": part.layers,
                "properties": part.properties,
            })
        })
        .collect();
    json!({
        "schema": SCHEMA,
        "units": "mm",
        "file": structure.file,
        "envelope": model.summary.envelope.map(|corners| envelope(corners, true)),
        "body_count": bodies.len(),
        "unique_shapes": structure.bodies.len(),
        "failed_faces": names(&failed_faces(model, scene)),
        "missing_parts": structure.missing_parts,
        "bodies": bodies,
    })
}

fn envelope([low, high]: [[f64; 3]; 2], exact: bool) -> Value {
    let size: [f64; 3] = std::array::from_fn(|i| high[i] - low[i]);
    json!({ "low": low, "high": high, "size": size, "exact": exact })
}

pub fn color(rgba: u32) -> String {
    let [r, g, b, _] = rgba.to_le_bytes();
    format!("#{r:02x}{g:02x}{b:02x}")
}
