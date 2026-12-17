//! Iconos SVG propios → texturas de egui, con caché.
//!
//! Los SVG van **dentro del ejecutable** (`include_str!`): no hay que leer el disco
//! para dibujarlos. Cada SVG usa `{c}` como color; lo sustituimos por el color de la
//! familia (y en la Fase 4, por el de la skin) antes de rasterizar. Así una sola
//! forma sirve para cualquier paleta.
//!
//! Rasterizar con `resvg` cuesta décimas de milisegundo por icono, y solo se hace la
//! primera vez que se pide cada combinación (icono, color, tamaño en píxeles).

use std::collections::HashMap;

use egui::{Color32, ColorImage, Context, TextureHandle, TextureOptions};
use rx_core::FileKind;

// `Star` y `Sort` aún no se usan en la interfaz (llegarán con favoritos y el menú Ordenar),
// pero forman parte del set y el test comprueba que se dibujan.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Icon {
    Kind(FileKind),
    Home,
    Pc,
    Drive,
    Star,
    Back,
    Forward,
    Up,
    Refresh,
    Chevron,
    Settings,
    Sort,
    NewFolder,
    Cut,
    Copy,
    Paste,
    Rename,
    Delete,
    Undo,
    Close,
    Plus,
    Eye,
    Search,
    ViewDetails,
    ViewList,
    ViewIcons,
    PreviewPane,
}

impl Icon {
    fn svg(self) -> &'static str {
        // `include_str!` copia el archivo en el binario al compilar. La ruta es
        // relativa a este archivo .rs.
        macro_rules! icon {
            ($name:literal) => {
                include_str!(concat!("../../../assets/icons/", $name, ".svg"))
            };
        }
        match self {
            Icon::Kind(kind) => match kind {
                FileKind::Folder => icon!("folder"),
                FileKind::Image => icon!("file-image"),
                FileKind::Video => icon!("file-video"),
                FileKind::Audio => icon!("file-audio"),
                FileKind::Code => icon!("file-code"),
                FileKind::Document => icon!("file-document"),
                FileKind::Spreadsheet => icon!("file-spreadsheet"),
                FileKind::Presentation => icon!("file-presentation"),
                FileKind::Pdf => icon!("file-pdf"),
                FileKind::Text => icon!("file-text"),
                FileKind::Archive => icon!("file-archive"),
                FileKind::Executable => icon!("file-executable"),
                FileKind::Shortcut => icon!("file-shortcut"),
                FileKind::Generic => icon!("file-generic"),
            },
            Icon::Home => icon!("ui-home"),
            Icon::Pc => icon!("ui-pc"),
            Icon::Drive => icon!("ui-drive"),
            Icon::Star => icon!("ui-star"),
            Icon::Back => icon!("ui-back"),
            Icon::Forward => icon!("ui-forward"),
            Icon::Up => icon!("ui-up"),
            Icon::Refresh => icon!("ui-refresh"),
            Icon::Chevron => icon!("ui-chevron"),
            Icon::Settings => icon!("ui-settings"),
            Icon::Sort => icon!("ui-sort"),
            Icon::NewFolder => icon!("ui-new-folder"),
            Icon::Cut => icon!("ui-cut"),
            Icon::Copy => icon!("ui-copy"),
            Icon::Paste => icon!("ui-paste"),
            Icon::Rename => icon!("ui-rename"),
            Icon::Delete => icon!("ui-delete"),
            Icon::Undo => icon!("ui-undo"),
            Icon::Close => icon!("ui-close"),
            Icon::Plus => icon!("ui-plus"),
            Icon::Eye => icon!("ui-eye"),
            Icon::Search => icon!("ui-search"),
            Icon::ViewDetails => icon!("ui-view-details"),
            Icon::ViewList => icon!("ui-view-list"),
            Icon::ViewIcons => icon!("ui-view-icons"),
            Icon::PreviewPane => icon!("ui-preview"),
        }
    }
}

#[derive(Default)]
pub struct IconCache {
    textures: HashMap<(Icon, [u8; 4], u32), TextureHandle>,
}

impl IconCache {
    /// Devuelve la textura del icono a `size` puntos lógicos.
    ///
    /// Se rasteriza a `size × pixels_per_point` píxeles físicos para que salga
    /// nítido en pantallas con escala del 125 %, 150 %, etc.
    pub fn get(&mut self, ctx: &Context, icon: Icon, color: Color32, size: f32) -> TextureHandle {
        let px = (size * ctx.pixels_per_point()).round().max(1.0) as u32;
        let key = (icon, color.to_array(), px);
        self.textures
            .entry(key)
            .or_insert_with(|| {
                let image = rasterize(icon.svg(), color, px);
                ctx.load_texture(format!("icon-{icon:?}-{px}"), image, TextureOptions::LINEAR)
            })
            .clone()
    }

    /// Vacía la caché (por ejemplo, al cambiar la escala de la pantalla).
    pub fn clear(&mut self) {
        self.textures.clear();
    }
}

fn rasterize(svg: &str, color: Color32, px: u32) -> ColorImage {
    let hex = format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b());
    let svg = svg.replace("{c}", &hex);
    let tree = resvg::usvg::Tree::from_str(&svg, &resvg::usvg::Options::default(), &resvg::usvg::Resolvers::default())
        .expect("los SVG incluidos son válidos (lo comprueba un test)");
    let mut pixmap = resvg::tiny_skia::Pixmap::new(px, px).expect("tamaño > 0");
    let scale = px as f32 / tree.size().width();
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    // tiny-skia entrega RGBA "premultiplicado" (el color ya multiplicado por la
    // transparencia), que es justo lo que egui espera internamente.
    ColorImage::from_rgba_premultiplied([px as usize, px as usize], pixmap.data())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_icons_parse_and_render() {
        let mut all: Vec<Icon> = FileKind::ALL.iter().map(|&k| Icon::Kind(k)).collect();
        all.extend([
            Icon::Home,
            Icon::Pc,
            Icon::Drive,
            Icon::Star,
            Icon::Back,
            Icon::Forward,
            Icon::Up,
            Icon::Refresh,
            Icon::Chevron,
            Icon::Settings,
            Icon::Sort,
            Icon::NewFolder,
            Icon::Cut,
            Icon::Copy,
            Icon::Paste,
            Icon::Rename,
            Icon::Delete,
            Icon::Undo,
            Icon::Close,
            Icon::Plus,
            Icon::Eye,
            Icon::Search,
            Icon::ViewDetails,
            Icon::ViewList,
            Icon::ViewIcons,
            Icon::PreviewPane,
        ]);
        for icon in all {
            let img = rasterize(icon.svg(), Color32::from_rgb(200, 100, 50), 24);
            let visible = img.pixels().iter().filter(|p| p.a() > 0).count();
            assert!(visible > 10, "{icon:?} no dibuja nada");
        }
    }
}
