//! Facts about pictures that can be worked out by hand, and comparison with pictures that were looked at.
//!
//! Set `SKIMVIEW_ACCEPT=1` to save the pictures as the new references, after looking at them.

mod common;

use common::{mesh, mesh_of, model, placed, without_face};
use glam::{DAffine3, DQuat, DVec2, DVec3};
use skimview_core::camera::Camera;
use skimview_core::model::{Id, Model};
use skimview_core::render::{self, CAP, Colors, Floor, Image, Palette, Renderer, Scene, Show, Style, View};
use skimview_core::section::{Look, Section};
use skimview_core::shot::{Labels, Shot, sheet, take};
use skimview_core::stl;
use std::path::{Path, PathBuf};

fn shot(view: &str) -> Shot {
    Shot { camera: Camera::named(view).unwrap(), width: 400, height: 400, background: [255; 3], ..Default::default() }
}

/// Software drawing, so that the result does not depend on the graphics card.
fn picture(name: &str, shot: &Shot) -> (Image, serde_json::Value) {
    picture_of(&model(name), shot)
}

fn picture_of(model: &Model, shot: &Shot) -> (Image, serde_json::Value) {
    take(&mut Renderer::new(true).unwrap(), model, &mut Scene::of(model), shot).unwrap()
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
    View { camera, width: 400, height: 400, style: Style::Solid, edges: true, palette: white(), scale: 1., floor: None, section: None, hovered: None, outline: true }
}

fn white() -> Palette {
    Palette { background: [1.; 3], ..Default::default() }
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
    assert_eq!(facts["visible"], "b1-b6");
}

#[test]
fn hide_isolate_and_highlight() {
    let ids = |list: &[u32]| list.iter().map(|&b| Id::Body(b)).collect::<Vec<_>>();
    let (_, facts) = picture("nested_assembly_colors", &Shot { hide: ids(&[0, 3]), ..shot("iso") });
    assert_eq!(facts["visible"], "b2-b3, b5-b6");
    let (_, facts) = picture("nested_assembly_colors", &Shot { isolate: ids(&[4]), ..shot("iso") });
    assert_eq!(facts["visible"], "b5");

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
    assert_eq!(facts["visible"], "b1-b3", "all of them can be seen");
    let far_apart = placed("block", &[DAffine3::IDENTITY, DAffine3::from_translation(DVec3::X * 1000.)]);
    let (_, facts) = picture_of(&far_apart, &Shot { style: Style::Transparent, fit: vec![Id::Body(0)], ..shot("front") });
    assert_eq!(facts["visible"], "b1", "the other one is outside the picture");
    let edge = |image: &Image| pixels(image).filter(|(x, y, _)| (150..250).contains(x) && (150..250).contains(y)).map(|p| u64::from(p.2[1])).collect::<Vec<_>>();
    let spread = |values: Vec<u64>| values.iter().max().unwrap() - values.iter().min().unwrap();
    assert!(spread(edge(&clear)) > 40, "no inner edges are visible");
    assert_eq!(silhouette(&solid), silhouette(&clear));
}

#[test]
fn asking_for_something_that_is_not_there_says_what_is() {
    let model = model("nested_assembly_colors");
    let mut renderer = Renderer::new(true).unwrap();
    let mut fail = |shot: Shot| take(&mut renderer, &model, &mut Scene::of(&model), &shot).err().unwrap();
    assert_eq!(fail(Shot { hide: vec![Id::Body(8)], ..shot("iso") }), "No body b9. This file has b1 to b6.");
    assert_eq!(fail(Shot { highlight: vec![Id::Face(1, 3)], ..shot("iso") }), "No b2.f4. Body b2 has f1 to f3.");
    assert!(fail(Shot { hide: vec![Id::Face(1, 0)], ..shot("iso") }).contains("use b2 instead"));
    assert!(fail(Shot { hide: (0..6).map(Id::Body).collect(), ..shot("iso") }).contains("nothing to draw"));
    assert!(fail(Shot { width: 100_000, ..shot("iso") }).contains("16 to 8192"));
    // The range is that of the body that is left, and it says so. b1 is 60 wide.
    let boxes = common::model("nested_boxes");
    let one = Shot { isolate: vec![Id::Body(2)], section: Some(Section::new([0., 0., 1.], -100.).unwrap()), ..shot("iso") };
    let error = take(&mut renderer, &boxes, &mut Scene::of(&boxes), &one).err().unwrap();
    assert!(error.contains("what is shown goes from -10 to 10 mm"), "{error}");
}

#[test]
fn fit_fills_the_picture_with_what_was_asked_for() {
    let (_, whole) = picture("nested_assembly_colors", &shot("front"));
    let (_, part) = picture("nested_assembly_colors", &Shot { fit: vec![Id::Body(1)], ..shot("front") });
    assert!(part["camera"][5].as_f64() < whole["camera"][5].as_f64(), "it shows fewer mm");

    let mut lost = placed("block", &[DAffine3::IDENTITY]);
    lost.geometry[0] = None;
    let error = take(&mut Renderer::new(true).unwrap(), &lost, &mut Scene::of(&lost), &Shot { fit: vec![Id::Body(0)], ..shot("iso") }).err().unwrap();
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
fn asking_what_is_under_the_mouse_is_not_a_picture() {
    let model = model("nested_assembly_colors");
    let (mut scene, view) = (Scene::of(&model), view("iso", &model));
    let mut renderer = Renderer::new(true).unwrap();
    renderer.draw(&mut scene, &view).unwrap();
    assert!(!scene.changed());

    let mut hidden = scene.show().clone();
    hidden.hidden[0] = true;
    scene.set_show(hidden);
    renderer.ids(&mut scene, &view).unwrap();
    assert!(scene.changed(), "what is shown");
    renderer.draw(&mut scene, &view).unwrap();
    assert!(!scene.changed());

    // As after the graphics driver was restarted.
    let mut other = Renderer::new(true).unwrap();
    other.ids(&mut scene, &view).unwrap();
    assert!(scene.changed(), "another device");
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
fn a_cut_out_picture_looks_the_same_in_front_of_any_background() {
    for (name, style) in [("block", Style::Solid), ("nested_assembly_colors", Style::Solid), ("nested_assembly_colors", Style::Transparent)] {
        let model = model(name);
        let floor = Some(Floor { middle: DVec3::ZERO, cell: [DVec3::X * 10., DVec3::Y * 10.], reach: 20. });
        let view = View { style, ..view("iso", &model) };
        let cut = Renderer::new(true).unwrap().cut_out(&mut Scene::of(&model), &View { floor, ..view }).unwrap();
        assert!(cut.rgba.chunks_exact(4).filter(|p| p[3] == 0).count() > 50_000, "{name}: it is not transparent, or the floor is in it");
        for behind in [0u8, 255] {
            let expected = drawn(&model, &View { palette: Palette { background: [f32::from(behind) / 255.; 3], ..view.palette }, ..view }, |_| ());
            let mut off: Vec<i32> = Vec::new();
            for (got, wanted) in cut.rgba.chunks_exact(4).zip(expected.rgba.chunks_exact(4)) {
                off.extend((0..3).map(|i| ((i32::from(got[i]) + i32::from(behind) * (255 - i32::from(got[3])) / 255).min(255) - i32::from(wanted[i])).abs()));
            }
            let average = off.iter().sum::<i32>() as f64 / off.len() as f64;
            // A pixel has one alpha for three colors, so it cannot dim them differently as colored glass does.
            let most = if style == Style::Transparent { 2. } else { 0.5 };
            assert!(average < most && (name != "block" || off.iter().all(|&o| o <= 8)), "{name} {style:?} on {behind}: {average} on average, {:?} at most", off.iter().max());
        }
    }
}

#[test]
fn colors_come_from_the_palette() {
    let corner = |image: &Image| [image.rgba[0], image.rgba[1], image.rgba[2]];
    let at = |background| Shot { background, ..shot("iso") };
    for color in [render::BACKGROUND, [0x14, 0x15, 0x17], [255, 0, 7]] {
        assert_eq!(corner(&picture("block", &at(color)).0), color);
    }
    assert_eq!(corner(&picture("block", &Shot { width: 400, height: 400, ..Default::default() }).0), render::BACKGROUND);
    let teal = |image: &Image| pixels(image).filter(|(_, _, [r, g, b])| *g > 80 && g.abs_diff(*b) < 20 && g.saturating_sub(*r) > 60).count();
    let block = model("block");
    let palette = Palette { accent: render::linear([0x3C, 0xC8, 0xC4]), ..white() };
    let [before, after] = [vec![], vec![Id::Body(0)]].map(|ids| drawn(&block, &View { palette, ..view("iso", &block) }, |show| show.highlighted = ids));
    assert!(teal(&before) == 0 && teal(&after) > 1000, "{} and {}", teal(&before), teal(&after));
}

/// Not everybody can tell the colors apart.
#[test]
fn a_selection_also_has_thicker_lines() {
    let block = model("block");
    let palette = Palette { accent: render::linear([0x9A, 0x9F, 0xA4]), ..white() }; // the color of the block itself
    let dark = |ids: Vec<Id>| pixels(&drawn(&block, &View { palette, ..view("iso", &block) }, |show| show.highlighted = ids)).filter(|p| p.2.iter().all(|c| *c < 40)).count();
    let none = dark(vec![]);
    let faces: Vec<usize> = (0..6).map(|f| dark(vec![Id::Face(0, f)])).collect();
    assert!(faces.iter().filter(|f| **f as f64 > 1.3 * none as f64).count() >= 3, "{faces:?} instead of {none}");
    assert!(dark(vec![Id::Body(0)]) as f64 > 1.8 * none as f64, "{} instead of {none}", dark(vec![Id::Body(0)]));
}

/// In the app, where the owner wants no lines around what is selected.
#[test]
fn a_selection_can_be_just_a_tint_darker_than_the_one_under_the_mouse() {
    let block = model("block");
    let palette = Palette { accent: render::linear([0x3C, 0xC8, 0xC4]), ..white() };
    let looks = |selected: Option<Id>, hovered| drawn(&block, &View { outline: false, hovered, palette, ..view("iso", &block) }, |show| show.highlighted = selected.into_iter().collect());
    let dark = |image: &Image| pixels(image).filter(|p| p.2.iter().all(|c| *c < 40)).count();
    let plain = looks(None, None);
    for style in [Style::Solid, Style::Transparent] {
        let [plain, tinted, outlined] = [(false, false), (true, false), (true, true)].map(|(on, outline)| {
            let view = View { outline, style, palette, ..view("iso", &block) };
            dark(&drawn(&block, &view, |show| show.highlighted = if on { vec![Id::Body(0)] } else { vec![] }))
        });
        assert!(tinted < plain + 20 && outlined > plain + 500, "{plain}, {tinted}, {outlined} dark pixels");
    }
    let mut seen = 0;
    for id in (0..6).map(|f| Id::Face(0, f)).chain([Id::Body(0)]) {
        let [selected, hovered] = [looks(Some(id), None), looks(None, Some(id))];
        assert!(dark(&selected) < dark(&plain) + 20, "{id}: {} instead of {} dark pixels", dark(&selected), dark(&plain));
        if pixels(&hovered).zip(pixels(&plain)).filter(|(a, b)| a != b).count() < 1000 {
            continue; // on the other side
        }
        let light = |image: &Image| image.rgba.chunks_exact(4).zip(hovered.rgba.chunks_exact(4).zip(plain.rgba.chunks_exact(4))).filter(|(_, (h, p))| h != p).map(|(c, _)| c[..3].iter().map(|c| u64::from(*c)).sum::<u64>()).sum::<u64>() as f64;
        seen += 1;
        assert!((0.75..0.93).contains(&(light(&selected) / light(&hovered))), "{id}: {} and {}", light(&selected), light(&hovered));
    }
    assert_eq!(seen, 4, "three faces and the whole block");
    // Also a red part and a blue one get the color of the selection.
    let colored = model("nested_assembly_colors");
    let palette = Palette { accent: render::linear([0x0B, 0x6E, 0x6B]), ..white() }; // of the light theme, where red is stronger
    let teal = |ids: Vec<Id>| {
        let image = drawn(&colored, &View { outline: false, palette, ..view("iso", &colored) }, |show| show.highlighted = ids);
        pixels(&image).filter(|(_, _, [r, g, b])| *g > 30 && g / 2 > *r && g.abs_diff(*b) < 60).count()
    };
    assert_eq!(teal(vec![]), 0);
    for body in 0..6 {
        assert!(teal(vec![Id::Body(body)]) > 300, "body {body}: {}", teal(vec![Id::Body(body)]));
    }
}

/// Lines are a little longer than their edges, so that corners are closed. The depth has to go on in the same way, or
/// the face beside the line hides a part of it.
#[test]
fn lines_have_no_gaps() {
    let block = model("block");
    let edges: Vec<(DVec3, DVec3)> = Scene::of(&block).geometry(0).unwrap().edges().iter().map(|e| (e.start.into(), e.end.into())).collect();
    for (azimuth, elevation) in [(-45., 35.), (30., 20.), (30., 60.)] {
        let mut view = View { width: 800, height: 800, scale: 2., ..view("iso", &block) };
        view.camera.axes = Camera::angles(azimuth, elevation).axes;
        let image = drawn(&block, &view, |show| show.highlighted = vec![Id::Body(0)]);
        let dark = |p: DVec3| {
            let at = view.camera.pixel(p, 800, 800);
            image.rgba[(at.y as usize * 800 + at.x as usize) * 4..][..3].iter().all(|c| *c < 60)
        };
        // Those that meet at the corner nearest to the viewer. The block hides half of a line at its outline.
        let toward = |p: &DVec3| p.dot(view.camera.axes.z_axis);
        let nearest = edges.iter().flat_map(|e| [e.0, e.1]).max_by(|a, b| toward(a).total_cmp(&toward(b))).unwrap();
        let there: Vec<_> = edges.iter().filter(|e| [e.0, e.1].iter().any(|p| p.distance(nearest) < 1e-6)).collect();
        let shown: Vec<usize> = there.iter().map(|&&(a, b)| (0..=200).filter(|i| dark(a.lerp(b, f64::from(*i) / 200.))).count()).collect();
        assert_eq!(shown, [201; 3], "from {azimuth}, {elevation}");
    }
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
        let (a, _) = take(&mut hardware, &model, &mut Scene::of(&model), &shot).unwrap();
        let (b, _) = picture("nested_assembly_colors", &shot);
        assert!(difference(&a, &b) < 0.6, "{style:?}: {}", difference(&a, &b));
    }
}

/// The bodies or faces in "b1-b3, b5" or "b2.f1-f6".
fn count(ids: &serde_json::Value) -> usize {
    let number = |id: &str| id.trim_start_matches(|c: char| !c.is_ascii_digit()).parse::<usize>().unwrap();
    let run = |run: &str| run.split_once('-').map_or(1, |(first, last)| number(last) + 1 - number(first.rsplit('.').next().unwrap()));
    ids.as_str().unwrap().split(", ").filter(|r| !r.is_empty()).map(run).sum()
}

#[test]
fn labels_name_what_can_be_seen() {
    let (plain, _) = picture("block", &shot("iso"));
    let (image, facts) = picture("block", &Shot { labels: Labels::Faces, ..shot("iso") });
    assert!(difference(&plain, &image) > 0.1);
    assert_eq!((count(&facts["labels"]["drawn"]), &facts["labels"]["left_out"]), (3, &0.into()), "an iso view of a block shows three faces");
    let (again, _) = picture("block", &Shot { labels: Labels::Faces, ..shot("iso") });
    assert!(image.rgba == again.rgba, "the same picture twice is the same bytes");

    let (_, facts) = picture("nested_assembly_colors", &Shot { labels: Labels::Bodies, ..shot("iso") });
    assert_eq!(facts["labels"]["drawn"], facts["visible"]);
    // One can see through the outer boxes, so the inner ones have labels too.
    let (_, facts) = picture("nested_boxes", &Shot { labels: Labels::Bodies, style: Style::Transparent, ..shot("iso") });
    assert_eq!(facts["labels"]["drawn"], "b1-b3");

    let (_, facts) = picture("nested_assembly_colors", &Shot { labels: Labels::Faces, width: 90, height: 60, ..shot("iso") });
    let (drawn, left_out) = (count(&facts["labels"]["drawn"]), facts["labels"]["left_out"].as_u64().unwrap());
    assert!(drawn > 0 && left_out > 0, "{drawn} drawn and {left_out} left out");
}

#[test]
fn a_pick_sees_what_the_picture_shows() {
    // Small, far away and round ones too, because most triangles are left out by rounded numbers.
    for name in ["nested_assembly_colors", "torus", "tiny", "far_from_origin", "spline_cylinder"] {
        let model = model(name);
        let (mut scene, mut renderer, view) = (Scene::of(&model), Renderer::new(true).unwrap(), view("iso", &model));
        let all = renderer.ids(&mut scene, &view).unwrap();
        let covered: Vec<usize> = (0..all.data.len()).filter(|&p| all.data[p][0] > 0).collect();
        let outside = [(-1, -1), (398, 398), (-5, 200)];
        let on_it = covered.iter().step_by(covered.len() / 60).map(|p| ((p % 400) as i32 - 1, (p / 400) as i32 - 1));
        let at = |x: i32, y: i32| if (0..400).contains(&x) && (0..400).contains(&y) { all.data[(y * 400 + x) as usize] } else { [0; 2] };
        for (left, top) in on_it.chain(outside) {
            let part = renderer.ids_in(&mut scene, &view, (left, top), 3, 3).unwrap();
            assert!((0..9).all(|p| part.data[p as usize] == at(left + p % 3, top + p / 3)), "{name} at {left}, {top}");
            // The point on the surface is where the pointer is, and on the box around the body.
            if let Some(id) = part.iter().nth(4).unwrap() {
                let pixel = DVec2::new(f64::from(left) + 1.5, f64::from(top) + 1.5);
                let point = scene.hit(id, view.camera.point(pixel, 400, 400), view.camera.axes.z_axis, None).unwrap();
                assert!(view.camera.pixel(point, 400, 400).distance(pixel) < 1e-6, "{name}");
                let (low, high, _) = scene.envelope(id.0).unwrap();
                assert!((point - point.clamp(low, high)).length() < 1e-3, "{point} is outside b{} of {name}", id.0 + 1);
            }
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

/// To the last pixel, and also after a trip through JSON.
#[test]
fn the_camera_in_a_reply_repeats_the_picture() {
    let first = Shot { camera: Camera::angles(33.3, 21.7), fit: vec![Id::Face(1, 1)], zoom: 1.7, ..shot("iso") };
    let (image, facts) = picture("nested_assembly_colors", &first);
    let settings: [f64; 6] = serde_json::from_str(&facts["camera"].to_string()).unwrap();
    let (again, same) = picture("nested_assembly_colors", &Shot { camera: Camera::from_settings(settings), framed: true, ..shot("iso") });
    assert!(image.rgba == again.rgba && facts["camera"] == same["camera"], "{facts} and {same}");
}

#[test]
fn zoom_enlarges_the_middle() {
    let height = |zoom| picture("block", &Shot { zoom, ..shot("top") }).1["camera"][5].as_f64().unwrap();
    assert!((height(1.) / height(4.) - 4.).abs() < 1e-6);
}

#[test]
fn a_sheet_has_four_views_and_the_size_asked_for() {
    let whole = Shot { width: 401, height: 303, labels: Labels::Bodies, envelope: true, ..Default::default() };
    let model = model("nested_assembly_colors");
    let (image, facts) = sheet(&mut Renderer::new(true).unwrap(), &model, &mut Scene::of(&model), &whole).unwrap();
    assert_eq!((image.width, image.height, image.rgba.len()), (401, 303, 401 * 303 * 4));
    let views: Vec<_> = facts["views"].as_array().unwrap().iter().map(|v| v["view"].as_str().unwrap()).collect();
    assert_eq!(views, ["iso", "front", "top", "right"]);
    assert!(facts["views"][1]["camera"][1] == 0. && facts["views"][1]["visible"].is_string());
    for size in [24, 4_000_000] {
        let error = sheet(&mut Renderer::new(true).unwrap(), &model, &mut Scene::of(&model), &Shot { width: size, height: size, ..whole.clone() }).err().unwrap();
        assert!(error.contains(&format!("not {size}")), "{error}");
    }
}

const GHOST: Look = Look { ghost: true, only: false, contrast: false };

fn cut(normal: [f64; 3], offset: f64) -> Option<Section> {
    Some(Section::new(normal, offset).unwrap())
}

/// The filled area of each body's cut in mm², counted in pixels, looking straight at the plane.
fn cut_areas(model: &Model, section: Section) -> Vec<f64> {
    let toward = section.normal();
    let mut view = view("top", model);
    view.camera = Camera::angles(toward.x.atan2(-toward.y).to_degrees(), toward.z.asin().to_degrees());
    view.camera.fit(Scene::of(model).points(&[]), 1.);
    (view.section, view.width, view.height) = (Some(section), 1600, 1600);
    let mut scene = Scene::of(model);
    let ids = Renderer::new(true).unwrap().ids(&mut scene, &view).unwrap();
    let mut out = vec![0.; scene.instances.len()];
    ids.iter().flatten().filter(|(_, face)| *face == CAP).for_each(|(body, _)| out[body as usize] += (view.camera.height / 1600.).powi(2));
    out
}

fn assert_areas(found: &[f64], expected: &[f64]) {
    assert_eq!(found.len(), expected.len());
    assert!(found.iter().zip(expected).all(|(f, e)| (f - e).abs() <= e * 0.01), "{found:?} instead of {expected:?}");
}

#[test]
fn a_cut_is_filled_where_there_is_material() {
    let pi = std::f64::consts::PI;
    let boxes = model("nested_boxes"); // outer 60 and 50 mm, middle 40 and 30, core 20
    for normal in [DVec3::X, DVec3::NEG_X, DVec3::Y, DVec3::NEG_Y, DVec3::Z, DVec3::NEG_Z] {
        assert_areas(&cut_areas(&boxes, Section::new(normal, 0.).unwrap()), &[1100., 700., 400.]);
    }
    assert_areas(&cut_areas(&boxes, Section::new([0., 0., 1.], -22.).unwrap()), &[1100., 0., 0.]);
    // A slanted plane through a box of 20 mm cuts out a regular hexagon.
    let slanted = cut_areas(&boxes, Section::new([1., 1., 1.], 0.).unwrap());
    let hexagon = |size: f64| size * size * 3f64.sqrt() * 0.75;
    assert_areas(&slanted, &[hexagon(60.) - hexagon(50.), hexagon(40.) - hexagon(30.), hexagon(20.)]);

    assert_areas(&cut_areas(&model("sphere"), Section::new([0.3, -0.5, 0.8], 0.).unwrap()), &[144. * pi]);
    assert_areas(&cut_areas(&model("torus"), Section::new([0., 0., 1.], 0.).unwrap()), &[pi * (25. * 25. - 15. * 15.)]);
    // A kilometer away, and a tenth of a millimeter large.
    assert_areas(&cut_areas(&model("far_from_origin"), Section::at(DVec3::Z, middle(&model("far_from_origin"))).unwrap()), &[25. * pi]);
    assert_areas(&cut_areas(&model("tiny"), Section::at(DVec3::Z, middle(&model("tiny"))).unwrap()), &[0.01 - 0.0004 * pi]);
}

fn middle(model: &Model) -> DVec3 {
    let [low, high] = model.summary.envelope.unwrap().map(DVec3::from);
    (low + high) / 2.
}

#[test]
fn a_cut_has_the_color_of_its_body_and_is_hatched() {
    let (model, middle_of) = (model("nested_boxes"), |at: f64| ((200. + at * 6.) as u32, 200)); // 6 pixels per mm
    let image = picture_of(&model, &Shot { section: cut([0., 0., 1.], 0.), ..shot("top") }).0;
    let around = |(x, y): (u32, u32)| pixels(&image).filter(|p| p.0.abs_diff(x) < 10 && p.1.abs_diff(y) < 10).map(|p| p.2.map(f64::from)).collect::<Vec<_>>();
    for (at, strongest) in [(27.5, 2), (17.5, 0), (5., 1)] {
        let colors = around(middle_of(at));
        let mean: [f64; 3] = std::array::from_fn(|c| colors.iter().map(|p| p[c]).sum::<f64>() / colors.len() as f64);
        assert!((0..3).all(|c| c == strongest || mean[c] < mean[strongest] - 20.), "{at} mm: {mean:?}");
        let (light, dark) = colors.iter().map(|p| p[strongest]).fold((0., 255.), |(l, d): (f64, f64), v| (l.max(v), d.min(v)));
        assert!(dark < light * 0.85, "no hatching at {at} mm: {dark} to {light}");
    }
}

#[test]
fn what_is_hovered_is_tinted_and_an_edge_is_drawn() {
    let block = model("block");
    let palette = Palette { accent: [0., 1., 0.], ..white() };
    let looks = |hovered: Option<Id>, edges: bool| drawn(&block, &View { palette, hovered, edges, ..view("iso", &block) }, |_| ());
    let differs = |a: &Image, b: &Image| pixels(a).zip(pixels(b)).filter(|(p, q)| p.2 != q.2).count();
    let plain = looks(None, false);
    let mut renderer = Renderer::new(true).unwrap();
    let seen = renderer.ids(&mut Scene::of(&block), &view("iso", &block)).unwrap();
    let face = seen.iter().flatten().next().unwrap().1;
    let (one, all, edge) = (looks(Some(Id::Face(0, face)), false), looks(Some(Id::Body(0)), false), looks(Some(Id::Edge(0, 0)), false));
    let (on_face, on_all) = (seen.iter().flatten().filter(|p| p.1 == face).count(), seen.iter().flatten().count());
    assert!(differs(&plain, &one).abs_diff(on_face) < on_face / 20, "{} of {on_face}", differs(&plain, &one));
    assert!(differs(&plain, &all).abs_diff(on_all) < on_all / 20, "{} of {on_all}", differs(&plain, &all));
    let strong = |image: &Image| pixels(image).filter(|p| p.2[1] > 200 && p.2[0] < 60).count();
    assert_eq!((strong(&plain), strong(&one)), (0, 0), "only selected faces have the full color");
    let shown = (0..12).filter(|&e| strong(&looks(Some(Id::Edge(0, e)), false)) > 100).count();
    assert!((8..=9).contains(&shown), "{shown} of 12 edges can be seen from a corner, also if edges are not drawn: {}", strong(&edge));
}

/// Its lines belong to the part, so they must not swim over it when the camera moves.
#[test]
fn the_hatching_stays_on_the_cut() {
    let model = model("nested_boxes");
    let view = View { edges: false, section: cut([0., 0., 1.], 0.), ..view("top", &model) };
    let mut moved = view;
    moved.camera.pan(DVec2::new(13., 7.), view.height);
    let [before, after] = [view, moved].map(|v| drawn(&model, &v, |_| ()));
    let at = |image: &Image, x: usize, y: usize| image.rgba[(y * 400 + x) * 4..][..3].iter().map(|c| i32::from(*c)).sum::<i32>();
    let changed = (100..300).flat_map(|y| (100..300).map(move |x| (x, y))).filter(|&(x, y)| (at(&before, x, y) - at(&after, x + 13, y + 7)).abs() > 12).count();
    assert!(changed < 200, "{changed} of 40000 pixels");
}

/// The exact lines of a cut lie in the plane, are drawn wherever the body is, and are behind it if one looks from behind.
#[test]
fn the_exact_lines_of_a_cut_are_drawn() {
    let model = placed("block", &[DAffine3::IDENTITY, DAffine3::from_translation(DVec3::new(30., 5., 0.))]); // 10 x 20 x 30
    let section = Section::new([0., 0., 1.], 0.).unwrap();
    let looks = |from: &str, lines: &[u32], hidden: bool| {
        let mut scene = Scene::of(&model);
        let mut show = scene.show().clone();
        show.hidden[1] = hidden;
        scene.set_show(show);
        // Instead of what the kernel would send: all edges of the block, of which the lower half is behind the cut.
        lines.iter().for_each(|&b| _ = scene.outline.insert(b, (section, scene.geometry(b).unwrap().clone())));
        let mut renderer = Renderer::new(true).unwrap();
        renderer.draw(&mut scene, &View { edges: false, section: Some(section), ..view(from, &model) }).unwrap();
        renderer.image().unwrap()
    };
    let drawn = |lines: &[u32], hidden: bool| pixels(&looks("iso", lines, hidden)).zip(pixels(&looks("iso", &[], hidden))).filter(|(a, b)| a.2 != b.2).count();
    let [one, other, both] = [&[0][..], &[1], &[0, 1]].map(|lines| drawn(lines, false));
    assert!(one > 500 && one.abs_diff(other) < one / 3 && both.abs_diff(one + other) < one / 10, "{one}, {other}, {both} pixels");
    assert_eq!((drawn(&[1], true), drawn(&[0, 1], true)), (0, drawn(&[0], true)), "a hidden body has no lines");

    // They come from the kernel after the picture, which has to be drawn again for them, once.
    let (mut scene, mut renderer) = (Scene::of(&model), Renderer::new(true).unwrap());
    let view = View { section: Some(section), ..view("iso", &model) };
    renderer.draw(&mut scene, &view).unwrap();
    assert!(!scene.changed());
    for body in [0, 1] {
        scene.outline.insert(body, (section, scene.geometry(body).unwrap().clone()));
        assert!(scene.changed(), "the lines of b{} are not in the picture yet", body + 1);
        renderer.draw(&mut scene, &view).unwrap();
        assert!(!scene.changed());
    }
    scene.outline.clear();
    renderer.draw(&mut scene, &View { section: None, ..view }).unwrap();
    assert!(!scene.changed(), "nothing more to draw");
}

/// An STL file in meters is 1000 times larger than its numbers.
#[test]
fn a_model_looks_the_same_in_every_unit() {
    let looks = |scale: f64| {
        let model = placed("block", &[DAffine3::from_scale(DVec3::splat(scale))]);
        let section = cut([0., 0., 1.], 0.);
        let mut scene = Scene::of(&model);
        scene.outline.insert(0, (section.unwrap(), scene.geometry(0).unwrap().clone()));
        let mut renderer = Renderer::new(true).unwrap();
        renderer.draw(&mut scene, &View { section, ..view("iso", &model) }).unwrap();
        renderer.image().unwrap()
    };
    let as_it_is = looks(1.);
    for scale in [0.1, 25.4, 1000.] {
        let differ = pixels(&looks(scale)).zip(pixels(&as_it_is)).filter(|(a, b)| (0..3).any(|i| a.2[i].abs_diff(b.2[i]) > 12)).count();
        assert!(differ < 50, "{differ} pixels differ when it is {scale} times as large");
    }
}

/// Twice as near, the same lines are twice as far apart, and there are no new ones between them.
#[test]
fn zooming_adds_no_lines_to_the_hatching() {
    let model = model("nested_boxes");
    let mut view = View { edges: false, section: cut([0., 0., 1.], 0.), ..view("top", &model) };
    let mut lines = |zoom: f64| {
        view.camera.height /= zoom;
        let image = drawn(&model, &view, |_| ());
        let around = (4. * f64::from(view.height) / view.camera.height) as usize; // 4 mm to each side of the middle
        let row: Vec<i32> = image.rgba[(200 * 400 + 200 - around) * 4..][..around * 8].as_chunks::<4>().0.iter().map(|p| p[..3].iter().map(|c| i32::from(*c)).sum()).collect();
        let half = (row.iter().min().unwrap() + row.iter().max().unwrap()) / 2;
        row.windows(2).filter(|p| p[0] >= half && p[1] < half).count()
    };
    let found = [lines(2.), lines(2.)];
    assert!(found[0] >= 3 && found[0].abs_diff(found[1]) <= 1, "{found:?}");
}

#[test]
fn placed_copies_are_filled_as_they_are_placed() {
    let at = |x: f64, y: f64| DVec3::new(x, y, 0.);
    let places = [
        DAffine3::IDENTITY,
        DAffine3 { translation: at(100., 0.), ..DAffine3::from_scale(DVec3::new(-1., 1., 1.)) }, // mirrored
        DAffine3 { translation: at(200., 0.), ..DAffine3::from_scale(DVec3::new(1., 1., -1.)) }, // mirrored at the plane itself
        DAffine3::from_rotation_translation(DQuat::from_rotation_x(std::f64::consts::FRAC_PI_2), at(0., 100.)),
        DAffine3::from_rotation_translation(DQuat::from_rotation_z(0.5), at(100., 100.)),
        DAffine3::from_scale_rotation_translation(DVec3::splat(1.5), DQuat::IDENTITY, at(230., 120.)),
    ];
    let model = placed("nested_boxes", &places);
    assert_areas(&cut_areas(&model, Section::new([0., 0., 1.], 0.).unwrap()), &[1100., 1100., 1100., 1100., 1100., 2475.]);
}

#[test]
fn bodies_that_overlap_are_both_filled() {
    // Two blocks of 10 x 20 mm that share 5 x 15.
    let model = placed("block", &[DAffine3::IDENTITY, DAffine3::from_translation(DVec3::new(5., 5., 2.))]);
    let found = cut_areas(&model, Section::new([0., 0., 1.], 0.).unwrap());
    assert!((found.iter().sum::<f64>() - 325.).abs() < 4. && found.iter().all(|&a| a >= 124.), "{found:?}");
    // The same place twice: which one is on top does not matter, but there must be no holes.
    let found = cut_areas(&placed("block", &[DAffine3::IDENTITY; 2]), Section::new([0., 0., 1.], 0.).unwrap());
    assert!((found.iter().sum::<f64>() - 200.).abs() < 2., "{found:?}");
}

#[test]
fn a_body_with_a_hole_in_its_skin_stays_open() {
    for face in 0..6 {
        let (_, facts) = picture_of(&without_face("block", face), &Shot { section: cut([0., 0., 1.], 0.), ..shot("top") });
        assert_eq!((&facts["section"]["cut"], &facts["section"]["left_open"]), (&"b1".into(), &"b1".into()));
        assert_eq!(cut_areas(&without_face("block", face), Section::new([0., 0., 1.], 0.).unwrap()), [0.]);
    }
    let (_, facts) = picture("block", &Shot { section: cut([0., 0., 1.], 0.), ..shot("top") });
    assert_eq!((&facts["section"]["cut"], &facts["section"]["left_open"]), (&"b1".into(), &"".into()));
}

/// A ring with bumps and 80,000 triangles, 80 mm across, in no useful order.
fn bumpy() -> Model {
    let point = |i: u32, j: u32| {
        let (u, v) = (f64::from(i % 200) * std::f64::consts::TAU / 200., f64::from(j % 200) * std::f64::consts::TAU / 200.);
        let thick = 10. + (9. * u).sin() * (5. * v).cos();
        let out = 29. + thick * v.cos();
        [out * u.cos(), out * u.sin(), thick * v.sin()].map(|v| v as f32)
    };
    let squares = (0..40_000).map(|i| i * 7_919 % 40_000).map(|i| (i / 200, i % 200));
    let corners = squares.flat_map(|(i, j)| [(0, 0), (1, 0), (1, 1), (0, 0), (1, 1), (0, 1)].map(|(a, b)| point(i + a, j + b))).collect();
    let mesh = stl::Mesh { corners, text: false, unreadable: 0 };
    let mut model = Model::new(mesh.structure("bumpy"));
    model.geometry[0] = Some(mesh.body().unwrap());
    model
}

/// The app sorts the triangles of an STL, merges their corners, and draws only the blocks of them that can be seen. That
/// must not show.
#[test]
fn a_tidied_stl_looks_the_same() {
    for (name, raw) in [("features", mesh("features", 0)), ("torus", mesh("torus", 0)), ("bumpy", bumpy())] {
        let mut tidy = raw.clone();
        tidy.geometry[0] = Some(stl::tidy(raw.geometry[0].as_ref().unwrap()).unwrap());
        let vertices = |m: &Model| m.geometry[0].as_ref().unwrap().header.vertices;
        assert!(vertices(&tidy) * 5 < vertices(&raw) * 2);
        let section = cut([0., 1., 0.3], 0.).map(|s| s.with(GHOST));
        for (style, section) in [(Style::Solid, None), (Style::Transparent, None), (Style::Solid, section)] {
            for zoom in [1., 6.] {
                let mut from = View { style, section, ..view("iso", &raw) };
                from.camera.height /= zoom;
                from.camera.pan(DVec2::new(140., 0.) * (zoom - 1.), from.height); // onto the ring
                let [a, b] = [&raw, &tidy].map(|m| drawn(m, &from, |_| ()));
                let differs = a.rgba.iter().zip(&b.rgba).filter(|(a, b)| a.abs_diff(**b) > 2).count();
                assert!(differs < 40, "{name}, {style:?}, {section:?}, {zoom} x: {differs} of {}", a.rgba.len());
                let [a, b] = [&raw, &tidy].map(|m| Renderer::new(true).unwrap().ids_in(&mut Scene::of(m), &from, (100, 180), 200, 30).unwrap());
                let differs = a.iter().zip(b.iter()).filter(|(a, b)| a != b).count();
                assert!(differs < 5, "{name}, {section:?}, {zoom} x: {differs} of 6000 are something else for the mouse");
                assert!(a.iter().flatten().count() > 200, "{name}, {zoom} x: nothing there");
            }
        }
    }
}

#[test]
fn an_stl_looks_like_the_model_it_came_from() {
    for name in ["block", "cylinder"] {
        let (original, mut mesh) = (model(name), mesh(name, 0));
        mesh.structure.bodies[0].color = original.structure.instances()[0].color; // an STL cannot say it
        mesh.find_edges().unwrap();
        // Without edges, because a line can be a pixel longer when it is drawn from its other end.
        let plain = View { edges: false, ..view("iso", &original) };
        let [step, stl] = [&original, &mesh].map(|m| silhouette(&drawn(m, &plain, |_| ())));
        assert_eq!(stl, step, "{name}");
        let [step, stl] = [&original, &mesh].map(|m| picture_of(m, &Shot { stl_edges: true, ..shot("iso") }).0);
        let apart = difference(&stl, &step);
        if apart >= 0.5 {
            for (image, kind) in [(&stl, "stl"), (&step, "step")] {
                std::fs::write(std::env::temp_dir().join(format!("skimview-{name}-{kind}.png")), render::png(image).unwrap()).unwrap();
            }
        }
        assert!(apart < 0.5, "{name}: {apart}"); // the triangles of round faces are lit one by one
    }
}

#[test]
fn an_stl_is_only_filled_if_it_is_closed() {
    let pi = std::f64::consts::PI;
    let flat = Section::new([0., 0., 1.], 0.).unwrap();
    assert_areas(&cut_areas(&mesh("block", 0), flat), &[200.]);
    assert_areas(&cut_areas(&mesh("torus", 0), flat), &[pi * (25. * 25. - 15. * 15.)]);
    // All three boxes are one body here.
    assert_areas(&cut_areas(&mesh("nested_boxes", 0), flat), &[2200.]);
    assert_eq!(cut_areas(&mesh("block", 1), flat), [0.]);
    let (_, facts) = picture_of(&mesh("block", 1), &Shot { section: Some(flat), ..shot("top") });
    assert_eq!(facts["section"]["left_open"], "b1", "nobody has looked for holes, but the cut is not filled");
}

/// `benchmarks/stl` is only on the owner's PC. The pictures are for looking at.
#[test]
#[ignore = "reads 150 MB"]
fn real_stl_files_can_be_drawn() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../benchmarks/stl");
    let folder = std::env::var_os("SKIMVIEW_STL").map_or(folder, PathBuf::from);
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/visual");
    std::fs::create_dir_all(&out).unwrap();
    let mut renderer = Renderer::new(true).unwrap();
    for file in std::fs::read_dir(folder).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("stl"))) {
        let name = file.file_stem().unwrap().to_string_lossy().into_owned();
        let model = match skimview_core::load::open(&file, false, &mut |_| true) {
            Ok(model) => model,
            Err(error) => {
                assert!(error.contains("empty"), "{error}");
                continue;
            }
        };
        let (image, facts) = take(&mut renderer, &model, &mut Scene::of(&model), &Shot { envelope: true, ..shot("iso") }).unwrap();
        assert_eq!(facts["visible"], "b1", "{name}");
        std::fs::write(out.join(format!("stl-{name}.png")), render::png(&image).unwrap()).unwrap();
    }
}

#[test]
fn bodies_that_arrive_later_are_cut_too() {
    let model = model("nested_boxes");
    let view = View { section: cut([0., 0., 1.], 0.), ..view("top", &model) };
    let (mut scene, mut renderer) = (Scene::new(&model.structure), Renderer::new(true).unwrap());
    renderer.draw(&mut scene, &view).unwrap();
    assert_eq!(scene.cuts().0, [], "nothing has arrived");
    for (count, geometry) in (1..).zip(model.geometry.iter().flatten()) {
        scene.add(geometry.clone());
        renderer.draw(&mut scene, &view).unwrap();
        assert_eq!(scene.cuts(), ((0..count).map(Id::Body).collect(), vec![]));
    }
    let loaded = renderer.image().unwrap();
    renderer.draw(&mut Scene::of(&model), &view).unwrap();
    assert!(loaded.rgba == renderer.image().unwrap().rgba, "the same picture as if it had been there at once");
}

/// The kernel sends the hidden ones last, so this can take seconds in a large file.
#[test]
fn a_hidden_body_can_be_shown_before_it_arrives() {
    let mut model = model("nested_assembly_colors");
    let view = view("iso", &model);
    let mut renderer = Renderer::new(true).unwrap();
    let mut picture = |scene: &mut Scene| {
        renderer.draw(scene, &view).unwrap();
        renderer.image().unwrap().rgba
    };
    let whole = picture(&mut Scene::of(&model));
    for instance in model.structure.instances().iter().filter(|i| i.body == 0) {
        model.structure.nodes[instance.node].hidden = true;
    }
    let mut scene = Scene::new(&model.structure);
    model.geometry[1..].iter().flatten().for_each(|g| scene.add(g.clone()));
    let without = picture(&mut scene);
    let mut show = scene.show().clone();
    show.hidden.fill(false);
    scene.set_show(show);
    assert!(picture(&mut scene) == without, "it is not there yet, and the others look the same");
    scene.add(model.geometry[0].clone().unwrap());
    assert!(picture(&mut scene) == whole && whole != without);
}

#[test]
fn a_plane_beside_the_model_changes_nothing() {
    for style in [Style::Solid, Style::Transparent] {
        let plain = Shot { style, ..shot("iso") };
        let (whole, _) = picture("nested_assembly_colors", &plain);
        let (image, facts) = picture("nested_assembly_colors", &Shot { section: cut([0., 0., 1.], 500.), ..plain.clone() });
        assert!(whole.rgba == image.rgba, "{style:?}");
        assert_eq!(facts["section"]["cut"], "");
    }
    // Everything on the other side is cut away, and somebody who asks for that has made a mistake.
    let model = model("block"); // 30 mm high around the origin
    for offset in [-500., -15.] {
        let error = take(&mut Renderer::new(true).unwrap(), &model, &mut Scene::of(&model), &Shot { section: cut([0., 0., 1.], offset), ..shot("iso") }).err().unwrap();
        assert!(error.contains("from -15 to 15 mm"), "{error}");
    }
}

#[test]
fn a_face_in_the_plane_is_not_filled() {
    let turn = DAffine3::from_rotation_translation(DQuat::from_rotation_y(0.5) * DQuat::from_rotation_x(0.8), DVec3::new(7., -3., 40.));
    let plate = model("features"); // 20 mm high, and a pin of radius 5 goes on
    let inside_out = mesh_of(&plate, |corners| corners.as_chunks_mut::<3>().0.iter_mut().for_each(|t| t.swap(0, 1)));
    for side in [1., -1.] {
        let at = |z: f64| Section::new([0., 0., side], z * side).unwrap();
        for z in [-15., 15.] {
            assert_eq!(cut_areas(&model("block"), at(z)), [0.]);
        }
        // The floor of the hollow in the outer box: only the wall goes on. And pins that stand on brackets.
        assert_areas(&cut_areas(&model("nested_boxes"), at(-25.)), &[1100., 0., 0.]);
        assert_eq!(cut_areas(&model("nested_assembly_colors"), at(2.5)), [0.; 6]);
        for (what, model) in [("exact", &plate), ("STL", &mesh_of(&plate, |_| ())), ("tidied", &tidied(&mesh_of(&plate, |_| ()))), ("inside out", &tidied(&inside_out))] {
            let found = cut_areas(model, at(20.));
            assert!((found[0] / (25. * std::f64::consts::PI) - 1.).abs() < 0.02, "{what} {side}: {found:?}");
        }
        let normal = turn.transform_vector3(DVec3::Z * side);
        let found = cut_areas(&placed("features", &[turn]), Section::at(normal, turn.transform_point3(DVec3::Z * 20.)).unwrap());
        assert!((found[0] / (25. * std::f64::consts::PI) - 1.).abs() < 0.02, "turned {side}: {found:?}");
    }
}

/// A picture, the pixels of each body's cut, and the bodies that are cut.
fn seen(model: &Model, view: &View, hidden: &[usize]) -> (Image, usize, Vec<Id>) {
    let (mut scene, mut renderer) = (Scene::of(model), Renderer::new(true).unwrap());
    let mut show = scene.show().clone();
    hidden.iter().for_each(|b| show.hidden[*b] = true);
    scene.set_show(show);
    renderer.draw(&mut scene, view).unwrap();
    let image = renderer.image().unwrap();
    let filled = renderer.ids(&mut scene, view).unwrap().iter().flatten().filter(|(_, face)| *face == CAP).count();
    (image, filled, scene.cuts().0)
}

/// It is as plain as without a section, with its lines, and what stood on it leaves no trace.
#[test]
fn a_face_in_the_plane_looks_as_if_nothing_was_cut() {
    for from in ["top", "iso", "front"] {
        let block = model("block");
        let plain = view(from, &block);
        let (whole, ..) = seen(&block, &plain, &[]);
        let (image, filled, cuts) = seen(&block, &View { section: cut([0., 0., 1.], 15.), ..plain }, &[]);
        assert!(image.rgba == whole.rgba && filled == 0 && cuts.is_empty(), "{from}");
        // Pins that stand on brackets.
        let pins = model("nested_assembly_colors");
        for style in [Style::Solid, Style::Transparent] {
            let plain = View { style, ..view(from, &pins) };
            let on_top: Vec<usize> = Scene::of(&pins).instances.iter().enumerate().filter(|(_, i)| pins.geometry[i.body].as_ref().unwrap().faces().len() == 3).map(|(i, _)| i).collect();
            assert_eq!(on_top.len(), 4);
            let (image, filled, cuts) = seen(&pins, &View { section: cut([0., 0., 1.], 2.5), ..plain }, &[]);
            assert!(difference(&image, &seen(&pins, &plain, &on_top).0) < 0.01 && filled == 0 && cuts.is_empty(), "{from} {style:?}");
        }
    }
    // From below only the pin is left. The large face around it is gone, and so are its lines.
    let plate = model("features");
    for model in [&plate, &tidied(&mesh_of(&plate, |_| ()))] {
        let view = View { edges: !model.structure.mesh, section: cut([0., 0., -1.], -20.), ..view("bottom", model) };
        let (image, filled, cuts) = seen(model, &view, &[]);
        let drawn = pixels(&image).filter(|p| p.2 != [255; 3]).count();
        assert!(cuts == [Id::Body(0)] && filled > 700 && drawn < filled + 200, "{drawn} pixels, {filled} of them filled");
    }
    // It can still be clicked, also where rounding puts it a little above the plane.
    let turn = DAffine3::from_rotation_translation(DQuat::from_rotation_y(0.5) * DQuat::from_rotation_x(0.8), DVec3::new(7., -3., 40.));
    let block = placed("block", &[turn]);
    let [up, top] = [turn.transform_vector3(DVec3::Z), turn.transform_point3(DVec3::Z * 15.)];
    let view = View { section: Section::at(up, top), ..view("iso", &block) };
    for (at, edge) in [(top, false), (turn.transform_point3(DVec3::new(5., 0., 15.)), true)] {
        let found = Renderer::new(true).unwrap().pick(&mut Scene::of(&block), &view, view.camera.pixel(at, 400, 400), 4).unwrap().unwrap();
        assert!(matches!(found.id, Id::Edge(..)) == edge && !matches!(found.id, Id::Body(_)) && found.point.distance(at) < 1., "{found:?}");
    }
}

fn tidied(raw: &Model) -> Model {
    let mut model = raw.clone();
    model.geometry[0] = Some(stl::tidy(raw.geometry[0].as_ref().unwrap()).unwrap());
    model
}

#[test]
fn a_cut_seen_from_its_edge_is_only_a_line() {
    let model = model("nested_boxes");
    let view = View { section: cut([0., 0., 1.], 0.), ..view("front", &model) };
    let (mut scene, mut renderer) = (Scene::of(&model), Renderer::new(true).unwrap());
    let ids = renderer.ids(&mut scene, &view).unwrap();
    let rows: std::collections::BTreeSet<usize> = ids.iter().enumerate().filter(|(_, id)| id.is_some_and(|(_, face)| face == CAP)).map(|(i, _)| i / 400).collect();
    assert!(rows.len() <= 1, "{rows:?}");
    assert_eq!(silhouette(&drawn(&model, &view, |_| ())).1.abs_diff(180), 1, "half of 60 mm is left, and the edge lines add a little");
}

#[test]
fn the_ghost_shows_what_was_cut_away() {
    let model = model("nested_boxes");
    let plain = View { section: cut([0., 0., 1.], 0.), ..view("front", &model) };
    let ghost = View { section: plain.section.map(|s| s.with(GHOST)), ..plain };
    let (without, with, whole) = (drawn(&model, &plain, |_| ()), drawn(&model, &ghost, |_| ()), drawn(&model, &View { section: None, ..plain }, |_| ()));
    let mean = |image: &Image, rows: std::ops::Range<u32>| {
        let darkness: Vec<f64> = pixels(image).filter(|(x, y, _)| (50..350).contains(x) && rows.contains(y)).map(|p| f64::from(255 - p.2[0])).collect();
        darkness.iter().sum::<f64>() / darkness.len() as f64
    };
    assert_eq!(mean(&without, 30..190), 0., "nothing is left there");
    let (faint, solid) = (mean(&with, 30..190), mean(&whole, 30..190));
    assert!(faint > 5. && faint < solid / 2., "{faint} and {solid}");
    assert_eq!(mean(&without, 210..370), mean(&with, 210..370), "the rest is as solid as before");
}

/// From above, from below, and exactly from the side, where a plane has no width.
#[test]
fn only_the_cut_is_left() {
    let model = model("nested_boxes"); // 60 mm around the origin
    for style in [Style::Solid, Style::Transparent] {
        let looks = |from: &str, look: Look| {
            let view = View { style, section: cut([0., 0., 1.], 0.).map(|s| s.with(look)), ..view(from, &model) };
            let (mut scene, mut renderer) = (Scene::of(&model), Renderer::new(true).unwrap());
            renderer.draw(&mut scene, &view).unwrap();
            let image = renderer.image().unwrap();
            let seen = renderer.ids(&mut scene, &view).unwrap();
            (image, (0..3).map(|b| seen.iter().flatten().filter(|p| p.0 == b).count()).collect::<Vec<_>>())
        };
        let only = Look { only: true, ghost: true, contrast: false };
        let drawn = |image: &Image| pixels(image).filter(|p| p.2 != [255; 3]).count();
        let (above, bodies) = looks("top", only);
        let (below, bodies_below) = looks("bottom", only);
        assert!(bodies.iter().all(|&n| n > 1000) && bodies == bodies_below, "{bodies:?} and {bodies_below:?}");
        assert!(drawn(&above).abs_diff(drawn(&below)) < 20 && drawn(&above).abs_diff(bodies.iter().sum()) < 1000, "{} and {} pixels, {bodies:?}", drawn(&above), drawn(&below));
        let (side, bodies) = looks("front", only);
        assert_eq!((drawn(&side), bodies), (0, vec![0; 3]), "{style:?}: something else is there");
        assert!(drawn(&looks("front", Look::default()).0) > 10_000);
    }
}

#[test]
fn cuts_can_stand_out_from_their_bodies() {
    let model = model("nested_boxes");
    let palette = Palette { cut: [1., 0., 1.], ..white() };
    let looks = |from: &str, contrast: bool| drawn(&model, &View { edges: false, palette, section: cut([0., 0., 1.], 0.).map(|s| s.with(Look { contrast, ..Default::default() })), ..view(from, &model) }, |_| ());
    let strong = |image: &Image| pixels(image).filter(|(_, _, [r, g, b])| *r > 90 && *b > 90 && *g < 60).count();
    let (plain, marked) = (looks("top", false), looks("top", true));
    let cut = (1100 + 700 + 400) * 36; // mm², with 6 pixels per mm
    assert!(strong(&plain) == 0 && strong(&marked).abs_diff(cut) < cut / 50, "{} and {} of {cut} pixels", strong(&plain), strong(&marked));
    assert_eq!(looks("bottom", false).rgba, looks("bottom", true).rgba, "only the cut has another color");
}

#[test]
fn a_click_on_a_cut_chooses_the_body_and_not_what_was_there() {
    let model = model("nested_boxes");
    let view = View { section: cut([0., 0., 1.], 3.), ..view("top", &model) };
    let (mut scene, mut renderer) = (Scene::of(&model), Renderer::new(true).unwrap());
    let mut pick = |x: f64, y: f64| renderer.pick(&mut scene, &view, view.camera.pixel(DVec3::new(x, y, 0.), 400, 400), 4).unwrap().unwrap();
    for (x, body) in [(27.5, 0), (17.5, 1), (0., 2)] {
        let found = pick(x, 0.);
        assert_eq!(found.id, Id::Body(body));
        assert!(found.point.distance(DVec3::new(x, 0., 3.)) < 1e-3, "{found:?}");
    }
    // In between one sees the bottom of the outer box. The roof is gone, and so are its edges.
    let found = pick(22.5, 0.);
    assert!(matches!(found.id, Id::Face(0, _)) && (found.point.z + 25.).abs() < 1e-3, "{found:?}");
}

#[test]
fn labels_do_not_name_what_a_cut_covers() {
    let (_, facts) = picture("nested_boxes", &Shot { labels: Labels::Faces, section: cut([0., 0., 1.], 0.), ..shot("top") });
    let drawn = &facts["labels"]["drawn"];
    assert_eq!(count(drawn), 2, "from above, only the bottoms of the two hollows can be seen: {drawn}");
    let (_, facts) = picture("nested_boxes", &Shot { labels: Labels::Bodies, section: cut([0., 0., 1.], 0.), ..shot("top") });
    assert_eq!(facts["labels"]["drawn"], "b1-b3");
}

#[test]
fn what_is_cut_away_is_not_visible() {
    let model = placed("block", &[DAffine3::IDENTITY, DAffine3::from_translation(DVec3::X * 100.)]);
    for shot in [shot("iso"), Shot { style: Style::Transparent, ..shot("iso") }] {
        let (_, facts) = picture_of(&model, &Shot { labels: Labels::Bodies, section: cut([1., 0., 0.], 50.), ..shot });
        assert_eq!((&facts["visible"], &facts["labels"]["drawn"]), (&"b1".into(), &"b1".into()));
    }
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
    let slanted = cut([1., -2., 3.], 4.);
    let ghost = slanted.map(|s| s.with(GHOST));
    let mut wrong = Vec::new();
    for (model, name, shot) in [
        ("nested_assembly_colors", "assembly", shot("iso")),
        ("nested_assembly_colors", "assembly-top", shot("top")),
        ("nested_boxes", "boxes-transparent", clear("iso")),
        ("torus", "torus", shot("iso")),
        ("cone", "cone-highlight", Shot { highlight: vec![Id::Face(0, 0)], ..shot("iso") }),
        ("nested_boxes", "section", Shot { section: slanted, ..shot("iso") }),
        ("nested_boxes", "section-transparent", Shot { section: slanted, ..clear("iso") }),
        ("nested_boxes", "section-ghost", Shot { section: ghost, highlight: vec![Id::Body(1)], ..shot("iso") }),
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
