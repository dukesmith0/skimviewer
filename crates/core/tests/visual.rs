//! Facts about pictures that can be worked out by hand, and comparison with pictures that were looked at.
//!
//! Set `SKIMVIEW_ACCEPT=1` to save the pictures as the new references, after looking at them.

mod common;

use common::{model, placed};
use glam::{DAffine3, DVec2, DVec3};
use skimview_core::camera::Camera;
use skimview_core::model::{Id, Model};
use skimview_core::render::{self, Colors, Floor, Image, Renderer, Scene, Show, Style, View};
use skimview_core::shot::{Labels, Shot, sheet, take};
use std::path::{Path, PathBuf};

fn shot(view: &str) -> Shot {
    Shot { camera: Camera::named(view).unwrap(), width: 400, height: 400, ..Default::default() }
}

/// Software drawing, so that the result does not depend on the graphics card.
fn picture(name: &str, shot: &Shot) -> (Image, serde_json::Value) {
    picture_of(&model(name), shot)
}

fn picture_of(model: &Model, shot: &Shot) -> (Image, serde_json::Value) {
    take(&mut Renderer::new(true).unwrap(), model, &mut Scene::of(model), shot, true).unwrap()
}

/// Drawn the way the app does it, with a camera and colors of its own.
fn drawn(model: &Model, view: &View, show: impl FnOnce(&mut Show)) -> Image {
    let mut scene = Scene::of(model);
    let mut wanted = scene.show().clone();
    show(&mut wanted);
    scene.set_show(wanted);
    let mut renderer = Renderer::new(true).unwrap();
    renderer.draw(&mut scene, view).unwrap();
    renderer.image().unwrap()
}

fn view(name: &str, model: &Model) -> View {
    let mut camera = Camera::named(name).unwrap();
    camera.fit(Scene::of(model).points(&[]), 1.);
    View { camera, width: 400, height: 400, style: Style::Solid, edges: true, background: [1.; 3], scale: 1., floor: None, section: None }
}

/// Any shade of it: a face turned away from the light is much darker.
fn orange(image: &Image) -> usize {
    pixels(image).filter(|(_, _, c)| c[0] > 120 && c[0].saturating_sub(c[1]) > 40 && c[1].saturating_sub(c[2]) > 40).count()
}

fn pixels(image: &Image) -> impl Iterator<Item = (u32, u32, [u8; 3])> {
    image.rgba.chunks_exact(4).enumerate().map(|(i, p)| (i as u32 % image.width, i as u32 / image.width, [p[0], p[1], p[2]]))
}

/// Width and height of everything that is not background.
fn silhouette(image: &Image) -> (u32, u32) {
    let used: Vec<_> = pixels(image).filter(|p| p.2 != [255; 3]).collect();
    let span = |f: fn(&(u32, u32, [u8; 3])) -> u32| used.iter().map(f).max().unwrap() - used.iter().map(f).min().unwrap() + 1;
    (span(|p| p.0), span(|p| p.1))
}

#[test]
fn a_block_has_the_right_outline() {
    // 10 x 20 x 30 mm. The larger side fills 90% of the picture, and edge lines add a pixel on each side.
    for (view, width, height) in [("front", 10., 30.), ("right", 20., 30.), ("top", 10., 20.), ("back", 10., 30.)] {
        let (image, _) = picture("block", &shot(view));
        let scale = 360. / f64::max(width, height);
        let (w, h) = silhouette(&image);
        assert!((f64::from(w) - width * scale).abs() <= 3. && (f64::from(h) - height * scale).abs() <= 3., "{view}: {w} x {h}");
    }
}

#[test]
fn a_part_a_kilometer_away_is_not_distorted() {
    let (image, _) = picture("far_from_origin", &shot("top"));
    let (w, h) = silhouette(&image);
    assert!(w.abs_diff(h) <= 1 && w.abs_diff(362) <= 2, "{w} x {h}");
}

#[test]
fn both_colors_and_all_instances_are_there() {
    let (image, facts) = picture("nested_assembly_colors", &shot("iso"));
    let red = pixels(&image).filter(|(_, _, [r, g, b])| *r > 100 && *g < 60 && *b < 60).count();
    let blue = pixels(&image).filter(|(_, _, [r, g, b])| *b > 100 && *r < 60 && *g < 90).count();
    assert!(red > 2000 && blue > 1000, "{red} red and {blue} blue pixels");
    assert_eq!(facts["visible"], serde_json::json!(["b1", "b2", "b3", "b4", "b5", "b6"]));
}

#[test]
fn hide_isolate_and_highlight() {
    let ids = |list: &[u32]| list.iter().map(|&b| Id::Body(b)).collect::<Vec<_>>();
    let (_, facts) = picture("nested_assembly_colors", &Shot { hide: ids(&[0, 3]), ..shot("iso") });
    assert_eq!(facts["visible"], serde_json::json!(["b2", "b3", "b5", "b6"]));
    let (_, facts) = picture("nested_assembly_colors", &Shot { isolate: ids(&[4]), ..shot("iso") });
    assert_eq!(facts["visible"], serde_json::json!(["b5"]));

    let (image, _) = picture("block", &shot("iso"));
    assert_eq!(orange(&image), 0);
    let whole = orange(&picture("block", &Shot { highlight: ids(&[0]), ..shot("iso") }).0);
    let faces: Vec<usize> = (0..6).map(|f| orange(&picture("block", &Shot { highlight: vec![Id::Face(0, f)], ..shot("iso") }).0)).collect();
    assert_eq!(faces.iter().filter(|&&n| n > 1000).count(), 3, "three faces of a block are visible: {faces:?}");
    assert!(faces.iter().sum::<usize>().abs_diff(whole) < 200, "{faces:?} and {whole}");
}

#[test]
fn transparent_shows_what_is_inside() {
    let solid = picture("nested_boxes", &shot("iso")).0;
    let (clear, facts) = picture("nested_boxes", &Shot { style: Style::Transparent, ..shot("iso") });
    assert_eq!(facts["visible"], serde_json::json!(["b1", "b2", "b3"]), "all of them can be seen");
    let far_apart = placed("block", &[DAffine3::IDENTITY, DAffine3::from_translation(DVec3::X * 1000.)]);
    let (_, facts) = picture_of(&far_apart, &Shot { style: Style::Transparent, fit: vec![Id::Body(0)], ..shot("front") });
    assert_eq!(facts["visible"], serde_json::json!(["b1"]), "the other one is outside the picture");
    let edge = |image: &Image| pixels(image).filter(|(x, y, _)| (150..250).contains(x) && (150..250).contains(y)).map(|p| u64::from(p.2[1])).collect::<Vec<_>>();
    let spread = |values: Vec<u64>| values.iter().max().unwrap() - values.iter().min().unwrap();
    assert!(spread(edge(&clear)) > 40, "no inner edges are visible");
    assert_eq!(silhouette(&solid), silhouette(&clear));
}

#[test]
fn asking_for_something_that_is_not_there_says_what_is() {
    let model = model("nested_assembly_colors");
    let mut renderer = Renderer::new(true).unwrap();
    let mut fail = |shot: Shot| take(&mut renderer, &model, &mut Scene::of(&model), &shot, false).err().unwrap();
    assert_eq!(fail(Shot { hide: vec![Id::Body(8)], ..shot("iso") }), "No body b9. This file has b1 to b6.");
    assert_eq!(fail(Shot { highlight: vec![Id::Face(1, 3)], ..shot("iso") }), "No b2.f4. Body b2 has f1 to f3.");
    assert!(fail(Shot { hide: vec![Id::Face(1, 0)], ..shot("iso") }).contains("use b2 instead"));
    assert!(fail(Shot { hide: (0..6).map(Id::Body).collect(), ..shot("iso") }).contains("nothing to draw"));
    assert!(fail(Shot { width: 100_000, ..shot("iso") }).contains("16 to 8192"));
}

#[test]
fn fit_fills_the_picture_with_what_was_asked_for() {
    let (_, whole) = picture("nested_assembly_colors", &shot("front"));
    let (_, part) = picture("nested_assembly_colors", &Shot { fit: vec![Id::Body(1)], ..shot("front") });
    assert!(part["camera"]["picture_height"].as_f64() < whole["camera"]["picture_height"].as_f64());

    let mut lost = placed("block", &[DAffine3::IDENTITY]);
    lost.geometry[0] = None;
    let error = take(&mut Renderer::new(true).unwrap(), &lost, &mut Scene::of(&lost), &Shot { fit: vec![Id::Body(0)], ..shot("iso") }, false).err().unwrap();
    assert!(error.contains("b1 has no shape"), "{error}");
}

#[test]
fn what_is_behind_a_thin_sheet_stays_hidden() {
    // A sheet of 1000 x 1 x 1000 mm, seen from the front, with a box of 200 mm touching its back.
    let sheet = DAffine3::from_scale(DVec3::new(100., 1. / 20., 1000. / 30.));
    let behind = DAffine3 { translation: DVec3::new(200., 100.5, 200.), ..DAffine3::from_scale(DVec3::new(20., 10., 200. / 30.)) };
    let (image, _) = picture_of(&placed("block", &[sheet, behind]), &shot("front"));
    let inside: Vec<_> = pixels(&image).filter(|(x, y, _)| (40..360).contains(x) && (40..360).contains(y)).map(|p| p.2).collect();
    assert!(inside.iter().all(|c| *c == inside[0]), "an edge shows through the sheet");
}

#[test]
fn a_part_far_from_the_rest_is_drawn_as_well_as_alone() {
    let fit = Shot { fit: vec![Id::Body(0)], ..shot("iso") };
    let (alone, _) = picture_of(&placed("cylinder", &[DAffine3::IDENTITY]), &fit);
    let (stray, _) = picture_of(&placed("cylinder", &[DAffine3::IDENTITY, DAffine3::from_translation(DVec3::new(1e6, 3e5, 0.))]), &fit);
    assert!(difference(&alone, &stray) < 0.02, "{}", difference(&alone, &stray));
}

#[test]
fn a_mirrored_part_is_lit_like_any_other() {
    let mirrored = DAffine3 { translation: DVec3::X * 10., ..DAffine3::from_scale(DVec3::new(-1., 1., 1.)) };
    let (a, _) = picture_of(&placed("block", &[DAffine3::IDENTITY]), &shot("iso"));
    let (b, _) = picture_of(&placed("block", &[mirrored]), &shot("iso"));
    assert!(difference(&a, &b) < 0.1, "{}", difference(&a, &b));
}

#[test]
fn a_scene_can_move_to_another_graphics_device() {
    // As after the graphics driver was updated or restarted.
    let model = model("nested_assembly_colors");
    let (mut scene, view) = (Scene::of(&model), view("iso", &model));
    let [a, b] = [0, 1].map(|_| {
        let mut renderer = Renderer::new(true).unwrap();
        assert!(!renderer.lost());
        renderer.draw(&mut scene, &view).unwrap();
        renderer.image().unwrap()
    });
    assert_eq!(a.rgba, b.rgba);
}

#[test]
fn one_edge_can_be_highlighted_while_edges_are_off() {
    let model = model("block");
    let view = View { edges: false, ..view("front", &model) };
    let dark = |image: &Image| pixels(image).filter(|(_, _, c)| c.iter().all(|&v| v < 60)).count();
    let off = drawn(&model, &view, |_| ());
    assert_eq!((dark(&off), orange(&off)), (0, 0));
    let found: Vec<usize> = (0..12).map(|e| drawn(&model, &view, |show| show.highlighted = vec![Id::Edge(0, e)])).map(|image| {
        assert_eq!(dark(&image), 0, "the other edges are off");
        orange(&image)
    }).collect();
    assert!(found.iter().filter(|&&n| n > 100).count() >= 4, "{found:?}");
}

#[test]
fn parts_can_have_their_own_colors_or_a_finish() {
    let model = model("nested_boxes");
    let view = view("iso", &model);
    let [standard, parts, realistic] = [Colors::Standard, Colors::Parts, Colors::Realistic].map(|colors| drawn(&model, &view, |show| show.colors = colors));
    assert!(difference(&standard, &parts) > 2. && difference(&standard, &realistic) > 2.);
    let colored = |image: &Image| pixels(image).filter(|(_, _, c)| c.iter().max().unwrap() - c.iter().min().unwrap() > 30).count();
    assert!(colored(&parts) > 10_000, "{}", colored(&parts));
}

#[test]
fn hardware_and_software_agree() {
    let mut hardware = Renderer::new(false).unwrap();
    if hardware.software {
        return; // no graphics card here
    }
    for style in [Style::Solid, Style::Transparent] {
        let shot = Shot { style, ..shot("iso") };
        let model = model("nested_assembly_colors");
        let (a, _) = take(&mut hardware, &model, &mut Scene::of(&model), &shot, false).unwrap();
        let (b, _) = picture("nested_assembly_colors", &shot);
        assert!(difference(&a, &b) < 0.6, "{style:?}: {}", difference(&a, &b));
    }
}

/// Mean difference per channel, 0 to 255.
fn strings(value: &serde_json::Value) -> Vec<&str> {
    value.as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect()
}

#[test]
fn labels_name_what_can_be_seen() {
    let (plain, _) = picture("block", &shot("iso"));
    let (image, facts) = picture("block", &Shot { labels: Labels::Faces, ..shot("iso") });
    assert!(difference(&plain, &image) > 0.1);
    assert_eq!((strings(&facts["labels"]["drawn"]).len(), &facts["labels"]["left_out"]), (3, &0.into()), "an iso view of a block shows three faces");
    let (again, _) = picture("block", &Shot { labels: Labels::Faces, ..shot("iso") });
    assert!(image.rgba == again.rgba, "the same picture twice is the same bytes");

    let (_, facts) = picture("nested_assembly_colors", &Shot { labels: Labels::Bodies, ..shot("iso") });
    assert_eq!(facts["labels"]["drawn"], facts["visible"]);
    // One can see through the outer boxes, so the inner ones have labels too.
    let (_, facts) = picture("nested_boxes", &Shot { labels: Labels::Bodies, style: Style::Transparent, ..shot("iso") });
    assert_eq!(strings(&facts["labels"]["drawn"]), ["b1", "b2", "b3"]);

    let (_, facts) = picture("nested_assembly_colors", &Shot { labels: Labels::Faces, width: 90, height: 60, ..shot("iso") });
    let (drawn, left_out) = (strings(&facts["labels"]["drawn"]).len(), facts["labels"]["left_out"].as_u64().unwrap());
    assert!(drawn > 0 && left_out > 0, "{drawn} drawn and {left_out} left out");
}

#[test]
fn a_pick_sees_what_the_picture_shows() {
    let model = model("nested_assembly_colors");
    let (mut scene, mut renderer, view) = (Scene::of(&model), Renderer::new(true).unwrap(), view("iso", &model));
    let all = renderer.ids(&mut scene, &view).unwrap();
    let covered: Vec<usize> = (0..all.data.len()).filter(|&p| all.data[p][0] > 0).collect();
    let outside = [(-1, -1), (398, 398), (-5, 200)];
    let on_it = covered.iter().step_by(covered.len() / 60).map(|p| ((p % 400) as i32 - 1, (p / 400) as i32 - 1));
    let at = |x: i32, y: i32| if (0..400).contains(&x) && (0..400).contains(&y) { all.data[(y * 400 + x) as usize] } else { [0; 2] };
    for (left, top) in on_it.chain(outside) {
        let part = renderer.ids_in(&mut scene, &view, (left, top), 3, 3).unwrap();
        assert!((0..9).all(|p| part.data[p as usize] == at(left + p % 3, top + p / 3)), "at {left}, {top}");
        // The point on the surface is where the pointer is, and on the box around the body.
        if let Some(id) = part.iter().nth(4).unwrap() {
            let pixel = DVec2::new(f64::from(left) + 1.5, f64::from(top) + 1.5);
            let point = scene.hit(id, view.camera.point(pixel, 400, 400), view.camera.axes.z_axis, None).unwrap();
            assert!(view.camera.pixel(point, 400, 400).distance(pixel) < 1e-6);
            let (low, high, _) = scene.envelope(id.0).unwrap();
            assert!((point - point.clamp(low, high)).length() < 1e-3, "{point} is outside b{}", id.0 + 1);
        }
    }
}

#[test]
fn edges_are_easier_to_hit_than_faces() {
    let model = model("block"); // 10 x 20 x 30 mm around the origin
    let (mut scene, mut renderer, view) = (Scene::of(&model), Renderer::new(true).unwrap(), view("front", &model));
    let mut pick = |x: f64, z: f64| renderer.pick(&mut scene, &view, view.camera.pixel(DVec3::new(x, -10., z), 400, 400), 4).unwrap();
    let face = pick(0., 0.).unwrap();
    assert!(matches!(face.id, Id::Face(0, _)) && face.point.distance(DVec3::new(0., -10., 0.)) < 1e-6, "{face:?}");
    for x in [4.9, 5.1] {
        let edge = pick(x, 3.).unwrap();
        assert!(matches!(edge.id, Id::Edge(0, _)) && (edge.point.x - 5.).abs() < 1e-6 && (edge.point.z - 3.).abs() < 1e-6, "{edge:?}");
    }
    assert_eq!(pick(8., 0.), None);
}

/// The bottom circle belongs to the side of the cylinder, but its far half is behind it.
#[test]
fn edges_behind_the_model_cannot_be_hit() {
    let model = model("cylinder");
    let (mut scene, mut renderer, view) = (Scene::of(&model), Renderer::new(true).unwrap(), view("iso", &model));
    let toward = view.camera.axes.z_axis;
    let circles: Vec<_> = scene.geometry(0).unwrap().edges().iter().zip(0..).filter(|(e, _)| e.kind == 2).map(|(e, i)| (*e, Id::Edge(0, i))).collect();
    let (bottom, id) = circles.iter().min_by(|a, b| a.0.center[2].total_cmp(&b.0.center[2])).unwrap();
    let mut seen = [0; 2];
    for step in 0..72 {
        let (sin, cos) = (f64::from(step) * 5f64.to_radians()).sin_cos();
        let out = DVec3::new(cos, sin, 0.);
        if out.dot(toward).abs() < 0.2 {
            continue; // nearly at the outline
        }
        let pixel = view.camera.pixel(DVec3::from(bottom.center) + out * bottom.radius, 400, 400);
        let picked = renderer.pick(&mut scene, &view, pixel, 4).unwrap().unwrap().id;
        let near = out.dot(toward) > 0.;
        assert_eq!(picked == *id, near, "{} degrees: {picked}", step * 5);
        seen[usize::from(near)] += 1;
    }
    assert!(seen[0] > 20 && seen[1] > 20, "{seen:?}");
}

#[test]
fn the_floor_lies_under_the_model() {
    let model = model("block");
    let floor = Floor { middle: DVec3::new(0., 0., -15.), cell: [DVec3::X * 5., DVec3::Y * 5.], reach: 20. };
    let changed = |name: &str, floor: Option<Floor>| {
        let view = View { floor, ..view(name, &model) };
        let (bare, drawn) = (drawn(&model, &View { floor: None, ..view }, |_| ()), drawn(&model, &view, |_| ()));
        // Not at the outline, where the model's pixels are partly what is behind it.
        let inside = |x: u32, y: u32| (x - 2..x + 3).all(|x| (y - 2..y + 3).all(|y| bare.rgba[(y * 400 + x) as usize * 4..][..3] != [255; 3]));
        let covered = pixels(&bare).zip(pixels(&drawn)).filter(|(a, b)| a.2 != [255; 3] && a.2 != b.2 && inside(a.0, a.1)).count();
        let empty = pixels(&bare).zip(pixels(&drawn)).filter(|(a, b)| a.2 == [255; 3] && a.2 != b.2).count();
        (covered, empty)
    };
    let (covered, empty) = changed("iso", Some(floor));
    assert!(empty > 2000 && covered == 0, "{covered} on the model, {empty} beside it");
    assert!(changed("bottom", Some(floor)).0 > 200, "from below it is in front");
    assert_eq!(changed("front", Some(floor)), (0, 0));
}

#[test]
fn the_size_box_shows_the_sizes_that_can_be_seen() {
    let sizes = |name: &str, view: &str| {
        let (_, facts) = picture(name, &Shot { envelope: true, ..shot(view) });
        facts["sizes"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect::<Vec<_>>()
    };
    assert_eq!(sizes("block", "iso"), ["X 10 mm", "Y 20 mm", "Z 30 mm"]);
    assert_eq!(sizes("block", "front"), ["X 10 mm", "Z 30 mm"], "the third has no length on the screen");
    assert_eq!(sizes("inch_block", "top").len(), 2);
    // The box belongs to what is shown.
    let one = Shot { envelope: true, isolate: vec![Id::Body(2)], ..shot("iso") };
    assert_ne!(picture("nested_boxes", &one).1["sizes"], picture("nested_boxes", &Shot { envelope: true, ..shot("iso") }).1["sizes"]);
}

#[test]
fn a_sheet_has_four_views_and_the_size_asked_for() {
    let whole = Shot { width: 401, height: 303, labels: Labels::Bodies, envelope: true, ..Default::default() };
    let model = model("nested_assembly_colors");
    let (image, facts) = sheet(&mut Renderer::new(true).unwrap(), &model, &mut Scene::of(&model), &whole).unwrap();
    assert_eq!((image.width, image.height, image.rgba.len()), (401, 303, 401 * 303 * 4));
    let views: Vec<_> = facts["views"].as_array().unwrap().iter().map(|v| v["view"].as_str().unwrap()).collect();
    assert_eq!(views, ["iso", "front", "top", "right"]);
    assert!(facts["views"][1]["camera"]["elevation_degrees"] == 0. && facts["views"][1]["visible"].is_array());
}

fn difference(a: &Image, b: &Image) -> f64 {
    assert_eq!((a.width, a.height), (b.width, b.height));
    a.rgba.iter().zip(&b.rgba).map(|(a, b)| f64::from(a.abs_diff(*b))).sum::<f64>() / a.rgba.len() as f64
}

fn read(path: &Path) -> Image {
    let mut reader = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).unwrap())).read_info().unwrap();
    let mut rgb = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut rgb).unwrap();
    Image { width: info.width, height: info.height, rgba: rgb.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect() }
}

#[test]
fn pictures_match_their_references() {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/reference");
    let accept = std::env::var_os("SKIMVIEW_ACCEPT").is_some();
    let clear = |view| Shot { style: Style::Transparent, ..shot(view) };
    let mut wrong = Vec::new();
    for (model, name, shot) in [
        ("nested_assembly_colors", "assembly", shot("iso")),
        ("nested_assembly_colors", "assembly-top", shot("top")),
        ("nested_boxes", "boxes-transparent", clear("iso")),
        ("torus", "torus", shot("iso")),
        ("cone", "cone-highlight", Shot { highlight: vec![Id::Face(0, 0)], ..shot("iso") }),
    ] {
        let (image, _) = picture(model, &shot);
        let path = folder.join(name).with_extension("png");
        if accept {
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(&path, render::png(&image).unwrap()).unwrap();
        } else if difference(&image, &read(&path)) > 0.1 {
            let new = std::env::temp_dir().join(format!("skimview-{name}.png"));
            std::fs::write(&new, render::png(&image).unwrap()).unwrap();
            wrong.push(format!("{} differs from {}", new.display(), path.display()));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
