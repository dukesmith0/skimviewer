//! Facts about pictures that can be worked out by hand, and comparison with pictures that were looked at.
//!
//! Set `SKIMVIEW_ACCEPT=1` to save the pictures as the new references, after looking at them.

mod common;

use common::{model, placed};
use glam::{DAffine3, DVec3};
use skimview_core::camera::Camera;
use skimview_core::model::{Id, Model};
use skimview_core::render::{self, Colors, Image, Renderer, Scene, Show, Style, View};
use skimview_core::shot::{Shot, take};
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
    View { camera, width: 400, height: 400, style: Style::Solid, edges: true, background: [1.; 3], scale: 1. }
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
