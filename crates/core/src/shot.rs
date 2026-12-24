//! One picture, asked for by the command line or by an AI, and the facts that go with it.

use crate::annotate::{self, Anchor, Pen, Place};
use crate::camera::{Camera, corners, extent};
use crate::model::{FACE_FAILED, Id, Model};
use crate::render::{self, Ids, Image, Renderer, Scene, Show, Style, View};
use crate::section::Section;
use crate::stl;
use glam::{DVec2, DVec3};
use serde_json::{Value, json};
use std::ops::Range;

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
    /// IDs written on the picture.
    pub labels: Labels,
    /// The box around everything that is shown, with its sizes.
    pub envelope: bool,
    pub section: Option<Section>,
    /// Draw the edges of an STL file, if they were looked for.
    pub stl_edges: bool,
    /// Written in the corner.
    pub title: &'static str,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Labels {
    #[default]
    None,
    Bodies,
    Faces,
}

impl Labels {
    pub const NAMES: [&str; 3] = ["none", "bodies", "faces"];

    pub fn named(name: &str) -> Option<Self> {
        Self::NAMES.iter().position(|n| *n == name).map(|i| [Self::None, Self::Bodies, Self::Faces][i])
    }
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
            labels: Labels::None,
            envelope: false,
            section: None,
            stl_edges: false,
            title: "",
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
    if let (true, Id::Face(..)) = (model.structure.mesh, id) {
        return Err(stl::NO_FACES.into());
    }
    let Some(geometry) = &model.geometry[instance.body] else { return Ok(()) };
    let (letter, number, count) = match id {
        Id::Body(_) => return Ok(()),
        Id::Face(_, n) => ("f", n, geometry.faces().len()),
        Id::Edge(_, n) => ("e", n, geometry.edges().len()),
        Id::Cut(b, n) => ("c", n, scene.outline.get(&b).map_or(0, |(_, g)| g.edges().len())),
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

    if model.structure.mesh && shot.labels == Labels::Faces {
        return Err(stl::NO_FACES.into());
    }

    let units = model.structure.units();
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

    if let Some(section) = shot.section {
        // How far the plane would have to move until it touches the first and the last corner.
        let above: Vec<f64> = scene.points(&[]).into_iter().map(|p| section.above(p)).collect();
        let (low, high) = above.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), &v| (low.min(v), high.max(v)));
        if low >= 0. {
            let [low, high] = [low, high].map(|v| annotate::number(v + section.offset, 3));
            return Err(format!("The section cuts everything away. In this direction the model goes from {low} to {high} {units}. What lies beyond the offset is removed."));
        }
    }

    let mut camera = shot.camera;
    let around = shot.envelope.then(|| shown_envelope(scene)).flatten();
    let points = match around {
        Some((low, high, _)) if shot.fit.is_empty() => corners(low, high).to_vec(),
        _ => scene.points(&shot.fit),
    };
    camera.fit(points, f64::from(shot.width) / f64::from(shot.height));
    let view = View { camera, width: shot.width, height: shot.height, style: shot.style, edges: shot.stl_edges || !model.structure.mesh, background: [1.; 3], scale: 1., floor: None, section: shot.section };
    let large = shot.width * shot.height > 4096 * 4096; // gigabytes, on the graphics card
    let failed = |e| if large { format!("{}. Try a smaller picture", graphics(e)) } else { graphics(e) };
    renderer.draw(scene, &view).map_err(failed)?;
    let mut image = renderer.image().map_err(failed)?;
    let solid = shot.style == Style::Solid;
    let ids = if shot.envelope || shot.labels != Labels::None || (details && solid) { Some(renderer.ids(scene, &view).map_err(failed)?) } else { None };
    if large {
        renderer.forget_picture();
    }

    let (azimuth, elevation) = camera.direction();
    let failed_faces = failed_faces(model, scene);
    let mut facts = json!({
        "schema": SCHEMA,
        "units": units,
        "width": shot.width,
        "height": shot.height,
        "camera": {
            "azimuth_degrees": tidy(azimuth),
            "elevation_degrees": tidy(elevation),
            "target": camera.target.to_array(),
            "picture_height": camera.height,
        },
        "failed_faces": names(&failed_faces),
        "warnings": model.warnings(),
        "hidden_in_file": names(&hidden_in_file),
    });
    if let Some(section) = shot.section {
        let (cut, open) = scene.cuts();
        facts["section"] = json!({ "normal": section.normal().to_array(), "offset": section.offset, "cut": names(&cut), "left_open": names(&open) });
    }
    let mut seen = vec![false; scene.instances.len()];
    if details || shot.labels == Labels::Bodies {
        if !solid {
            // One can see through everything, so whatever is inside the picture is visible.
            for (i, seen) in seen.iter_mut().enumerate().filter(|(i, _)| !scene.show().hidden[*i]) {
                let points = scene.points(&[Id::Body(i as u32)]);
                let kept = shot.section.is_none_or(|s| points.iter().any(|p| s.above(*p) < 0.));
                let on_screen = points.into_iter().map(|p| camera.axes.transpose() * (p - camera.target));
                let (half, aspect) = (camera.height / 2., view.aspect());
                *seen = kept && extent(on_screen).is_some_and(|(low, high)| low.x < half * aspect && high.x > -half * aspect && low.y < half && high.y > -half);
            }
        } else {
            ids.iter().flat_map(Ids::iter).flatten().for_each(|(body, _)| seen[body as usize] = true);
        }
        let seen: Vec<Id> = (0..).map(Id::Body).zip(&seen).filter(|(_, s)| **s).map(|(id, _)| id).collect();
        facts["visible"] = json!(names(&seen));
    }

    let pen = Pen::new((shot.width.min(shot.height) / 64).clamp(13, 28));
    let mut taken = Vec::new();
    if !shot.title.is_empty() {
        let (width, height) = annotate::padded(pen.size(shot.title));
        taken.push(Place { x: 4, y: 4, width, height, line_to: None });
        annotate::note(&mut image, &pen, &taken[0], shot.title, annotate::INK);
    }
    let Some(ids) = ids else { return Ok((image, facts)) };
    if let Some((low, high, exact)) = around {
        let length = |size| format!("{}{}", if exact { "" } else { "about " }, if units == "mm" { annotate::millimeters(size) } else { annotate::number(size, 3) });
        facts["sizes"] = json!(annotate::size_box(&mut image, &pen, &camera, &ids, (low, high), length, &mut taken));
    }
    if shot.labels != Labels::None {
        let faces = shot.labels == Labels::Faces;
        let mut anchors = annotate::anchors(&ids, |(body, face)| (body, if faces { face } else { 0 }));
        if faces {
            anchors.retain(|a| a.key.1 != render::CAP);
            // Along the outline of a body, hidden faces show up as a line one pixel wide. Naming them would mislead.
            anchors.retain(|a| a.room > 1 || faces_viewer(scene, &camera, a.key));
        }
        if !solid && !faces {
            // Bodies inside others have no pixels of their own, but they can be seen.
            anchors.iter().for_each(|a| seen[a.key.0 as usize] = false);
            for body in (0..).zip(&seen).filter(|(_, s)| **s).map(|(b, _)| b) {
                let Some((low, high)) = extent(scene.points(&[Id::Body(body)])) else { continue };
                let at = camera.pixel((low + high) / 2., shot.width, shot.height).as_ivec2();
                anchors.push(Anchor { key: (body, 0), x: at.x, y: at.y, room: 0 });
            }
        }
        let id = |(body, face)| if faces { Id::Face(body, face) } else { Id::Body(body) };
        let (mut drawn, left_out) = annotate::label(&mut image, &pen, &anchors, taken, |key| id(key).to_string());
        drawn.sort_unstable();
        facts["labels"] = json!({ "drawn": drawn.into_iter().map(|key| id(key).to_string()).collect::<Vec<_>>(), "left_out": left_out });
    }
    Ok((image, facts))
}

fn faces_viewer(scene: &Scene, camera: &Camera, (body, face): (u32, u32)) -> bool {
    let (Some(g), world) = (scene.geometry(body), scene.instances[body as usize].world) else { return false };
    let face = g.faces()[face as usize];
    let mut corners = g.indices()[face.first_index as usize..][..face.index_count as usize].iter();
    corners.any(|&i| (world.matrix3 * DVec3::from(g.normals()[i as usize].map(f64::from))).dot(camera.axes.z_axis) > 1e-3)
}

/// Around everything that is shown, and whether it is exact.
pub fn shown_envelope(scene: &Scene) -> Option<(DVec3, DVec3, bool)> {
    let boxes = (0..).zip(&scene.show().hidden).filter(|(_, hidden)| !**hidden).filter_map(|(i, _)| scene.envelope(i));
    boxes.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1), a.2 && b.2))
}

/// Four views in one picture: iso, front, top and right. The camera and fit of `shot` are not used.
pub fn sheet(renderer: &mut Renderer, model: &Model, scene: &mut Scene, shot: &Shot) -> Result<(Image, Value), String> {
    let (left, top) = (shot.width / 2, shot.height / 2);
    let (right, bottom) = (shot.width - left, shot.height - top);
    let mut sheet = Image { width: shot.width, height: shot.height, rgba: vec![255; shot.width as usize * shot.height as usize * 4] };
    let mut facts = Value::Null;
    let mut views = Vec::new();
    for (view, x, y, width, height) in [("iso", 0, 0, left, top), ("front", left, 0, right, top), ("top", 0, top, left, bottom), ("right", left, top, right, bottom)] {
        let one = Shot { camera: Camera::named(view).expect("a known view"), fit: Vec::new(), width, height, title: view, ..shot.clone() };
        let (image, mut about) = take(renderer, model, scene, &one, true)?;
        let bytes = width as usize * 4;
        for (row, line) in image.rgba.chunks_exact(bytes).enumerate() {
            let at = ((y as usize + row) * shot.width as usize + x as usize) * 4;
            sheet.rgba[at..at + bytes].copy_from_slice(line);
        }
        let mut part = json!({ "view": view, "x": x, "y": y, "width": width, "height": height });
        for key in ["camera", "visible", "labels", "sizes"] {
            if let Some(value) = about.as_object_mut().and_then(|a| a.remove(key)) {
                part[key] = value;
            }
        }
        views.push(part);
        facts = about;
    }
    let (across, down) = (DVec2::new(f64::from(left), 0.), DVec2::new(0., f64::from(top)));
    for (from, to) in [(across, across + 2. * down + DVec2::Y), (down, down + 2. * across + DVec2::X)] {
        annotate::line(&mut sheet, from, to, 1., [190; 3], |_, _| true);
    }
    (facts["width"], facts["height"], facts["views"]) = (shot.width.into(), shot.height.into(), views.into());
    Ok((sheet, facts))
}

fn tidy(degrees: f64) -> f64 {
    (degrees * 1e6).round() / 1e6
}

/// Everything known about a file, apart from its geometry. Lists only these bodies.
pub fn info(model: &Model, scene: &Scene, list: Range<usize>) -> Value {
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
        .take(list.end)
        .skip(list.start)
        .map(|(b, instance)| {
            let part = &structure.bodies[instance.body];
            let geometry = model.geometry[instance.body].as_ref();
            let id = Id::Body(b as u32);
            json!({
                "id": id.to_string(),
                "name": structure.nodes[instance.node].name,
                "path": path(instance.node),
                "shape": instance.body + 1,
                "faces": (!structure.mesh).then(|| geometry.map_or(0, |g| g.faces().len())),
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
    let around = || scene.envelope(0).map(|(low, high, exact)| envelope([low.to_array(), high.to_array()], exact));
    let mut facts = json!({
        "schema": SCHEMA,
        "units": structure.units(),
        "file": structure.file,
        "envelope": model.summary.envelope.map(|corners| envelope(corners, true)).or_else(|| if structure.mesh { around() } else { None }),
        "body_count": scene.instances.len(),
        "unique_shapes": structure.bodies.len(),
        "failed_faces": names(&failed_faces(model, scene)),
        "warnings": model.warnings(),
        "bodies": bodies,
    });
    if structure.mesh {
        let defects = &model.summary.defects;
        facts["mesh"] = defects.as_ref().map_or(json!({}), |d| json!(d));
        facts["mesh"]["closed"] = json!(defects.as_ref().map(|d| d.closed()));
        facts["mesh"]["unreadable"] = model.summary.unreadable.into();
        let unit = &structure.file.unit;
        facts["file"]["unit"] = if unit.is_empty() { "not stated in the file".into() } else { format!("{unit}, as you said. The file does not state it").into() };
    }
    facts
}

fn envelope([low, high]: [[f64; 3]; 2], exact: bool) -> Value {
    let size: [f64; 3] = std::array::from_fn(|i| high[i] - low[i]);
    json!({ "low": low, "high": high, "size": size, "exact": exact })
}

pub fn color(rgba: u32) -> String {
    let [r, g, b, _] = rgba.to_le_bytes();
    format!("#{r:02x}{g:02x}{b:02x}")
}
