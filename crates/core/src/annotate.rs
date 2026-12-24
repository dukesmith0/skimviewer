//! IDs, sizes and names written onto a finished picture.

use crate::camera::{Camera, corners};
use crate::render::{Ids, Image};
use glam::{DVec2, DVec3};
use std::collections::HashMap;
use std::sync::LazyLock;
use windows::Win32::Foundation::{COLORREF, SIZE};
use windows::Win32::Graphics::Gdi::*;
use windows::core::w;

pub const INK: [u8; 3] = [24, 28, 36];
const PAPER: [u8; 3] = [255, 255, 255];
pub const BLUE: [u8; 3] = [32, 96, 200];

/// The best place to point at one visible area.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchor {
    pub key: (u32, u32),
    pub x: i32,
    pub y: i32,
    /// How many pixels the area continues in every direction.
    pub room: i32,
}

/// For each area the pixel farthest from the area's border, so it is always on the area itself, even on a ring.
/// The roomiest areas come first.
pub fn anchors(ids: &Ids, key: impl Fn((u32, u32)) -> (u32, u32)) -> Vec<Anchor> {
    let (width, count) = (ids.width as usize, ids.data.len());
    let keys: Vec<Option<(u32, u32)>> = ids.iter().map(|id| id.map(&key)).collect();

    // Distance to the border, spread from the top left and then from the bottom right.
    let mut room = vec![0_i32; count];
    for back in [false, true] {
        let at = |i: usize| if back { count - 1 - i } else { i };
        for i in 0..count {
            let here = at(i);
            if keys[here].is_none() {
                continue;
            }
            let (first, last, top) = (i % width == 0, i % width == width - 1, i < width);
            let near = |outside: bool, behind: usize| {
                if outside || keys[at(i - behind)] != keys[here] { 0 } else { room[at(i - behind)] }
            };
            let least = near(first, 1).min(near(top || first, width + 1)).min(near(top, width)).min(near(top || last, width.wrapping_sub(1)));
            room[here] = if back { room[here].min(least + 1) } else { least + 1 };
        }
    }

    #[derive(Default)]
    struct Area {
        pixels: i64,
        x: i64,
        y: i64,
        room: i32,
        best: Option<(i64, usize)>,
    }
    let mut index = HashMap::new();
    let mut areas: Vec<((u32, u32), Area)> = Vec::new();
    // Neighbouring pixels nearly always belong together, so only look an area up when it changes.
    let mut runs: Vec<(usize, usize, usize)> = Vec::new();
    for (i, key) in keys.iter().enumerate() {
        let Some(key) = *key else { continue };
        match runs.last_mut() {
            Some((area, _, end)) if *end == i && areas[*area].0 == key => *end = i + 1,
            _ => {
                let area = *index.entry(key).or_insert_with(|| {
                    areas.push((key, Area::default()));
                    areas.len() - 1
                });
                runs.push((area, i, i + 1));
            }
        }
        let area = &mut areas[runs.last().expect("just added").0].1;
        area.pixels += 1;
        area.x += (i % width) as i64;
        area.y += (i / width) as i64;
        area.room = area.room.max(room[i]);
    }
    // Many pixels can be equally far from the border, as along a strip. Take the one nearest the middle.
    for (area, start, end) in runs {
        let area = &mut areas[area].1;
        for i in (start..end).filter(|&i| room[i] == area.room) {
            let (x, y) = ((i % width) as i64 - area.x / area.pixels, (i / width) as i64 - area.y / area.pixels);
            let candidate = (x * x + y * y, i);
            if area.best.is_none_or(|best| candidate < best) {
                area.best = Some(candidate);
            }
        }
    }
    let mut out: Vec<Anchor> = areas
        .into_iter()
        .filter_map(|(key, area)| area.best.map(|(_, i)| Anchor { key, x: (i % width) as i32, y: (i / width) as i32, room: area.room }))
        .collect();
    out.sort_by_key(|a| (-a.room, a.key));
    out
}

/// A label's box, and the point it belongs to if the box is not on it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub line_to: Option<(i32, i32)>,
}

impl Place {
    fn touches(&self, o: &Self) -> bool {
        self.x < o.x + o.width && o.x < self.x + self.width && self.y < o.y + o.height && o.y < self.y + self.height
    }

    fn covers(&self, (x, y): (i32, i32)) -> bool {
        (self.x..self.x + self.width).contains(&x) && (self.y..self.y + self.height).contains(&y)
    }
}

/// Finds room for one more label: on its area if it fits there, else beside it. None if there is no room.
/// It covers what `next` wants to point at only if there is no other room. `covered` says whether a pixel is under one
/// of `taken`: asking for a few pixels is much faster than looking through hundreds of labels. It may miss some.
pub fn place(anchor: (i32, i32), room: i32, (width, height): (i32, i32), taken: &[Place], covered: impl Fn(i32, i32) -> bool, next: &[Anchor], picture: (i32, i32)) -> Option<Place> {
    if covered(anchor.0, anchor.1) {
        return None; // neither a label on it nor a line from it is possible
    }
    let centered = |x: i32, y: i32, line_to| Place { x: x - width / 2, y: y - height / 2, width, height, line_to };
    let free = |p: &Place| {
        // The point where a line starts must stay in sight, or it seems to belong to the label that covers it.
        let clear = |t: &Place| !t.touches(p) && t.line_to.is_none_or(|start| !p.covers(start)) && p.line_to.is_none_or(|start| !t.covers(start));
        let inside = p.x >= 0 && p.y >= 0 && p.x + width <= picture.0 && p.y + height <= picture.1;
        let (right, bottom) = (p.x + width - 1, p.y + height - 1);
        inside && ![(p.x, p.y), (right, p.y), (p.x, bottom), (right, bottom)].into_iter().any(|(x, y)| covered(x, y)) && taken.iter().all(clear)
    };
    let on_top = (room * 2 > height).then(|| centered(anchor.0, anchor.1, None));
    // Up and to the right first, where people look for a note.
    static AROUND: LazyLock<[(f64, f64); 12]> = LazyLock::new(|| std::array::from_fn(|step| (step as f64 * 210. - 45.).to_radians()).map(|angle: f64| (angle.cos(), angle.sin())));
    let beside = (1..=5).flat_map(|ring| {
        AROUND.iter().map(move |(across, down)| {
            let (dx, dy) = (across * f64::from(width / 2 + ring * height), down * f64::from(ring * height + height / 2));
            centered(anchor.0 + dx as i32, anchor.1 + dy as i32, Some(anchor))
        })
    });
    let mut all = on_top.into_iter().chain(beside).filter(free);
    let first = all.next()?;
    let considerate = |p: &Place| next.iter().all(|a| !p.covers((a.x, a.y)));
    Some(if considerate(&first) { first } else { all.find(considerate).unwrap_or(first) })
}

/// Writes text with the Windows interface font.
pub struct Pen {
    dc: HDC,
    font: HFONT,
}

impl Pen {
    pub fn new(height: u32) -> Self {
        // SAFETY: plain creation calls. A font that cannot be made is replaced by the system's own.
        unsafe {
            let dc = CreateCompatibleDC(None);
            let font = CreateFontW(-(height as i32), 0, 0, 0, FW_SEMIBOLD.0 as i32, 0, 0, 0, DEFAULT_CHARSET, OUT_TT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, w!("Segoe UI"));
            SelectObject(dc, font.into());
            Self { dc, font }
        }
    }

    pub fn size(&self, text: &str) -> (i32, i32) {
        let text: Vec<u16> = text.encode_utf16().collect();
        let mut size = SIZE::default();
        // SAFETY: `size` outlives the call.
        unsafe { _ = GetTextExtentPoint32W(self.dc, &text, &mut size) };
        (size.cx, size.cy)
    }

    /// Draws `text` with its top left corner at `x`, `y`.
    pub fn write(&self, image: &mut Image, text: &str, x: i32, y: i32, color: [u8; 3]) {
        let (width, height) = self.size(text);
        if width <= 0 || height <= 0 {
            return;
        }
        let header = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height, // from the top
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        };
        let info = BITMAPINFO { bmiHeader: header, ..Default::default() };
        let text: Vec<u16> = text.encode_utf16().collect();
        let mut bits = std::ptr::null_mut();
        // SAFETY: the bitmap has width * height pixels of 4 bytes, and lives until DeleteObject below.
        unsafe {
            let Ok(bitmap) = CreateDIBSection(Some(self.dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) else { return };
            let before = SelectObject(self.dc, bitmap.into());
            SetBkColor(self.dc, COLORREF(0));
            SetTextColor(self.dc, COLORREF(0xff_ffff));
            _ = TextOutW(self.dc, 0, 0, &text);
            _ = GdiFlush();
            // White on black, so a pixel's brightness is how much of it the letter covers.
            let pixels = std::slice::from_raw_parts(bits as *const [u8; 4], (width * height) as usize);
            for (i, pixel) in (0..).zip(pixels) {
                blend(image, x + i % width, y + i / width, color, f64::from(pixel[1]) / 255.);
            }
            SelectObject(self.dc, before);
            _ = DeleteObject(bitmap.into());
        }
    }
}

impl Drop for Pen {
    fn drop(&mut self) {
        // SAFETY: both were made by `new` and are used nowhere else.
        unsafe {
            _ = DeleteDC(self.dc);
            _ = DeleteObject(self.font.into());
        }
    }
}

fn blend(image: &mut Image, x: i32, y: i32, color: [u8; 3], alpha: f64) {
    if alpha <= 0. || x < 0 || y < 0 || x >= image.width as i32 || y >= image.height as i32 {
        return;
    }
    let at = (y as usize * image.width as usize + x as usize) * 4;
    for (old, new) in image.rgba[at..at + 3].iter_mut().zip(color) {
        *old = (f64::from(*old) + (f64::from(new) - f64::from(*old)) * alpha.min(1.)).round() as u8;
    }
}

/// A smooth line. `shown` can leave pixels out.
pub fn line(image: &mut Image, from: DVec2, to: DVec2, width: f64, color: [u8; 3], shown: impl Fn(i32, i32) -> bool) {
    let along = to - from;
    if !along.is_finite() || along.length() < 1e-9 {
        return;
    }
    let steep = along.y.abs() > along.x.abs();
    let turn = |v: DVec2| if steep { DVec2::new(v.y, v.x) } else { v };
    let (mut a, mut b) = (turn(from), turn(to));
    if a.x > b.x {
        (a, b) = (b, a);
    }
    let slope = (b.y - a.y) / (b.x - a.x);
    let straight = (1. + slope * slope).sqrt(); // from the distance across to the shortest distance
    let reach = (width / 2. + 1.) * straight;
    let longest = f64::from(if steep { image.height } else { image.width });
    for x in a.x.max(0.).round() as i32..=b.x.min(longest).round() as i32 {
        let middle = a.y + slope * (f64::from(x) - a.x);
        for y in (middle - reach).floor() as i32..=(middle + reach).ceil() as i32 {
            let covered = width / 2. + 0.5 - (f64::from(y) - middle).abs() / straight;
            let (px, py) = if steep { (y, x) } else { (x, y) };
            if covered > 0. && shown(px, py) {
                blend(image, px, py, color, covered);
            }
        }
    }
}

/// The space around the text in a label's box.
pub fn padded((width, height): (i32, i32)) -> (i32, i32) {
    (width + height / 2, height + 2)
}

/// A white box with a thin border and text in it.
pub fn note(image: &mut Image, pen: &Pen, place: &Place, text: &str, color: [u8; 3]) {
    let inside = |v: i32, start: i32, size: i32| v > start && v < start + size - 1;
    for y in place.y..place.y + place.height {
        for x in place.x..place.x + place.width {
            let paper = inside(x, place.x, place.width) && inside(y, place.y, place.height);
            blend(image, x, y, if paper { PAPER } else { color }, 0.92);
        }
    }
    let (width, height) = pen.size(text);
    pen.write(image, text, place.x + (place.width - width) / 2, place.y + (place.height - height) / 2, color);
}

/// One edge of the box around the model, in pixels.
pub struct BoxLine {
    pub ends: [DVec2; 2],
    /// Where the model hides it. These are the three edges that meet in the farthest corner.
    pub behind: bool,
    /// The axis and the length in mm, on the one edge of each direction where the size is written.
    pub size: Option<(usize, f64)>,
}

pub fn box_lines(camera: &Camera, width: u32, height: u32, (low, high): (DVec3, DVec3)) -> Vec<BoxLine> {
    let corners = corners(low, high);
    let pixel = corners.map(|c| camera.pixel(c, width, height));
    let depth = corners.map(|c| c.dot(camera.axes.z_axis));
    let farthest = (0..8).min_by(|&a, &b| depth[a].total_cmp(&depth[b])).expect("eight corners");
    let middle = camera.pixel((low + high) / 2., width, height);
    let mut out = Vec::new();
    for axis in 0..3 {
        let edges = (0..8).filter(|i| i >> axis & 1 == 0).map(|i| (i, i | 1 << axis));
        // The size goes on the edge at the outside of the picture, and below rather than above.
        let outside = |&(a, b): &(usize, usize)| ((pixel[a] + pixel[b]) / 2. - middle).length() + (pixel[a].y + pixel[b].y) * 1e-3;
        let best = edges.clone().max_by(|a, b| outside(a).total_cmp(&outside(b))).expect("four edges");
        out.extend(edges.map(|(a, b)| {
            let size = ((a, b) == best && pixel[a].distance(pixel[b]) >= 4.).then(|| (axis, high[axis] - low[axis]));
            BoxLine { ends: [pixel[a], pixel[b]], behind: a == farthest || b == farthest, size }
        }));
    }
    out
}

/// The box around the model, and its size along each axis that can be seen from here, as `length` writes it. Returns
/// those sizes.
pub fn size_box(image: &mut Image, pen: &Pen, camera: &Camera, ids: &Ids, around: (DVec3, DVec3), length: impl Fn(f64) -> String, taken: &mut Vec<Place>) -> Vec<String> {
    let empty = |x: i32, y: i32| (0..ids.width as i32).contains(&x) && (0..ids.height as i32).contains(&y) && ids.data[(y * ids.width as i32 + x) as usize][0] == 0;
    let mut sizes = Vec::new();
    let mut notes = Vec::new();
    for BoxLine { ends: [a, b], behind, size } in box_lines(camera, image.width, image.height, around) {
        line(image, a, b, 1.5, BLUE, |x, y| !behind || empty(x, y));
        if let Some((axis, size)) = size {
            sizes.push(format!("{} {}", ["X", "Y", "Z"][axis], length(size)));
            notes.push((a + b) / 2.);
        }
    }
    let picture = (image.width as i32, image.height as i32);
    for (text, at) in sizes.iter().zip(notes) {
        let size = padded(pen.size(text));
        // Slide in from the border, so that it stays on its line.
        let within = |v: f64, size: i32, whole: i32| (v as i32).min(whole - size + size / 2).max(size / 2);
        if let Some(place) = place((within(at.x, size.0, picture.0), within(at.y, size.1, picture.1)), size.1, size, taken, |_, _| false, &[], picture) {
            note(image, pen, &place, text, BLUE);
            taken.push(place);
        }
    }
    sizes
}

/// As short as possible, to a thousandth of a millimeter, or for tiny parts to four digits.
pub fn millimeters(value: f64) -> String {
    format!("{} mm", number(value, 3))
}

/// With at most this many digits after the point, or more if there would not be four that count.
pub fn number(value: f64, digits: usize) -> String {
    let digits = if value != 0. && value.abs() < 0.1 { digits.max((3. - value.abs().log10().floor()).min(12.) as usize) } else { digits };
    let text = format!("{value:.digits$}");
    let text = if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.') } else { &text };
    if text == "-0" { "0" } else { text }.to_string()
}

/// Labels as many areas as there is room for, beside what is there already. Returns the labelled ones, and how many
/// were left out.
pub fn label(image: &mut Image, pen: &Pen, anchors: &[Anchor], mut places: Vec<Place>, text: impl Fn((u32, u32)) -> String) -> (Vec<(u32, u32)>, usize) {
    let picture = (image.width as i32, image.height as i32);
    let before = places.len();
    let mut drawn = Vec::new();
    let mut covered = vec![false; (picture.0 * picture.1) as usize];
    let mut sizes = HashMap::new();
    for (i, anchor) in anchors.iter().enumerate() {
        // Digits are all equally wide, so the size only depends on the length.
        let text = text(anchor.key);
        let size = *sizes.entry(text.len()).or_insert_with(|| padded(pen.size(&text)));
        let next = &anchors[i + 1..anchors.len().min(i + 50)]; // of thousands, few get a label
        if let Some(place) = place((anchor.x, anchor.y), anchor.room, size, &places, |x, y| covered[(y * picture.0 + x) as usize], next, picture) {
            places.push(place);
            for y in place.y..place.y + place.height {
                covered[(y * picture.0 + place.x) as usize..][..place.width as usize].fill(true);
            }
            drawn.push(anchor.key);
        }
    }
    let places = &places[before..];
    for place in places {
        if let Some((x, y)) = place.line_to {
            let middle = DVec2::new(f64::from(place.x) + f64::from(place.width) / 2., f64::from(place.y) + f64::from(place.height) / 2.);
            let point = DVec2::new(f64::from(x), f64::from(y));
            line(image, point, middle, 3.5, PAPER, |_, _| true);
            line(image, point, middle, 1.5, INK, |_, _| true);
        }
    }
    for (place, key) in places.iter().zip(&drawn) {
        note(image, pen, place, &text(*key), INK);
    }
    let left_out = anchors.len() - drawn.len();
    (drawn, left_out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(rows: &[&str]) -> Ids {
        let data = rows.iter().flat_map(|r| r.bytes()).map(|b| if b == b'.' { [0; 2] } else { [u32::from(b) + 1, 8] }).collect();
        Ids { width: rows[0].len() as u32, height: rows.len() as u32, data }
    }

    #[test]
    fn anchors_are_on_the_area_and_far_from_its_border() {
        let picture = ids(&[
            ".........q",
            ".aaaaaaa..",
            ".aaaaaaa..",
            ".aa...aa..",
            ".aa.b.aa..",
            ".aa...aa..",
            ".aaaaaaa..",
            ".aaaaaaa..",
            "ccccccccc.",
        ]);
        let found = anchors(&picture, |id| id);
        assert_eq!(found.len(), 4);
        for a in &found {
            assert_eq!(picture.data[(a.y * 10 + a.x) as usize], [a.key.0 + 1, a.key.1 + 1], "{a:?}");
        }
        let c = found.iter().find(|a| a.key.0 == u32::from(b'c')).unwrap();
        assert_eq!((c.x, c.y, c.room), (4, 8, 1), "the middle of the strip");

        let square = ids(&["ddddd", "ddddd", "ddddd", "ddddd", "ddddd"]);
        assert_eq!(anchors(&square, |id| id), [Anchor { key: (100, 7), x: 2, y: 2, room: 3 }]);
        assert!(anchors(&ids(&["...", "..."]), |id| id).is_empty());
    }

    #[test]
    fn anchors_can_be_asked_for_whole_bodies() {
        let mut picture = ids(&["aaaa"]);
        picture.data[2] = [98, 9];
        assert_eq!(anchors(&picture, |id| id).len(), 2);
        assert_eq!(anchors(&picture, |(body, _)| (body, 0)).len(), 1);
    }

    #[test]
    fn sizes_are_short_and_never_zero() {
        for (value, text) in [(10., "10 mm"), (25.4, "25.4 mm"), (1234.5678, "1234.568 mm"), (100., "100 mm"), (0.01234, "0.01234 mm"), (0.0001, "0.0001 mm"), (0., "0 mm"), (29.999_999_999, "30 mm")] {
            assert_eq!(millimeters(value), text);
        }
    }

    #[test]
    fn labels_never_overlap_or_leave_the_picture() {
        let picture = (300, 200);
        let mut taken: Vec<Place> = Vec::new();
        let mut refused = 0;
        for i in 0..200 {
            let anchor = ((i * 37) % 300, (i * 53) % 200);
            match place(anchor, i % 20, (40, 16), &taken, |x, y| taken.iter().any(|t| t.covers((x, y))), &[], picture) {
                Some(p) => {
                    assert!(p.x >= 0 && p.y >= 0 && p.x + 40 <= 300 && p.y + 16 <= 200);
                    assert!(taken.iter().all(|t| !t.touches(&p)));
                    assert!(p.line_to.is_some() || p.covers(anchor));
                    taken.push(p);
                }
                None => refused += 1,
            }
        }
        assert!(taken.len() > 20 && refused > 0);
    }

    /// It would seem to belong to the other label.
    #[test]
    fn a_line_never_starts_under_another_label() {
        let (size, picture) = ((50, 16), (300, 200));
        let second = Anchor { key: (1, 0), x: 115, y: 100, room: 2 };
        let first = place((100, 100), 20, size, &[], |_, _| false, &[], picture).unwrap();
        assert!(first.covers((115, 100)));
        assert_eq!(place((115, 100), 2, size, &[first], |_, _| false, &[], picture), None);
        assert!(place((130, 100), 2, size, &[first], |_, _| false, &[], picture).is_some());
        // If it can, the first one makes room.
        let first = place((100, 100), 20, size, &[], |_, _| false, &[second], picture).unwrap();
        assert!(place((115, 100), 2, size, &[first], |_, _| false, &[], picture).is_some());
    }

    #[test]
    fn text_is_drawn_where_it_should_be_and_the_same_each_time() {
        let draw = || {
            let mut image = Image { width: 80, height: 40, rgba: vec![255; 80 * 40 * 4] };
            let pen = Pen::new(16);
            let size = pen.size("b3.f17");
            pen.write(&mut image, "b3.f17", 10, 10, INK);
            pen.write(&mut image, "b3.f17", 70, 30, INK); // partly outside
            (image.rgba, size)
        };
        let (pixels, (width, height)) = draw();
        assert!((30..60).contains(&width) && (14..30).contains(&height), "{width} x {height}");
        let dark = |x: usize, y: usize| pixels[(y * 80 + x) * 4] < 100;
        assert!((10..60).any(|x| (10..30).any(|y| dark(x, y))));
        assert!((0..80).all(|x| (0..10).all(|y| !dark(x, y))));
        assert_eq!(pixels, draw().0);
    }

    #[test]
    fn lines_reach_both_ends_at_any_angle() {
        for to in [(30., 5.), (5., 30.), (30., 30.), (5., 5.0001), (20., 38.)] {
            let mut image = Image { width: 40, height: 40, rgba: vec![255; 40 * 40 * 4] };
            line(&mut image, DVec2::new(10., 10.), DVec2::from(to), 2., [0; 3], |_, _| true);
            let dark = |x: f64, y: f64| image.rgba[(y.round() as usize * 40 + x.round() as usize) * 4] < 60;
            assert!(dark(10., 10.) && dark(to.0, to.1) && dark((10. + to.0) / 2., (10. + to.1) / 2.), "{to:?}");
            assert!(!dark(39., 0.));
        }
        let mut image = Image { width: 4, height: 4, rgba: vec![255; 64] };
        line(&mut image, DVec2::new(-1e9, 2.), DVec2::new(1e9, 2.), 1., [0; 3], |_, _| true);
        line(&mut image, DVec2::new(f64::NAN, 2.), DVec2::new(1e9, 2.), 1., [0; 3], |_, _| true);
        assert_eq!(image.rgba[(2 * 4 + 1) * 4], 0);
    }
}
