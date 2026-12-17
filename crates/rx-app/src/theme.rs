//! Tema visual de la Fase 1: la futura skin "Cristal", fija en código.
//!
//! En la Fase 4 estos valores vendrán de `skins/cristal/skin.toml`. Ya los
//! agrupamos en una estructura con los mismos nombres que tendrá el TOML para
//! que ese paso sea solo "leerlos de un archivo".

use egui::{Color32, CornerRadius, Stroke, Visuals};
use rx_core::FileKind;
use rx_win::Material;

/// Ajustes de aspecto que el usuario cambia en vivo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Appearance {
    pub material: Material,
    /// Opacidad del tinte pintado sobre el material: 0 = transparente, 1 = opaco.
    pub tint_opacity: f32,
    pub theme: ThemeChoice,
    pub animations: bool,
}

impl Default for Appearance {
    fn default() -> Self {
        Self { material: Material::Mica, tint_opacity: 0.35, theme: ThemeChoice::System, animations: true }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeChoice {
    System,
    Light,
    Dark,
}

/// Paleta para un modo (claro u oscuro).
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub tint: Color32,
    pub text: Color32,
    pub text_dim: Color32,
    pub accent: Color32,
    pub selection: Color32,
    pub hover: Color32,
    /// Capa sutil para separar zonas (panel lateral, barra de direcciones).
    pub panel: Color32,
    pub border: Color32,
}

impl Palette {
    pub fn cristal(dark: bool) -> Self {
        if dark {
            Palette {
                tint: Color32::from_rgb(0x1c, 0x1f, 0x26),
                text: Color32::from_rgb(0xec, 0xec, 0xef),
                text_dim: Color32::from_rgb(0x9a, 0x9c, 0xa5),
                accent: Color32::from_rgb(0x4c, 0xc2, 0xff),
                selection: Color32::from_rgba_unmultiplied(0x4c, 0xc2, 0xff, 0x38),
                hover: Color32::from_rgba_unmultiplied(0xff, 0xff, 0xff, 0x12),
                panel: Color32::from_rgba_unmultiplied(0xff, 0xff, 0xff, 0x09),
                border: Color32::from_rgba_unmultiplied(0xff, 0xff, 0xff, 0x16),
            }
        } else {
            Palette {
                tint: Color32::from_rgb(0xf3, 0xf4, 0xf8),
                text: Color32::from_rgb(0x1b, 0x1b, 0x1f),
                text_dim: Color32::from_rgb(0x5f, 0x62, 0x6b),
                accent: Color32::from_rgb(0x00, 0x67, 0xc0),
                selection: Color32::from_rgba_unmultiplied(0x00, 0x67, 0xc0, 0x2a),
                hover: Color32::from_rgba_unmultiplied(0x00, 0x00, 0x00, 0x0d),
                panel: Color32::from_rgba_unmultiplied(0xff, 0xff, 0xff, 0x55),
                border: Color32::from_rgba_unmultiplied(0x00, 0x00, 0x00, 0x14),
            }
        }
    }

    /// Color de icono por familia de archivo (en la Fase 4: `[icons.colors]` de la skin).
    pub fn kind_color(&self, kind: FileKind) -> Color32 {
        let hex = match kind {
            FileKind::Folder => 0xF5C04A,
            FileKind::Image => 0x3DDC97,
            FileKind::Video => 0xB48CFF,
            FileKind::Audio => 0xFF7AB6,
            FileKind::Code => 0x4CC2FF,
            FileKind::Document => 0x6FA8FF,
            FileKind::Spreadsheet => 0x34C77B,
            FileKind::Presentation => 0xFF8A5B,
            FileKind::Pdf => 0xFF5A5A,
            FileKind::Text => 0xA0A4AE,
            FileKind::Archive => 0xFFA94D,
            FileKind::Executable => 0x8E9BFF,
            FileKind::Shortcut => 0x4CC2FF,
            FileKind::Generic => 0xA0A4AE,
        };
        Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
    }
}

pub const ROW_HEIGHT: f32 = 28.0;
pub const RADIUS: u8 = 6;

/// Traduce la paleta a los "visuals" de egui (colores de botones, campos de texto…).
pub fn visuals(dark: bool, p: &Palette) -> Visuals {
    let mut v = if dark { Visuals::dark() } else { Visuals::light() };
    // Fondos transparentes: el fondo real (material + tinte) lo pintamos nosotros.
    v.panel_fill = Color32::TRANSPARENT;
    v.window_fill = if dark { Color32::from_rgb(0x2a, 0x2d, 0x35) } else { Color32::from_rgb(0xfb, 0xfb, 0xfd) };
    v.extreme_bg_color = p.panel;
    v.override_text_color = Some(p.text);
    v.hyperlink_color = p.accent;
    v.selection.bg_fill = p.selection;
    v.selection.stroke = Stroke::new(1.0, p.accent);
    v.window_corner_radius = CornerRadius::same(8);
    v.menu_corner_radius = CornerRadius::same(8);

    let radius = CornerRadius::same(RADIUS);
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = radius;
    }
    // Botones "planos" al estilo Windows 11: sin fondo hasta que pasas el ratón.
    v.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    v.widgets.inactive.bg_stroke = Stroke::NONE;
    v.widgets.hovered.weak_bg_fill = p.hover;
    v.widgets.hovered.bg_stroke = Stroke::NONE;
    v.widgets.active.weak_bg_fill = p.selection;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    v
}
