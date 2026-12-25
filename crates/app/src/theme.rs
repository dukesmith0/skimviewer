//! Every color of the app. DESIGN.md section 5 decides them. No other file here may have a color of its own.

use egui::{Color32, Context, Response, Shadow, Stroke, StrokeKind, Ui, Visuals, vec2};
use skimview_core::render::Palette;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub dark: bool,
    pub viewport: Color32,
    pub panel: Color32,
    pub control: Color32,
    pub border: Color32,
    pub text: Color32,
    pub text_muted: Color32,
    pub grid: Color32,
    pub model_edge: Color32,
    /// Selection, the active tool, measurements, the section plane and keyboard focus. Nothing else.
    pub accent: Color32,
    /// Cut faces that are to stand out from their bodies.
    pub cut: Color32,
    pub error: Color32,
    /// X, Y and Z: red, green and blue, as light or dark as it takes to read them.
    pub axes: [Color32; 3],
}

const fn hex(rgb: u32) -> Color32 {
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

pub const LIGHT: Theme = Theme {
    dark: false,
    viewport: hex(0xE9EBED),
    panel: hex(0xF7F8F8),
    control: hex(0xFFFFFF),
    border: hex(0xCDD1D5),
    text: hex(0x1A1C1E),
    text_muted: hex(0x5C6166),
    grid: hex(0xD3D7DA),
    model_edge: hex(0x2B2E31),
    accent: hex(0x0B7A7C),
    cut: hex(0xE07A2F),
    error: hex(0xB3261E),
    axes: [hex(0xB8322A), hex(0x2E7D32), hex(0x2A5BD7)],
};

pub const DARK: Theme = Theme {
    dark: true,
    viewport: hex(0x141517),
    panel: hex(0x1F2123),
    control: hex(0x2A2D30),
    border: hex(0x3A3E42),
    text: hex(0xECEDEE),
    text_muted: hex(0xA2A7AD),
    grid: hex(0x26292C),
    model_edge: hex(0x0A0B0C),
    accent: hex(0x3CC8C4),
    cut: hex(0xE07A2F),
    error: hex(0xFF8A80),
    axes: [hex(0xF0716A), hex(0x6CC070), hex(0x7FA8FF)],
};

/// The one that is on the screen.
pub fn now(ui: &Ui) -> &'static Theme {
    if ui.visuals().dark_mode { &DARK } else { &LIGHT }
}

/// Tells egui about both. Which one is used, `Context::set_theme` says.
pub fn apply(ctx: &Context) {
    ctx.style_mut_of(egui::Theme::Light, |style| style.visuals = LIGHT.visuals());
    ctx.style_mut_of(egui::Theme::Dark, |style| style.visuals = DARK.visuals());
}

/// `None` follows Windows.
pub fn choose(ctx: &Context, dark: Option<bool>) {
    ctx.set_theme(dark.map_or(egui::ThemePreference::System, |dark| if dark { egui::Theme::Dark } else { egui::Theme::Light }.into()));
}

/// For menus with switches. An empty ring or box must be seen, and egui takes the borders away in menus.
pub fn switches(ui: &mut Ui) {
    ui.spacing_mut().button_padding = vec2(8., 3.);
    let (border, focus) = (Stroke::new(1., now(ui).text_muted), now(ui).focus());
    let w = &mut ui.visuals_mut().widgets;
    (w.inactive.bg_stroke, w.hovered.bg_stroke, w.active.bg_stroke) = (border, border, focus);
}

/// For what is painted by hand, where egui shows nothing.
pub fn ring(ui: &Ui, response: &Response) {
    if response.has_focus() {
        ui.painter().rect_stroke(response.rect, 3., now(ui).focus(), StrokeKind::Inside);
    }
}

impl Theme {
    /// Around what the keyboard is on.
    pub fn focus(&self) -> Stroke {
        Stroke::new(2., self.accent)
    }

    /// Behind something selected, light enough for normal text on it.
    pub fn selected(&self) -> Color32 {
        self.panel.lerp_to_gamma(self.accent, if self.dark { 0.3 } else { 0.22 })
    }

    /// Behind every other row of a table.
    pub fn stripe(&self) -> Color32 {
        self.panel.lerp_to_gamma(self.border, 0.4)
    }

    /// For what is drawn into the picture of the model.
    pub fn palette(&self) -> Palette {
        let [background, accent, cut, grid, edge] = [self.viewport, self.accent, self.cut, self.grid, self.model_edge].map(|color| {
            let [r, g, b, _] = egui::Rgba::from(color).to_array();
            [r, g, b]
        });
        Palette { background, accent, cut, grid, edge }
    }

    fn visuals(&self) -> Visuals {
        let mut v = if self.dark { Visuals::dark() } else { Visuals::light() };
        let shadow = Shadow { offset: [0, 2], blur: 8, spread: 0, color: Color32::from_black_alpha(if self.dark { 80 } else { 40 }) };
        (v.panel_fill, v.window_fill, v.extreme_bg_color, v.faint_bg_color) = (self.panel, self.control, self.control, self.control);
        v.window_stroke = Stroke::new(1., self.border);
        (v.window_shadow, v.popup_shadow) = (shadow, shadow);
        v.selection.bg_fill = self.selected();
        v.selection.stroke = Stroke::new(1., self.text);
        (v.hyperlink_color, v.warn_fg_color, v.error_fg_color) = (self.accent, self.text, self.error);
        v.weak_text_color = Some(self.text_muted);
        let w = &mut v.widgets;
        for (state, fill) in [(&mut w.noninteractive, self.panel), (&mut w.inactive, self.control), (&mut w.hovered, self.border), (&mut w.active, self.border), (&mut w.open, self.border)] {
            (state.bg_fill, state.weak_bg_fill) = (fill, fill);
            state.bg_stroke = Stroke::new(1., self.border);
            state.fg_stroke = Stroke::new(1., self.text);
        }
        w.active.bg_stroke = self.focus(); // egui shows a button with the focus like one that is held down
        w.inactive.weak_bg_fill = Color32::TRANSPARENT; // buttons are flat until the mouse is there
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As in WCAG 2: 21 is black on white, 1 is no difference.
    fn contrast(a: Color32, b: Color32) -> f32 {
        let light = |c| egui::Rgba::from(c).to_array().iter().zip([0.2126, 0.7152, 0.0722]).map(|(v, share)| v * share).sum::<f32>() + 0.05;
        let (a, b) = (light(a), light(b));
        a.max(b) / a.min(b)
    }

    #[test]
    fn everything_can_be_read() {
        assert!((contrast(hex(0xFFFFFF), hex(0)) - 21.).abs() < 0.01);
        for theme in [LIGHT, DARK] {
            // Tables have no other text.
            assert!([theme.text, theme.text_muted].into_iter().all(|text| contrast(text, theme.stripe()) >= 4.5));
            assert!(contrast(theme.stripe(), theme.panel) > 1.1, "nobody would see the rows");
            for behind in [theme.panel, theme.control] {
                for text in [theme.text, theme.text_muted, theme.accent, theme.error] {
                    assert!(contrast(text, behind) >= 4.5, "{text:?} on {behind:?}: {}", contrast(text, behind));
                }
            }
            assert!(contrast(theme.text, theme.selected()) >= 4.5, "a selected row: {}", contrast(theme.text, theme.selected()));
            assert!(contrast(theme.text, theme.border) >= 4.5, "under the mouse: {}", contrast(theme.text, theme.border));
            for line in theme.axes.into_iter().chain([theme.accent]) {
                assert!(contrast(line, theme.viewport) >= 3., "{line:?}: {}", contrast(line, theme.viewport));
            }
        }
    }

    #[test]
    fn no_other_file_has_a_color() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        for file in std::fs::read_dir(folder).unwrap().map(|e| e.unwrap().path()).filter(|p| !p.ends_with("theme.rs")) {
            let text = std::fs::read_to_string(&file).unwrap();
            for (n, line) in text.split("mod tests").next().unwrap().lines().enumerate() {
                let color = ["Color32::from_", "Color32::WHITE", "Color32::BLACK", "Color32::GRAY", "Rgba::from_"].iter().any(|c| line.contains(c));
                assert!(!color, "{}:{}: {line}", file.display(), n + 1);
            }
        }
    }
}
