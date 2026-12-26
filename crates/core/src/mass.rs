//! Volume, surface area and center of mass of bodies. For a STEP file the kernel works them out on the exact geometry,
//! once for each unique body, and they stay beside the cached model. For triangles they come from the triangles.

use crate::load::{self, Kernel};
use crate::measure::{Basis, scale};
use crate::model::{Geometry, Instance, Model, Part};
use crate::stl;
use glam::DVec3;
use serde::Deserialize;
use std::path::Path;

/// Of one unique body, in its own coordinates. What cannot be told has the reason, to be read after "b3: ".
#[derive(Clone, Debug, PartialEq)]
pub struct Mass {
    pub area: Result<f64, String>,
    pub solid: Result<Solid, String>,
    pub basis: Basis,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Solid {
    pub volume: f64,
    pub center: DVec3,
}

/// What the kernel says about one body. Everything is worked out twice, the second time with more care.
#[derive(Deserialize)]
struct Row {
    closed: bool,
    volume: [f64; 2],
    area: [f64; 2],
    center: [[f64; 3]; 2],
}

/// Two results that are nearer to each other than this fraction are both good: the careful one was always right to
/// 2e-7 then, compared with a far more careful one. See docs/BENCHMARKS.md.
const AGREE: f64 = 1e-5;
/// Two that are further apart than this say nothing. `check` allows for as much.
const APART: f64 = 0.01;
const UNSURE: &str = "two ways to work it out differ by more than 1 %";

impl Mass {
    pub fn unknown(why: &str) -> Self {
        Self { area: Err(why.into()), solid: Err(why.into()), basis: Basis::Exact }
    }

    fn of(row: &Row, size: f64) -> Self {
        let near = |[a, b]: [f64; 2], size: f64| (a - b).abs() <= AGREE * size.abs();
        let centers = row.center.map(DVec3::from);
        let agree = near(row.area, row.area[1]) && (!row.closed || near(row.volume, row.volume[1]) && centers[0].distance(centers[1]) <= AGREE * size);
        let solid = Solid { volume: row.volume[1], center: centers[1] };
        let apart = |[a, b]: [f64; 2]| (a - b).abs() > APART * b.abs();
        Self {
            area: if apart(row.area) { Err(UNSURE.into()) } else { Ok(row.area[1]) },
            solid: if !row.closed {
                Err("its surface is not closed".into())
            } else if solid.volume <= 0. {
                Err("its surface encloses nothing".into())
            } else if apart(row.volume) {
                Err(UNSURE.into())
            } else {
                Ok(solid)
            },
            basis: if agree { Basis::Exact } else { Basis::Sampled },
        }
    }

    /// Only a closed mesh whose triangles agree on which way is out has an inside.
    fn of_triangles(g: &Geometry, unreadable: usize) -> Self {
        let corners = match stl::corners(g) {
            Ok(corners) => corners,
            Err(why) => return Self::unknown(why),
        };
        let about = corners.first().map_or(DVec3::ZERO, |p| DVec3::from(p.map(f64::from)));
        let (mut area, mut volume, mut moment) = (0., 0., DVec3::ZERO);
        for triangle in corners.as_chunks::<3>().0 {
            let [a, b, c] = triangle.map(|p| DVec3::from(p.map(f64::from)) - about);
            let across = (b - a).cross(c - a);
            // The tetrahedron between the triangle and that point, six times too large.
            let part = a.dot(across);
            area += across.length() / 2.;
            volume += part / 6.;
            moment += (a + b + c) * part / 24.;
        }
        let solid = match stl::defects(&corners).map(|d| d.0) {
            Err(message) => Err(message),
            Ok(_) if unreadable > 0 => Err("some of its triangles could not be read".into()),
            Ok(d) if d.open_edges > 0 => Err("its surface has holes".into()),
            Ok(d) if d.crowded_edges > 0 => Err("some of its edges belong to more than two triangles".into()),
            Ok(d) if d.turned_edges > 0 => Err("its triangles do not agree on which side is out".into()),
            Ok(d) if d.inside_out > 0 => Err("some of its pieces are inside out".into()),
            Ok(_) if volume == 0. => Err("its surface encloses nothing".into()),
            // All the wrong way round is still a closed surface.
            Ok(_) => Ok(Solid { volume: volume.abs(), center: g.origin() + about + moment / volume }),
        };
        Self { area: Ok(area), solid, basis: Basis::Sampled }
    }

    /// Where the body was placed, and as large as it is there.
    pub fn placed(&self, instance: &Instance) -> Self {
        let scale = scale(&instance.world);
        Self {
            area: self.area.clone().map(|a| a * scale.powi(2)),
            solid: self.solid.clone().map(|s| Solid { volume: s.volume * scale.powi(3), center: instance.world.transform_point3(s.center) }),
            basis: self.basis,
        }
    }
}

/// Like `of`. If that is not possible, every body has the reason, because the rest is still worth saying without them.
pub fn or_why(kernel: &dyn Fn() -> Result<Kernel, String>, file: &Path, model: &Model, wanted: &dyn Fn() -> bool) -> Vec<Mass> {
    of(kernel, file, model, wanted).unwrap_or_else(|why| vec![Mass::unknown(&why); model.geometry.len()])
}

/// Of every unique body. `file` is where the model came from. Triangles need no kernel.
pub fn of(kernel: &dyn Fn() -> Result<Kernel, String>, file: &Path, model: &Model, wanted: &dyn Fn() -> bool) -> Result<Vec<Mass>, String> {
    let failed = |g: &Geometry| g.failed_faces() > 0;
    let ask = model.geometry.iter().flatten().any(|g| !failed(g) && !g.mesh_based());
    let rows = if ask { rows(kernel, file, model, wanted)? } else { Vec::new() };
    let one = |(i, g): (usize, &Option<Geometry>)| match g {
        None => Mass::unknown("it has no shape"),
        Some(g) if failed(g) => Mass::unknown("some of its faces are missing"),
        Some(g) if g.mesh_based() => Mass::of_triangles(g, model.summary.unreadable),
        Some(g) => match rows.get(i).and_then(Option::as_ref) {
            Some(row) => Mass::of(row, DVec3::from(g.header.high).distance(g.header.low.into())),
            None => Mass::unknown("its geometry could not be worked out"),
        },
    };
    Ok(model.geometry.iter().enumerate().map(one).collect())
}

/// From the kernel, or from the file where its last answer is kept.
fn rows(kernel: &dyn Fn() -> Result<Kernel, String>, file: &Path, model: &Model, wanted: &dyn Fn() -> bool) -> Result<Vec<Option<Row>>, String> {
    let exact = load::exact(file, model.exact.as_deref(), &mut |_| wanted())?;
    let kept = exact.with_extension(crate::cache::MASS);
    let read = |json: &[u8]| serde_json::from_slice::<Vec<Option<Row>>>(json).ok().filter(|rows| rows.len() == model.geometry.len());
    if let Some(rows) = std::fs::read(&kept).ok().and_then(|json| read(&json)) {
        return Ok(rows);
    }
    let answer = load::mass(&kernel()?, &exact, &mut || wanted())?;
    let rows = read(&answer).ok_or("the STEP converter sent something unreadable")?;
    let _ = crate::save(&kept, &answer); // it only saves time
    Ok(rows)
}

/// In kg/m³, if the file states one with a unit that fits. The kernel writes it like "7850 kg m^-3".
pub fn density(part: &Part) -> Option<f64> {
    let read = |text: &str| {
        let [value, mass, length] = text.split(' ').collect::<Vec<_>>()[..] else { return None };
        let mass = [("kg", 1.), ("g", 1e-3)].iter().find(|m| m.0 == mass)?.1;
        let per = [("m^-3", 1.), ("dm^-3", 1e3), ("cm^-3", 1e6), ("mm^-3", 1e9)].iter().find(|l| l.0 == length)?.1;
        value.parse::<f64>().ok().map(|v| v * mass * per).filter(|d| *d > 0. && d.is_finite())
    };
    part.properties.iter().filter(|(name, _)| name.to_lowercase().contains("density")).find_map(|(_, value)| read(value))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_density_needs_a_unit_that_fits() {
        let part = |name: &str, value: &str| Part { properties: vec![("color".into(), "7 kg m^-3".into()), (name.into(), value.into())], ..Default::default() };
        assert_eq!(density(&part("Density", "7850 kg m^-3")), Some(7850.));
        assert_eq!(density(&part("density measure", "2.7 g cm^-3")).map(f64::round), Some(2700.));
        for bad in ["1", "1000", "0 kg m^-3", "-1 kg m^-3", "7850 kg m^-2", "7850 lb m^-3", "NaN kg m^-3"] {
            assert_eq!(density(&part("Density", bad)), None, "{bad}");
        }
    }

    #[test]
    fn two_results_that_differ_are_not_exact() {
        let row = |volume| Row { closed: true, volume, area: [6.; 2], center: [[0.; 3]; 2] };
        assert_eq!(Mass::of(&row([1., 1. + 1e-6]), 1.).basis, Basis::Exact);
        assert_eq!(Mass::of(&row([1., 1. + 1e-4]), 1.).basis, Basis::Sampled);
        assert!(Mass::of(&row([-1., -1.]), 1.).solid.unwrap_err().contains("encloses nothing"));
        assert!(Mass::of(&Row { closed: false, ..row([1., 1.]) }, 1.).solid.unwrap_err().contains("not closed"));
    }
}
