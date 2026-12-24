//! Facts about pictures that can be worked out by hand, and comparison with pictures that were looked at.
//!
//! Set `SKIMVIEW_ACCEPT=1` to save the pictures as the new references, after looking at them.

mod common;

use common::model;
use skimview_core::camera::Camera;
use skimview_core::model::Id;
use skimview_core::render::{self, Image, Renderer, Scene, Style};
use skimview_core::shot::{Shot, take};
use std::path::{Path, PathBuf};

fn shot(view: &str) -> Shot {
    Shot { camera: Camera::named(view).unwrap(), width: 400, height: 400, ..Default::default() }
}

/// Software drawing, so that the result does not depend on the graphics card.
fn picture(name: &str, shot: &Shot) -> (Image, serde_json::Value) {
    let model = model(name);
    take(&mut Renderer::new(true).unwrap(), &model, &mut Scene::of(&model), shot, true).unwrap()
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

    // Any shade of it: the face turned away from the light is much darker.
    let orange = |image: &Image| pixels(image).filter(|(_, _, c)| c[0] > 120 && c[0].saturating_sub(c[1]) > 40 && c[1].saturating_sub(c[2]) > 40).count();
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
    let clear = picture("nested_boxes", &Shot { style: Style::Transparent, ..shot("iso") }).0;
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
