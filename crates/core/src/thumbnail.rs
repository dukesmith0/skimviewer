//! A small picture of a model on a transparent background, for Explorer.

use crate::cache::Cache;
use crate::camera::Camera;
use crate::load::{self, Kernel};
use crate::render::{Image, Palette, Renderer, Scene, Style, View};
use std::time::Duration;

/// Then the file keeps its icon.
const PATIENCE: Duration = Duration::from_secs(10);

/// Draws the bytes of a STEP or STL file as the app shows it first. The colors are already multiplied by the alpha.
pub fn picture(kernel: &dyn Fn() -> Result<Kernel, String>, cache: &Cache, bytes: &[u8], size: u32) -> Result<Image, String> {
    let model = load::quickly(kernel, cache, bytes, PATIENCE)?;
    let mut scene = Scene::of(&model);
    let mut camera = Camera::named("iso").expect("a view with that name");
    let points = scene.points(&[]);
    if points.is_empty() {
        return Err("there is nothing to see".into());
    }
    camera.fit(points, 1.);
    // Without the graphics card, because starting its driver takes 80 ms and drawing without it only 10 to 40.
    let mut renderer = Renderer::new(true).map_err(|e| e.to_string())?;
    let mut on = |background| {
        let view = View { camera, width: size, height: size, style: Style::Solid, edges: true, palette: Palette { background: [background; 3], ..Default::default() }, scale: 1., floor: None, section: None };
        renderer.draw(&mut scene, &view).and_then(|_| renderer.image()).map_err(|e| e.to_string())
    };
    // What shows more of a white background than of a black one is that much transparent.
    let (mut black, white) = (on(0.)?, on(1.)?);
    for (b, w) in black.rgba.as_chunks_mut::<4>().0.iter_mut().zip(white.rgba.as_chunks::<4>().0) {
        b[3] = 255 - (0..3).map(|i| w[i].saturating_sub(b[i])).max().expect("three colors");
    }
    Ok(black)
}
