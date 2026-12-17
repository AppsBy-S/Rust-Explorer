//! Traducción de la skin (`rx_skin::Skin`) a lo que usa la interfaz: una paleta
//! de colores `Color32`, los "visuals" de egui y los ajustes de Aspecto.
//!
//! Las vistas nunca leen la skin directamente: solo ven `Palette`, que es `Copy`
//! y barata de pasar. Cambiar de skin = construir otra `Palette`.

use egui::{Color32, CornerRadius, Stroke, Visuals};
use rx_core::FileKind;
use rx_skin::{IconSet, MaterialKind, Rgba, Skin, ThemeKind};
use rx_win::Material;

/// Ajustes de aspecto que el usuario cambia en vivo. Al elegir una skin toman
/// los valores de su sección `[window]` y `[effects]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Appearance {
    pub material: Material,
    /// Opacidad del tinte pintado sobre el material: 0 = transparente, 1 = opaco.
    pub tint_opacity: f32,
    pub theme: ThemeChoice,
    pub animations: bool,
    /// Efecto de monitor antiguo (líneas de barrido). Ver `paint_crt`.
    pub crt: bool,
}

impl Appearance {
    pub fn from_skin(s: &Skin) -> Self {
        Self {
            material: material_from(s.window.material),
            tint_opacity: s.window.tint_opacity.clamp(0.0, 1.0),
            theme: match s.window.theme {
                ThemeKind::Sistema => ThemeChoice::System,
                ThemeKind::Claro => ThemeChoice::Light,
                ThemeKind::Oscuro => ThemeChoice::Dark,
            },
            animations: s.effects.animations,
            crt: s.effects.crt.enabled,
        }
    }
}

pub fn material_from(m: MaterialKind) -> Material {
    match m {
        MaterialKind::Mica => Material::Mica,
        MaterialKind::MicaAlt => Material::MicaAlt,
        MaterialKind::Acrylic => Material::Acrylic,
        MaterialKind::Solido => Material::Solid,
    }
}

pub fn material_to(m: Material) -> MaterialKind {
    match m {
        Material::Mica => MaterialKind::Mica,
        Material::MicaAlt => MaterialKind::MicaAlt,
        Material::Acrylic => MaterialKind::Acrylic,
        Material::Solid => MaterialKind::Solido,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeChoice {
    System,
    Light,
    Dark,
}

/// Todo lo que las vistas necesitan saber de la skin para dibujar.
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
    pub popup: Color32,
    /// Color de icono de cada familia, en el orden de `kind_index`.
    kinds: [Color32; 14],
    pub row_height: f32,
    pub radius: u8,
    /// Iconos de archivo como etiquetas de texto (`DIR`, `IMG`…) en vez de SVG.
    pub ascii_icons: bool,
}

pub fn color(c: Rgba) -> Color32 {
    let [r, g, b, a] = c.0;
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

impl Palette {
    pub fn from_skin(s: &Skin, dark: bool) -> Self {
        let c = if dark { &s.colors.oscuro } else { &s.colors.claro };
        let k = &s.icons.colors;
        // Mismo orden que `kind_index`.
        let kinds = [
            k.folder, k.image, k.video, k.audio, k.code, k.document, k.spreadsheet, k.presentation, k.pdf, k.text,
            k.archive, k.executable, k.shortcut, k.generic,
        ]
        .map(color);
        Palette {
            tint: color(c.tint),
            text: color(c.text),
            text_dim: color(c.text_dim),
            accent: color(c.accent),
            selection: color(c.selection),
            hover: color(c.hover),
            panel: color(c.panel),
            border: color(c.border),
            popup: color(c.popup),
            kinds,
            row_height: s.layout.row_height.clamp(18.0, 64.0),
            radius: s.shape.radius,
            ascii_icons: s.icons.set == IconSet::Ascii,
        }
    }

    /// Color de icono por familia de archivo (`[icons.colors]` de la skin).
    pub fn kind_color(&self, kind: FileKind) -> Color32 {
        self.kinds[kind_index(kind)]
    }
}

fn kind_index(kind: FileKind) -> usize {
    match kind {
        FileKind::Folder => 0,
        FileKind::Image => 1,
        FileKind::Video => 2,
        FileKind::Audio => 3,
        FileKind::Code => 4,
        FileKind::Document => 5,
        FileKind::Spreadsheet => 6,
        FileKind::Presentation => 7,
        FileKind::Pdf => 8,
        FileKind::Text => 9,
        FileKind::Archive => 10,
        FileKind::Executable => 11,
        FileKind::Shortcut => 12,
        FileKind::Generic => 13,
    }
}

/// Etiqueta de texto de cada familia para el juego de iconos `ascii`.
pub fn ascii_label(kind: FileKind) -> &'static str {
    match kind {
        FileKind::Folder => "DIR",
        FileKind::Image => "IMG",
        FileKind::Video => "VID",
        FileKind::Audio => "AUD",
        FileKind::Code => "</>",
        FileKind::Document => "DOC",
        FileKind::Spreadsheet => "XLS",
        FileKind::Presentation => "PPT",
        FileKind::Pdf => "PDF",
        FileKind::Text => "TXT",
        FileKind::Archive => "ZIP",
        FileKind::Executable => "EXE",
        FileKind::Shortcut => "LNK",
        FileKind::Generic => "···",
    }
}

/// Traduce la paleta a los "visuals" de egui (colores de botones, campos de texto…).
pub fn visuals(dark: bool, p: &Palette) -> Visuals {
    let mut v = if dark { Visuals::dark() } else { Visuals::light() };
    // Fondos transparentes: el fondo real (material + tinte) lo pintamos nosotros.
    v.panel_fill = Color32::TRANSPARENT;
    v.window_fill = p.popup;
    v.window_stroke = Stroke::new(1.0, p.border);
    v.extreme_bg_color = p.panel;
    v.override_text_color = Some(p.text);
    v.hyperlink_color = p.accent;
    v.selection.bg_fill = p.selection;
    v.selection.stroke = Stroke::new(1.0, p.accent);
    let big = CornerRadius::same(p.radius.saturating_add(2));
    v.window_corner_radius = big;
    v.menu_corner_radius = big;

    let radius = CornerRadius::same(p.radius);
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = radius;
        w.fg_stroke.color = p.text;
    }
    v.widgets.noninteractive.fg_stroke.color = p.text_dim;
    // Botones "planos" al estilo Windows 11: sin fondo hasta que pasas el ratón.
    v.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    v.widgets.inactive.bg_fill = p.panel;
    v.widgets.inactive.bg_stroke = Stroke::NONE;
    v.widgets.hovered.weak_bg_fill = p.hover;
    v.widgets.hovered.bg_fill = p.hover;
    v.widgets.hovered.bg_stroke = Stroke::NONE;
    v.widgets.active.weak_bg_fill = p.selection;
    v.widgets.active.bg_fill = p.accent;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    v
}

/// Efecto CRT ligero: líneas de barrido horizontales y bordes oscurecidos,
/// pintados con egui encima de todo. No es un shader (ver PLAN.md, punto 10):
/// son ~250 rectángulos de 1 px por fotograma, coste despreciable.
pub fn paint_crt(ctx: &egui::Context, crt: &rx_skin::Crt) {
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("crt")));
    let rect = ctx.content_rect();
    let lines = Color32::from_black_alpha((crt.scanlines.clamp(0.0, 1.0) * 255.0) as u8);
    let mut y = rect.top();
    while y < rect.bottom() {
        painter.rect_filled(egui::Rect::from_min_size(egui::pos2(rect.left(), y), egui::vec2(rect.width(), 1.0)), 0, lines);
        y += 3.0;
    }
    // Viñeta: bandas cada vez más oscuras hacia los bordes.
    let strength = crt.vignette.clamp(0.0, 1.0);
    let steps = 12;
    let band = 6.0;
    for i in 0..steps {
        let a = strength * (1.0 - i as f32 / steps as f32).powi(2) * 0.5;
        let c = Color32::from_black_alpha((a * 255.0) as u8);
        let r = rect.shrink(i as f32 * band);
        painter.rect_stroke(r, 0, Stroke::new(band, c), egui::StrokeKind::Inside);
    }
}
