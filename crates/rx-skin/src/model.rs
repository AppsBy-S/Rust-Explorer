//! El modelo de una skin: lo que puede ir en `skin.toml`.
//!
//! Todos los campos tienen valor por defecto (`#[serde(default)]`) y los valores
//! por defecto son los de la skin "Cristal". `deny_unknown_fields` hace que una
//! clave mal escrita (p. ej. `acent`) dé un error con su línea, en vez de
//! ignorarse en silencio.

use serde::{Deserialize, Serialize};

use crate::Rgba;

/// Versión del formato que entiende esta versión de la app.
pub const FORMAT: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Skin {
    pub format: u32,
    pub meta: Meta,
    pub layout: Layout,
    pub window: Window,
    pub fonts: Fonts,
    pub colors: Colors,
    pub shape: Shape,
    pub icons: Icons,
    pub effects: Effects,
    pub keys: Keys,
}

impl Default for Skin {
    fn default() -> Self {
        Self {
            format: FORMAT,
            meta: Meta::default(),
            layout: Layout::default(),
            window: Window::default(),
            fonts: Fonts::default(),
            colors: Colors::default(),
            shape: Shape::default(),
            icons: Icons::default(),
            effects: Effects::default(),
            keys: Keys::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Meta {
    pub name: String,
    pub author: String,
    pub description: String,
    /// Carpeta de la skin de la que hereda (vacío = de los valores por defecto).
    pub extends: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LayoutKind {
    /// La del Explorador de Windows 11: panel lateral, barra de comandos y lista.
    Clasica,
    /// Columnas de Miller (como el Finder): carpeta superior | actual | contenido.
    Columnas,
    /// Solo la barra de direcciones y la lista. Todo lo demás, con el teclado.
    Minimal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DefaultView {
    Detalles,
    Lista,
    Iconos,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Layout {
    pub kind: LayoutKind,
    pub command_bar: bool,
    pub sidebar: bool,
    pub sidebar_width: f32,
    pub preview_pane: bool,
    pub status_bar: bool,
    /// Alto de fila en la vista de detalles (píxeles lógicos).
    pub row_height: f32,
    pub default_view: DefaultView,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            kind: LayoutKind::Clasica,
            command_bar: true,
            sidebar: true,
            sidebar_width: 230.0,
            preview_pane: false,
            status_bar: true,
            row_height: 28.0,
            default_view: DefaultView::Detalles,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaterialKind {
    Mica,
    MicaAlt,
    Acrylic,
    Solido,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeKind {
    Sistema,
    Claro,
    Oscuro,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Window {
    pub material: MaterialKind,
    pub theme: ThemeKind,
    /// 0 = transparente … 1 = opaco. Es el valor inicial del deslizador de Aspecto.
    pub tint_opacity: f32,
}

impl Default for Window {
    fn default() -> Self {
        Self { material: MaterialKind::Mica, theme: ThemeKind::Sistema, tint_opacity: 0.35 }
    }
}

/// Fuentes: lista de archivos por orden de preferencia; se usa el primero que exista.
/// Un nombre suelto (`"georgia.ttf"`) se busca en `C:\Windows\Fonts`; una ruta con
/// barras (`"fonts/MiFuente.ttf"`) es relativa a la carpeta de la skin.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Fonts {
    pub ui: Vec<String>,
    pub mono: Vec<String>,
}

impl Default for Fonts {
    fn default() -> Self {
        Self { ui: vec!["SegUIVar.ttf".into(), "segoeui.ttf".into()], mono: vec!["CascadiaMono.ttf".into(), "consola.ttf".into()] }
    }
}

/// Paleta de un modo (claro u oscuro).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Palette {
    /// Color pintado sobre el material de la ventana (con la opacidad del tinte).
    pub tint: Rgba,
    pub text: Rgba,
    pub text_dim: Rgba,
    pub accent: Rgba,
    pub selection: Rgba,
    pub hover: Rgba,
    /// Capa sutil de las zonas (panel lateral, barra de direcciones).
    pub panel: Rgba,
    pub border: Rgba,
    /// Fondo de ventanas y menús emergentes (opaco).
    pub popup: Rgba,
}

/// Solo hace falta para validar una skin suelta (ver `catalog::load`); al resolverla,
/// lo que falte se rellena con la paleta correcta (clara u oscura) de la skin base.
impl Default for Palette {
    fn default() -> Self {
        Colors::default().oscuro
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Colors {
    pub oscuro: Palette,
    pub claro: Palette,
}

impl Default for Colors {
    fn default() -> Self {
        Self {
            oscuro: Palette {
                tint: Rgba::hex(0x1C1F26),
                text: Rgba::hex(0xECECEF),
                text_dim: Rgba::hex(0x9A9CA5),
                accent: Rgba::hex(0x4CC2FF),
                selection: Rgba::hex_alpha(0x4CC2FF38),
                hover: Rgba::hex_alpha(0xFFFFFF12),
                panel: Rgba::hex_alpha(0xFFFFFF09),
                border: Rgba::hex_alpha(0xFFFFFF16),
                popup: Rgba::hex(0x2A2D35),
            },
            claro: Palette {
                tint: Rgba::hex(0xF3F4F8),
                text: Rgba::hex(0x1B1B1F),
                text_dim: Rgba::hex(0x5F626B),
                accent: Rgba::hex(0x0067C0),
                selection: Rgba::hex_alpha(0x0067C02A),
                hover: Rgba::hex_alpha(0x0000000D),
                panel: Rgba::hex_alpha(0xFFFFFF55),
                border: Rgba::hex_alpha(0x00000014),
                popup: Rgba::hex(0xFBFBFD),
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Shape {
    /// Radio de las esquinas (0 = cuadradas).
    pub radius: u8,
}

impl Default for Shape {
    fn default() -> Self {
        Self { radius: 6 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IconSet {
    /// Los iconos SVG propios, coloreados por familia.
    Rx,
    /// Etiquetas de texto (`DIR`, `IMG`, `</>`…) con la fuente monoespaciada.
    Ascii,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Icons {
    pub set: IconSet,
    pub colors: KindColors,
}

impl Default for Icons {
    fn default() -> Self {
        Self { set: IconSet::Rx, colors: KindColors::default() }
    }
}

/// Color del icono de cada familia de archivo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct KindColors {
    pub folder: Rgba,
    pub image: Rgba,
    pub video: Rgba,
    pub audio: Rgba,
    pub code: Rgba,
    pub document: Rgba,
    pub spreadsheet: Rgba,
    pub presentation: Rgba,
    pub pdf: Rgba,
    pub text: Rgba,
    pub archive: Rgba,
    pub executable: Rgba,
    pub shortcut: Rgba,
    pub generic: Rgba,
}

impl Default for KindColors {
    fn default() -> Self {
        Self {
            folder: Rgba::hex(0xF5C04A),
            image: Rgba::hex(0x3DDC97),
            video: Rgba::hex(0xB48CFF),
            audio: Rgba::hex(0xFF7AB6),
            code: Rgba::hex(0x4CC2FF),
            document: Rgba::hex(0x6FA8FF),
            spreadsheet: Rgba::hex(0x34C77B),
            presentation: Rgba::hex(0xFF8A5B),
            pdf: Rgba::hex(0xFF5A5A),
            text: Rgba::hex(0xA0A4AE),
            archive: Rgba::hex(0xFFA94D),
            executable: Rgba::hex(0x8E9BFF),
            shortcut: Rgba::hex(0x4CC2FF),
            generic: Rgba::hex(0xA0A4AE),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Effects {
    pub animations: bool,
    /// Duración de las animaciones (el requisito es < 150 ms).
    pub animation_ms: u32,
    pub crt: Crt,
}

impl Default for Effects {
    fn default() -> Self {
        Self { animations: true, animation_ms: 120, crt: Crt::default() }
    }
}

/// Efecto de monitor antiguo: líneas de barrido y bordes oscurecidos.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Crt {
    /// Si empieza activado (se puede cambiar en Aspecto).
    pub enabled: bool,
    /// Intensidad de las líneas de barrido (0–1).
    pub scanlines: f32,
    /// Oscurecimiento de los bordes (0–1).
    pub vignette: f32,
}

impl Default for Crt {
    fn default() -> Self {
        Self { enabled: false, scanlines: 0.18, vignette: 0.35 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum KeyPreset {
    /// Los atajos del Explorador de Windows.
    Estandar,
    /// Además: h/j/k/l para moverse, `/` para buscar y `:` para escribir una ruta.
    Vim,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Keys {
    pub preset: KeyPreset,
}

impl Default for Keys {
    fn default() -> Self {
        Self { preset: KeyPreset::Estandar }
    }
}
