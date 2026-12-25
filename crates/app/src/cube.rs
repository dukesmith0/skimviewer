//! The cube that shows which way the model is turned. A click on a face, edge or corner looks from there.

use crate::theme;
use egui::{Align2, FontId, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2, pos2, vec2};
use glam::{DMat3, DVec2, DVec3};
use skimview_core::camera::{Camera, Up};

pub const SIZE: f32 = 104.;
/// The part of a side, from its middle, that belongs to the face. The rest is edges and corners.
const FACE: f64 = 0.62;
const FACES: [(&str, [i8; 3]); 6] = [("Front", [0, -1, 0]), ("Back", [0, 1, 0]), ("Right", [1, 0, 0]), ("Left", [-1, 0, 0]), ("Top", [0, 0, 1]), ("Bottom", [0, 0, -1])];

/// One piece of a side: its corners on the screen, from -1 to 1 with y up, and where it looks from.
struct Piece {
    corners: [DVec2; 4],
    from: [i8; 3],
}

/// `axes` as in `Camera`, for a model with Z up.
fn pieces(axes: DMat3) -> impl Iterator<Item = Piece> {
    let on_screen = move |p: DVec3| (axes.transpose() * p).truncate() / 3f64.sqrt();
    FACES.into_iter().filter(move |(_, n)| vector(*n).dot(axes.z_axis) > 0.02).flat_map(move |(_, n)| {
        let normal = vector(n);
        let (a, b) = if n[2] != 0 { (DVec3::X, DVec3::Y) } else { (DVec3::Z.cross(normal), DVec3::Z) };
        (0..9).map(move |i| {
            let (x, y) = (i % 3 - 1, i / 3 - 1);
            let span = |k: i32| [[-1., -FACE], [-FACE, FACE], [FACE, 1.]][(k + 1) as usize];
            let ([x0, x1], [y0, y1]) = (span(x), span(y));
            let from = normal + a * f64::from(x) + b * f64::from(y);
            Piece { corners: [(x0, y0), (x1, y0), (x1, y1), (x0, y1)].map(|(x, y)| on_screen(normal + a * x + b * y)), from: from.to_array().map(|v| v as i8) }
        })
    })
}

fn vector(v: [i8; 3]) -> DVec3 {
    DVec3::from(v.map(f64::from))
}

fn at(axes: DMat3, p: DVec2) -> Option<[i8; 3]> {
    let inside = |c: &[DVec2; 4]| (0..4).all(|i| (c[(i + 1) % 4] - c[i]).perp_dot(p - c[i]) >= 0.) || (0..4).all(|i| (c[(i + 1) % 4] - c[i]).perp_dot(p - c[i]) <= 0.);
    pieces(axes).find(|piece| inside(&piece.corners)).map(|piece| piece.from)
}

fn camera(from: [i8; 3], up: Up) -> Camera {
    let v = vector(from).normalize();
    // `0. - y` and not `-y`, which would be -0 for the top view and turn it around.
    Camera::angles(v.x.atan2(0. - v.y).to_degrees(), v.z.asin().to_degrees()).with_up(up)
}

/// Returns where to look from after a click.
pub fn show(ui: &mut Ui, axes: DMat3, up: Up) -> Option<Camera> {
    let axes = up.turn().transpose() * axes;
    let (rect, response) = ui.allocate_exact_size(vec2(SIZE, SIZE), Sense::click());
    let pointed = response.hover_pos().and_then(|p| at(axes, from_screen(rect, p)));
    draw(ui, rect, axes, pointed);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "View cube"));
    pointed.filter(|_| response.clicked()).map(|from| camera(from, up))
}

fn from_screen(rect: Rect, p: Pos2) -> DVec2 {
    let v: Vec2 = (p - rect.center()) / (rect.width() / 2.);
    DVec2::new(f64::from(v.x), f64::from(-v.y))
}

fn draw(ui: &Ui, rect: Rect, axes: DMat3, pointed: Option<[i8; 3]>) {
    let theme = theme::now(ui);
    // The brighter of the two is on top, as in the light of the picture.
    let [dim, bright] = if theme.dark { [theme.control, theme.border] } else { [theme.border, theme.control] };
    let to_screen = |p: DVec2| rect.center() + vec2(p.x as f32, -p.y as f32) * rect.width() / 2.;
    for piece in pieces(axes) {
        let corners = piece.corners.map(to_screen).to_vec();
        let side = piece.from.iter().map(|v| v.abs()).sum::<i8>();
        let fill = if pointed == Some(piece.from) {
            theme.selected()
        } else {
            dim.lerp_to_gamma(bright, 0.4 + 0.6 * f32::from(piece.from[2].max(0)) - 0.12 * f32::from(side - 1))
        };
        ui.painter().add(Shape::convex_polygon(corners, fill, Stroke::new(0.5, theme.text_muted)));
    }
    for (name, n) in FACES {
        let facing = vector(n).dot(axes.z_axis);
        if facing > 0.35 {
            let middle = to_screen((axes.transpose() * vector(n)).truncate() / 3f64.sqrt());
            let size = 8. + 4. * facing as f32;
            ui.painter().text(pos2(middle.x, middle.y), Align2::CENTER_CENTER, name, FontId::proportional(size), theme.text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn a_click_on_each_piece_looks_from_there() {
        let mut seen = HashSet::new();
        for view in ["iso", "front", "right", "back", "left", "top", "bottom"] {
            let start = Camera::named(view).unwrap();
            for turned in [start, Camera { axes: start.axes * DMat3::from_rotation_y(2.5) * DMat3::from_rotation_x(1.9), ..start }] {
                for piece in pieces(turned.axes) {
                    let middle = piece.corners.iter().sum::<DVec2>() / 4.;
                    assert_eq!(at(turned.axes, middle), Some(piece.from));
                    let toward = camera(piece.from, Up::Z).axes.z_axis;
                    assert!(toward.distance(vector(piece.from).normalize()) < 1e-9, "{:?} looks from {toward}", piece.from);
                    seen.insert(piece.from);
                }
            }
        }
        assert_eq!(seen.len(), 26);
        for (name, from) in FACES {
            assert_eq!(camera(from, Up::Z).axes, Camera::named(&name.to_lowercase()).unwrap().axes, "{name}");
        }
        assert_eq!(at(DMat3::IDENTITY, DVec2::new(0.9, 0.9)), None);
    }
}
