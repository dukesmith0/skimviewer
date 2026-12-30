//! What happens when the kernel misbehaves. This program plays the kernel itself when it is started with `load`.

mod common;

use glam::{DAffine3, DVec3, dvec3};
use serde_json::{Value, json};
use skimview_core::cache::{Cache, LIMIT};
use skimview_core::cut;
use skimview_core::diff::{self, Side};
use skimview_core::features;
use skimview_core::inspect::Matter;
use skimview_core::load::{self, Event, Kernel, open_with};
use skimview_core::mass::{self, Mass};
use skimview_core::measure::{self, Basis, Filter, Item, Kind, Spot};
use skimview_core::model::{FACE_BAD_GEOMETRY, FACE_FAILED, FACE_ROUGH_AREA, Id, Model, RECOGNIZED};
use skimview_core::render::Scene;
use skimview_core::section::Section;
use std::collections::BTreeSet;
use std::io::Write;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const STRUCTURE: &[u8] = br#"{"bodies":[{"name":"a","color":0,"part_id":"","description":"","material":"","layers":[],"properties":[]}],"nodes":[{"name":"a","parent":-1,"body":0}]}"#;

fn main() {
    let mut args = std::env::args_os().skip(1);
    let command = args.next().unwrap_or_default();
    if command == "measure" || command == "section" || command == "mass" {
        std::thread::sleep(Duration::from_secs(60)); // until it is stopped
    }
    if command == "load" {
        misbehave(Path::new(&args.next().unwrap()).file_stem().unwrap().to_str().unwrap());
    }
    let folder = std::env::temp_dir().join(format!("skimview-kernel-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder); // Windows gives out numbers again, and a run that failed left its files
    std::fs::create_dir_all(&folder).unwrap();
    pretend(&folder);
    two_at_once(&folder);
    distances(&folder);
    volumes(&folder);
    outlines(&folder);
    cuts(&folder);
    awkward_shapes(&folder);
    one_moved_hole(&folder);
    words(&folder);
    damaged_and_missing(&folder);
    long_paths(&folder);
    occt_version();
    changed_while_reading(&folder);
    preview(&folder);
    stopped(&folder);
    quickly(&folder);
    memory_limit(&folder);
    killed(&folder);
    std::fs::remove_dir_all(&folder).unwrap();
    println!("all kernel tests passed");
}

unsafe extern "system" {
    fn SetErrorMode(mode: u32) -> u32;
}

fn misbehave(how: &str) -> ! {
    // As the real kernel does it. Otherwise Windows holds on to a crashed program for seconds, to report it.
    unsafe { SetErrorMode(3) };
    let mut out = std::io::stdout();
    let mut send = |kind: u32, length: usize, data: &[u8]| {
        out.write_all(&[&kind.to_le_bytes()[..], &(length as u32).to_le_bytes(), data].concat()).unwrap();
        out.flush().unwrap();
    };
    send(1, STRUCTURE.len(), STRUCTURE);
    match how {
        "exits" => std::process::exit(0),
        "aborts" => std::process::abort(),
        "complains" => {
            eprintln!("error: this file is about cheese");
            std::process::exit(2)
        }
        "shouts" => {
            (0..20_000).for_each(|_| eprintln!("a long line of nonsense that would fill a pipe nobody reads"));
            std::process::exit(2)
        }
        "stops in a record" => send(2, 1000, &[0; 500]),
        "sends garbage" => send(2, 1000, &[0xff; 1000]),
        "promises 4 GB" => send(2, u32::MAX as usize, &[]),
        "finishes early" => send(3, 2, b"{}"),
        _ => {}
    }
    if how == "stops in a record" {
        std::process::exit(0);
    }
    std::thread::sleep(Duration::from_secs(60)); // silent, until it is stopped
    std::process::exit(0)
}

fn open(kernel: &Kernel, folder: &Path, file: &Path) -> Result<Model, String> {
    open_with(kernel, &Cache::new(folder.join("cache"), LIMIT), file, false, &mut |_| true)
}

fn cached(folder: &Path) -> usize {
    std::fs::read_dir(folder.join("cache")).map_or(0, |files| files.count())
}

fn pretend(folder: &Path) {
    for (how, message) in [
        ("exits", "crashed"),
        ("aborts", "crashed"),
        ("complains", "this file is about cheese"),
        ("shouts", "nonsense"),
        ("stops in a record", "crashed"),
        ("sends garbage", "unreadable"),
        ("promises 4 GB", "too large"),
        ("finishes early", "unreadable"),
        ("goes silent", "stopped responding"),
    ] {
        let file = folder.join(how).with_extension("step");
        std::fs::write(&file, how).unwrap();
        // Only one of them may be found out by waiting. To end a program that aborts, Windows takes 0.2 s here and took over 0.7 s on GitHub.
        let silence = Duration::from_millis(if how == "goes silent" { 700 } else { 8000 });
        let kernel = Kernel { silence, ..Kernel::at(std::env::current_exe().unwrap()) };
        let began = Instant::now();
        let error = open(&kernel, folder, &file).err().unwrap_or_else(|| panic!("{how}: accepted"));
        assert!(error.contains(message), "{how}: {error}");
        assert!(began.elapsed() < Duration::from_secs(8), "{how}: took {:?}", began.elapsed());
        assert_eq!(cached(folder), 0, "{how}: left files in the cache");
    }
    assert_eq!(children(), Vec::<u32>::new(), "kernels are still running");
}

/// Processes started by this one that are still running.
fn children() -> Vec<u32> {
    std::thread::sleep(Duration::from_millis(300));
    let query = format!("(Get-CimInstance Win32_Process -Filter 'ParentProcessId={}' | Where-Object Name -match 'kernel').ProcessId", std::process::id());
    let out = Command::new("powershell").args(["-NoProfile", "-Command", &query]).output().unwrap();
    String::from_utf8(out.stdout).unwrap().split_whitespace().map(|id| id.parse().unwrap()).collect()
}

fn generated(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../benchmarks/generated").join(name)
}

/// Too large for git.
fn many_bodies() -> PathBuf {
    let file = generated("bodies_1000_unique.step");
    assert!(file.exists(), "{} is missing. benchmarks/generated/generate.py makes it", file.display());
    file
}

fn two_at_once(folder: &Path) {
    let kernel = common::kernel();
    let file = folder.join("größe und Länge.step");
    std::fs::copy(generated("nested_boxes.step"), &file).unwrap();
    std::thread::scope(|scope| {
        let runs: Vec<_> = (0..4).map(|_| scope.spawn(|| open(&kernel, folder, &file).map(|m| m.geometry.len()))).collect();
        runs.into_iter().for_each(|r| assert_eq!(r.join().unwrap(), Ok(3)));
    });
    assert_eq!(cached(folder), 2, "one model and its exact geometry");
}

/// The smallest distances between trimmed faces and between placed copies. Also after the cache was emptied.
fn distances(folder: &Path) {
    let kernel = common::kernel();
    let cache = Cache::new(folder.join("exact"), LIMIT);
    let open = |name: &str| open_with(&kernel, &cache, &generated(name), false, &mut |_| true).unwrap();
    let distance = |model: &Model, a: &str, b: &str| {
        let scene = Scene::of(model);
        let question = measure::question(model, &scene, a.parse().unwrap(), b.parse().unwrap()).unwrap();
        let ([p, q], _) = measure::ask(&kernel, model.exact.as_ref().unwrap(), &question, &mut || true).unwrap();
        (p.distance(q), p, q)
    };
    let near = |got: f64, want: f64| assert!((got - want).abs() < 1e-6, "{got} instead of {want}");

    let plates = open("trimmed_distance.step");
    let scene = Scene::of(&plates);
    let facing = |body: u32, up: f64| {
        let all = measure::faces(&scene, Filter { body: Some(body), ..Default::default() });
        all.iter().map(|f| f.0).find(|id| measure::describe(&plates, &scene, *id).unwrap()["normal"][2] == up).unwrap().to_string()
    };
    let (d, p, q) = distance(&plates, &facing(0, 1.), &facing(1, -1.));
    near(d, 5.);
    assert!((p.x - 10.).abs() < 1e-6 && (p.z - 1.).abs() < 1e-6 && (q.x - 13.).abs() < 1e-6 && (q.z - 5.).abs() < 1e-6, "{p} {q}");
    near(distance(&plates, "b1", "b2").0, 5.);

    // Copies of one ball with a radius of 12: moved, and turned about a point far from its middle.
    let mut ball = open("sphere.step");
    let turned = DAffine3::from_translation(dvec3(100., 0., 0.)) * DAffine3::from_rotation_z(1.) * DAffine3::from_translation(dvec3(0., 50., 0.));
    ball.structure.nodes = common::nodes(&[DAffine3::from_translation(dvec3(0., 0., 7.)), turned]);
    let middles = dvec3(0., 0., 7.).distance(turned.transform_point3(DVec3::ZERO));
    let (d, p, _) = distance(&ball, "b1.f1", "b2.f1");
    near(d, middles - 24.);
    near(p.distance(dvec3(0., 0., 7.)), 12.);
    near(distance(&ball, "b2", "0,0,7").0, middles - 12.);
    near(distance(&ball, "0,0,40", "b1").0, 21.);

    // A block and its mirror image, 10 mm beside it.
    let mut block = open("block.step");
    let (low, _, _) = Scene::of(&block).envelope(0).unwrap();
    let mirrored = DAffine3 { translation: dvec3(2. * low.x - 10., 0., 0.), ..DAffine3::from_scale(dvec3(-1., 1., 1.)) };
    block.structure.nodes = common::nodes(&[DAffine3::IDENTITY, mirrored]);
    for (a, b) in [("b1", "b2"), ("b2", "b1")] {
        let (d, p, q) = distance(&block, a, b);
        near(d, 10.);
        near((p.x + q.x) / 2., low.x - 5.);
    }
    // Twice as large, from -10 to 10, beside itself and beside a copy as large.
    let large = |x: f64| DAffine3 { translation: dvec3(x, 0., 0.), ..DAffine3::from_scale(DVec3::splat(2.)) };
    block.structure.nodes = common::nodes(&[DAffine3::IDENTITY, large(30.), large(60.)]);
    near(distance(&block, "b1", "b2").0, 15.);
    near(distance(&block, "b2", "b1").0, 15.);
    near(distance(&block, "b3", "b2").0, 10.);

    // One click too many: the answer is not wanted any more.
    let scene = Scene::of(&ball);
    let question = measure::question(&ball, &scene, "b1".parse().unwrap(), "b2".parse().unwrap()).unwrap();
    assert_eq!(measure::ask(&Kernel::at(std::env::current_exe().unwrap()), ball.exact.as_ref().unwrap(), &question, &mut || false).err().unwrap(), "stopped");

    // Without the exact shapes, the cache is no use and is filled again.
    let exact = plates.exact.clone().unwrap();
    std::fs::remove_file(&exact).unwrap();
    assert_eq!(open("trimmed_distance.step").exact, Some(exact.clone()));
    assert!(exact.is_file());
}

/// Where planes cut bodies, and what one can measure there.
/// Against the sizes that were set when the files were made.
fn volumes(folder: &Path) {
    let cache = Cache::new(folder.join("volumes"), LIMIT);
    let open = |file: &Path| open_with(&common::kernel(), &cache, file, false, &mut |_| true).unwrap();
    let masses = |file: &Path, model: &Model| mass::of(&|| Ok(common::kernel()), file, model, &|| true).unwrap();
    let expected: serde_json::Value = serde_json::from_slice(&std::fs::read(generated("expected.json")).unwrap()).unwrap();
    for (name, want) in expected.as_object().unwrap() {
        if ["plate_5000_holes.step", "screws_10000.step", "bodies_1000_unique.step"].contains(&name.as_str()) {
            continue; // too slow for here
        }
        let model = open(&generated(name));
        let masses = masses(&generated(name), &model);
        let placed: Vec<Mass> = Scene::of(&model).instances.iter().map(|i| masses[i.body].placed(i)).collect();
        let volume: f64 = placed.iter().map(|m| m.solid.as_ref().unwrap().volume).sum();
        let want = want["volume_mm3"].as_f64().unwrap();
        assert!((volume / want - 1.).abs() < 1e-6, "{name}: {volume} instead of {want}");
        assert!(placed.iter().all(|m| m.basis == Basis::Exact), "{name}");
        for (g, mass) in model.geometry.iter().flatten().zip(&masses).filter(|(g, _)| g.faces().iter().all(|f| f.flags & FACE_ROUGH_AREA == 0)) {
            let faces: f64 = g.faces().iter().map(|f| f.area).sum();
            let area = mass.area.clone().unwrap();
            assert!((area / faces - 1.).abs() < 1e-6, "{name}: {area} instead of {faces}");
        }
    }

    let block = open(&generated("block.step"));
    let exact = &masses(&generated("block.step"), &block)[0];
    assert!((exact.area.clone().unwrap() - 2200.).abs() < 1e-6 && exact.solid.clone().unwrap().center.length() < 1e-9, "{exact:?}");
    // The second time, no kernel is needed.
    let again = mass::of(&|| Err("asked again".into()), &generated("block.step"), &block, &|| true).unwrap();
    assert_eq!(&again[0], exact);
    // Unless what was kept is damaged.
    std::fs::write(block.exact.as_ref().unwrap().with_extension("mass"), b"[]").unwrap();
    assert!(mass::of(&|| Err("asked again".into()), &generated("block.step"), &block, &|| true).unwrap_err().contains("asked again"));
    let stopped = mass::of(&|| Ok(Kernel::at(std::env::current_exe().unwrap())), &generated("block.step"), &block, &|| false);
    assert_eq!(stopped.unwrap_err(), "stopped");
    assert_eq!(&masses(&generated("block.step"), &block)[0], exact);

    // One side is missing. And a block that states what it is made of.
    let changed = |name: &str, old: &str, new: &str, extra: &str| {
        let text = std::fs::read_to_string(generated("block.step")).unwrap().replace("\r\n", "\n");
        assert!(text.contains(old));
        let file = folder.join(name);
        std::fs::write(&file, text.replace(old, new).replace("ENDSEC;\nEND-ISO", &format!("{extra}ENDSEC;\nEND-ISO"))).unwrap();
        file
    };
    let open_file = changed("open.step", "(#17,#137,#237,#284,#331,#338)", "(#17,#137,#237,#284,#331)", "");
    let open_block = open(&open_file);
    let open_mass = &masses(&open_file, &open_block)[0];
    assert!(open_mass.solid.as_ref().unwrap_err().contains("not closed") && open_mass.area.is_ok(), "{open_mass:?}");

    let property = |unit: &str| format!("#9001=(MASS_UNIT()NAMED_UNIT(*)SI_UNIT({unit}.GRAM.));\n#9002=DERIVED_UNIT_ELEMENT(#9001,1.0);\n#9003=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.CENTI.,.METRE.));\n#9004=DERIVED_UNIT_ELEMENT(#9003,-3.0);\n#9005=DERIVED_UNIT((#9002,#9004));\n#9006=MEASURE_REPRESENTATION_ITEM('',POSITIVE_RATIO_MEASURE(2.7),#9005);\n#9007=PROPERTY_DEFINITION('Density','',#5);\n#9008=REPRESENTATION('',(#9006),#345);\n#9009=PROPERTY_DEFINITION_REPRESENTATION(#9007,#9008);\n");
    let part = |name: &str, unit: &str| open(&changed(name, "#4 = ", "#4 = ", &property(unit))).structure.bodies.remove(0);
    let aluminum = part("aluminum.step", "$,");
    assert!((mass::density(&aluminum).unwrap() - 2700.).abs() < 1e-9 && aluminum.material.is_empty(), "{:?}", aluminum.properties);
    assert_eq!(mass::density(&part("odd.step", ".EXA.,")), None);
}

/// The section tool: exact wherever the cut is made of lines and circles.
fn cuts(folder: &Path) {
    let pi = std::f64::consts::PI;
    let cache = Cache::new(folder.join("cuts"), LIMIT);
    let open = |name: &str| open_with(&common::kernel(), &cache, &generated(name), false, &mut |_| true).unwrap();
    let cut = |model: &Model, normal: [f64; 3], offset: f64| cut::report(&|| Ok((common::kernel(), model.exact.clone().unwrap())), model, &Scene::of(model), &[], &Section::new(normal, offset).unwrap(), None, 0..9, &|| true).unwrap();
    let near = |got: &serde_json::Value, want: f64| assert!((got.as_f64().unwrap() / want - 1.).abs() < 1e-6, "{got} instead of {want}");

    let cylinder = open("cylinder.step");
    let round = cut(&cylinder, [0., 0., 1.], 10.);
    (near(&round["area"], 25. * pi), near(&round["length"], 10. * pi));
    assert_eq!((&round["basis"], &round["list"][0]["size"], &round["list"][0]["outlines"]), (&"exact".into(), &serde_json::json!([10., 10., 0.]), &1.into()));
    near(&cut(&cylinder, [1., 0., 0.], 0.)["area"], 200.);
    // An ellipse is followed from point to point.
    let slanted = cut(&cylinder, [1., 0., 1.], 10. / 2f64.sqrt());
    assert!(slanted["basis"] == "sampled" && (slanted["area"].as_f64().unwrap() / (25. * pi * 2f64.sqrt()) - 1.).abs() < 0.01, "{slanted}");

    // 1 mm below the top of the plate: every hole and pocket is open there.
    let plate = open("features.step");
    let want = 6000. - 25. * (1. - pi / 4.) - 4.5 - (16. + 9. + 36. + 16.) * pi - 240. - (192. - 9. * (4. - pi)) - 27. * pi;
    let top = cut(&plate, [0., 0., 1.], 19.);
    near(&top["area"], want);
    assert_eq!((&top["basis"], &top["list"][0]["outlines"]), (&"exact".into(), &8.into()), "the outside, four holes, two pockets and the dimple");
    // From below it is the same, and in a mirrored copy.
    near(&cut(&plate, [0., 0., -2.], -19.)["area"], want);
    let mut copies = open("features.step");
    copies.structure.nodes = common::nodes(&[DAffine3::IDENTITY, DAffine3 { translation: dvec3(0., 200., 0.), ..DAffine3::from_scale(dvec3(1., -1., 1.)) }]);
    near(&cut(&copies, [0., 0., 1.], 19.)["area"], 2. * want);
}

fn outlines(folder: &Path) {
    let kernel = common::kernel();
    let cache = Cache::new(folder.join("outlines"), LIMIT);
    let open = |name: &str| open_with(&kernel, &cache, &generated(name), false, &mut |_| true).unwrap();
    // As the app does it: each placed body is cut in its own coordinates.
    let cut = |model: &Model, section: Section| {
        let mut scene = Scene::of(model);
        let section = scene.level(section);
        let planes: Vec<Section> = scene.instances.iter().map(|i| section.seen_from(&i.world)).collect();
        let cuts: Vec<_> = scene.instances.iter().zip(&planes).map(|(i, plane)| (i.body, *plane)).collect();
        load::outlines(&kernel, model.exact.as_ref().unwrap(), &cuts, &mut |found| {
            if let Some((i, outline)) = found {
                scene.outline.insert(i as u32, (planes[i], outline));
            }
            true
        })
        .unwrap();
        assert_eq!(scene.outline.len(), cuts.len(), "an answer for every question");
        scene
    };
    let edges = |scene: &Scene, body: u32| (0..scene.outline[&body].1.edges().len() as u32).map(|i| Item::Whole(Id::Cut(body, i))).collect::<Vec<_>>();
    let near = |got: f64, want: f64| assert!((got - want).abs() < 1e-6, "{got} instead of {want}");
    // The faces that the cut makes, and not the air that they surround.
    let areas = |model: &Model, scene: &Scene, body: u32| {
        let faces = 0..scene.outline[&body].1.faces().len() as u32;
        let area = |f| measure::one(model, scene, Item::Whole(Id::CutFace(body, f))).unwrap()[0];
        faces.map(area).inspect(|v| assert_eq!((v.name, v.kind), ("area", Kind::Area))).map(|v| (v.amount, v.basis)).collect::<Vec<_>>()
    };
    let apart = |model: &Model, scene: &Scene, a: Item, b: Item| {
        let question = measure::question(model, scene, a, b)?;
        measure::ask(&kernel, model.exact.as_ref().unwrap(), &question, &mut || true).map(|([p, q], _)| p.distance(q))
    };
    let length = |model: &Model, scene: &Scene, body: u32| {
        edges(scene, body).iter().map(|e| measure::one(model, scene, *e).unwrap()[0]).inspect(|v| assert_eq!((v.name, v.basis), ("length", Basis::Exact))).map(|v| v.amount).sum::<f64>()
    };
    let pi = std::f64::consts::PI;

    let boxes = open("nested_boxes.step");
    let scene = cut(&boxes, Section::new([0., 0., 1.], 0.).unwrap());
    for (body, count, want) in [(0, 8, 440.), (1, 8, 280.), (2, 4, 80.)] {
        assert_eq!(edges(&scene, body).len(), count);
        near(length(&boxes, &scene, body), want);
    }
    // From the wall of the outer box to the core: 30 - 10 - 5 mm of air and wall.
    let gaps = edges(&scene, 0).into_iter().flat_map(|a| edges(&scene, 2).into_iter().map(move |b| (a, b)));
    let nearest = gaps.map(|(a, b)| measure::two(&boxes, &scene, a, b).unwrap().closest.map(|[p, q]| p.distance(q)).unwrap()).fold(f64::INFINITY, f64::min);
    near(nearest, 15.);
    for (body, want) in [(0, 1100.), (1, 700.), (2, 400.)] {
        let [(area, Basis::Exact)] = areas(&boxes, &scene, body)[..] else { panic!("{:?}", areas(&boxes, &scene, body)) };
        near(area, want);
    }
    let [outer, core] = [0, 2].map(|b| Item::Whole(Id::CutFace(b, 0)));
    near(apart(&boxes, &scene, outer, core).unwrap(), 15.);
    let top = scene.geometry(2).unwrap().faces().iter().zip(0..).max_by(|a, b| (a.0.origin[2]).total_cmp(&b.0.origin[2])).unwrap();
    let values = measure::two(&boxes, &scene, outer, Item::Whole(Id::Face(2, top.1))).unwrap().values;
    assert_eq!(values.iter().map(|v| (v.name, v.amount, v.basis)).collect::<Vec<_>>(), [("angle", 0., Basis::Exact), ("plane distance", 10., Basis::Exact)]);
    // A plane beside a body gives an empty outline, and one that lies on its outermost face too.
    let scene = cut(&boxes, Section::new([0., 0., 1.], 22.).unwrap());
    assert_eq!([0, 1, 2].map(|b| edges(&scene, b).len()), [8, 0, 0]);
    let block = open("block.step");
    let scene = cut(&block, Section::new([0., 0., 1.], 15.).unwrap());
    assert_eq!((edges(&scene, 0).len(), scene.outline[&0].1.faces().len()), (0, 0));
    // On the floors of two pockets, on the flat face around a boss, and on the bottom: only material on both sides counts.
    let plate = open("features.step");
    let file = folder.join("splines.step");
    std::fs::write(&file, flat_faces_as_splines("features.step")).unwrap();
    let splines = open(file.to_str().unwrap());
    let report = |model: &Model, section: &Section| cut::report(&|| Ok((common::kernel(), model.exact.clone().unwrap())), model, &Scene::of(model), &[], section, None, 0..9, &|| true);
    let holes = 6000. - 25. * (1. - pi / 4.) - 4.5 - (16. + 9. + 9. + 6.25) * pi; // the plate where all holes are straight
    let around = 320. - 10. + 2.5 * pi - 6. + 3. * 2f64.sqrt() + (8. + 6. + 6. + 5.) * pi;
    let (upper, lower) = (192. - 9. * (4. - pi), 140. - 4. * (4. - pi)); // the soft pocket 2 mm above its floor, and its floor
    for (z, area, length) in [(14., holes - 240. - upper, around + 64. + 32. + 6. * pi), (12., holes - lower, around + 32. + 4. * pi), (20., 25. * pi, 10. * pi), (0., 0., 0.), (28., 0., 0.)] {
        for side in [1., -1.] {
            let section = Section::new([0., 0., side], z * side).unwrap();
            // Some programs write flat faces as splines too.
            for (what, model) in [("planes", &plate), ("splines", &splines)] {
                let scene = cut(model, section);
                let found: f64 = areas(model, &scene, 0).iter().map(|a| a.0).sum();
                assert!((found - area).abs() < 1e-3, "{what} at {z} mm, side {side}: {found} instead of {area}");
                let found: f64 = edges(&scene, 0).iter().map(|e| measure::one(model, &scene, *e).unwrap()[0].amount).sum();
                assert!((found - length).abs() < 1e-3, "{what} at {z} mm, side {side}: {found} instead of {length}");
                let Ok(facts) = report(model, &section) else {
                    assert_eq!(area, 0., "{what} at {z} mm, side {side}");
                    continue;
                };
                assert!((facts["area"].as_f64().unwrap() - area).abs() < 1e-3 && (facts["length"].as_f64().unwrap() - length).abs() < 1e-3, "{what} at {z} mm, side {side}: {facts}");
            }
        }
    }
    // One body with all that can happen at z = 10: 30 x 30 mm go on, with a hole whose top touches the plane along a line.
    // On one side a step ends there, with an oval pin of 6 x 3 mm on it, and on the other side something hangs over.
    let own = |name: &str| open_with(&kernel, &cache, &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join(name), false, &mut |_| true).unwrap();
    let level = own("level_with_the_plane.step");
    // OCCT sees that a face lies in the plane up to 1e-7 mm.
    for (side, beside) in [1., -1.].into_iter().flat_map(|side| [0., 1e-7, -1e-7, 1e-6, -1e-6].map(|beside| (side, beside))) {
        let section = Section::new([0., 0., side], (10. + beside) * side).unwrap();
        let scene = cut(&level, section);
        let found: f64 = areas(&level, &scene, 0).iter().map(|a| a.0).sum();
        assert!((found - 900. - 18. * pi).abs() < 0.01, "{side} {beside}: {found}");
        let lines: f64 = edges(&scene, 0).iter().map(|e| measure::one(&level, &scene, *e).unwrap()[0].amount).sum();
        assert!((lines - 120. - 29.0653).abs() < 0.01, "{side} {beside}: {lines}"); // the oval by its series
        let facts = report(&level, &section).unwrap();
        assert!((facts["area"].as_f64().unwrap() - 900. - 18. * pi).abs() < 0.6 && (facts["length"].as_f64().unwrap() - 149.0653).abs() < 0.3, "{side} {beside}: {facts}");
    }

    // What is truly beside the plane does not lie in it: the step goes on, or what hangs over, with a slit where the hole is open.
    for (side, (beside, want)) in [1., -1.].into_iter().flat_map(|side| [(1e-5, 1200. + 18. * pi), (-1e-5, 1500. - 50. * 2. * 8e-5_f64.sqrt())].map(|case| (side, case))) {
        let found: f64 = areas(&level, &cut(&level, Section::new([0., 0., side], (10. + beside) * side).unwrap()), 0).iter().map(|a| a.0).sum();
        assert!((found - want).abs() < 0.01, "{side} {beside}: {found} instead of {want}");
    }

    // Where a round face only touches the plane, material is on both sides of the line, or on none. b1 is 60 x 60 mm with two
    // slots of 10 x 40 and two pipes between them, whose tops touch z = 10. b2 is a plate with its top there and a boss of
    // 10 x 10, and the bottom of a hole through the boss touches it. b3 is 40 x 40 mm, with a closed bore of 6 x 10 that touches
    // the side of the block from within: there, air borders on air, and no area is claimed. The triangles still know it.
    let touching = own("touching_the_plane.step");
    let turn = DAffine3::from_rotation_translation(glam::DQuat::from_rotation_y(0.5) * glam::DQuat::from_rotation_x(0.8), dvec3(7., -3., 40.));
    for (side, world) in [1., -1.].into_iter().flat_map(|side| [(side, DAffine3::IDENTITY), (side, turn)]) {
        let mut turned = touching.clone();
        turned.structure.nodes = common::nodes(&[world; 3]);
        (turned.structure.nodes[1].body, turned.structure.nodes[2].body) = (1, 2);
        let section = Section::at(world.transform_vector3(DVec3::Z * side), world.transform_point3(DVec3::Z * 10.)).unwrap();
        let scene = cut(&turned, section);
        for (body, area, length) in [(0, 2800., 440.), (1, 100., 40.)] {
            let found: f64 = areas(&turned, &scene, body).iter().map(|a| a.0).sum();
            let lines: f64 = edges(&scene, body).iter().map(|e| measure::one(&turned, &scene, *e).unwrap()[0].amount).sum();
            assert!((found - area).abs() < 1e-3 && (lines - length).abs() < 1e-3, "b{} from {side}: {found} and {lines}", body + 1);
        }
        let facts = report(&turned, &section).unwrap();
        let bored = facts["list"].as_array().unwrap().iter().find(|cut| cut["id"] == "b3").unwrap();
        assert!(scene.outline[&2].1.faces().is_empty() && !edges(&scene, 2).is_empty(), "b3 from {side}");
        assert!((bored["area"].as_f64().unwrap() - 1540.).abs() < 0.5 && facts["basis"] == "sampled" && bored.get("basis").is_none(), "b3 from {side}: {facts}");
    }
    let ring = open("torus.step");
    for side in [1., -1.] {
        let scene = cut(&ring, Section::new([0., 0., side], 5. * side).unwrap());
        assert_eq!((edges(&scene, 0).len(), scene.outline[&0].1.faces().len()), (0, 0), "a ring that lies on the plane");
    }

    // A plate of 12 x 12 mm with a pin of radius 1, and 100 times as large: whether its top lies in the plane is the same for the
    // command, the picture and the kernel. In the plane and above it only the pin is cut, and below it the whole plate.
    let pin = own("plate_with_a_pin.step");
    for (size, (side, turn)) in [1., 100.].into_iter().flat_map(|size| [(1., DAffine3::IDENTITY), (-1., DAffine3::IDENTITY), (1., turn)].map(|t| (size, t))) {
        let mut pin = pin.clone();
        let world = turn * DAffine3::from_scale(dvec3(size, size, -size)); // mirrored
        pin.structure.nodes = common::nodes(&[world]);
        let beside = Scene::of(&pin).beside();
        assert!((1e-7..1e-6).contains(&(beside / size / 8.5)), "{beside}"); // from corner to corner it is 17.4 mm
        for (away, area) in [(-3., 144.), (-0.4, pi), (0., pi), (0.4, pi), (3., pi)] {
            let top = Section::at(world.transform_vector3(DVec3::Z * side), world.transform_point3(DVec3::Z * (1.190625 + away * beside / size))).unwrap();
            let kernel: f64 = areas(&pin, &cut(&pin, top), 0).iter().map(|a| a.0).sum();
            let command = report(&pin, &top).unwrap()["area"].as_f64().unwrap();
            let picture = common::cut_areas(&pin, top)[0];
            for (what, found, within) in [("kernel", kernel, 1e-6), ("command", command, 1e-6), ("picture", picture, 0.02)] {
                assert!((found / size / size / area - 1.).abs() < within, "{what}, {size} times, {away} from {side}: {found}");
            }
        }
    }

    // Radius 5, from z = 0 to 20: a circle, an ellipse, and a rectangle.
    let cylinder = open("cylinder.step");
    let half = Section::new([0., 0., 1.], 10.).unwrap();
    let scene = cut(&cylinder, half);
    let [circle] = edges(&scene, 0)[..] else { panic!("{:?}", edges(&scene, 0)) };
    let values = measure::one(&cylinder, &scene, circle).unwrap();
    [10. * pi, 5., 10.].iter().zip(&values).for_each(|(want, v)| near(v.amount, *want));
    let center = measure::point(&cylinder, &scene, Item::Spot(circle.id().unwrap(), Spot::Center)).unwrap().unwrap();
    assert!(center.0.distance(dvec3(0., 0., 10.)) < 1e-9 && center.1 == Basis::Exact, "{center:?}");
    near(length(&cylinder, &cut(&cylinder, Section::at(dvec3(1., 0., 1.), dvec3(0., 0., 10.)).unwrap()), 0), 38.201977666);
    near(length(&cylinder, &cut(&cylinder, Section::new([1., 0., 0.], 0.).unwrap()), 0), 60.);
    // The kernel measures from an outline too. The plane is in the question.
    let question = measure::question(&cylinder, &scene, circle, "20,0,13".parse().unwrap()).unwrap();
    let ([p, q], _) = measure::ask(&kernel, cylinder.exact.as_ref().unwrap(), &question, &mut || true).unwrap();
    near(p.distance(q), 15f64.hypot(3.));
    let disc = Item::Whole(Id::CutFace(0, 0));
    assert_eq!(areas(&cylinder, &scene, 0).len(), 1);
    assert!((areas(&cylinder, &scene, 0)[0].0 - 25. * pi).abs() < 1e-6 && areas(&cylinder, &scene, 0)[0].1 == Basis::Exact, "{:?}", areas(&cylinder, &scene, 0));
    near(apart(&cylinder, &scene, disc, "20,0,13".parse().unwrap()).unwrap(), 15f64.hypot(3.));
    // It faces what is cut away, like the plane.
    let along = measure::along(&cylinder, &scene, Id::CutFace(0, 0), DVec3::X).unwrap();
    assert!((along.normal(), along.offset) == (half.normal(), half.offset), "{along}");
    let flipped = cut(&cylinder, half.flipped());
    assert_eq!(measure::along(&cylinder, &flipped, Id::CutFace(0, 0), DVec3::X).unwrap().normal(), DVec3::NEG_Z);

    // A cylinder written as a spline: a circle again, but never called exact.
    let spline = open("spline_cylinder.step");
    let scene = cut(&spline, half);
    let total: f64 = edges(&scene, 0).iter().map(|e| measure::one(&spline, &scene, *e).unwrap()[0].amount).sum();
    assert!((total - 10. * pi).abs() < 1e-3, "{total}");

    // Neither line nor circle: OCCT follows it from point to point.
    let torus = open("torus.step");
    let scene = cut(&torus, Section::new([1., 0., 0.], 3.).unwrap());
    let problem = measure::question(&torus, &scene, edges(&scene, 0)[0], "20,0,13".parse().unwrap()).err().unwrap();
    assert!(problem.contains("b1.c1") && problem.contains("point to point"), "{problem}");
    // Its area is only as good as that, and there is no exact distance to it either.
    assert!(areas(&torus, &scene, 0).iter().all(|a| a.1 == Basis::Sampled) && !areas(&torus, &scene, 0).is_empty());
    let problem = apart(&torus, &scene, Item::Whole(Id::CutFace(0, 0)), "20,0,13".parse().unwrap()).unwrap_err();
    assert!(problem.contains("b1.s1") && problem.contains("point to point"), "{problem}");
    // Through the axis, a ring gives two discs.
    let scene = cut(&torus, Section::new([1., 0., 0.], 0.).unwrap());
    let discs = areas(&torus, &scene, 0);
    assert!(discs.len() == 2 && (discs[0].0 / discs[1].0 - 1.).abs() < 1e-9, "{discs:?}");

    // A 100 x 100 x 10 plate with a hole of radius 7 whose middle is 1e-7 mm less than 7 mm from a wall. OCCT finds the face
    // of a cut across it, but no triangles. That must not cost the other cut in the same question its answer.
    let holed = open_with(&kernel, &cache, &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/hole_over_the_wall.step"), false, &mut |_| true).unwrap();
    let planes = [Section::new([0., 0., 1.], 5.).unwrap(), Section::new([1., 0., 0.], 50.).unwrap()];
    let mut faces = Vec::new();
    load::outlines(&kernel, holed.exact.as_ref().unwrap(), &planes.map(|p| (0, p)), &mut |found| {
        faces.extend(found.map(|(_, outline)| outline.faces().iter().map(|f| (f.index_count == 0, f.flags & (FACE_FAILED | FACE_BAD_GEOMETRY))).collect::<Vec<_>>()));
        true
    })
    .unwrap();
    assert_eq!(faces, [vec![(true, FACE_FAILED | FACE_BAD_GEOMETRY)], vec![(false, 0)]]);
    let scene = cut(&holed, planes[0]);
    let problem = measure::one(&holed, &scene, Item::Whole(Id::CutFace(0, 0))).unwrap_err();
    assert!(problem.contains("cannot be measured"), "{problem}");
    // The CLI takes its area from the lines.
    let facts = cut::report(&|| Ok((common::kernel(), holed.exact.clone().unwrap())), &holed, &Scene::of(&holed), &[], &planes[0], None, 0..9, &|| true).unwrap();
    assert_eq!(facts["basis"], "exact", "{facts}");
    assert!((facts["area"].as_f64().unwrap() - (10000. - 49. * pi)).abs() < 1e-3, "{facts}"); // the CLI rounds to seven digits

    // Copies: moved, turned, mirrored, and twice as large. The cut is where it is in the assembly.
    let mut copies = open("cylinder.step");
    copies.structure.nodes = common::nodes(&[
        DAffine3::from_translation(dvec3(100., 0., -5.)),
        DAffine3::from_rotation_x(std::f64::consts::FRAC_PI_2),
        DAffine3 { translation: dvec3(0., 200., 20.), ..DAffine3::from_scale(dvec3(1., 1., -1.)) },
        DAffine3 { translation: dvec3(0., 300., 0.), ..DAffine3::from_scale(DVec3::splat(2.)) },
    ]);
    let scene = cut(&copies, Section::new([0., 0., 1.], 4.).unwrap());
    [10. * pi, 40. + 12., 10. * pi, 20. * pi].iter().zip(0..).for_each(|(want, body)| near(length(&copies, &scene, body), *want));
    [25. * pi, 20. * 6., 25. * pi, 100. * pi].iter().zip(0..).for_each(|(want, body)| near(areas(&copies, &scene, body)[0].0, *want));
    assert_eq!((0..4).map(|b| measure::along(&copies, &scene, Id::CutFace(b, 0), DVec3::X).unwrap().normal().round()).collect::<Vec<_>>(), [DVec3::Z; 4]);
    for body in [0, 1, 2, 3] {
        for point in scene.points(&edges(&scene, body).iter().filter_map(|e| e.id()).collect::<Vec<_>>()) {
            assert!((point.z - 4.).abs() < 1e-4, "b{}: {point}", body + 1);
        }
    }

    // More than fit in one command line, and what does not exist.
    let exact = block.exact.as_ref().unwrap();
    let many: Vec<_> = (0..450).map(|i| (if i == 333 { 7 } else { 0 }, Section::new([0., 0., 1.], f64::from(i) / 20. - 11.25).unwrap())).collect();
    let mut found = vec![None; many.len()];
    let problem = load::outlines(&kernel, exact, &many, &mut |one| {
        if let Some((i, outline)) = one {
            assert!(found[i].replace(outline.edges().iter().map(|e| e.start[2]).collect::<Vec<_>>()).is_none(), "{i} came twice");
        }
        true
    });
    assert!(problem.unwrap_err().contains("lines of 1 cut could not"), "a missing line must not look like a plane that misses");
    assert!(found[333].is_none());
    for (i, heights) in found.iter().enumerate().filter(|(i, _)| *i != 333) {
        let heights = heights.as_ref().unwrap();
        assert_eq!(heights.len(), 4, "cut {i}");
        heights.iter().for_each(|z| near(*z, i as f64 / 20. - 11.25));
    }

    // The section has moved on, and nobody wants this any more.
    let began = Instant::now();
    let error = load::outlines(&Kernel::at(std::env::current_exe().unwrap()), exact, &many[..1], &mut |_| false).err().unwrap();
    assert!(error == "stopped" && began.elapsed() < Duration::from_secs(2), "{error} after {:?}", began.elapsed());
    assert!(load::outlines(&kernel, Path::new("no such file"), &many[..1], &mut |_| true).err().unwrap().contains("Open the file again"));
}

/// Files with a few lines changed, so that they hold what is rare in generated ones.
fn awkward_shapes(folder: &Path) {
    let kernel = common::kernel();
    let cache = Cache::new(folder.join("awkward"), LIMIT);
    let changed = |name: &str, changes: &[(&str, &str)], extra: &str| {
        let mut text = std::fs::read_to_string(generated(name)).unwrap().replace("\r\n", "\n");
        for (old, new) in changes {
            assert_eq!(text.matches(old).count(), 1, "{old}");
            text = text.replace(old, new);
        }
        let file = folder.join("changed.step");
        std::fs::write(&file, text.replace("ENDSEC;\nEND-ISO", &format!("{extra}ENDSEC;\nEND-ISO"))).unwrap();
        open_with(&kernel, &cache, &file, false, &mut |_| true).unwrap()
    };
    let measured = |model: &Model, a: &str, b: &str| {
        let question = measure::question(model, &Scene::of(model), a.parse().unwrap(), b.parse().unwrap())?;
        measure::ask(&kernel, model.exact.as_ref().unwrap(), &question, &mut || true).map(|([p, q], _)| p.distance(q))
    };
    let amount = |model: &Model, item: &str, name: &str| {
        let values = measure::one(model, &Scene::of(model), item.parse().unwrap()).unwrap();
        values.iter().find(|v| v.name == name).unwrap_or_else(|| panic!("no {name} in {values:?}")).amount
    };
    let near = |got: f64, want: f64| assert!((got - want).abs() < 1e-6, "{got} instead of {want}");

    // A cylinder with a slanted end: the edge there is a whole ellipse.
    let weighed = |model: &Model| mass::of(&|| Ok(common::kernel()), Path::new("changed.step"), model, &|| true).unwrap().remove(0);
    let half = "0.7071067811865476";
    let slanted = changed("cylinder.step", &[
        ("#53 = CIRCLE('',#54,5.);", "#53 = ELLIPSE('',#54,7.0710678118654755,5.);"),
        ("#51 = EDGE_CURVE('',#24,#24,#52,.T.);", "#51 = EDGE_CURVE('',#24,#24,#53,.T.);"),
        ("#25 = CARTESIAN_POINT('',(5.,0.,20.));", "#25 = CARTESIAN_POINT('',(5.,0.,25.));"),
        ("#56 = DIRECTION('',(0.,0.,1.));", &format!("#56 = DIRECTION('',(-{half},0.,{half}));")),
        ("#57 = DIRECTION('',(1.,0.,0.));", &format!("#57 = DIRECTION('',({half},0.,{half}));")),
        ("#69 = DIRECTION('',(0.,0.,1.));", &format!("#69 = DIRECTION('',(-{half},0.,{half}));")),
        ("#70 = DIRECTION('',(1.,0.,-0.));", &format!("#70 = DIRECTION('',({half},0.,{half}));")),
    ], "");
    let body = slanted.geometry[0].as_ref().unwrap();
    let ellipse = body.edges().iter().position(|e| e.kind == 0).unwrap();
    near(amount(&slanted, &format!("b1.e{}", ellipse + 1), "length"), 38.201977666);
    let mut areas: Vec<f64> = body.faces().iter().map(|f| f.area).collect();
    areas.sort_by(f64::total_cmp);
    // OCCT brings the slanted outline onto the round side with a small error. What is called exact is right to 1e-5.
    let pi = std::f64::consts::PI;
    areas.iter().zip([25. * pi, 25. * pi * 2f64.sqrt(), 200. * pi]).for_each(|(got, want)| assert!((got / want - 1.).abs() < 1e-5, "{got} instead of {want}"));

    let mass = weighed(&slanted);
    let (volume, area) = (mass.solid.unwrap().volume / (500. * pi), mass.area.unwrap() / (pi * (25. + 25. * 2f64.sqrt() + 200.)));
    assert!(mass.basis == Basis::Exact && (volume - 1.).abs().max((area - 1.).abs()) < 1e-5, "{volume} and {area} instead of 1");

    // A block with a zigzag side, as a spline with corners. OCCT's areas can be wrong there, and it does not say so.
    // What we call exact must be right.
    let zigzag = |id: u32, z: f64| {
        let points = [(-5., -10.), (-2., -5.), (-5., 0.), (-2., 5.), (-5., 10.)].iter().zip(id + 1..);
        let points: String = points.map(|((x, y), i)| format!("#{i} = CARTESIAN_POINT('',({x:?},{y:?},{z:?}));\n")).collect();
        let list = (id + 1..=id + 5).map(|i| format!("#{i}")).collect::<Vec<_>>().join(",");
        format!("{points}#{id} = B_SPLINE_CURVE_WITH_KNOTS('',1,({list}),.UNSPECIFIED.,.F.,.F.,(2,1,1,1,2),(0.,1.,2.,3.,4.),.UNSPECIFIED.);\n")
    };
    let folded = changed("block.step", &[
        ("#32 = PLANE('',#33);", "#32 = SURFACE_OF_LINEAR_EXTRUSION('',#9010,#9030);"),
        ("#21 = EDGE_CURVE('',#22,#24,#26,.T.);", "#21 = EDGE_CURVE('',#22,#24,#27,.T.);"),
        ("#56 = EDGE_CURVE('',#22,#57,#59,.T.);", "#56 = EDGE_CURVE('',#22,#57,#9010,.T.);"),
        ("#84 = EDGE_CURVE('',#57,#85,#87,.T.);", "#84 = EDGE_CURVE('',#57,#85,#88,.T.);"),
        ("#112 = EDGE_CURVE('',#24,#85,#113,.T.);", "#112 = EDGE_CURVE('',#24,#85,#9020,.T.);"),
    ], &format!("{}{}#9030 = VECTOR('',#30,30.);\n", zigzag(9010, -15.), zigzag(9020, 15.)));
    let scene = Scene::of(&folded);
    let folded_side = 4. * 34f64.sqrt() * 30.;
    let mut all: Vec<_> = measure::faces(&scene, Filter::default()).iter().map(|(id, _)| measure::one(&folded, &scene, Item::Whole(*id)).unwrap()[0]).collect();
    all.sort_by(|a, b| a.amount.total_cmp(&b.amount));
    let sum: f64 = all.iter().map(|v| v.amount).sum();
    assert!((sum / (2. * 170. + 2. * 300. + 600. + folded_side) - 1.).abs() < 0.03, "{all:?}");
    for (got, want) in all.iter().zip([170., 170., 300., 300., 600., folded_side]) {
        assert!(got.basis != Basis::Exact || (got.amount / want - 1.).abs() < 1e-5, "{got:?} instead of {want}");
    }

    // OCCT gets 4841 and, with more care, 5061 mm³ instead of 5100. That is no answer.
    let mass = weighed(&folded);
    assert!(mass.solid.as_ref().is_err_and(|why| why.contains("differ by more than 1 %")) && mass.basis == Basis::Sampled, "{mass:?}");
    assert!((mass.area.unwrap() / (2. * 170. + 2. * 300. + 600. + folded_side) - 1.).abs() < 1e-5);

    // Its mirror image at x = 30: the tip is at x = 25, and still on top.
    let mut pair = slanted.clone();
    pair.structure.nodes = common::nodes(&[DAffine3::IDENTITY, DAffine3 { translation: dvec3(30., 0., 0.), ..DAffine3::from_scale(dvec3(-1., 1., 1.)) }]);
    near(measured(&pair, "b2", "25,0,30").unwrap(), 5.);
    near(measured(&pair, "b1", "b2").unwrap(), 20.);

    // Without its edge, the hole is filled in. Two faces are not what the file says, and so neither is the body.
    let filled = changed("tiny.step", &[("#265 = EDGE_CURVE('',#266,#266,#268,.T.);", "#265 = EDGE_CURVE('',#266,#266,$,.T.);")], "");
    let scene = Scene::of(&filled);
    let faces = filled.geometry[0].as_ref().unwrap().faces();
    assert_eq!(faces.iter().filter(|f| f.flags & FACE_FAILED != 0).count(), 2);
    for (i, face) in faces.iter().enumerate() {
        let name = format!("b1.f{}", i + 1);
        let failed = face.flags & FACE_FAILED != 0;
        assert_eq!(measure::one(&filled, &scene, name.parse().unwrap()).is_err(), failed, "{name}");
        assert_eq!(measured(&filled, &name, "5,5,5").is_err(), failed, "{name}");
    }
    assert!(measured(&filled, "b1", "5,5,5").err().unwrap().contains("could not be read completely"));

    // Without an edge, OCCT gives a face a surface without an end. It has no area, and a body of only such faces has no size.
    let endless = changed("block.step", &[
        ("#21 = EDGE_CURVE('',#22,#24,#26,.T.);", "#21 = EDGE_CURVE('',#22,#24,$,.T.);"),
        ("('',(#11,#15),#345)", "('',(#11,#15,#9001),#345)"),
    ], "#9001 = MANIFOLD_SOLID_BREP('',#9002);\n#9002 = CLOSED_SHELL('',(#17));\n");
    let scene = Scene::of(&endless);
    for (id, _) in measure::faces(&scene, Filter::default()) {
        let values = measure::one(&endless, &scene, Item::Whole(id));
        assert!(values.iter().flatten().all(|v| v.amount.abs() < 1e9), "{id}: {values:?}");
    }
    assert!(endless.geometry.iter().flatten().all(|g| g.faces().iter().all(|f| f.area < 1e9)));
    near(amount(&endless, "b1", "Z size"), 30.);
    assert!(measure::one(&endless, &scene, "b2".parse().unwrap()).unwrap_err().contains("No face of b2 could be displayed"));

    // Such a face does not change how fine the outline of a cut is.
    let round = |model: &Model| {
        let mut points = 0;
        load::outlines(&kernel, model.exact.as_ref().unwrap(), &[(0, Section::new(DVec3::Z, 5.).unwrap())], &mut |found| {
            points += found.map_or(0, |(_, outline)| outline.edges().iter().filter(|e| e.radius > 0.).map(|e| e.point_count).sum());
            true
        })
        .unwrap();
        points
    };
    let fine = round(&open_with(&kernel, &cache, &generated("cylinder.step"), false, &mut |_| true).unwrap());
    let damaged = changed("cylinder.step", &[("#21 = EDGE_CURVE('',#22,#24,#26,.T.);", "#21 = EDGE_CURVE('',#22,#24,$,.T.);")], "");
    assert!(fine > 20 && round(&damaged) == fine, "{fine} and {}", round(&damaged));

    // Without its top, a block of 10 x 20 x 30 has no inside that is sure, so the distance to its wall may not be the answer.
    // Beside it there is no doubt, and a sheet has no inside at all.
    let without_top = ("#331,#338));", "#331));");
    let open = changed("block.step", &[without_top], "");
    let sheet = changed("block.step", &[without_top, ("#15 = MANIFOLD_SOLID_BREP('',#16);", "#15 = SHELL_BASED_SURFACE_MODEL('',(#16));")], "");
    for (open, point, want, basis) in [(&open, "1,2,3", 4., Basis::Sampled), (&open, "9,2,3", 4., Basis::Exact), (&sheet, "1,2,3", 4., Basis::Exact)] {
        let question = measure::question(open, &Scene::of(open), "b1".parse().unwrap(), point.parse().unwrap()).unwrap();
        let ([p, q], sure) = measure::ask(&kernel, open.exact.as_ref().unwrap(), &question, &mut || true).unwrap();
        near(p.distance(q), want);
        assert_eq!(sure, basis, "{point}");
    }

    // A corner that is 0.01 mm off its face. OCCT then takes everything that near for touching.
    let mut loose = changed("block.step", &[("#25 = CARTESIAN_POINT('',(-5.,-10.,15.));", "#25 = CARTESIAN_POINT('',(-5.,-10.,14.99));")], "");
    loose.structure.nodes = common::nodes(&[DAffine3::IDENTITY, DAffine3::from_translation(dvec3(-10.005, 0., 0.))]);
    near(measured(&loose, "b1", "b2").unwrap(), 0.005);

    // The outline of the top goes to the hole and back again, so it uses one edge twice. Numbers must still agree.
    let corner = |id: &str| -> Vec<f64> {
        let text = std::fs::read_to_string(generated("tiny.step")).unwrap();
        let line = text.split(id).nth(1).unwrap().split(['(', ')']).nth(2).unwrap().to_string();
        line.split(',').map(|n| n.trim().parse().unwrap()).collect()
    };
    let (a, b) = (corner("#86 = "), corner("#267 = "));
    let along = DVec3::from_slice(&b) - DVec3::from_slice(&a);
    let bridge = format!("#9001 = EDGE_CURVE('',#85,#266,#9002,.T.);\n#9002 = LINE('',#86,#9003);\n#9003 = VECTOR('',#9004,1.);\n#9004 = DIRECTION('',({:?},{:?},{:?}));\n#9005 = ORIENTED_EDGE('',*,*,#9001,.T.);\n#9006 = ORIENTED_EDGE('',*,*,#9001,.F.);\n", along.x, along.y, along.z);
    let keyhole = changed("tiny.step", &[
        ("#213 = ADVANCED_FACE('',(#214,#262),#126,.T.);", "#213 = ADVANCED_FACE('',(#214),#126,.T.);"),
        ("#215 = EDGE_LOOP('',(#216,#217,#218,#241));", "#215 = EDGE_LOOP('',(#9005,#264,#9006,#216,#217,#218,#241));"),
    ], &bridge);
    let edges = keyhole.geometry[0].as_ref().unwrap().edges();
    assert_eq!(edges.len(), 15);
    for (i, edge) in edges.iter().enumerate() {
        let name = format!("b1.e{}", i + 1);
        let start = edge.start.map(|v| v.to_string()).join(",");
        near(measured(&keyhole, &name, &start).unwrap(), 0.);
        near(measured(&keyhole, &name, &edge.end.map(|v| v.to_string()).join(",")).unwrap(), 0.);
    }

    // One side of a block as a spline, once running one way and once the other, and one of its edges too.
    for (points, sense) in [("((#9001,#9002),(#9003,#9004))", ".F."), ("((#9001,#9003),(#9002,#9004))", ".T.")] {
        let spline = changed("block.step", &[
            ("#17 = ADVANCED_FACE('',(#18),#32,.F.);", &format!("#17 = ADVANCED_FACE('',(#18),#32,{sense});")),
            ("#32 = PLANE('',#33);", &format!("#32 = B_SPLINE_SURFACE_WITH_KNOTS('',1,1,{points},.UNSPECIFIED.,.F.,.F.,.F.,(2,2),(2,2),(0.,1.),(0.,1.),.UNSPECIFIED.);")),
            ("#21 = EDGE_CURVE('',#22,#24,#26,.T.);", "#21 = EDGE_CURVE('',#22,#24,#27,.T.);"),
            ("#56 = EDGE_CURVE('',#22,#57,#59,.T.);", "#56 = EDGE_CURVE('',#22,#57,#60,.T.);"),
            ("#84 = EDGE_CURVE('',#57,#85,#87,.T.);", "#84 = EDGE_CURVE('',#57,#85,#88,.T.);"),
            ("#112 = EDGE_CURVE('',#24,#85,#113,.T.);", "#112 = EDGE_CURVE('',#24,#85,#114,.T.);"),
            ("#27 = LINE('',#28,#29);", "#27 = B_SPLINE_CURVE_WITH_KNOTS('',1,(#23,#25),.UNSPECIFIED.,.F.,.F.,(2,2),(0.,1.),.UNSPECIFIED.);"),
        ], "#9001 = CARTESIAN_POINT('',(-5.,-12.,-17.));\n#9002 = CARTESIAN_POINT('',(-5.,-12.,17.));\n#9003 = CARTESIAN_POINT('',(-5.,12.,-17.));\n#9004 = CARTESIAN_POINT('',(-5.,12.,17.));\n");
        let scene = Scene::of(&spline);
        let body = spline.geometry[0].as_ref().unwrap();
        let sides: Vec<_> = measure::faces(&scene, Filter::default()).into_iter().filter(|(_, f)| f.flags & RECOGNIZED != 0).collect();
        assert_eq!((sides.len(), body.failed_faces()), (1, 0));
        near(sides[0].1.area, 600.);
        let about = measure::describe(&spline, &scene, sides[0].0).unwrap();
        near(about["normal"][0].as_f64().unwrap(), -1.); // out of the material, as for any other plane
        let edge = body.edges().iter().position(|e| e.flags & RECOGNIZED != 0).unwrap() as u32;
        let middle = measure::point(&spline, &scene, Item::Spot(Id::Edge(0, edge), Spot::Middle)).unwrap().unwrap();
        assert!(middle.0.distance(dvec3(-5., -10., 0.)) < 1e-6 && middle.1 == Basis::Fitted, "{middle:?}");
    }
}

/// What a file says about itself and its parts, besides the header. Most of these lines are as real programs write them.
/// From the file to the answer: the middle one of three holes is 3 mm further along x, a pin 2 mm along y, and one side 1 mm along x.
fn one_moved_hole(folder: &Path) {
    let kernel = common::kernel();
    let cache = Cache::new(folder.join("moved"), LIMIT);
    let [old, new] = ["plate_before.step", "plate_after.step"].map(|name| {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join(name);
        let model = open_with(&kernel, &cache, &file, false, &mut |_| true).unwrap();
        (mass::of(&|| Ok(common::kernel()), &file, &model, &|| true).unwrap(), features::of(&model), Scene::of(&model), model)
    });
    let [old, new] = [&old, &new].map(|(masses, features, scene, model)| Side { model, scene, matter: Matter { masses, features, density: None } });
    let entry = diff::report(&old, &new, 0..9).unwrap()["list"][0].take();
    let moved = json!([{ "feature": "through hole", "count": 1, "diameter": 5., "depth": 8., "from": [[0., -10., 8.]], "to": [[3., -10., 8.]], "distance": 3. }]);
    // Without the empty fields and the face numbers, which another version of OCCT may change.
    let told = |name: &str| {
        let mut list = entry[name].clone();
        list.as_array_mut().into_iter().flatten().filter_map(Value::as_object_mut).for_each(|e| e.retain(|name, v| !v.is_null() && !["old", "new"].contains(&name.as_str())));
        list
    };
    let others = json!([
        { "change": "moved", "face": "outer cylinder", "count": 1, "radius": 3., "from": [[10., 10., 11.]], "to": [[10., 12., 11.]], "distance": 2. },
        { "change": "moved", "face": "plane", "count": 1, "from": [[30., 0., 4.]], "to": [[31., 0., 4.]], "distance": 1. },
    ]);
    // The other three sides, the top and the bottom only got another outline, and so did the top of the pin.
    let outlines = &entry["faces_only_outline_changed"];
    assert_eq!((told("features_moved"), told("features_only_in_old"), told("features_only_in_new"), told("other_changed_faces"), outlines), (moved, Value::Null, Value::Null, others, &json!(5)), "{entry}");
}

fn words(folder: &Path) {
    let kernel = common::kernel();
    let stated = |name: &str, changes: &[(&str, &str)], extra: &str| {
        let mut text = std::fs::read_to_string(generated(name)).unwrap().replace("\r\n", "\n");
        for (old, new) in changes {
            assert_eq!(text.matches(old).count(), 1, "{old}");
            text = text.replace(old, new);
        }
        let file = folder.join("words.step");
        std::fs::write(&file, text.replace("ENDSEC;\nEND-ISO", &format!("{extra}ENDSEC;\nEND-ISO"))).unwrap();
        let model = open_with(&kernel, &Cache::new(folder.join("words"), LIMIT), &file, false, &mut |_| true).unwrap();
        let rows = model.structure.file.stated.iter().map(|s| (s.of.clone(), format!("{}: {}", s.name, s.value), s.bodies.clone())).collect::<BTreeSet<_>>();
        (model, rows)
    };
    let row = |of: &str, says: &str, bodies: &[u32]| (of.to_string(), says.to_string(), bodies.to_vec());

    let (model, rows) = stated("block.step", &[("'Unknown');", "'the boss');"), ("#6 = PRODUCT_DEFINITION_FORMATION('','',#7);", "#6 = PRODUCT_DEFINITION_FORMATION('D','after the fall',#7);")], "\
#900=APPROVAL_STATUS('not_yet_approved');
#901=APPROVAL(#900,' ');
#902=CC_DESIGN_APPROVAL(#901,(#5,#904));
#903=SECURITY_CLASSIFICATION_LEVEL('confidential');
#904=SECURITY_CLASSIFICATION(' ','so that nobody copies it',#903);
#905=CC_DESIGN_SECURITY_CLASSIFICATION(#904,(#6));
#906=DATE_TIME_ROLE('creation_date');
#907=COORDINATED_UNIVERSAL_TIME_OFFSET(0,0,.EXACT.);
#908=LOCAL_TIME(14,5,0.,#907);
#909=DATE_AND_TIME(#910,#908);
#910=CALENDAR_DATE(2008,30,1);
#911=CC_DESIGN_DATE_AND_TIME_ASSIGNMENT(#909,#906,(#5));
#912=DATE_TIME_ROLE('classification_date');
#913=DATE_AND_TIME(#914,#908);
#914=CALENDAR_DATE(0,1,1);
#915=CC_DESIGN_DATE_AND_TIME_ASSIGNMENT(#913,#912,(#904));
#916=PERSON('1','Doe','Jo',$,$,$);
#917=ORGANIZATION('','Works','');
#918=PERSON_AND_ORGANIZATION(#916,#917);
#919=PERSON_AND_ORGANIZATION_ROLE('creator');
#920=CC_DESIGN_PERSON_AND_ORGANIZATION_ASSIGNMENT(#918,#919,(#5,#6));
#921=PERSON(' ',' ',' ',$,$,$);
#922=ORGANIZATION(' ',' ',' ');
#923=PERSON_AND_ORGANIZATION(#921,#922);
#924=PERSON_AND_ORGANIZATION_ROLE('design_owner');
#925=CC_DESIGN_PERSON_AND_ORGANIZATION_ASSIGNMENT(#923,#924,(#7));
#926=APPROVAL_ROLE('approver');
#927=APPROVAL_PERSON_ORGANIZATION(#917,#901,#926);
#928=APPROVAL_DATE_TIME(#910,#901);
#929=DOCUMENT_TYPE('');
#930=DOCUMENT('ISO 10303','a standard','a standard',#929);
#931=PROPERTY_DEFINITION('geometric validation property','',#5);
#932=MEASURE_REPRESENTATION_ITEM('volume measure',VOLUME_MEASURE(6000.),#933);
#933=DERIVED_UNIT((#934));
#934=DERIVED_UNIT_ELEMENT(#346,3.);
#935=CARTESIAN_POINT('centre point',(1.,2.5,3.));
#936=REPRESENTATION('',(#932,#935),#345);
#937=PROPERTY_DEFINITION_REPRESENTATION(#931,#936);
#938=CAMERA_MODEL_D3('Isometric',#11,#939);
#939=VIEW_VOLUME(.PARALLEL.,#12,0.,1.,.F.,1.,.F.,.T.,#940);
#940=PLANAR_BOX('',1.,1.,#11);
#941=DATUM('','',#4,.F.,'A');
#942=PRODUCT('ANSI B4.2','','',(#8));
#943=PRODUCT_DEFINITION_FORMATION('ANSI B4.2:1978','',#942);
#944=PRODUCT_RELATED_PRODUCT_CATEGORY('document','',(#942));
#945=SHAPE_ASPECT('','',#4,.F.);
#946=PROPERTY_DEFINITION('semantic text','',#945);
#947=DESCRIPTIVE_REPRESENTATION_ITEM('','NOTES:\\X\\0A1. 304 SST \\X2\\00B1\\X0\\ 1');
#948=REPRESENTATION('',(#947),#345);
#949=PROPERTY_DEFINITION_REPRESENTATION(#946,#948);
#950=PROPERTY_DEFINITION('semantic text','',#4);
#951=DESCRIPTIVE_REPRESENTATION_ITEM('Text.1','DO NOT');
#952=DESCRIPTIVE_REPRESENTATION_ITEM('Text.2','/n');
#953=DESCRIPTIVE_REPRESENTATION_ITEM('Text.3','  POLISH');
#954=REPRESENTATION('',(#951,#952,#953),#345);
#955=PROPERTY_DEFINITION_REPRESENTATION(#950,#954);
#956=PROPERTY_DEFINITION('pmi validation property','',#945);
#957=DESCRIPTIVE_REPRESENTATION_ITEM('equivalent unicode string','TXT NOTES');
#958=REPRESENTATION('',(#957),#345);
#959=PROPERTY_DEFINITION_REPRESENTATION(#956,#958);
#960=PROPERTY_DEFINITION('Finish','',#5);
#961=DESCRIPTIVE_REPRESENTATION_ITEM('Finish','oiled');
#962=REPRESENTATION('',(#961),#345);
#963=PROPERTY_DEFINITION_REPRESENTATION(#960,#962);
#964=TEXT_LITERAL('','older note',#11,'left',.RIGHT.,#965);
#965=DRAUGHTING_PRE_DEFINED_TEXT_FONT('ISO 3098');
");
    let wanted = [
        "approval date: 2008-01-30", "approval: not_yet_approved", "approver: Works", "authorization: the boss", "category: part", "creation date: 2008-01-30 14:05",
        "creator: Jo Doe, Works", "dimensions, tolerances and datums: 1, which are not read", "document: ANSI B4.2:1978", "document: ISO 10303, a standard",
        "geometric validation property, centre point: 1, 2.5, 3", "geometric validation property, volume measure: 6000 mm^3", "modeling accuracy: 1e-07 mm",
        "note: DO NOT\n  POLISH", "note: NOTES:\n1. 304 SST ± 1", "note: older note",
        "revision description: after the fall", "revision: D", "saved view: Isometric", "security classification purpose: so that nobody copies it", "security classification: confidential",
    ];
    assert_eq!(rows, wanted.iter().map(|says| row("", says, &[])).collect());
    assert_eq!(model.structure.bodies[0].properties, [("Finish".to_string(), "oiled".to_string())], "a property is no note, and a note no property");
    let file = &model.structure.file;
    assert_eq!([file.security(), file.approval(), file.revision(), file.design_date(), file.accuracy()], ["confidential", "not yet approved", "D", "2008-01-30 14:05", "1e-07 mm"]);

    // In an assembly, it says which part it is about: its bodies, or its name if it is an assembly itself.
    let formations = [(6, "1"), (32, "2"), (63, "3"), (412, "4")].map(|(id, revision)| {
        let line = |revision: &str| format!("#{id} = PRODUCT_DEFINITION_FORMATION('{revision}','',#{});", id + 1);
        (line(""), line(revision))
    });
    let changes: Vec<_> = formations.iter().map(|(old, new)| (old.as_str(), new.as_str())).collect();
    let (model, rows) = stated("nested_assembly_colors.step", &changes, "");
    let body = |name: &str| (0..).zip(&model.structure.bodies).find(|(_, b)| b.part_id == name).unwrap().0;
    let revisions: BTreeSet<_> = rows.into_iter().filter(|r| r.1.starts_with("revision")).collect();
    assert_eq!(revisions, [row("", "revision: 1", &[]), row("bracket with pins", "revision: 2", &[]), row("", "revision: 3", &[body("bracket")]), row("", "revision: 4", &[body("pin")])].into());
    assert_eq!(model.structure.file.revision(), "1");
}

/// The same file, but with splines that have the same u and v as the planes, so that the curves on them still fit.
fn flat_faces_as_splines(name: &str) -> String {
    let text = std::fs::read_to_string(generated(name)).unwrap().replace("\r\n", "\n");
    let line = |id: &str| text.split_once(&format!("\n{id} = ")).unwrap().1.split_once(';').unwrap().0;
    let inner = |line: &str| line.rsplit_once('(').unwrap().1.trim_end_matches(')').to_string();
    let vector = |id: &str| DVec3::from_slice(&inner(line(id)).split(',').map(|n| n.trim().parse().unwrap()).collect::<Vec<f64>>());
    let (mut out, mut points) = (text.clone(), String::new());
    for (i, plane) in text.split(" = PLANE('',").skip(1).map(|rest| rest.split_once(");").unwrap().0).enumerate() {
        let place = inner(line(plane));
        let [_, at, z, x] = place.split(',').collect::<Vec<_>>()[..] else { panic!("{place}") };
        let (at, z, x) = (vector(at), vector(z), vector(x));
        let ids = [0, 1, 2, 3].map(|corner| 900_000 + i * 4 + corner);
        for (id, (u, v)) in ids.iter().zip([(-100., -100.), (-100., 100.), (100., -100.), (100., 100.)]) {
            let p = at + x * u + z.cross(x) * v;
            points += &format!("#{id} = CARTESIAN_POINT('',({:.9},{:.9},{:.9}));\n", p.x, p.y, p.z);
        }
        let [a, b, c, d] = ids;
        let spline = format!("B_SPLINE_SURFACE_WITH_KNOTS('',1,1,((#{a},#{b}),(#{c},#{d})),.UNSPECIFIED.,.F.,.F.,.F.,(2,2),(2,2),(-100.,100.),(-100.,100.),.UNSPECIFIED.);");
        out = out.replace(&format!("PLANE('',{plane});"), &spline);
    }
    assert!(!points.is_empty());
    out.replace("ENDSEC;\nEND-ISO", &format!("{points}ENDSEC;\nEND-ISO"))
}

fn damaged_and_missing(folder: &Path) {
    let kernel = common::kernel();
    let whole = std::fs::read(generated("nested_boxes.step")).unwrap();
    let write = |name: &str, bytes: &[u8]| {
        let file = folder.join(name);
        std::fs::write(&file, bytes).unwrap();
        file
    };
    for file in [write("empty.step", b""), write("text.step", b"hello"), write("cut.step", &whole[..whole.len() / 20]), folder.join("missing.step"), folder.to_path_buf()] {
        let error = open(&kernel, folder, &file).err().unwrap_or_else(|| panic!("{}: accepted", file.display()));
        assert!(!error.contains("crashed"), "{}: {error}", file.display());
    }
    // The exact shape in the cache, after a full disk or a bad one.
    let cache = Cache::new(folder.join("damaged"), LIMIT);
    let file = write("exact.step", &whole);
    let read = || open_with(&kernel, &cache, &file, false, &mut |_| true).unwrap().exact.unwrap();
    let good = std::fs::read(read()).unwrap();
    for length in [0, 1, good.len() / 3, good.len() / 2, good.len() - 100, good.len() - 1] {
        std::fs::write(read(), &good[..length]).unwrap();
        let error = load::mass(&kernel, &read(), &mut || true).err().unwrap_or_else(|| panic!("{length} of {} bytes: accepted", good.len()));
        assert!(error.contains("Open the file again") && !error.contains("crashed"), "{length} bytes: {error}");
        assert!(load::mass(&kernel, &read(), &mut || true).is_ok(), "{length} bytes: it was not made again");
    }
    // Only what is from the cache is deleted.
    assert!(load::mass(&kernel, &file, &mut || true).is_err() && file.is_file());
}

/// As on a PC where Windows does not allow long paths: the same kernel, but it does not ask for them.
fn long_paths(folder: &Path) {
    let short = folder.join("short");
    std::fs::create_dir_all(&short).unwrap();
    let program = common::kernel().program;
    for file in std::fs::read_dir(program.parent().unwrap()).unwrap().map(|f| f.unwrap().path()).filter(|f| f.is_file()) {
        std::fs::copy(&file, short.join(file.file_name().unwrap())).unwrap();
    }
    let mut bytes = std::fs::read(&program).unwrap();
    let asks = b">true</longPathAware>";
    let at = bytes.windows(asks.len()).position(|part| part == asks).unwrap();
    bytes[at + 1..at + 5].copy_from_slice(b"  no");
    let kernel = Kernel::at(short.join(program.file_name().unwrap()));
    std::fs::write(&kernel.program, bytes).unwrap();

    let deep = (0..6).fold(folder.to_path_buf(), |path, _| path.join("Aufträge und Änderungen 图纸 ".repeat(2).trim_end()));
    std::fs::create_dir_all(&deep).unwrap();
    let file = deep.join("größe 零件.step");
    std::fs::copy(generated("nested_boxes.step"), &file).unwrap();
    assert!(file.as_os_str().encode_wide().count() > 260);
    let refused = Command::new(&kernel.program).arg("bench").arg(&file).output().unwrap();
    assert!(String::from_utf8_lossy(&refused.stderr).contains("cannot open the file"), "this kernel takes long paths, so the rest shows nothing");

    // The cache too, for whoever has moved it.
    let model = open_with(&kernel, &Cache::new(deep.join("cache"), LIMIT), &file, false, &mut |_| true).unwrap();
    assert_eq!(model.geometry.len(), 3);
    let exact = model.exact.expect("the exact shapes were not kept");
    load::mass(&kernel, &exact, &mut || true).unwrap();
    load::measure(&kernel, &exact, ["b0", "p0,0,99", "1,0,0,0,0,1,0,0,0,0,1,0"], &mut || true).unwrap();
    load::outlines(&kernel, &exact, &[(0, Section::new(DVec3::Z, 0.).unwrap())], &mut |_| true).unwrap();

    let missing = deep.join("missing.step");
    let error = open(&kernel, folder, &missing).err().unwrap();
    assert!(error.starts_with(&format!("cannot open {}: ", missing.display())), "{error}");
}

/// The key of the cache is made from the kernel program, and OCCT is in DLLs beside it.
fn occt_version() {
    let build = include_str!("../../../kernel/CMakeLists.txt");
    let version = build.split_once("find_package(OpenCASCADE ").unwrap().1.split_once(' ').unwrap().0;
    let (program, says) = (std::fs::read(common::kernel().program).unwrap(), format!("OCCT {version}"));
    assert!(program.windows(says.len()).any(|part| part == says.as_bytes()), "the kernel does not contain {says:?}");
}

/// A program saves a new version just after we started. What we show is then not what the key says.
fn changed_while_reading(folder: &Path) {
    let kernel = common::kernel();
    let file = folder.join("changing.step");
    std::fs::copy(generated("nested_boxes.step"), &file).unwrap();
    let before = cached(folder);
    let cache = Cache::new(folder.join("cache"), LIMIT);
    open_with(&kernel, &cache, &file, false, &mut |event| {
        if matches!(event, Event::Structure(_)) {
            std::fs::copy(generated("block.step"), &file).unwrap();
        }
        true
    })
    .unwrap();
    assert_eq!(cached(folder), before, "a model was kept under the key of another one");
}

/// Quick versions first, and in the end exactly what comes without them.
fn preview(folder: &Path) {
    let file = many_bodies();
    let open = |preview: bool, name: &str| {
        let mut stages = vec![Vec::new(); 1000];
        let model = open_with(&common::kernel(), &Cache::new(folder.join(name), LIMIT), &file, preview, &mut |event| {
            if let Event::Body(g) = event {
                stages[g.header.body as usize].push(g.header.stage);
            }
            true
        });
        (model.unwrap(), stages)
    };
    let (with, stages) = open(true, "with");
    assert!(stages.iter().all(|s| *s == [0, 1, 2]), "{:?}", stages[0]);
    let (without, stages) = open(false, "without");
    assert!(stages.iter().all(|s| *s == [2]));
    for (a, b) in with.geometry.iter().flatten().zip(without.geometry.iter().flatten()) {
        assert!(a.block() == b.block(), "body {} depends on how it was opened", a.header.body);
    }
}

/// Opening another file must end the work on this one, also while the kernel is silent.
fn stopped(folder: &Path) {
    let kernel = Kernel::at(std::env::current_exe().unwrap());
    let file = folder.join("goes silent.step");
    let mut waited = 0;
    let began = Instant::now();
    let result = open_with(&kernel, &Cache::new(folder.join("cache"), LIMIT), &file, true, &mut |event| {
        waited += usize::from(matches!(event, Event::Waiting));
        waited < 2
    });
    assert_eq!(result.err().unwrap(), "stopped");
    assert!(began.elapsed() < Duration::from_secs(2), "took {:?}", began.elapsed());
    assert_eq!(children(), Vec::<u32>::new(), "the kernel is still running");
}

/// For thumbnails: from bytes without a name, within a time limit, and nothing is left behind.
fn quickly(folder: &Path) {
    let cache = Cache::new(folder.join("quick"), LIMIT);
    let files = || std::fs::read_dir(cache.dir()).map_or(0, |files| files.count());
    let file = generated("torus.step");
    let bytes = std::fs::read(&file).unwrap();
    let quick = |bytes: &[u8]| load::quickly(&|| Ok(common::kernel()), &cache, bytes, Duration::from_secs(20));
    let triangles = |model: &Model| model.geometry[0].as_ref().unwrap().header.indices / 3;
    let coarse = triangles(&quick(&bytes).unwrap());
    assert_eq!(files(), 0, "a thumbnail left something in the cache");
    let fine = triangles(&open_with(&common::kernel(), &cache, &file, false, &mut |_| true).unwrap());
    assert!(coarse * 2 < fine, "{coarse} of {fine} triangles");
    assert_eq!(triangles(&quick(&bytes).unwrap()), fine, "the file was opened before");
    assert_eq!(files(), 2);
    // More bodies than threads: they come before they are repaired.
    let model = quick(&std::fs::read(many_bodies()).unwrap()).unwrap();
    assert!(model.geometry.iter().all(|g| g.as_ref().is_some_and(|g| g.header.stage == 0 && g.failed_faces() == 0)));
    for (bad, message) in [(&bytes[..bytes.len() / 20], "STEP"), (b"ISO-10303-21;", "STEP"), (b"", "empty"), (b"cheese", "STL")] {
        let error = quick(bad).err().unwrap();
        assert!(error.contains(message) && !error.contains("crashed"), "{error}");
    }
    let began = Instant::now();
    let silent = || Ok(Kernel::at(std::env::current_exe().unwrap()));
    let slow = || load::quickly(&silent, &cache, &bytes, Duration::from_millis(500)).err().unwrap();
    assert_eq!(slow(), "stopped");
    assert!(began.elapsed() < Duration::from_secs(2), "took {:?}", began.elapsed());
    assert_eq!(files(), 3, "only the note that this file is slow, and no copy of it");
    let began = Instant::now();
    assert!(slow().contains("took too long"));
    assert!(began.elapsed() < Duration::from_millis(400), "tried again, for {:?}", began.elapsed());
    // Perhaps the computer was only busy.
    let note = std::fs::read_dir(cache.dir()).unwrap().map(|f| f.unwrap().path()).find(|f| f.extension().is_some_and(|e| e == "slow")).unwrap();
    std::fs::File::options().write(true).open(note).unwrap().set_modified(std::time::SystemTime::now() - Duration::from_secs(2 * 3600)).unwrap();
    assert_eq!(slow(), "stopped", "not tried again after two hours");
    assert_eq!(cache.clear(), 0);
    assert_eq!(files(), 0, "emptying the cache takes the note along");
    assert_eq!(children(), Vec::<u32>::new(), "the kernel is still running");
}

fn memory_limit(folder: &Path) {
    let kernel = Kernel { memory: 60 << 20, ..common::kernel() };
    let file = many_bodies();
    let error = open(&kernel, folder, &file).err().expect("60 MB cannot be enough");
    assert!(error.contains("memory"), "{error}");
    // Just too little: all of it, or a clear error, or a model that is not kept, as another time there may be more memory.
    let folder = &folder.join("tight");
    for megabytes in [90, 120, 150, 180, 210, 240] {
        let kernel = Kernel { memory: megabytes << 20, ..common::kernel() };
        let before = cached(folder);
        let complete = match open(&kernel, folder, &file) {
            Ok(model) => model.geometry.iter().flatten().all(|g| g.failed_faces() == 0),
            Err(error) => {
                assert!(error.contains("memory"), "{megabytes} MB: {error}");
                false
            }
        };
        assert!(complete || cached(folder) == before, "{megabytes} MB: an incomplete model was kept");
        if complete {
            println!("{megabytes} MB is enough");
            break;
        }
    }
}

fn killed(folder: &Path) {
    let kernel = common::kernel();
    let file = many_bodies();
    let before = cached(folder);
    let mut killed = false;
    let result = open_with(&kernel, &Cache::new(folder.join("cache"), LIMIT), &file, false, &mut |event| {
        if matches!(event, Event::Structure(_)) {
            for id in children() {
                killed |= Command::new("taskkill").args(["/F", "/PID", &id.to_string()]).output().unwrap().status.success();
            }
        }
        true
    });
    assert!(killed, "there was no kernel to kill");
    assert!(result.err().unwrap().contains("crashed"));
    assert_eq!(cached(folder), before, "a half-finished model was kept");
}
