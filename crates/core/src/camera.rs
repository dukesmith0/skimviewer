//! Where the viewer looks from. Always a parallel projection, so sizes on screen can be compared.

use glam::{DMat3, DQuat, DVec2, DVec3, Mat4, Vec4};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// The point in the middle of the picture, in mm.
    pub target: DVec3,
    /// Columns: to the right of the picture, up, and toward the viewer.
    pub axes: DMat3,
    /// How many mm the picture is high.
    pub height: f64,
}

/// Which way is up in the model.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Up {
    #[default]
    Z,
    Y,
}

impl Up {
    /// From a world with Z up to this one.
    pub fn turn(self) -> DMat3 {
        match self {
            Up::Z => DMat3::IDENTITY,
            Up::Y => DMat3::from_cols(DVec3::X, -DVec3::Z, DVec3::Y),
        }
    }
}

pub const VIEWS: [(&str, f64, f64); 7] =
    [("iso", 45., 35.264_389_682_754_654), ("front", 0., 0.), ("right", 90., 0.), ("back", 180., 0.), ("left", 270., 0.), ("top", 0., 90.), ("bottom", 0., -90.)];

impl Camera {
    /// The same for a model that was drawn with Y up.
    pub fn with_up(self, up: Up) -> Self {
        Self { axes: up.turn() * self.axes, ..self }
    }

    /// Turns like a globe around `about`, which stays where it is on the screen. Degrees; stops above and below.
    pub fn orbit(&mut self, azimuth: f64, elevation: f64, about: DVec3, up: Up) {
        let (a, e) = Self { axes: up.turn().transpose() * self.axes, ..*self }.direction();
        let turned = Self::angles(a + azimuth, (e + elevation).clamp(-90., 90.)).with_up(up).axes;
        self.target = about - turned * (self.axes.transpose() * (about - self.target));
        self.axes = turned;
    }

    /// Moves the model with the pointer. Pixels, to the right and down.
    pub fn pan(&mut self, by: DVec2, picture_height: u32) {
        let mm = self.height / f64::from(picture_height);
        self.target -= self.axes.x_axis * by.x * mm - self.axes.y_axis * by.y * mm;
    }

    /// Shows `factor` times as many mm. What is at this pixel stays there.
    pub fn zoom_at(&mut self, factor: f64, pixel: DVec2, width: u32, height: u32) {
        let new = (self.height * factor).clamp(1e-6, 1e9);
        let before = self.point(pixel, width, height);
        self.height = new;
        self.target += before - self.point(pixel, width, height);
    }

    /// Fills the picture with what is between these two corners.
    pub fn zoom_box(&mut self, a: DVec2, b: DVec2, width: u32, height: u32) {
        let (size, whole) = ((b - a).abs(), DVec2::new(f64::from(width), f64::from(height)));
        if size.min_element() >= 1. {
            self.target = self.point((a + b) / 2., width, height);
            self.height = (self.height * (size / whole).max_element()).max(1e-6);
        }
    }

    /// The point at a pixel, in the plane through `target`.
    pub fn point(&self, pixel: DVec2, width: u32, height: u32) -> DVec3 {
        let mm = self.height / f64::from(height);
        let (x, y) = ((pixel.x - f64::from(width) / 2.) * mm, (f64::from(height) / 2. - pixel.y) * mm);
        self.target + self.axes.x_axis * x + self.axes.y_axis * y
    }

    /// Degrees. Azimuth 0 looks at the front (the -Y side) and 90 at the right side (+X). Elevation 90 looks down.
    pub fn angles(azimuth: f64, elevation: f64) -> Self {
        // Exact zeros and ones for the straight views, or flat faces seen from the side would show as slivers.
        let exact = |v: f64| if (v - v.round()).abs() < 1e-14 { v.round() } else { v };
        let (sa, ca) = azimuth.to_radians().sin_cos();
        let (se, ce) = elevation.to_radians().sin_cos();
        let (sa, ca, se, ce) = (exact(sa), exact(ca), exact(se), exact(ce));
        let toward = DVec3::new(sa * ce, -ca * ce, se);
        let right = DVec3::new(ca, sa, 0.);
        Self { target: DVec3::ZERO, axes: DMat3::from_cols(right, toward.cross(right), toward), height: 1. }
    }

    /// Azimuth, elevation, the point in the middle and the height.
    pub fn from_settings([azimuth, elevation, x, y, z, height]: [f64; 6]) -> Self {
        Self { target: DVec3::new(x, y, z), height, ..Self::angles(azimuth, elevation) }
    }

    pub fn named(name: &str) -> Option<Self> {
        VIEWS.iter().find(|v| v.0 == name).map(|v| Self::angles(v.1, v.2))
    }

    /// Azimuth and elevation in degrees.
    pub fn direction(&self) -> (f64, f64) {
        let toward = self.axes.z_axis;
        let right = self.axes.x_axis;
        (right.y.atan2(right.x).to_degrees().rem_euclid(360.), toward.z.clamp(-1., 1.).asin().to_degrees())
    }

    /// The next of the 26 views of the cube to the right or left (1 or -1), and up or down. From straight above and below,
    /// right and left turn the picture by a quarter.
    pub fn step(&self, right: i32, higher: i32, up: Up) -> Self {
        let (around, elevation) = Self { axes: up.turn().transpose() * self.axes, ..*self }.direction();
        // The next whole number in that direction, or the nearest one.
        let next = |now: f64, by: i32| match by {
            1.. => (now + 1e-6).floor() + 1.,
            0 => now.round(),
            _ => (now - 1e-6).ceil() - 1.,
        };
        let pole = |elevation: f64| elevation.abs() > 90. - 1e-6;
        let step = if pole(elevation) { 90. } else { 45. };
        let mut around = next(around / step, right) * step;
        let corner = if around.rem_euclid(90.) == 0. { 45. } else { 35.264_389_682_754_654 };
        let levels = [-90., -corner, 0., corner, 90.];
        let to = |level: &&f64| (**level - elevation) * f64::from(higher) > 1e-6;
        let nearest = levels.iter().min_by(|a, b| (*a - elevation).abs().total_cmp(&(*b - elevation).abs()));
        let level = *match higher {
            1.. => levels.iter().find(to).unwrap_or(&levels[4]),
            0 => nearest.expect("there are five"),
            _ => levels.iter().rev().find(to).unwrap_or(&levels[0]),
        };
        if pole(level) && !pole(elevation) {
            // The picture goes along the axes. Between two of them, the one nearer to the front.
            let signed = (around + 180.).rem_euclid(360.) - 180.;
            around = ((signed.abs() / 90. - 1e-6).round() * 90.).copysign(signed);
        }
        Self::angles(around.rem_euclid(360.), level).with_up(up)
    }

    /// A part of the way to another camera: 0 is here and 1 is there.
    pub fn toward(&self, to: &Self, part: f64) -> Self {
        let [a, b] = [self, to].map(|c| DQuat::from_mat3(&c.axes));
        Self { target: self.target.lerp(to.target, part), axes: DMat3::from_quat(a.slerp(b, part)), height: self.height * (to.height / self.height).powf(part) }
    }

    /// Looks from this direction, with the model upright. From straight above and below, it turns as little as possible to
    /// have the picture along the axes.
    pub fn from_direction(&self, toward: DVec3, up: Up) -> Self {
        let back = up.turn().transpose();
        let level = back * toward;
        let around = if level.truncate().length() < 1e-9 {
            (Self { axes: back * self.axes, ..*self }.direction().0 / 90.).round() * 90.
        } else {
            level.x.atan2(-level.y).to_degrees()
        };
        Self::angles(around, level.z.atan2(level.truncate().length()).to_degrees()).with_up(up)
    }

    /// Centers the points and leaves 5% free on each side. Keeps the direction.
    pub fn fit(&mut self, points: impl IntoIterator<Item = DVec3>, aspect: f64) {
        let Some((low, high)) = extent(points.into_iter().map(|p| self.axes.transpose() * p)) else { return };
        self.target = self.axes * ((low + high) / 2.);
        let size = high - low;
        self.height = size.y.max(size.x / aspect) / 0.9;
        if self.height <= size.z * 1e-9 {
            self.height = if size.z > 0. { size.z } else { 1. };
        }
    }

    /// Where a point is in a picture of this size, in pixels from the top left.
    pub fn pixel(&self, point: DVec3, width: u32, height: u32) -> DVec2 {
        let p = self.axes.transpose() * (point - self.target) * (f64::from(height) / self.height);
        DVec2::new(f64::from(width) / 2. + p.x, f64::from(height) / 2. - p.y)
    }

    /// How far the balls inside the picture reach toward the viewer and away, in mm from the target.
    pub fn depths(&self, balls: impl IntoIterator<Item = (DVec3, f64)>, aspect: f64) -> (f64, f64) {
        let half = self.height / 2.;
        let (near, far) = balls.into_iter().fold((f64::NEG_INFINITY, f64::INFINITY), |(near, far), (middle, radius)| {
            let p = self.axes.transpose() * (middle - self.target);
            let outside = p.x.abs() - radius > half * aspect || p.y.abs() - radius > half;
            if outside { (near, far) } else { (near.max(p.z + radius), far.min(p.z - radius)) }
        });
        let (near, far) = if near >= far { (near, far) } else { (0., 0.) }; // nothing in the picture
        let margin = (near - far + self.height) * 0.01;
        (near + margin, far - margin)
    }

    /// From mm, measured from `center`, to Direct3D clip space. `near` and `far` as `depths` gives them.
    pub fn clip(&self, center: DVec3, (near, far): (f64, f64), aspect: f64) -> Mat4 {
        let shift = center - self.target;
        let row = |axis: DVec3, scale: f64, offset: f64| {
            let r = axis * scale;
            Vec4::new(r.x as f32, r.y as f32, r.z as f32, (axis.dot(shift) * scale + offset) as f32)
        };
        let depth = 1. / (far - near);
        Mat4::from_cols(
            row(self.axes.x_axis, 2. / (self.height * aspect), 0.),
            row(self.axes.y_axis, 2. / self.height, 0.),
            row(self.axes.z_axis, depth, -near * depth),
            Vec4::W,
        )
        .transpose()
    }
}

pub fn corners(low: DVec3, high: DVec3) -> [DVec3; 8] {
    std::array::from_fn(|i| DVec3::select(glam::BVec3::new(i & 1 != 0, i & 2 != 0, i & 4 != 0), high, low))
}

pub fn extent(points: impl IntoIterator<Item = DVec3>) -> Option<(DVec3, DVec3)> {
    points.into_iter().fold(None, |box_, p| box_.map_or(Some((p, p)), |(low, high): (DVec3, DVec3)| Some((low.min(p), high.max(p)))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    const SIZE: (u32, u32) = (640, 480);

    fn some_camera() -> Camera {
        Camera { target: DVec3::new(5., -3., 40.), height: 25., ..Camera::angles(30., 20.) }
    }

    #[test]
    fn orbiting_keeps_the_point_it_turns_around() {
        for up in [Up::Z, Up::Y] {
            let mut camera = some_camera().with_up(up);
            let (start, about) = (camera, DVec3::new(9., 1., 35.));
            let pixel = camera.pixel(about, SIZE.0, SIZE.1);
            for _ in 0..36 {
                camera.orbit(10., 3., about, up);
                assert!(camera.pixel(about, SIZE.0, SIZE.1).distance(pixel) < 1e-6);
            }
            // At the top it stops, and 360 degrees around it is the start again.
            assert!(camera.axes.z_axis.dot(if up == Up::Z { DVec3::Z } else { DVec3::Y }) > 1. - 1e-9);
            camera.orbit(0., -70., about, up);
            assert!(camera.target.distance(start.target) < 1e-6 && (camera.axes - start.axes).to_cols_array().iter().all(|v| v.abs() < 1e-9));
        }
    }

    #[test]
    fn steps_go_from_view_to_view() {
        let corner = 35.264_389_682_754_654;
        for up in [Up::Z, Up::Y] {
            // As from the front to its edge with the right side, to the corner above it, to the top and back down.
            let mut camera = Camera::angles(0., 0.).with_up(up);
            for ((right, higher), (around, elevation)) in [
                ((1, 0), (45., 0.)),
                ((0, 1), (45., corner)),
                ((0, 1), (0., 90.)),
                ((0, 1), (0., 90.)),
                ((1, 0), (90., 90.)),
                ((0, -1), (90., 45.)),
                ((1, 0), (135., corner)),
                ((0, -1), (135., 0.)),
                ((0, -1), (135., -corner)),
                ((-1, 0), (90., -45.)),
                ((0, -1), (90., -90.)),
                ((0, 1), (90., -45.)),
                ((0, 1), (90., 0.)),
                ((-1, 0), (45., 0.)),
                ((-1, 0), (0., 0.)),
                ((-1, 0), (315., 0.)),
                ((0, 1), (315., corner)),
                ((0, 1), (0., 90.)),
            ] {
                camera = camera.step(right, higher, up);
                let wanted = Camera::angles(around, elevation).with_up(up).axes;
                assert!(camera.axes.abs_diff_eq(wanted, 1e-9), "{right} {higher} did not get to {around} {elevation}: {camera:?}");
            }
        }
        // From anywhere else to the next one in that direction.
        let from = Camera::angles(50., 25.);
        for ((right, higher), wanted) in [((1, 0), (90., 45.)), ((-1, 0), (45., corner)), ((0, 1), (45., corner)), ((0, -1), (45., 0.))] {
            let wanted = Camera::angles(wanted.0, wanted.1).axes;
            assert!(from.step(right, higher, Up::Z).axes.abs_diff_eq(wanted, 1e-9), "{right} {higher}");
        }
    }

    #[test]
    fn the_way_between_two_views_stays_upright() {
        let (from, to) = (Camera { height: 10., ..Camera::angles(0., 0.) }, Camera { height: 40., target: DVec3::X * 6., ..Camera::angles(180., 0.) });
        assert!(from.toward(&to, 0.).axes.abs_diff_eq(from.axes, 1e-9) && from.toward(&to, 1.).axes.abs_diff_eq(to.axes, 1e-9));
        let half = from.toward(&to, 0.5);
        assert!((half.height - 20.).abs() < 1e-9 && half.target.distance(DVec3::X * 3.) < 1e-9 && half.axes.y_axis.distance(DVec3::Z) < 1e-9, "{half:?}");
    }

    #[test]
    fn any_direction_can_be_looked_from() {
        for up in [Up::Z, Up::Y] {
            for toward in [DVec3::X, DVec3::NEG_Y, DVec3::Z, DVec3::NEG_Z, DVec3::new(0.48, -0.6, 0.64), DVec3::new(-0.36, 0.48, -0.8)] {
                let axes = some_camera().from_direction(toward, up).axes;
                assert!(axes.z_axis.distance(toward) < 1e-9, "{toward}: {axes}");
                assert!((axes.y_axis.dot(up.turn() * DVec3::Z) >= 0.) && axes.x_axis.dot(up.turn() * DVec3::Z).abs() < 1e-9, "{toward} is not upright: {axes}");
            }
        }
        // From above, a picture that was along the axes stays as it was.
        let from_the_right = Camera::angles(90., 20.);
        assert!(from_the_right.from_direction(DVec3::Z, Up::Z).axes.x_axis.distance(DVec3::Y) < 1e-9);
    }

    #[test]
    fn with_y_up_the_front_is_seen_from_z() {
        let camera = Camera::named("front").unwrap().with_up(Up::Y);
        assert_eq!((camera.axes.x_axis, camera.axes.y_axis, camera.axes.z_axis), (DVec3::X, DVec3::Y, DVec3::Z));
        assert_eq!(Camera::named("top").unwrap().with_up(Up::Y).axes.z_axis, DVec3::Y);
    }

    #[test]
    fn the_pointer_holds_on_to_the_model() {
        let (mut camera, pixel) = (some_camera(), DVec2::new(100., 77.));
        let under = camera.point(pixel, SIZE.0, SIZE.1);
        assert!(camera.pixel(under, SIZE.0, SIZE.1).distance(pixel) < 1e-9);
        camera.zoom_at(0.5, pixel, SIZE.0, SIZE.1);
        assert!(camera.pixel(under, SIZE.0, SIZE.1).distance(pixel) < 1e-9 && camera.height == 12.5);
        camera.pan(DVec2::new(20., -8.), SIZE.1);
        assert!(camera.pixel(under, SIZE.0, SIZE.1).distance(pixel + DVec2::new(20., -8.)) < 1e-9);
        for factor in [1e-300, 1e300, 0.] {
            camera.zoom_at(factor, pixel, SIZE.0, SIZE.1);
            assert!(camera.height > 0. && camera.target.is_finite());
        }
    }

    #[test]
    fn a_zoom_box_fills_the_picture() {
        let mut camera = some_camera();
        let (a, b) = (DVec2::new(300., 200.), DVec2::new(100., 300.));
        let corner = camera.point(DVec2::new(100., 200.), SIZE.0, SIZE.1);
        camera.zoom_box(a, b, SIZE.0, SIZE.1);
        let at = camera.pixel(corner, SIZE.0, SIZE.1);
        assert!(at.x.abs() < 1e-6 && at.y >= 0., "{at}");
        let before = camera;
        camera.zoom_box(a, a, SIZE.0, SIZE.1);
        assert_eq!(camera, before, "a click is not a box");
    }

    #[test]
    fn named_views_look_the_right_way() {
        for (name, right, up) in [
            ("front", DVec3::X, DVec3::Z),
            ("back", -DVec3::X, DVec3::Z),
            ("right", DVec3::Y, DVec3::Z),
            ("left", -DVec3::Y, DVec3::Z),
            ("top", DVec3::X, DVec3::Y),
            ("bottom", DVec3::X, -DVec3::Y),
        ] {
            let camera = Camera::named(name).unwrap();
            assert_eq!((camera.axes.x_axis, camera.axes.y_axis), (right, up), "{name}");
        }
        assert!(Camera::named("iso").unwrap().axes.z_axis.abs_diff_eq(DVec3::new(1., -1., 1.).normalize(), 1e-12));
        assert!(Camera::named("side").is_none());
        for (_, azimuth, elevation) in VIEWS {
            let (a, e) = Camera::angles(azimuth, elevation).direction();
            assert!((a - azimuth).abs() < 1e-9 && (e - elevation).abs() < 1e-6);
        }
    }

    #[test]
    fn fit_puts_every_corner_inside_the_picture() {
        let (low, high) = (DVec3::new(1e6, -20., 3.), DVec3::new(1e6 + 40., 10., 5.));
        for (name, ..) in VIEWS {
            for aspect in [0.5, 1., 3.] {
                let mut camera = Camera::named(name).unwrap();
                camera.fit(corners(low, high), aspect);
                let clip = camera.clip(low, camera.depths([around(low, high)], aspect), aspect);
                let seen: Vec<Vec3> = corners(low, high).iter().map(|&p| clip.project_point3((p - low).as_vec3())).collect();
                let most = seen.iter().map(|p| p.x.abs().max(p.y.abs())).fold(0., f32::max);
                assert!((most - 0.9).abs() < 1e-3, "{name} {aspect}: {most}");
                assert!(seen.iter().all(|p| p.z > 0. && p.z < 1.), "{name}: {seen:?}");
            }
        }
    }

    fn around(low: DVec3, high: DVec3) -> (DVec3, f64) {
        ((low + high) / 2., low.distance(high) / 2.)
    }

    #[test]
    fn depths_ignore_what_is_outside_the_picture() {
        let camera = Camera { height: 10., ..Camera::named("front").unwrap() };
        let near = camera.depths([(DVec3::ZERO, 1.)], 1.);
        assert!(near.0 > 1. && near.0 < 1.2 && near.1 == -near.0);
        assert_eq!(camera.depths([(DVec3::ZERO, 1.), (DVec3::new(1e6, 1e6, 0.), 1.)], 1.), near);
        assert!(camera.depths([(DVec3::X * 1e6, 1.)], 1.).0 > 0., "an empty picture still has a depth");
    }

    #[test]
    fn nearer_points_have_smaller_depth() {
        let (low, high) = (DVec3::ZERO, DVec3::ONE);
        let mut camera = Camera::named("front").unwrap();
        camera.fit(corners(low, high), 1.);
        let clip = camera.clip(DVec3::ZERO, camera.depths([around(low, high)], 1.), 1.);
        assert!(clip.project_point3(Vec3::ZERO).z < clip.project_point3(Vec3::Y).z);
    }

    #[test]
    fn a_single_point_can_be_fitted() {
        let mut camera = Camera::named("iso").unwrap();
        camera.fit([DVec3::ONE], 1.);
        assert!(camera.height > 0. && camera.target.abs_diff_eq(DVec3::ONE, 1e-12));
    }
}
