//! Cutting a model with a plane: where it is, and which bodies can be filled together.

use crate::model::Geometry;
use std::fmt::{Display, Formatter};
use glam::{DAffine3, DVec2, DVec3, Vec3};

/// How a cut is drawn, wherever the plane is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    /// Shows what is cut away as a faint ghost.
    pub ghost: bool,
    /// Shows nothing but the cut.
    pub only: bool,
    /// Fills all cuts with the color that the palette has for it, and not with those of the bodies.
    pub contrast: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Section {
    /// Length 1. What lies on the side it points to is cut away.
    normal: DVec3,
    /// How far the plane is from the origin, along the normal.
    pub offset: f64,
    /// What is nearer to the plane than this lies in it. `Scene::level` knows it.
    pub beside: f64,
    pub look: Look,
}

/// As the kernel reads it.
impl Display for Section {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{},{},{},{},{}", self.normal.x, self.normal.y, self.normal.z, self.offset, self.beside)
    }
}

impl Section {
    /// None if the normal has no direction or a number is not one.
    pub fn new(normal: impl Into<DVec3>, offset: f64) -> Option<Self> {
        let normal = normal.into();
        let largest = normal.abs().max_element();
        let normal = (normal / largest).try_normalize().filter(|_| largest.is_finite() && offset.is_finite())?;
        Some(Self { normal: straight(normal), offset, beside: 0., look: Look::default() })
    }

    /// Through this point.
    pub fn at(normal: DVec3, point: DVec3) -> Option<Self> {
        let section = Self::new(normal, 0.)?;
        Self::new(normal, point.dot(section.normal))
    }

    pub fn with(self, look: Look) -> Self {
        Self { look, ..self }
    }

    pub fn normal(&self) -> DVec3 {
        self.normal
    }

    /// How far a point is from the plane. Above zero, it is cut away.
    pub fn above(&self, point: DVec3) -> f64 {
        point.dot(self.normal) - self.offset
    }

    /// The part of a line that is not cut away.
    pub fn kept(&self, [a, b]: [DVec3; 2]) -> Option<[DVec3; 2]> {
        let (from, to) = (self.above(a), self.above(b));
        let meet = || a.lerp(b, from / (from - to));
        match (from > 0., to > 0.) {
            (true, true) => None,
            (true, false) => Some([meet(), b]),
            (false, true) => Some([a, meet()]),
            (false, false) => Some([a, b]),
        }
    }

    /// The point of the plane that is nearest to this one.
    pub fn nearest(&self, point: DVec3) -> DVec3 {
        point - self.normal * self.above(point)
    }

    /// Turned to another direction, around the point of the plane that is nearest to `middle`.
    pub fn turned(self, normal: DVec3, middle: DVec3) -> Self {
        Self::at(normal, self.nearest(middle)).map_or(self, |s| s.with(self.look))
    }

    /// The other half stays.
    pub fn flipped(self) -> Self {
        Self { normal: -self.normal, offset: -self.offset, ..self }
    }

    /// The same plane in a body's own coordinates.
    pub fn seen_from(&self, world: &DAffine3) -> Self {
        let normal = world.matrix3.transpose() * self.normal;
        let length = normal.length();
        Self { normal: straight(normal / length), offset: (self.offset - self.normal.dot(world.translation)) / length, beside: self.beside / length, ..*self }
    }

    /// Two directions in the plane, both of length 1. The first is level, so that they turn together with the plane and
    /// never jump.
    pub fn axes(&self) -> [DVec3; 2] {
        let level = DVec3::Z.cross(self.normal);
        let level = if level.length() < 1e-9 { DVec3::X } else { level.normalize() };
        [level, self.normal.cross(level)]
    }
}

/// What people must know if this many cut bodies could not be filled.
pub fn left_open(bodies: usize) -> Option<String> {
    match bodies {
        0 => None,
        1 => Some("1 body has holes in its surface, so its cut is not filled".into()),
        n => Some(format!("{n} bodies have holes in their surface, so their cuts are not filled")),
    }
}

/// Without what rounding leaves over when a direction is along an axis.
fn straight(normal: DVec3) -> DVec3 {
    normal.to_array().map(|v| if v.abs() < 1e-14 { 0. } else { v }).into()
}

/// Whether every line that does not touch it crosses the body an even number of times, so that there is an inside.
///
/// For that, every side of a triangle must be there twice, or four times. Then the exclusive or of a hash of every side
/// is zero.
pub fn closed(g: &Geometry) -> bool {
    let positions = g.positions();
    let point = |i: u32| {
        let [x, y, z] = positions[i as usize].map(|v| u64::from((v + 0.).to_bits())); // makes -0 the same as 0
        mix(mix(x << 32 | y) ^ z)
    };
    let (triangles, _) = g.indices().as_chunks::<3>();
    let sides = triangles.iter().flat_map(|t| {
        let [a, b, c] = t.map(point);
        [(a, b), (b, c), (c, a)]
    });
    !triangles.is_empty() && sides.filter(|(a, b)| a != b).fold(0, |all, (a, b)| all ^ mix(a.wrapping_add(b))) == 0
}

/// Whether the triangles of a closed mesh are the wrong way round, so that its volume is below zero.
pub fn inward(g: &Geometry) -> bool {
    let positions = g.positions();
    let Some(first) = positions.first().map(|p| Vec3::from(*p).as_dvec3()) else { return false };
    let (triangles, _) = g.indices().as_chunks::<3>();
    let volume = |t: &[u32; 3]| {
        let [a, b, c] = t.map(|i| Vec3::from(positions[i as usize]).as_dvec3() - first);
        a.dot(b.cross(c))
    };
    triangles.iter().map(volume).sum::<f64>() < 0.
}

/// Spreads every bit over all others (the last step of SplitMix64).
fn mix(mut v: u64) -> u64 {
    v = v.wrapping_add(0x9e37_79b9_7f4a_7c15);
    v = (v ^ v >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    v = (v ^ v >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
    v ^ v >> 31
}

/// A group for each rectangle, given by its lowest and highest corner. Rectangles in the same group do not overlap.
pub fn groups(rectangles: &[[DVec2; 2]]) -> Vec<usize> {
    const CELLS: usize = 128;
    let low = rectangles.iter().map(|r| r[0]).fold(DVec2::INFINITY, DVec2::min);
    let high = rectangles.iter().map(|r| r[1]).fold(DVec2::NEG_INFINITY, DVec2::max);
    let cell = |p: DVec2| ((p - low) / (high - low).max(DVec2::splat(f64::MIN_POSITIVE)) * CELLS as f64).as_usizevec2().min(glam::USizeVec2::splat(CELLS - 1));
    // Each cell has a bit for each of the first groups that need it.
    let mut taken = vec![0u64; CELLS * CELLS];
    let mut alone = 63;
    let group = |r: &[DVec2; 2]| {
        let (from, to) = (cell(r[0]), cell(r[1]));
        let cells = || (from.y..=to.y).flat_map(move |y| y * CELLS + from.x..=y * CELLS + to.x);
        let mut all = 0;
        for i in cells() {
            all |= taken[i];
            if all == u64::MAX {
                alone += 1;
                return alone;
            }
        }
        let free = all.trailing_ones() as usize;
        cells().for_each(|i| taken[i] |= 1 << free);
        free
    };
    rectangles.iter().map(group).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Model;

    fn model(name: &str) -> Model {
        crate::load::open(format!("{}/tests/fixtures/{name}.skim", env!("CARGO_MANIFEST_DIR")).as_ref(), false, &mut |_| true).unwrap()
    }

    #[test]
    fn a_plane_is_a_direction_and_a_distance() {
        let s = Section::new(DVec3::new(0., 0., 5.), 10.).unwrap();
        assert_eq!((s.normal(), s.above(DVec3::new(3., 4., 12.)), s.flipped().above(DVec3::new(3., 4., 12.))), (DVec3::Z, 2., -2.));
        let tiny = Section::new(DVec3::new(1e-300, 0., 1e-300), 0.).unwrap();
        assert!((tiny.normal().length() - 1.).abs() < 1e-12);
        let s = Section::at(DVec3::new(1., 2., 3.), DVec3::new(7., 8., 9.)).unwrap();
        assert!(s.above(DVec3::new(7., 8., 9.)).abs() < 1e-12);
        let turned = s.with(Look { ghost: true, ..Default::default() }).turned(DVec3::Y, DVec3::new(7., 8., 9.));
        assert!(turned.look.ghost && turned.normal() == DVec3::Y && (turned.offset - 8.).abs() < 1e-12, "{turned:?}");
        assert_eq!(s.turned(DVec3::ZERO, DVec3::ZERO), s, "not a direction");
        for normal in [s.normal(), DVec3::X, DVec3::NEG_Z, DVec3::new(0.6, 0.8, 1e-12), DVec3::new(0.6, 0.8, -1e-12)] {
            let [a, b] = Section::new(normal, 0.).unwrap().axes();
            assert!((a.cross(b).dot(normal) - 1.).abs() < 1e-9 && a.z == 0. && (normal.x != 0.6 || a.distance(DVec3::new(-0.8, 0.6, 0.)) < 1e-9), "{normal}: {a} {b}");
        }
        for (normal, offset) in [(DVec3::ZERO, 0.), (DVec3::NAN, 0.), (DVec3::X, f64::NAN), (DVec3::X, f64::INFINITY), (DVec3::new(f64::INFINITY, 0., 0.), 0.)] {
            assert_eq!(Section::new(normal, offset), None, "{normal} {offset}");
        }
    }

    #[test]
    fn a_plane_in_the_coordinates_of_a_body() {
        let world = DAffine3::from_scale_rotation_translation(DVec3::new(2., 2., -2.), glam::DQuat::from_rotation_x(0.7), DVec3::new(1., -2., 3.));
        let s = Section::new([1., 2., 3.], 4.).unwrap();
        let own = s.seen_from(&world);
        for p in [DVec3::ZERO, DVec3::new(5., -6., 7.), DVec3::new(-1., 0.5, 2.)] {
            assert!((s.above(world.transform_point3(p)) - 2. * own.above(p)).abs() < 1e-9);
        }
    }

    #[test]
    fn bodies_without_holes_are_closed() {
        for name in ["block", "cylinder", "cone", "sphere", "torus", "nested_boxes", "nested_assembly_colors", "spline_cylinder", "tiny", "far_from_origin"] {
            for (i, g) in model(name).geometry.iter().flatten().enumerate() {
                assert!(closed(g), "{name} {i}");
            }
        }
    }

    #[test]
    fn loose_triangles_are_not_closed() {
        let two_triangles = crate::model::tests::sample();
        assert!(!closed(two_triangles.geometry[0].as_ref().unwrap()));
    }

    #[test]
    fn rectangles_in_a_group_do_not_overlap() {
        let mut seed = 1;
        let mut random = |most: f64| {
            seed = mix(seed);
            (seed >> 11) as f64 / (1u64 << 53) as f64 * most
        };
        let all: Vec<_> = (0..3000).map(|i| {
            let (from, size) = (DVec2::new(random(900.), random(900.)), if i % 100 == 0 { 300. } else { 9. });
            [from, from + DVec2::new(random(size), random(size))]
        }).collect();
        let found = groups(&all);
        assert!(*found.iter().max().unwrap() < 40, "{:?}", found.iter().max());
        for (i, a) in all.iter().enumerate() {
            for (j, b) in all.iter().enumerate().take(i) {
                assert!(found[i] != found[j] || a[0].cmpgt(b[1]).any() || b[0].cmpgt(a[1]).any(), "{a:?} and {b:?}");
            }
        }
        // More in one place than there are bits: the rest are alone.
        let same = groups(&[[DVec2::ZERO, DVec2::ONE]; 70]);
        assert_eq!(same, (0..70).collect::<Vec<_>>());
        assert_eq!(groups(&[[DVec2::ONE; 2]; 2]), [0, 1]);
        assert_eq!(groups(&[]), [0; 0]);
    }
}
