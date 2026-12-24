//! Where the viewer looks from. Always a parallel projection, so sizes on screen can be compared.

use glam::{DMat3, DVec3, Mat4, Vec4};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// The point in the middle of the picture, in mm.
    pub target: DVec3,
    /// Columns: to the right of the picture, up, and toward the viewer.
    pub axes: DMat3,
    /// How many mm the picture is high.
    pub height: f64,
}

pub const VIEWS: [(&str, f64, f64); 7] =
    [("iso", 45., 35.264_389_682_754_654), ("front", 0., 0.), ("right", 90., 0.), ("back", 180., 0.), ("left", 270., 0.), ("top", 0., 90.), ("bottom", 0., -90.)];

impl Camera {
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

    pub fn named(name: &str) -> Option<Self> {
        VIEWS.iter().find(|v| v.0 == name).map(|v| Self::angles(v.1, v.2))
    }

    /// Azimuth and elevation in degrees.
    pub fn direction(&self) -> (f64, f64) {
        let toward = self.axes.z_axis;
        let right = self.axes.x_axis;
        (right.y.atan2(right.x).to_degrees().rem_euclid(360.), toward.z.clamp(-1., 1.).asin().to_degrees())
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

    /// From mm, measured from `center`, to Direct3D clip space. `low` and `high` are the corners of what is to be seen.
    pub fn clip(&self, center: DVec3, low: DVec3, high: DVec3, aspect: f64) -> Mat4 {
        let depths = corners(low, high).map(|p| self.axes.z_axis.dot(p - self.target));
        let far = depths.iter().copied().fold(f64::INFINITY, f64::min);
        let near = depths.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let margin = (near - far) * 0.01 + self.height * 0.01;
        let (near, far) = (near + margin, far - margin);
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

    /// The depth that `clip` spreads over 0 to 1, in mm.
    pub fn depth_range(&self, low: DVec3, high: DVec3) -> f64 {
        let size = (high - low).abs();
        let depth = self.axes.z_axis.abs().dot(size);
        depth * 1.02 + self.height * 0.02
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
                let clip = camera.clip(low, low, high, aspect);
                let seen: Vec<Vec3> = corners(low, high).iter().map(|&p| clip.project_point3((p - low).as_vec3())).collect();
                let most = seen.iter().map(|p| p.x.abs().max(p.y.abs())).fold(0., f32::max);
                assert!((most - 0.9).abs() < 1e-3, "{name} {aspect}: {most}");
                assert!(seen.iter().all(|p| p.z > 0. && p.z < 1.), "{name}: {seen:?}");
            }
        }
    }

    #[test]
    fn nearer_points_have_smaller_depth() {
        let (low, high) = (DVec3::ZERO, DVec3::ONE);
        let mut camera = Camera::named("front").unwrap();
        camera.fit(corners(low, high), 1.);
        let clip = camera.clip(DVec3::ZERO, low, high, 1.);
        assert!(clip.project_point3(Vec3::ZERO).z < clip.project_point3(Vec3::Y).z);
    }

    #[test]
    fn a_single_point_can_be_fitted() {
        let mut camera = Camera::named("iso").unwrap();
        camera.fit([DVec3::ONE], 1.);
        assert!(camera.height > 0. && camera.target.abs_diff_eq(DVec3::ONE, 1e-12));
    }
}
