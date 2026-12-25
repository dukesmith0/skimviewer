//! The arrow and the rings that move the section: solid things in the same light as the model. They are painted in front of
//! it, so that they can always be reached.

use egui::{Color32, Mesh, Pos2, Rgba, Vec2, vec2};
use glam::{DMat3, DVec3, Vec3};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// The length of the arrow and the size of the rings, in points on the screen.
pub const LENGTH: f64 = 79.;
pub const RADIUS: f64 = 53.;
const BALL: f64 = 5.;
/// Where the head of the arrow begins, beyond the rings, and how wide it is there.
const HEAD: [f64; 2] = [57., 9.];

/// Points in rows that go around it. Each row is joined to the next one, and in a ring also the last one to the first.
pub struct Solid {
    rows: Vec<Vec<DVec3>>,
    ring: bool,
}

impl Solid {
    /// `point` is how many mm a point on the screen is.
    pub fn arrow(from: DVec3, along: DVec3, point: f64, thick: f64) -> Self {
        let (side, stem) = (along.any_orthonormal_vector(), 2.2 * thick);
        let part = |i: u32, n: u32| f64::from(i) / f64::from(n);
        // Radius and height, from the back of the ball to the tip. The stem is cut into pieces, because which of two things
        // is in front is decided piece by piece.
        let ball = (0..=8).map(|i| part(i, 8) * (FRAC_PI_2 + (stem / BALL).acos()) - FRAC_PI_2).map(|a| (BALL * a.cos(), BALL * a.sin()));
        let wide = HEAD[1] * (1. + (thick - 1.) / 2.);
        let stem = (1..=14).map(|i| (stem, BALL + part(i, 14) * (HEAD[0] - BALL)));
        let head = (0..=4).map(|i| (wide * (1. - part(i, 4)), HEAD[0] + part(i, 4) * (LENGTH - HEAD[0])));
        Self::turned(ball.chain(stem).chain(head), from, side, along, point)
    }

    /// The middle of the rings, for when there is no arrow.
    pub fn ball(middle: DVec3, point: f64) -> Self {
        let half = (0..=12).map(|i| (f64::from(i) / 12. - 0.5) * PI).map(|a| (BALL * a.cos(), BALL * a.sin()));
        Self::turned(half, middle, DVec3::X, DVec3::Z, point)
    }

    fn turned(outline: impl Iterator<Item = (f64, f64)>, from: DVec3, side: DVec3, along: DVec3, point: f64) -> Self {
        let around = |(radius, height): (f64, f64)| {
            let at = |a: f64| from + ((side * a.cos() + along.cross(side) * a.sin()) * radius + along * height) * point;
            (0..24).map(|j| at(f64::from(j) / 24. * TAU)).collect()
        };
        Self { rows: outline.map(around).collect(), ring: false }
    }

    pub fn ring(middle: DVec3, axis: DVec3, point: f64, thick: f64) -> Self {
        let (side, tube) = (axis.any_orthonormal_vector(), 2.2 * thick);
        let row = |i: u32| {
            let a = f64::from(i) / 72. * TAU;
            let out = side * a.cos() + axis.cross(side) * a.sin();
            (0..12).map(|j| f64::from(j) / 12. * TAU).map(|t| middle + (out * (RADIUS + tube * t.cos()) - axis * tube * t.sin()) * point).collect()
        };
        Self { rows: (0..72).map(row).collect(), ring: true }
    }
}

struct Face {
    /// Toward the viewer.
    depth: f64,
    corners: [Pos2; 4],
    color: Color32,
    /// For each side at the border of what can be seen, the way out at its two ends.
    borders: [Option<[Vec2; 2]>; 4],
}

/// Those that face the viewer, the nearest one last.
fn faces(solids: &[(Solid, Color32)], axes: DMat3, place: impl Fn(DVec3) -> Pos2) -> Vec<Face> {
    let mut faces = Vec::new();
    for (Solid { rows, ring }, color) in solids {
        let (joined, sides) = (rows.len() - usize::from(!ring), rows[0].len());
        let corners = |i: usize, j: usize| [(i, j), (i, (j + 1) % sides), ((i + 1) % rows.len(), (j + 1) % sides), ((i + 1) % rows.len(), j)];
        // As the camera sees it, where z is toward the viewer.
        let normals: Vec<Vec<DVec3>> = (0..joined)
            .map(|i| (0..sides).map(|j| corners(i, j).map(|(i, j)| rows[i][j])).map(|[a, b, c, d]| axes.transpose() * (c - a).cross(d - b)).collect())
            .collect();
        let places: Vec<Vec<Pos2>> = rows.iter().map(|row| row.iter().map(|p| place(*p)).collect()).collect();
        // Beyond the first and the last row there is nothing, but these are single points.
        let hidden = |i: Option<usize>, j: usize| i.is_some_and(|i| normals[i][j].z <= 0.);
        let [before, after] = [|i: usize, n: usize, ring: bool| i.checked_sub(1).or(ring.then_some(n - 1)), |i: usize, n: usize, ring: bool| (i + 1 < n).then_some(i + 1).or(ring.then_some(0))];
        let mut out = vec![vec![Vec2::ZERO; sides]; rows.len()];
        let mut seen = Vec::new();
        for (i, row) in normals.iter().enumerate() {
            for (j, _) in row.iter().enumerate().filter(|(_, n)| n.z > 0.) {
                let ends = corners(i, j);
                let border = [hidden(before(i, joined, *ring), j), hidden(Some(i), (j + 1) % sides), hidden(after(i, joined, *ring), j), hidden(Some(i), (j + sides - 1) % sides)];
                for side in (0..4).filter(|side| border[*side]) {
                    let [(i, j), (k, l)] = [ends[side], ends[(side + 1) % 4]];
                    let along = places[k][l] - places[i][j];
                    let way = vec2(-along.y, along.x).normalized();
                    out[i][j] += way;
                    out[k][l] += way;
                }
                seen.push((i, j, ends, border));
            }
        }
        for (i, j, ends, border) in seen {
            let way = |side: usize| [ends[side], ends[(side + 1) % 4]].map(|(i, j)| out[i][j].normalized());
            faces.push(Face {
                depth: ends.iter().map(|&(i, j)| rows[i][j].dot(axes.z_axis)).sum::<f64>() / 4.,
                corners: ends.map(|(i, j)| places[i][j]),
                color: lit(*color, normals[i][j].normalize().as_vec3()),
                borders: std::array::from_fn(|side| border[side].then(|| way(side))),
            });
        }
    }
    faces.sort_by(|a, b| a.depth.total_cmp(&b.depth));
    faces
}

/// The same light as in shaders.hlsl.
fn lit(color: Color32, normal: Vec3) -> Color32 {
    let from = |x, y, z| normal.dot(Vec3::new(x, y, z).normalize()).max(0.);
    let key = Vec3::new(-0.45, 0.65, 0.75).normalize();
    let shine = normal.dot((key + Vec3::Z).normalize()).max(0.).powi(40) * 0.25;
    let light = 0.6 * from(-0.45, 0.65, 0.75) + 0.18 * from(0.8, -0.1, 0.55) + 0.1 * normal.z + 0.2 + 0.06 * normal.y;
    (Rgba::BLACK + Rgba::from(color).additive() * light + Rgba::WHITE.additive() * shine).into()
}

/// `axes` as in `Camera`. `place` tells where a point is in the window, and `pixel` how many points a pixel is. The border
/// fades, because nothing else smooths it.
pub fn mesh(solids: &[(Solid, Color32)], axes: DMat3, place: impl Fn(DVec3) -> Pos2, pixel: f32, outline: Color32) -> Mesh {
    let mut mesh = Mesh::default();
    for face in faces(solids, axes, place) {
        let mut quad = |corners: [(Pos2, Color32); 4]| {
            let first = mesh.vertices.len() as u32;
            corners.into_iter().for_each(|(at, color)| mesh.colored_vertex(at, color));
            mesh.add_triangle(first, first + 1, first + 2);
            mesh.add_triangle(first, first + 2, first + 3);
        };
        quad(face.corners.map(|at| (at, face.color)));
        for (side, way) in face.borders.iter().enumerate() {
            let Some([from, to]) = way else { continue };
            let [p, q] = [face.corners[side], face.corners[(side + 1) % 4]];
            let steps = [(0., face.color), (pixel, outline), (pixel + 0.75, outline), (2. * pixel + 0.75, Color32::TRANSPARENT)];
            for pair in steps.windows(2) {
                let [(near, inner), (far, outer)] = [pair[0], pair[1]];
                quad([(p + *from * near, inner), (q + *to * near, inner), (q + *to * far, outer), (p + *from * far, outer)]);
            }
        }
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Rect, pos2};

    /// Looked at from the front, with X to the right and Z up. One mm is one point.
    fn seen(solid: Solid, axes: DMat3) -> (Vec<Face>, Rect, Rect) {
        let place = |p: DVec3| pos2(p.dot(axes.x_axis) as f32, -p.dot(axes.y_axis) as f32);
        let solids = [(solid, Color32::from_rgb(60, 200, 196))];
        let faces = faces(&solids, axes, place);
        let around = |points: Vec<Pos2>| Rect::from_points(&points);
        let inside = around(faces.iter().flat_map(|f| f.corners).collect());
        let all = around(mesh(&solids, axes, place, 1., Color32::BLACK).vertices.iter().map(|v| v.pos).collect());
        (faces, inside, all)
    }

    fn close(a: Rect, b: [f64; 4]) -> bool {
        [a.left(), a.top(), a.right(), a.bottom()].iter().zip(b).all(|(a, b)| (f64::from(*a) - b).abs() < 0.3)
    }

    const FRONT: DMat3 = DMat3::from_cols(DVec3::X, DVec3::Z, DVec3::NEG_Y);

    #[test]
    fn an_arrow_is_solid_from_every_side() {
        let arrow = || Solid::arrow(DVec3::ZERO, DVec3::Z, 1., 1.);
        let (faces, inside, all) = seen(arrow(), FRONT);
        assert!(close(inside, [-HEAD[1], -LENGTH, HEAD[1], BALL]), "{inside:?}");
        // Only the front of it, with the border around it.
        assert!(faces.iter().all(|f| f.depth > 0.), "one sees its back");
        assert!(all.contains_rect(inside.expand(0.9)) && inside.expand(4.).contains_rect(all), "{all:?} around {inside:?}");
        // The light comes from the left, above.
        let across = |f: &Face| f.corners.iter().map(|c| c.x).sum::<f32>();
        let mut stem: Vec<&Face> = faces.iter().filter(|f| (f.corners[0].y + 30.).abs() < 9.).collect();
        stem.sort_by_key(|f| f.color.g());
        let [dark, bright] = [stem[0], stem[stem.len() - 1]];
        assert!(across(bright) < 0. && across(dark) > 0. && f32::from(bright.color.g()) > 1.3 * f32::from(dark.color.g()), "{:?} and {:?}", bright.color, dark.color);
        // Under the mouse all of it grows, also the head.
        let (_, held, _) = seen(Solid::arrow(DVec3::ZERO, DVec3::Z, 1., 1.6), FRONT);
        assert!(held.width() > 1.2 * inside.width() && held.height() == inside.height(), "{held:?} and {inside:?}");
        // Pointing at the viewer it is a round head, and pointing away its ball is in front.
        let toward = DMat3::from_cols(DVec3::X, DVec3::Y, DVec3::Z);
        let (faces, inside, _) = seen(arrow(), toward);
        assert!(close(inside, [-HEAD[1], -HEAD[1], HEAD[1], HEAD[1]]) && faces.last().unwrap().depth > HEAD[0], "{inside:?}");
        let (faces, _, _) = seen(arrow(), DMat3::from_cols(DVec3::X, DVec3::NEG_Y, DVec3::NEG_Z));
        assert!((0. ..=BALL).contains(&faces.last().unwrap().depth), "{}", faces.last().unwrap().depth);
    }

    #[test]
    fn a_ball_is_round() {
        for axes in [FRONT, DMat3::from_cols(DVec3::X, DVec3::Y, DVec3::Z)] {
            let (_, inside, _) = seen(Solid::ball(DVec3::ZERO, 1.), axes);
            assert!(close(inside, [-BALL, -BALL, BALL, BALL]), "{inside:?}");
        }
    }

    #[test]
    fn a_ring_passes_in_front_and_behind() {
        let ring = || Solid::ring(DVec3::ZERO, DVec3::Z, 1., 1.);
        let size = RADIUS + 2.2;
        let (faces, inside, _) = seen(ring(), DMat3::from_cols(DVec3::X, DVec3::Y, DVec3::Z));
        assert!(close(inside, [-size, -size, size, size]) && faces.iter().all(|f| f.depth > 0.), "{inside:?}");
        // From its edge it is a bar.
        let (faces, inside, _) = seen(ring(), FRONT);
        assert!(close(inside, [-size, -2.2, size, 2.2]), "{inside:?}");
        assert!(faces.first().unwrap().depth < -RADIUS + 1. && faces.last().unwrap().depth > RADIUS - 1. && faces.is_sorted_by_key(|f| f.depth));
    }
}
