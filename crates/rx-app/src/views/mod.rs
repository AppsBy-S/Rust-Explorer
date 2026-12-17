//! Las piezas de la interfaz. Cada vista **dibuja** y **devuelve acciones**; no
//! cambia el estado global por su cuenta.
//!
//! ¿Por qué acciones? En egui la interfaz se vuelve a ejecutar cada fotograma.
//! Si una vista navegara a otra carpeta en mitad del dibujo, el resto del
//! fotograma dibujaría con datos a medio cambiar (y el *borrow checker* de Rust
//! se quejaría, con razón). Así que las vistas anotan lo que el usuario quiere
//! (`Action::Navigate(...)`) y `app.rs` lo aplica todo junto al final.
//! Esto también nos dará gratis los atajos de teclado y, en la Fase 2, el deshacer.

pub mod commands;
pub mod details;
pub mod dialogs;
pub mod grid;
pub mod items;
pub mod menu;
pub mod miller;
pub mod preview;
pub mod tabs;
pub mod places;
pub mod settings;
pub mod sidebar;
pub mod skins;
pub mod status;
pub mod toolbar;

use egui::{Color32, FontId, Galley, Rect, Response, Sense, Ui, Vec2, text::LayoutJob};
use rx_core::nav::Location;
use rx_core::ops::TransferKind;
use std::path::PathBuf;
use std::sync::Arc;

use crate::icons::{Icon, IconCache};
use crate::state::ViewMode;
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

    // --- Operaciones de archivos (Fase 2) ---
    NewFolder,
    /// Copiar (`cut = false`) o cortar la selección al portapapeles de Windows.
    ToClipboard { cut: bool },
    Paste,
    /// Empezar a renombrar el elemento con el foco (F2).
    StartRename,
    /// Confirmar el nombre nuevo escrito en la fila.
    CommitRename { path: PathBuf, new_name: String },
    /// Supr (papelera) o Mayús+Supr (definitivo, pide confirmación).
    Delete { permanent: bool },
    Undo,
    /// Soltar archivos (arrastrados dentro de la app o desde otra) en una carpeta.
    Drop { sources: Vec<PathBuf>, dest: PathBuf, kind: TransferKind },
    /// Los archivos arrastrados han salido de la ventana: pasar el arrastre a Windows.
    DragOut(Vec<PathBuf>),
    /// Abrir una carpeta en una pestaña nueva (clic central).
    OpenInNewTab(PathBuf),
    NewTab,
    CloseTab(usize),
    SelectTab(usize),
    /// Ctrl+Tab (`true`) o Ctrl+Mayús+Tab (`false`).
    CycleTab(bool),
    SetView(ViewMode),
    ToggleHidden,
    TogglePreview,
    /// Poner el cursor en la caja de búsqueda (Ctrl+F).
    FocusSearch,
    /// Intro en la caja de búsqueda: buscar también en las subcarpetas.
    SearchRecursive(String),
    /// El texto de la caja de búsqueda cambió: filtrar la carpeta actual.
    FilterChanged,
    /// Ir a la carpeta de un archivo y seleccionarlo.
    Reveal(PathBuf),
    SetSkin(String),
    ToggleSkins,
    RefreshSkins,
    OpenSkinsFolder,
    /// Volver al material, tema y efectos que trae la skin.
    ResetAppearance,
    /// Extraer cada archivo comprimido en su propia carpeta nueva.
    Extract(Vec<PathBuf>),
    /// Comprimir la selección en un ZIP en la misma carpeta.
    CompressZip,
    OpenWith(PathBuf),
    Properties(Vec<PathBuf>),
    /// Menú clásico de Windows sobre esos elementos (vacío: sobre la carpeta actual).
    ShellMenu(Vec<PathBuf>),
    /// Encender o apagar una parte de la integración con Windows (Fase 5).
    SetIntegration(Integration, bool),
    /// Encender o apagar el «modo de dibujo compatible» (wgpu; se aplica al reiniciar).
    SetCompatRender(bool),
}

/// Lo que se arrastra dentro de la app (egui lo guarda mientras dura el arrastre).
pub struct DragPayload(pub Vec<PathBuf>);

/// Regla de Windows al soltar: en el mismo disco se mueve, en otro se copia.
/// Ctrl fuerza copiar y Mayús fuerza mover.
pub fn drop_kind(sources: &[PathBuf], dest: &std::path::Path, m: egui::Modifiers) -> TransferKind {
    let same_volume = sources.first().is_some_and(|s| rx_core::ops::same_volume(s, dest));
    if !m.ctrl && (m.shift || same_volume) { TransferKind::Move } else { TransferKind::Copy }
}

/// Las tres partes de la integración con Windows (ver `rx_win::integration`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Integration {
    FolderMenu,
    DefaultFolders,
    WinE,
}

/// Lo que todas las vistas necesitan para dibujar.
pub struct Ui2<'a> {
    pub icons: &'a mut IconCache,
    pub palette: &'a Palette,
    /// Para marcar "Mostrar archivos ocultos" en el menú del clic derecho.
    pub show_hidden: bool,
}

/// Botón cuadrado con un icono, al estilo de la barra del Explorador.
pub fn icon_button(ui: &mut Ui, g: &mut Ui2, icon: Icon, enabled: bool, tooltip: &str) -> Response {
    let size = Vec2::splat(32.0);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    if ui.is_rect_visible(rect) {
        if enabled && response.hovered() {
            ui.painter().rect_filled(rect, g.palette.radius, g.palette.hover);
        }
        let color = if enabled { g.palette.text } else { g.palette.text_dim.gamma_multiply(0.5) };
        paint_icon(ui, g, icon, color, Rect::from_center_size(rect.center(), Vec2::splat(16.0)));
    }
    response.on_hover_text(tooltip)
}

pub fn paint_icon(ui: &Ui, g: &mut Ui2, icon: Icon, color: Color32, rect: Rect) {
    // Juego de iconos "ascii" (skin Terminal): una etiqueta de texto en vez del SVG.
    if g.palette.ascii_icons
        && let Icon::Kind(kind) = icon
    {
        let label = crate::theme::ascii_label(kind);
        let size = (rect.width() * 0.62).clamp(9.0, 40.0);
        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, label, FontId::monospace(size), color);
        return;
    }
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
