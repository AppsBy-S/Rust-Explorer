//! Las piezas de la interfaz. Cada vista **dibuja** y **devuelve acciones**; no
//! cambia el estado global por su cuenta.
//!
//! ¿Por qué acciones? En egui la interfaz se vuelve a ejecutar cada fotograma.
//! Si una vista navegara a otra carpeta en mitad del dibujo, el resto del
//! fotograma dibujaría con datos a medio cambiar (y el *borrow checker* de Rust
//! se quejaría, con razón). Así que las vistas anotan lo que el usuario quiere
//! (`Action::Navigate(...)`) y `app.rs` lo aplica todo junto al final.
//! Esto también nos dará gratis los atajos de teclado y, en la Fase 2, el deshacer.

pub mod details;
pub mod places;
pub mod settings;
pub mod sidebar;
pub mod status;
pub mod toolbar;

use egui::{Color32, FontId, Galley, Rect, Response, Sense, Ui, Vec2, text::LayoutJob};
use rx_core::nav::Location;
use std::sync::Arc;

use crate::icons::{Icon, IconCache};
use crate::theme::Palette;

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Navigate(Location),
    Back,
    Forward,
    Up,
    Refresh,
    /// Abrir la entrada con este índice: entrar si es carpeta, abrir si es archivo.
    Open(u32),
}

/// Lo que todas las vistas necesitan para dibujar.
pub struct Ui2<'a> {
    pub icons: &'a mut IconCache,
    pub palette: &'a Palette,
}

/// Botón cuadrado con un icono, al estilo de la barra del Explorador.
pub fn icon_button(ui: &mut Ui, g: &mut Ui2, icon: Icon, enabled: bool, tooltip: &str) -> Response {
    let size = Vec2::splat(32.0);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    if ui.is_rect_visible(rect) {
        if enabled && response.hovered() {
            ui.painter().rect_filled(rect, 6, g.palette.hover);
        }
        let color = if enabled { g.palette.text } else { g.palette.text_dim.gamma_multiply(0.5) };
        paint_icon(ui, g, icon, color, Rect::from_center_size(rect.center(), Vec2::splat(16.0)));
    }
    response.on_hover_text(tooltip)
}

pub fn paint_icon(ui: &Ui, g: &mut Ui2, icon: Icon, color: Color32, rect: Rect) {
    let tex = g.icons.get(ui.ctx(), icon, color, rect.width());
    let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    ui.painter().image(tex.id(), rect, uv, Color32::WHITE);
}

/// Texto de una línea recortado con "…" si no cabe en `max_width`.
pub fn elided(ui: &Ui, text: &str, font: FontId, color: Color32, max_width: f32) -> Arc<Galley> {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_width.max(0.0));
    ui.painter().layout_job(job)
}
