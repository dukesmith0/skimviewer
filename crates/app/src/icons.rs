//! The icons of the tools and the view: lines on a grid of 16 x 16, so that they are sharp on every screen and have the color
//! of the text.

use crate::theme;
use egui::{Atom, Color32, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, vec2};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Icon {
    Pointer,
    Hand,
    Dashed,
    Ruler,
    Cube,
    CutCube,
    Eye,
    Sidebar,
    Expand,
    Collapse,
    /// Opens a menu above.
    Up,
    Close,
    Plus,
}

/// Around a middle, from one angle to another. 0 is to the right, and a quarter turn is down.
fn arc(x: f32, y: f32, radius: [f32; 2], from: f32, to: f32) -> Vec<[f32; 2]> {
    (0..=12).map(|i| from + (to - from) * i as f32 / 12.).map(|a| [x + radius[0] * a.cos(), y + radius[1] * a.sin()]).collect()
}

/// Where the plane goes through the cube.
const CUT: [[f32; 2]; 4] = [[5., 6.375], [11., 3.125], [11., 9.625], [5., 12.875]];

fn lines(icon: Icon) -> Vec<Vec<[f32; 2]>> {
    const HEXAGON: [[f32; 2]; 7] = [[8., 1.5], [14., 4.75], [14., 11.25], [8., 14.5], [2., 11.25], [2., 4.75], [8., 1.5]];
    match icon {
        Icon::Pointer => vec![vec![[3.5, 1.5], [3.5, 12.5], [6.4, 9.9], [8.4, 14.3], [10.4, 13.4], [8.4, 9.1], [12.3, 8.8], [3.5, 1.5]]],
        Icon::Hand => {
            // Four fingers, and the outline from the little one around the palm to the thumb.
            let finger = |x: f32, top: f32| arc(x, top, [1.15, 1.15], PI, TAU);
            let mut out: Vec<_> = [(5.15, 3.9), (7.45, 2.65), (9.75, 3.4), (12.05, 5.3)].map(|(x, top)| finger(x, top)).into();
            out.extend([vec![[6.3, 3.9], [6.3, 7.6]], vec![[8.6, 2.65], [8.6, 7.6]], vec![[10.9, 3.6], [10.9, 7.9]]]);
            out.push([vec![[13.2, 5.3], [13.2, 9.8]], arc(8.9, 9.8, [4.3, 4.6], 0., 0.8 * PI), vec![[2.2, 9.6]], arc(3., 8.8, [1., 1.], 0.8 * PI, 1.75 * PI), vec![[4., 9.4], [4., 3.9]]].concat());
            out
        }
        Icon::Dashed => {
            let mut out = Vec::new();
            for (x, y, along, down) in [(2., 2., 1., 1.), (14., 2., -1., 1.), (14., 14., -1., -1.), (2., 14., 1., -1.)] {
                out.push(vec![[x + 3. * along, y], [x, y], [x, y + 3. * down]]);
            }
            for side in [2., 14.] {
                out.push(vec![[6.6, side], [9.4, side]]);
                out.push(vec![[side, 6.6], [side, 9.4]]);
            }
            out
        }
        Icon::Ruler => {
            let mut out = vec![vec![[1.5, 11.], [11., 1.5], [14.5, 5.], [5., 14.5], [1.5, 11.]]];
            for (i, long) in [1.5, 2.4, 1.5, 2.4].into_iter().enumerate() {
                let along = 1.9 * (i + 1) as f32;
                out.push(vec![[1.5 + along, 11. - along], [1.5 + along + long, 11. - along + long]]);
            }
            out
        }
        Icon::Cube => vec![HEXAGON.into(), vec![[2., 4.75], [8., 8.], [14., 4.75]], vec![[8., 8.], [8., 14.5]]],
        Icon::CutCube => vec![HEXAGON.into(), vec![[2., 4.75], CUT[0]], CUT.into()],
        Icon::Eye => {
            let lid = |up: f32| (0..=16).map(|i| i as f32 / 16.).map(|t| [1.2 + 13.6 * t, 8. - up * 4.9 * (PI * t).sin().max(0.).powf(0.85)]).collect::<Vec<_>>();
            vec![lid(1.), lid(-1.), arc(8., 8., [2.1, 2.1], 0., TAU)]
        }
        Icon::Expand => vec![vec![[4.5, 6.], [8., 2.5], [11.5, 6.]], vec![[4.5, 10.], [8., 13.5], [11.5, 10.]]],
        Icon::Collapse => vec![vec![[4.5, 2.5], [8., 6.], [11.5, 2.5]], vec![[4.5, 13.5], [8., 10.], [11.5, 13.5]]],
        Icon::Close => vec![vec![[4.5, 4.5], [11.5, 11.5]], vec![[4.5, 11.5], [11.5, 4.5]]],
        Icon::Plus => vec![vec![[8., 3.5], [8., 12.5]], vec![[3.5, 8.], [12.5, 8.]]],
        Icon::Up => vec![vec![[4.5, 9.8], [8., 6.3], [11.5, 9.8]]],
        Icon::Sidebar => vec![vec![[2., 3.], [14., 3.], [14., 13.], [2., 13.], [2., 3.]], vec![[6., 3.], [6., 13.]]],
    }
}

/// In the middle of `rect`, 16 points large.
pub fn paint(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let corner = rect.center() - vec2(8., 8.);
    if icon == Icon::CutCube {
        painter.add(Shape::convex_polygon(CUT.iter().map(|[x, y]| corner + vec2(*x, *y)).collect(), color, Stroke::NONE));
    }
    for line in lines(icon) {
        let line: Vec<Pos2> = line.iter().map(|[x, y]| corner + vec2(*x, *y)).collect();
        painter.line(line, Stroke::new(1.3, color));
    }
}

/// Beside the words of a menu, in their color.
pub fn atom(icon: Icon) -> Atom<'static> {
    Atom::paint(vec2(16., 16.), move |ui, place| paint(ui.painter(), place.rect, icon, place.fallback_text_color))
}

/// An icon to click. `name` is what people see under the mouse, with the key if there is one. `on` marks the tool in use.
pub fn button(ui: &mut Ui, icon: Icon, name: &str, key: &str, on: bool) -> Response {
    let size = match icon {
        Icon::Up => vec2(20., 28.),
        Icon::Expand | Icon::Collapse | Icon::Close | Icon::Plus => vec2(22., 22.), // in a line of text
        _ => vec2(30., 28.),
    };
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, on, name));
    #[cfg(test)]
    tests::SEEN.with_borrow_mut(|seen| seen.push((name.into(), rect.center())));
    let (theme, painter) = (theme::now(ui), ui.painter());
    if on || response.hovered() || response.has_focus() {
        painter.rect_filled(rect, 4., if on { theme.selected() } else { theme.border });
    }
    if on || response.has_focus() {
        painter.rect_stroke(rect, 4., if response.has_focus() { theme.focus() } else { Stroke::new(1., theme.accent) }, StrokeKind::Inside);
    }
    // A disabled part of the window is faded by egui.
    paint(painter, rect, icon, theme.text);
    response.on_hover_text(if key.is_empty() { name.to_string() } else { format!("{name}  ({key})") })
}

/// The mouse pointer for turning something, because Windows has none: a round arrow, white with a black border. Returns its
/// pixels, and how many there are on each side.
pub fn turning(scale: f32) -> (Vec<u8>, u16) {
    const RADIUS: f32 = 8.5;
    let size = (32. * scale).round() as u16;
    let pixel = 32. / f32::from(size);
    // Open at the top right, where the head points into the gap. Down is positive, so this goes clockwise.
    let (from, to) = (-0.05 * PI, 1.52 * PI);
    let round = |a: f32| vec2(a.cos(), a.sin());
    let away = |p: egui::Vec2| {
        let along = (p.y.atan2(p.x) - from).rem_euclid(TAU);
        let line = if along <= to - from { (p.length() - RADIUS).abs() } else { (p - round(from) * RADIUS).length() } - 1.6;
        let (p, ahead) = (p - round(to) * RADIUS, round(to).rot90());
        let (ahead, aside) = (p.dot(-ahead), p.dot(ahead.rot90()).abs());
        let head = (-ahead).max((aside - 5. * (1. - ahead / 7.)) * 0.81);
        line.min(head)
    };
    let mut rgba = Vec::new();
    for (y, x) in (0..size).flat_map(|y| (0..size).map(move |x| (y, x))) {
        let away = away((vec2(f32::from(x), f32::from(y)) + vec2(0.5, 0.5)) * pixel - vec2(16., 16.)) / pixel;
        let (white, all) = ((0.5 - away).clamp(0., 1.), (0.5 + 1.3 / pixel - away).clamp(0., 1.));
        let gray = (255. * white / all.max(1e-3)) as u8;
        rgba.extend([gray, gray, gray, (255. * all) as u8]);
    }
    (rgba, size)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    thread_local! {
        /// The names and places of the icons in the last picture, because they have no words to look for.
        pub static SEEN: std::cell::RefCell<Vec<(String, Pos2)>> = const { std::cell::RefCell::new(Vec::new()) };
    }

    #[test]
    fn the_pointer_for_turning_is_a_round_arrow() {
        for scale in [1., 1.5, 2.] {
            let (rgba, size) = turning(scale);
            let at = |x: f32, y: f32| { let i = ((y * scale) as usize * usize::from(size) + (x * scale) as usize) * 4; <[u8; 4]>::try_from(&rgba[i..i + 4]).unwrap() };
            assert_eq!(rgba.len(), usize::from(size) * usize::from(size) * 4);
            for (x, y) in [(16., 16.), (0., 0.), (31., 31.), (27., 9.)] {
                assert_eq!(at(x, y)[3], 0, "{x}, {y} is not empty");
            }
            for (x, y) in [(7.5, 16.), (16., 24.5), (19., 7.5)] {
                assert_eq!(at(x, y), [255; 4], "{x}, {y} is not on the arrow");
            }
            let border = at(5.1, 16.);
            assert!(border[0] < 40 && border[3] == 255, "the border is {border:?}");
        }
    }

    #[test]
    fn every_icon_stays_inside_its_square() {
        for icon in [Icon::Pointer, Icon::Hand, Icon::Dashed, Icon::Ruler, Icon::Cube, Icon::CutCube, Icon::Eye, Icon::Sidebar, Icon::Expand, Icon::Collapse, Icon::Up, Icon::Close, Icon::Plus] {
            let points = lines(icon).concat();
            assert!(points.len() > 2 && points.iter().flatten().all(|v| (0.6..=15.4).contains(v)), "{icon:?}: {points:?}");
        }
    }
}
